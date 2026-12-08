// SPDX-License-Identifier: GPL-3.0-or-later
//! Reconstrução do layout para exportação: linhas, parágrafos, títulos,
//! listas, tabelas, cabeçalhos e rodapés. As regras geométricas funcionam
//! sozinhas; o modelo de layout, quando presente, melhora a classificação.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use image::RgbImage;
use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;

use crate::error::PdfError;
use crate::types::Rect;

/// Texto de uma página, em coordenadas da página (pontos, origem no topo).
#[derive(Debug, Clone)]
pub struct Span {
    pub rect: Rect,
    pub text: String,
    pub size: f32,
    pub font: String,
    pub color: String,
    pub bold: bool,
    pub italic: bool,
    /// Linha de base na página; `None` em texto inclinado.
    pub baseline: Option<f32>,
    /// Ajuste entre letras (pontos) para a largura coincidir com a original.
    pub spacing: f32,
    /// Posição do objeto na página.
    pub index: u32,
}

pub struct Picture {
    pub rect: Rect,
    pub png: Vec<u8>,
}

pub struct PageData {
    pub width: f32,
    pub height: f32,
    pub spans: Vec<Span>,
    pub pictures: Vec<Picture>,
    /// Página desenhada sem o texto extraído (PNG ou JPEG e a extensão).
    pub background: Option<(Vec<u8>, &'static str)>,
    /// Imagem da página, usada pelo modelo de layout.
    pub render: Option<RgbImage>,
}

#[derive(Debug, Clone)]
pub struct Line {
    pub rect: Rect,
    /// Trechos da esquerda para a direita; os espaços já estão no texto.
    pub spans: Vec<Span>,
}

impl Line {
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }

    pub fn size(&self) -> f32 {
        self.spans.iter().map(|s| s.size).fold(0.0, f32::max)
    }
}

pub enum Block {
    Title(Vec<Span>),
    Heading(Vec<Span>),
    Paragraph { spans: Vec<Span>, centered: bool },
    ListItem { spans: Vec<Span>, numbered: bool },
    /// Células e corpo da fonte.
    Table(Vec<Vec<String>>, f32),
    /// Índice em `PageData::pictures`.
    Picture(usize),
}

pub struct PageLayout {
    pub blocks: Vec<Block>,
}

pub struct Layout {
    pub pages: Vec<PageLayout>,
    pub header: String,
    pub footer: String,
}

// ---- Linhas ---------------------------------------------------------------

pub fn lines(spans: &[Span]) -> Vec<Line> {
    let mut sorted: Vec<&Span> = spans.iter().collect();
    // Pela linha de base: letras com descendente (p, g) têm outro centro.
    let middle = |s: &Span| s.baseline.map_or(s.rect[1] + s.rect[3] / 2.0, |b| b - s.size * 0.3);
    sorted.sort_by(|a, b| middle(a).total_cmp(&middle(b)));
    let mut rows: Vec<Vec<&Span>> = Vec::new();
    for span in sorted {
        match rows.last_mut() {
            Some(row) if (middle(span) - middle(row[0])).abs() < row[0].size.max(span.size) * 0.45 => row.push(span),
            _ => rows.push(vec![span]),
        }
    }
    rows.into_iter()
        .map(|mut row| {
            row.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
            let mut spans: Vec<Span> = Vec::new();
            let mut rect = row[0].rect;
            for span in row {
                let mut span = span.clone();
                let mut joins = false;
                if let Some(last) = spans.last() {
                    let gap = span.rect[0] - (last.rect[0] + last.rect[2]);
                    // Alguns PDFs guardam uma letra por objeto.
                    joins = gap < span.size * 0.6
                        && (last.size - span.size).abs() < 0.5
                        && (&last.font, &last.color, last.bold, last.italic)
                            == (&span.font, &span.color, span.bold, span.italic);
                    // O algarismo 1 deixa uma folga larga que não é um espaço.
                    let space = if last.text.ends_with('1') { 0.3 } else { 0.2 };
                    if gap > span.size * space && !last.text.ends_with(' ') {
                        span.text.insert(0, ' ');
                    }
                }
                let right = (rect[0] + rect[2]).max(span.rect[0] + span.rect[2]);
                let bottom = (rect[1] + rect[3]).max(span.rect[1] + span.rect[3]);
                rect = [rect[0].min(span.rect[0]), rect[1].min(span.rect[1]), 0.0, 0.0];
                rect[2] = right - rect[0];
                rect[3] = bottom - rect[1];
                match spans.last_mut() {
                    Some(last) if joins => {
                        last.text.push_str(&span.text);
                        last.rect[2] = span.rect[0] + span.rect[2] - last.rect[0];
                    }
                    _ => spans.push(span),
                }
            }
            Line { rect, spans }
        })
        .collect()
}

