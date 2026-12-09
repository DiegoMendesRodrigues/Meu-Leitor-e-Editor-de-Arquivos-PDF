// SPDX-License-Identifier: GPL-3.0-or-later
//! Comparação de dois documentos: texto, formatação, imagens e aparência.

use std::io::Cursor;
use std::path::Path;

use image::{Rgb, RgbImage, imageops};
use similar::{Algorithm, DiffOp, capture_diff_slices};

use crate::engine::{DocId, PdfEngine};
use crate::error::PdfError;
use crate::layout::PageData;
use crate::types::Rect;

const MAX_PAGES: usize = 500;
const MAX_DIFFERENCES: usize = 2_000;

/// Retângulos no espaço em que a página aparece, com a página (base 0).
pub type Marks = Vec<(u32, Rect)>;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Difference {
    /// "added", "removed", "changed", "format", "image" ou "look".
    pub kind: std::borrow::Cow<'static, str>,
    /// Trechos no documento original e no novo.
    pub before: String,
    pub after: String,
    pub old: Marks,
    pub new: Marks,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub differences: Vec<Difference>,
    /// Tamanho de cada página como aparece.
    pub old_sizes: Vec<(f32, f32)>,
    pub new_sizes: Vec<(f32, f32)>,
}

struct Word {
    text: String,
    page: u32,
    rect: Rect,
    style: (String, u32, String, bool, bool),
}

fn words(pages: &[PageData]) -> Vec<Word> {
    let mut out = Vec::new();
    for (page, data) in pages.iter().enumerate() {
        for span in &data.spans {
            let total = span.text.chars().count().max(1) as f32;
            let [x, y, w, h] = span.rect;
            let mut start = 0;
            for piece in span.text.split(' ') {
                let length = piece.chars().count();
                if length > 0 {
                    out.push(Word {
                        text: piece.to_string(),
                        page: page as u32,
                        // Posição proporcional dentro do trecho.
                        rect: [x + w * start as f32 / total, y, w * length as f32 / total, h],
                        style: (
                            span.font.clone(),
                            (span.size * 2.0).round() as u32,
                            span.color.clone(),
                            span.bold,
                            span.italic,
                        ),
                    });
                }
                start += length + 1;
            }
        }
    }
    out
}

fn marks(words: &[Word]) -> Marks {
    let mut out: Marks = Vec::new();
    for w in words {
        // Palavras vizinhas na mesma linha viram um retângulo só.
        if let Some((page, last)) = out.last_mut() {
            let gap = w.rect[0] - (last[0] + last[2]);
            if *page == w.page && (last[1] - w.rect[1]).abs() < 2.0 && (-2.0..w.rect[3]).contains(&gap) {
                last[2] = w.rect[0] + w.rect[2] - last[0];
                continue;
            }
        }
        out.push((w.page, w.rect));
    }
    out
}

fn join(words: &[Word]) -> String {
    let text = words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
    if text.chars().count() > 300 { text.chars().take(300).chain(['…']).collect() } else { text }
}

fn difference(kind: &'static str, old: &[Word], new: &[Word]) -> Difference {
    Difference { kind: kind.into(), before: join(old), after: join(new), old: marks(old), new: marks(new) }
}

fn text_differences(a: &[Word], b: &[Word]) -> Vec<Difference> {
    let key = |w: &[Word]| w.iter().map(|w| w.text.clone()).collect::<Vec<_>>();
    let mut out = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, &key(a), &key(b)) {
        match op {
            DiffOp::Delete { old_index, old_len, .. } => {
                out.push(difference("removed", &a[old_index..old_index + old_len], &[]));
            }
            DiffOp::Insert { new_index, new_len, .. } => {
                out.push(difference("added", &[], &b[new_index..new_index + new_len]));
            }
            DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                out.push(difference("changed", &a[old_index..old_index + old_len], &b[new_index..new_index + new_len]));
            }
            DiffOp::Equal { old_index, new_index, len } => {
                let mut i = 0;
                while i < len {
                    let changed = |k: usize| a[old_index + k].style != b[new_index + k].style;
                    if !changed(i) {
                        i += 1;
                        continue;
                    }
                    let from = i;
                    while i < len && changed(i) {
                        i += 1;
                    }
                    out.push(difference("format", &a[old_index + from..old_index + i], &b[new_index + from..new_index + i]));
                }
            }
        }
    }
    out
}