/// Células de uma linha: trechos separados por espaços largos.
pub fn cells(line: &Line) -> Vec<(f32, String)> {
    let mut out: Vec<(f32, String)> = Vec::new();
    let mut end = f32::MIN;
    for span in &line.spans {
        if out.is_empty() || span.rect[0] - end > span.size * 1.5 {
            out.push((span.rect[0], span.text.trim().to_string()));
        } else if let Some(last) = out.last_mut() {
            last.1.push_str(&span.text);
        }
        end = span.rect[0] + span.rect[2];
    }
    out
}

/// Monta uma grade a partir de linhas, agrupando os inícios de coluna.
pub fn table(rows: &[Line]) -> Vec<Vec<String>> {
    let split: Vec<Vec<(f32, String)>> = rows.iter().map(cells).collect();
    let mut starts: Vec<f32> = split.iter().flatten().map(|c| c.0).collect();
    starts.sort_by(f32::total_cmp);
    starts.dedup_by(|a, b| (*a - *b).abs() < 12.0);
    let mut grid: Vec<Vec<String>> = Vec::new();
    let mut bottom = f32::MIN;
    for (line, row) in rows.iter().zip(split) {
        // Continuação de célula: bem colada à anterior e sem todas as colunas.
        let wraps = line.rect[1] - bottom < line.size() * 0.45 && row.len() < starts.len();
        bottom = line.rect[1] + line.rect[3];
        if !wraps || grid.is_empty() {
            grid.push(vec![String::new(); starts.len()]);
        }
        if let Some(out) = grid.last_mut() {
            for (x, text) in row {
                let column = starts.iter().rposition(|s| *s <= x + 6.0).unwrap_or(0);
                if !out[column].is_empty() {
                    out[column].push(' ');
                }
                out[column].push_str(&text);
            }
        }
    }
    grid
}

// ---- Modelo de layout -----------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Label {
    Title,
    Section,
    ListItem,
    Table,
    Header,
    Footer,
    Other,
}

pub struct Region {
    pub label: Label,
    pub rect: Rect,
    pub score: f32,
}

/// Modelo `docling-layout-heron` executado pelo ONNX Runtime.
pub struct Detector {
    session: Mutex<Session>,
    _environment: Environment,
}

fn model_error(e: impl std::fmt::Display) -> PdfError {
    PdfError::Other(format!("modelo de layout: {e}"))
}

impl Detector {
    /// `None` se os arquivos de `scripts/obter-modelos` não estiverem na pasta.
    /// Carregado uma vez por processo: o ONNX Runtime não se reinicializa.
    pub fn load(dirs: &[PathBuf]) -> Option<&'static Self> {
        static LOADED: Mutex<Option<&'static Detector>> = Mutex::new(None);
        let mut loaded = LOADED.lock().ok()?;
        if loaded.is_none() {
            *loaded = Self::open(dirs).map(|d| &*Box::leak(Box::new(d)));
        }
        *loaded
    }

    fn open(dirs: &[PathBuf]) -> Option<Self> {
        let library = if cfg!(windows) { "onnxruntime.dll" } else { "libonnxruntime.so" };
        let dir: &Path = dirs.iter().find(|d| d.join(library).is_file() && d.join("layout.onnx").is_file())?;
        let environment = ort::init_from(dir.join(library)).ok()?.build().ok()?;
        let session = Session::builder(&environment).ok()?.commit_from_file(dir.join("layout.onnx")).ok()?;
        Some(Self { session: Mutex::new(session), _environment: environment })
    }

    /// Regiões da página, em pontos.
    pub fn detect(&self, render: &RgbImage, width: f32, height: f32) -> Result<Vec<Region>, PdfError> {
        let small = image::imageops::resize(render, 640, 640, image::imageops::FilterType::Triangle);
        let mut data = vec![0u8; 3 * 640 * 640];
        for (i, pixel) in small.pixels().enumerate() {
            for c in 0..3 {
                data[c * 640 * 640 + i] = pixel.0[c];
            }
        }
        let images = Tensor::from_array(([1usize, 3, 640, 640], data)).map_err(model_error)?;
        // Pedindo o tamanho em centésimos de ponto, as caixas saem na página.
        let sizes = Tensor::from_array(([1usize, 2], vec![(width * 100.0) as i64, (height * 100.0) as i64]))
            .map_err(model_error)?;
        let mut session = self.session.lock().map_err(model_error)?;
        let outputs = session
            .run(ort::inputs!["images" => images, "orig_target_sizes" => sizes])
            .map_err(model_error)?;
        let (_, labels) = outputs["labels"].try_extract_tensor::<i64>().map_err(model_error)?;
        let (_, boxes) = outputs["boxes"].try_extract_tensor::<f32>().map_err(model_error)?;
        let (_, scores) = outputs["scores"].try_extract_tensor::<f32>().map_err(model_error)?;
        Ok(labels
            .iter()
            .zip(scores)
            .zip(boxes.chunks_exact(4))
            .filter(|((_, score), _)| **score > 0.4)
            .map(|((&label, &score), b)| Region {
                label: match label {
                    10 => Label::Title,
                    7 => Label::Section,
                    3 => Label::ListItem,
                    8 | 11 => Label::Table,
                    5 => Label::Header,
                    4 => Label::Footer,
                    _ => Label::Other,
                },
                rect: [b[0] / 100.0, b[1] / 100.0, (b[2] - b[0]) / 100.0, (b[3] - b[1]) / 100.0],
                score,
            })
            .collect())
    }
}

// ---- Blocos ---------------------------------------------------------------

fn region_of<'a>(line: &Line, regions: &'a [Region]) -> Option<(usize, &'a Region)> {
    let x = line.rect[0] + line.rect[2] / 2.0;
    let y = line.rect[1] + line.rect[3] / 2.0;
    regions
        .iter()
        .enumerate()
        .filter(|(_, r)| x >= r.rect[0] && x <= r.rect[0] + r.rect[2] && y >= r.rect[1] && y <= r.rect[1] + r.rect[3])
        .max_by(|a, b| a.1.score.total_cmp(&b.1.score))
}

/// Marcador de lista no começo do texto: devolve se é numerado e o seu tamanho.
fn list_marker(text: &str) -> Option<(bool, usize)> {
    for mark in ["• ", "◦ ", "▪ ", "- ", "– ", "* "] {
        if text.starts_with(mark) {
            return Some((false, mark.len()));
        }
    }
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    let rest = &text[digits..];
    ((1..=3).contains(&digits) && (rest.starts_with(". ") || rest.starts_with(") "))).then_some((true, digits + 2))
}

/// Texto sem números, para reconhecer o que se repete em cabeçalhos.
fn repeated_key(text: &str) -> String {
    text.chars().filter(|c| !c.is_ascii_digit()).collect::<String>().trim().to_lowercase()
}

/// Ordena em duas colunas quando há um corredor vazio no meio da página.
fn reading_order(mut all: Vec<Line>, width: f32) -> Vec<Line> {
    let middle = width / 2.0;
    let mut split: Vec<Line> = Vec::new();
    // Separa linhas formadas por trechos das duas colunas.
    let two = all.iter().filter(|l| cells(l).len() == 2 && cells(l)[1].0 > middle - 20.0).count();
    let long = all.iter().filter(|l| cells(l).iter().all(|c| c.1.len() > 25)).count();
    if two > 5 && long * 2 > all.len() {
        let mut right = Vec::new();
        for line in all.drain(..) {
            let (a, b): (Vec<Span>, Vec<Span>) = line.spans.into_iter().partition(|s| s.rect[0] < middle - 20.0);
            split.extend(lines(&a));
            right.extend(lines(&b));
        }
        split.extend(right);
        return split;
    }
    all
}

/// Linhas vizinhas com várias colunas formam uma tabela.
fn table_run(all: &[Line], from: usize) -> usize {
    let mut end = from;
    while end < all.len() && cells(&all[end]).len() >= 2 {
        end += 1;
    }
    if end - from >= 3 { end } else { from }
}