/// Áreas (em pixels) em que as duas imagens diferem, numa grade de 16 px.
fn visual(a: &RgbImage, b: &RgbImage) -> Vec<[u32; 4]> {
    const CELL: u32 = 16;
    let (w, h) = (a.width().min(b.width()), a.height().min(b.height()));
    let mut boxes: Vec<[u32; 4]> = Vec::new();
    for cy in (0..h).step_by(CELL as usize) {
        for cx in (0..w).step_by(CELL as usize) {
            let mut changed = 0;
            for y in cy..(cy + CELL).min(h) {
                for x in cx..(cx + CELL).min(w) {
                    let (p, q) = (a.get_pixel(x, y).0, b.get_pixel(x, y).0);
                    if p.iter().zip(q).any(|(p, q)| p.abs_diff(q) > 48) {
                        changed += 1;
                    }
                }
            }
            if changed < 6 {
                continue;
            }
            let cell = [cx, cy, (cx + CELL).min(w), (cy + CELL).min(h)];
            // Junta com uma área vizinha.
            match boxes.iter_mut().find(|r| {
                cell[0] <= r[2] + CELL && cell[2] + CELL >= r[0] && cell[1] <= r[3] + CELL && cell[3] + CELL >= r[1]
            }) {
                Some(r) => *r = [r[0].min(cell[0]), r[1].min(cell[1]), r[2].max(cell[2]), r[3].max(cell[3])],
                None => boxes.push(cell),
            }
        }
    }
    boxes
}

impl PdfEngine {
    fn pages_data(&self, id: DocId) -> Result<Vec<PageData>, PdfError> {
        let count = self.info(id)?.pages.len().min(MAX_PAGES);
        (0..count as u32).map(|p| self.page_data(id, p)).collect()
    }

    /// Compara o documento `old` com o `new`, ambos já abertos.
    pub fn compare(&self, old: DocId, new: DocId) -> Result<Comparison, PdfError> {
        let (a, b) = (self.pages_data(old)?, self.pages_data(new)?);
        let (wa, wb) = (words(&a), words(&b));
        let mut differences = text_differences(&wa, &wb);
        for i in 0..a.len().max(b.len()) {
            let page = i as u32;
            let (Some(pa), Some(pb)) = (a.get(i), b.get(i)) else {
                // Página que só existe num dos lados e não tem texto.
                let (kind, data) = a.get(i).map_or(("added", &b[i]), |p| ("removed", p));
                if data.spans.is_empty() {
                    let whole = vec![(page, [0.0, 0.0, data.width, data.height])];
                    let (old, new) = if kind == "added" { (Vec::new(), whole) } else { (whole, Vec::new()) };
                    differences.push(Difference { kind: kind.into(), before: String::new(), after: String::new(), old, new });
                }
                continue;
            };
            let pictures = |p: &PageData| p.pictures.iter().map(|x| x.png.clone()).collect::<Vec<_>>();
            if pictures(pa) != pictures(pb) {
                let list = |p: &PageData| p.pictures.iter().map(|x| (page, x.rect)).collect();
                differences.push(Difference {
                    kind: "image".into(),
                    before: String::new(),
                    after: String::new(),
                    old: list(pa),
                    new: list(pb),
                });
                continue;
            }
            // A aparência só é comparável quando o texto da página é o mesmo.
            let text = |p: &PageData| p.spans.iter().map(|s| (s.text.clone(), s.rect.map(f32::to_bits))).collect::<Vec<_>>();
            if text(pa) != text(pb) {
                continue;
            }
            let (ia, ib) = (self.page_background(old, page, Vec::new(), 800)?, self.page_background(new, page, Vec::new(), 800)?);
            let scale = pa.width / ia.width().max(1) as f32;
            let areas: Marks = visual(&ia, &ib)
                .into_iter()
                .map(|[x0, y0, x1, y1]| {
                    (page, [x0 as f32 * scale, y0 as f32 * scale, (x1 - x0) as f32 * scale, (y1 - y0) as f32 * scale])
                })
                .collect();
            if !areas.is_empty() {
                differences.push(Difference {
                    kind: "look".into(),
                    before: String::new(),
                    after: String::new(),
                    old: areas.clone(),
                    new: areas,
                });
            }
        }
        differences.truncate(MAX_DIFFERENCES);
        differences.sort_by_key(|d| d.new.first().or(d.old.first()).map_or(0, |m| m.0));
        let sizes = |p: &[PageData]| p.iter().map(|p| (p.width, p.height)).collect();
        Ok(Comparison { differences, old_sizes: sizes(&a), new_sizes: sizes(&b) })
    }