fn page_blocks(page: &PageData, all: Vec<Line>, regions: &[Region], body: f32) -> Vec<Block> {
    let mut out: Vec<(f32, Block)> = Vec::new();
    // Parágrafo em construção: spans, última linha e região.
    let mut open: Option<(Vec<Span>, Line, Option<usize>, Option<bool>)> = None;
    let margin = all.iter().map(|l| l.rect[0] + l.rect[2]).fold(0.0, f32::max);
    let flush = |open: &mut Option<(Vec<Span>, Line, Option<usize>, Option<bool>)>, out: &mut Vec<(f32, Block)>| {
        if let Some((spans, last, _, list)) = open.take() {
            let center = last.rect[0] + last.rect[2] / 2.0;
            let block = match list {
                Some(numbered) => Block::ListItem { spans, numbered },
                None => Block::Paragraph {
                    spans,
                    centered: (center - page.width / 2.0).abs() < 8.0 && last.rect[2] < page.width * 0.7,
                },
            };
            out.push((last.rect[1], block));
        }
    };

    let mut i = 0;
    while i < all.len() {
        let line = &all[i];
        let region = region_of(line, regions);
        let label = region.map(|r| r.1.label);

        // Tabela indicada pelo modelo ou reconhecida pelo alinhamento.
        let table_end = if label == Some(Label::Table) {
            let id = region.map(|r| r.0);
            i + all[i..].iter().take_while(|l| region_of(l, regions).map(|r| r.0) == id).count()
        } else if regions.is_empty() {
            table_run(&all, i)
        } else {
            i
        };
        if table_end > i {
            flush(&mut open, &mut out);
            let rows = &all[i..table_end];
            let size = rows.iter().map(Line::size).fold(f32::MAX, f32::min);
            out.push((line.rect[1], Block::Table(table(rows), size)));
            i = table_end;
            continue;
        }

        let text = line.text();
        let size = line.size();
        let bold = line.spans.iter().all(|s| s.bold);
        let heading = matches!(label, Some(Label::Title | Label::Section))
            || size > body * 1.2
            || (bold && size >= body && text.len() < 70 && !text.ends_with('.'));
        if heading {
            flush(&mut open, &mut out);
            let title = label == Some(Label::Title) || size > body * 1.6;
            let spans = line.spans.clone();
            out.push((line.rect[1], if title { Block::Title(spans) } else { Block::Heading(spans) }));
            i += 1;
            continue;
        }

        let marker = list_marker(&text);
        let continues = open.as_ref().is_some_and(|(_, last, id, _)| {
            let gap = line.rect[1] - (last.rect[1] + last.rect[3]);
            marker.is_none()
                && *id == region.map(|r| r.0)
                && gap < size * 0.9
                && gap > -size
                && (size - last.size()).abs() < 1.0
                // A linha anterior chegou perto da margem: o texto segue.
                && (id.is_some() || last.rect[0] + last.rect[2] > margin - size * 5.0)
        });
        let mut spans = line.spans.clone();
        if continues {
            if let Some((all_spans, last, _, _)) = open.as_mut() {
                if let Some(tail) = all_spans.last_mut() {
                    let starts_lower = text.chars().next().is_some_and(char::is_lowercase);
                    if tail.text.ends_with('-') && starts_lower {
                        tail.text.pop();
                    } else {
                        tail.text.push(' ');
                    }
                }
                all_spans.append(&mut spans);
                *last = line.clone();
            }
        } else {
            flush(&mut open, &mut out);
            let list = marker.map(|(numbered, len)| {
                if let Some(first) = spans.first_mut() {
                    first.text = first.text.get(len..).unwrap_or("").to_string();
                }
                numbered
            });
            let list = list.or((label == Some(Label::ListItem)).then_some(false));
            open = Some((spans, line.clone(), region.map(|r| r.0), list));
        }
        i += 1;
    }
    flush(&mut open, &mut out);

    for (index, picture) in page.pictures.iter().enumerate() {
        let at = out.iter().position(|(y, _)| *y > picture.rect[1]).unwrap_or(out.len());
        out.insert(at, (picture.rect[1], Block::Picture(index)));
    }
    out.into_iter().map(|(_, b)| b).collect()
}

pub fn analyze(pages: &[PageData], detector: Option<&Detector>) -> Result<Layout, PdfError> {
    // Tamanho de fonte mais usado: o do corpo do texto.
    let mut sizes = std::collections::HashMap::<u32, usize>::new();
    for span in pages.iter().flat_map(|p| &p.spans) {
        *sizes.entry((span.size * 2.0).round() as u32).or_default() += span.text.len();
    }
    let body = sizes.into_iter().max_by_key(|s| s.1).map_or(11.0, |s| s.0 as f32 / 2.0);

    let mut prepared = Vec::with_capacity(pages.len());
    for page in pages {
        let regions = match (detector, &page.render) {
            (Some(d), Some(render)) => d.detect(render, page.width, page.height)?,
            _ => Vec::new(),
        };
        prepared.push((reading_order(lines(&page.spans), page.width), regions));
    }

    // Cabeçalho e rodapé: marcados pelo modelo ou repetidos nas margens.
    let margin_line = |page: &PageData, line: &Line, top: bool| {
        if top { line.rect[1] < page.height * 0.08 } else { line.rect[1] > page.height * 0.9 }
    };
    let mut header = String::new();
    let mut footer = String::new();
    for top in [true, false] {
        let wanted = if top { Label::Header } else { Label::Footer };
        let mut seen = std::collections::HashMap::<String, usize>::new();
        for (page, (all, _)) in pages.iter().zip(&prepared) {
            for line in all.iter().filter(|l| margin_line(page, l, top)) {
                *seen.entry(repeated_key(&line.text())).or_default() += 1;
            }
        }
        let target = if top { &mut header } else { &mut footer };
        for (page, (all, regions)) in pages.iter().zip(&mut prepared) {
            all.retain(|line| {
                let repeated = pages.len() > 1
                    && margin_line(page, line, top)
                    && seen.get(&repeated_key(&line.text())).is_some_and(|n| *n * 2 > pages.len());
                let marked = region_of(line, regions).is_some_and(|r| r.1.label == wanted);
                // Um trecho marcado numa única página continua no corpo.
                let out = repeated || (marked && pages.len() == 1);
                if out && target.is_empty() {
                    *target = line.text();
                }
                !out
            });
        }
    }

    let pages = pages
        .iter()
        .zip(prepared)
        .map(|(page, (all, regions))| PageLayout { blocks: page_blocks(page, all, &regions, body) })
        .collect();
    Ok(Layout { pages, header, footer })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(x: f32, y: f32, w: f32, text: &str) -> Span {
        Span {
            rect: [x, y, w, 10.0],
            text: text.into(),
            size: 11.0,
            font: "Arial".into(),
            color: "#000000".into(),
            bold: false,
            italic: false,
            baseline: Some(y + 8.0),
            spacing: 0.0,
            index: 0,
        }
    }

    #[test]
    fn junta_paragrafos_reconhece_listas_e_tabelas() {
        let spans = vec![
            span(50.0, 100.0, 400.0, "Uma frase longa que continua na li-"),
            span(50.0, 113.0, 200.0, "nha seguinte."),
            span(50.0, 150.0, 80.0, "• item"),
            span(50.0, 200.0, 30.0, "Nome"),
            span(200.0, 200.0, 30.0, "Valor"),
            span(50.0, 214.0, 30.0, "Ana"),
            span(200.0, 214.0, 30.0, "10"),
            span(50.0, 228.0, 30.0, "Bia"),
            span(200.0, 228.0, 30.0, "20"),
        ];
        let page = PageData { width: 595.0, height: 842.0, spans, pictures: Vec::new(), background: None, render: None };
        let layout = analyze(&[page], None).unwrap();
        let blocks = &layout.pages[0].blocks;
        assert_eq!(blocks.len(), 3);
        assert!(matches!(&blocks[0], Block::Paragraph { spans, .. }
            if spans.iter().map(|s| s.text.as_str()).collect::<String>() == "Uma frase longa que continua na linha seguinte."));
        assert!(matches!(&blocks[1], Block::ListItem { numbered: false, .. }));
        assert!(matches!(&blocks[2], Block::Table(t, _) if t.len() == 3 && t[1] == ["Ana", "10"]));
    }
}