    /// Relatório em PDF: as páginas com diferenças, lado a lado e marcadas.
    pub fn comparison_report(&self, old: DocId, new: DocId, destination: &Path) -> Result<(), PdfError> {
        let result = self.compare(old, new)?;
        const WIDTH: u32 = 800;
        let mut touched: Vec<u32> = result
            .differences
            .iter()
            .flat_map(|d| d.old.iter().chain(&d.new).map(|m| m.0))
            .collect();
        touched.sort_unstable();
        touched.dedup();
        let draw = |id: DocId, page: u32, sizes: &[(f32, f32)], old_side: bool| -> Result<RgbImage, PdfError> {
            let Some(&(width, _)) = sizes.get(page as usize) else {
                return Ok(RgbImage::from_pixel(WIDTH, 1, Rgb([255, 255, 255])));
            };
            let mut image = self.page_background(id, page, Vec::new(), WIDTH)?;
            let scale = image.width() as f32 / width;
            for d in &result.differences {
                let list = if old_side { &d.old } else { &d.new };
                for (_, [x, y, w, h]) in list.iter().filter(|m| m.0 == page) {
                    let color = match d.kind.as_ref() {
                        "format" | "look" | "image" => [235, 170, 0],
                        _ if old_side => [215, 40, 40],
                        _ => [20, 150, 60],
                    };
                    for py in (y * scale) as u32..(((y + h) * scale) as u32).min(image.height()) {
                        for px in (x * scale) as u32..(((x + w) * scale) as u32).min(image.width()) {
                            let p = image.get_pixel_mut(px, py);
                            p.0 = std::array::from_fn(|i| ((u16::from(p.0[i]) * 2 + color[i]) / 3) as u8);
                        }
                    }
                }
            }
            Ok(image)
        };
        let folder = crate::import::TempDir::new()?;
        let mut files = Vec::new();
        for (n, &page) in touched.iter().take(100).enumerate() {
            let left = draw(old, page, &result.old_sizes, true)?;
            let right = draw(new, page, &result.new_sizes, false)?;
            let mut sheet = RgbImage::from_pixel(WIDTH * 2 + 20, left.height().max(right.height()), Rgb([90, 90, 90]));
            imageops::replace(&mut sheet, &left, 0, 0);
            imageops::replace(&mut sheet, &right, i64::from(WIDTH) + 20, 0);
            let path = folder.0.join(format!("{n:03}.png"));
            let mut png = Cursor::new(Vec::new());
            sheet.write_to(&mut png, image::ImageFormat::Png).map_err(|e| PdfError::Save(e.to_string()))?;
            std::fs::write(&path, png.into_inner()).map_err(|e| PdfError::Save(e.to_string()))?;
            files.push(path);
        }
        let mut summary = format!(
            "Relatório de comparação\n\n{} diferença(s). Original à esquerda, novo à direita.\n\
             Vermelho: removido. Verde: acrescentado. Amarelo: formatação ou imagem.\n\n",
            result.differences.len()
        );
        for d in &result.differences {
            let page = d.new.first().or(d.old.first()).map_or(0, |m| m.0 + 1);
            let label = match d.kind.as_ref() {
                "added" => format!("acrescentado: {}", d.after),
                "removed" => format!("removido: {}", d.before),
                "changed" => format!("alterado: {} -> {}", d.before, d.after),
                "format" => format!("formatação: {}", d.after),
                "image" => "imagem alterada".into(),
                _ => "aparência alterada".into(),
            };
            summary += &format!("Página {page}: {label}\n");
        }
        let text = folder.0.join("resumo.txt");
        std::fs::write(&text, summary).map_err(|e| PdfError::Save(e.to_string()))?;
        files.insert(0, text);
        self.create_pdf(files, None, destination.to_path_buf())
    }
}
