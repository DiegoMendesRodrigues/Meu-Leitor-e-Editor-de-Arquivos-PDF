// SPDX-License-Identifier: GPL-3.0-or-later
//! Conteúdo das páginas (objetos do PDFium): texto, imagens, cabeçalhos,
//! numeração, marca-d'água e assinaturas simples.
//!
//! As coordenadas vêm no espaço da interface: pontos, página sem rotação,
//! origem no canto superior esquerdo da área visível.

use std::path::PathBuf;

use image::{DynamicImage, ImageReader, Limits};
use pdfium_render::prelude::*;

use crate::error::PdfError;
use crate::fonts::Fonts;
use crate::layout::{PageData, Picture, Span};
use crate::ocr::Word;
use crate::types::Rect;

/// Fonte usada na assinatura digitada.
const SIGNATURE_FONT: &str = "Dancing Script";
/// Opacidade que identifica os sublinhados criados aqui, para que acompanhem o
/// texto quando ele é movido ou editado.
const UNDERLINE_ALPHA: u8 = 254;

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextStyle {
    pub font: String,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    pub size: f32,
    /// Cor "#rrggbb".
    pub color: String,
}

/// Trecho de texto com um único estilo. Pode conter quebras de linha.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub text: String,
    /// Cor "#rrggbb".
    pub color: String,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
}

/// Assinatura eletrônica simples (não é assinatura digital com certificado).
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Signature {
    /// Traços com pontos x, y alternados, em qualquer escala (y para baixo).
    Draw { strokes: Vec<Vec<f32>> },
    Typed { name: String },
    /// Imagem de um arquivo ou já em memória; o fundo branco fica transparente.
    Image {
        #[serde(default)]
        path: Option<PathBuf>,
        #[serde(default)]
        data: Option<Vec<u8>>,
    },
}

/// Texto de cabeçalho ou rodapé. `position`: "tl", "tc", "tr", "bl", "bc" ou
/// "br". O texto aceita {n}, {total} e {data}.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct Stamp {
    pub position: String,
    pub text: String,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ContentOp {
    /// Texto novo a partir do canto superior esquerdo de `rect`.
    AddText {
        page: u32,
        rect: Rect,
        runs: Vec<Run>,
        font: String,
        size: f32,
        /// Graus no sentido horário.
        #[serde(default)]
        rotate: f32,
    },
    /// Reescreve um objeto de texto; sem trechos, o exclui.
    EditText {
        page: u32,
        index: u32,
        runs: Vec<Run>,
        #[serde(default)]
        size: Option<f32>,
        /// Fonte nova; sem ela, mantém a original quando possível.
        #[serde(default)]
        font: Option<String>,
        #[serde(default)]
        rotate: f32,
    },
    /// Move (pontos, no espaço da interface) e gira um objeto em torno do centro.
    Transform {
        page: u32,
        index: u32,
        #[serde(default)]
        dx: f32,
        #[serde(default)]
        dy: f32,
        #[serde(default)]
        rotate: f32,
    },
    AddImage { page: u32, rect: Rect, path: PathBuf },
    /// Leva uma imagem (ou assinatura) para outra página, na área `rect` dela.
    MoveImage { page: u32, index: u32, to: u32, rect: Rect },
    /// Move/redimensiona (`rect`), substitui (`path`) ou exclui (`delete`).
    EditImage {
        page: u32,
        index: u32,
        #[serde(default)]
        rect: Option<Rect>,
        #[serde(default)]
        path: Option<PathBuf>,
        #[serde(default)]
        delete: bool,
    },
    Stamps {
        pages: Vec<u32>,
        stamps: Vec<Stamp>,
        style: TextStyle,
        margin: f32,
        /// Número da primeira página escolhida.
        first_number: u32,
        /// Data já formatada, usada em {data}.
        date: String,
    },
    /// `position`: "c" (centro), "tl", "tr", "bl" ou "br".
    Watermark {
        pages: Vec<u32>,
        text: String,
        style: TextStyle,
        opacity: f32,
        angle: f32,
        #[serde(default)]
        position: String,
    },
    Sign { page: u32, rect: Rect, signature: Signature, color: String },
    /// Texto reconhecido: invisível (PDF pesquisável) ou no lugar da imagem
    /// (documento editável).
    TextLayer {
        pages: Vec<(u32, Vec<Word>)>,
        #[serde(default)]
        visible: bool,
    },
}

/// Objeto de texto ou imagem de uma página.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageObject {
    pub index: u32,
    /// "text", "image" ou "block" (grupo, como uma assinatura).
    pub kind: std::borrow::Cow<'static, str>,
    pub rect: Rect,
    pub text: String,
    pub size: f32,
    pub font: String,
    pub color: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

fn failed(e: impl std::fmt::Debug) -> PdfError {
    PdfError::Other(format!("conteúdo: {e:?}"))
}

fn color(value: &str, alpha: u8) -> Result<PdfColor, PdfError> {
    let v = value
        .strip_prefix('#')
        .filter(|h| h.len() == 6)
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .ok_or_else(|| failed("cor inválida"))?;
    Ok(PdfColor::new((v >> 16) as u8, (v >> 8) as u8, v as u8, alpha))
}

/// Geometria de uma página: área visível e rotação de exibição.
#[derive(Clone, Copy)]
struct Frame {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    rotation: u16,
}

impl Frame {
    fn of(page: &PdfPage) -> Result<Self, PdfError> {
        let b = page.boundaries().bounding().map_err(failed)?.bounds;
        let rotation = match page.rotation().map_err(failed)? {
            PdfPageRenderRotation::None => 0,
            PdfPageRenderRotation::Degrees90 => 90,
            PdfPageRenderRotation::Degrees180 => 180,
            PdfPageRenderRotation::Degrees270 => 270,
        };
        Ok(Self {
            left: b.left().value,
            top: b.top().value,
            width: b.right().value - b.left().value,
            height: b.top().value - b.bottom().value,
            rotation,
        })
    }

    /// Largura e altura como a página aparece.
    fn shown(&self) -> (f32, f32) {
        if self.rotation.is_multiple_of(180) { (self.width, self.height) } else { (self.height, self.width) }
    }

    /// Ponto da página exibida (origem no topo) em coordenadas do PDF.
    fn user(&self, u: f32, v: f32) -> (f32, f32) {
        let (x, y) = match self.rotation {
            90 => (v, self.height - u),
            180 => (self.width - u, self.height - v),
            270 => (self.width - v, u),
            _ => (u, v),
        };
        (self.left + x, self.top - y)
    }

    /// Retângulo da interface como aparece na tela: [u, v, largura, altura].
    fn displayed(&self, r: Rect) -> Rect {
        let [x, y, w, h] = r;
        match self.rotation {
            90 => [self.height - y - h, x, h, w],
            180 => [self.width - x - w, self.height - y - h, w, h],
            270 => [y, self.width - x - w, h, w],
            _ => r,
        }
    }
}

fn valid(r: Rect) -> Result<Rect, PdfError> {
    if r.iter().all(|v| v.is_finite()) && r[2] >= 1.0 && r[3] >= 1.0 {
        Ok(r)
    } else {
        Err(failed("área inválida"))
    }
}

fn load_font(
    doc: &mut PdfDocument,
    fonts: &mut Fonts,
    family: &str,
    bold: bool,
    italic: bool,
) -> Result<PdfFontToken, PdfError> {
    let data = fonts.find(family, bold, italic).ok_or_else(|| failed("fonte não encontrada"))?;
    doc.fonts_mut().load_true_type_from_bytes(&data, true).map_err(failed)
}

/// Cria uma linha de texto com a linha de base em (u, v) da página exibida,
/// deslocada conforme `align` (0 = esquerda, 0,5 = centro, 1 = direita).
#[allow(clippy::too_many_arguments)]
fn put_line<'a>(
    doc: &PdfDocument<'a>,
    page: &mut PdfPage<'a>,
    font: PdfFontToken,
    text: &str,
    size: f32,
    paint: PdfColor,
    (u, v): (f32, f32),
    align: f32,
) -> Result<(), PdfError> {
    if text.trim().is_empty() {
        return Ok(());
    }
    let frame = Frame::of(page)?;
    let mut object = PdfPageTextObject::new(doc, text, font, PdfPoints::new(size)).map_err(failed)?;
    object.set_fill_color(paint).map_err(failed)?;
    let width = object.width().map_err(failed)?.value;
    let (x, y) = frame.user(u - width * align, v);
    object.rotate_counter_clockwise_degrees(f32::from(frame.rotation)).map_err(failed)?;
    object.translate(PdfPoints::new(x), PdfPoints::new(y)).map_err(failed)?;
    page.objects_mut().add_text_object(object).map_err(failed)?;
    Ok(())
}

fn read_image(path: Option<&PathBuf>, data: Option<&[u8]>) -> Result<DynamicImage, PdfError> {
    let bytes = match (data, path) {
        (Some(d), _) => d.to_vec(),
        (None, Some(p)) => std::fs::read(p).map_err(|_| PdfError::FileNotFound)?,
        _ => return Err(PdfError::InvalidImage),
    };
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| PdfError::InvalidImage)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    reader.limits(limits);
    reader.decode().map_err(|_| PdfError::InvalidImage)
}

/// Desenha a imagem centralizada em `rect`, mantendo a proporção.
fn put_image<'a>(doc: &PdfDocument<'a>, page: &mut PdfPage<'a>, rect: Rect, image: &DynamicImage) -> Result<(), PdfError> {
    let frame = Frame::of(page)?;
    let [u, v, w, h] = frame.displayed(valid(rect)?);
    let scale = (w / image.width() as f32).min(h / image.height() as f32);
    let (iw, ih) = (image.width() as f32 * scale, image.height() as f32 * scale);
    let (x, y) = frame.user(u + (w - iw) / 2.0, v + (h + ih) / 2.0);
    let mut object = PdfPageImageObject::new(doc, image).map_err(failed)?;
    object.scale(iw, ih).map_err(failed)?;
    object.rotate_counter_clockwise_degrees(f32::from(frame.rotation)).map_err(failed)?;
    object.translate(PdfPoints::new(x), PdfPoints::new(y)).map_err(failed)?;
    page.objects_mut().add_image_object(object).map_err(failed)?;
    Ok(())
}

fn page_at<'a>(doc: &PdfDocument<'a>, page: u32) -> Result<PdfPage<'a>, PdfError> {
    if page >= doc.pages().len() as u32 {
        return Err(PdfError::PageOutOfRange);
    }
    doc.pages().get(page as PdfPageIndex).map_err(failed)
}

pub fn apply(
    pdfium: &'static Pdfium,
    doc: &mut PdfDocument<'static>,
    fonts: &mut Fonts,
    op: &ContentOp,
) -> Result<(), PdfError> {
    match op {
        ContentOp::AddText { page, rect, runs, font, size, rotate } => {
            add_text(doc, fonts, *page, *rect, runs, font, *size, *rotate)?;
        }
        ContentOp::EditText { page, index, runs, size, font, rotate } => {
            edit_text(doc, fonts, *page, *index, runs, *size, font.as_deref(), *rotate)?;
        }
        ContentOp::Transform { page, index, dx, dy, rotate } => {
            transform(doc, *page, *index, *dx, *dy, *rotate)?;
        }
        ContentOp::AddImage { page, rect, path } => {
            let image = read_image(Some(path), None)?;
            let mut p = page_at(doc, *page)?;
            put_image(doc, &mut p, *rect, &image)?;
        }
        ContentOp::MoveImage { page, index, to, rect } => {
            let [x, y, w, h] = valid(*rect)?;
            let mut source = page_at(doc, *page)?;
            let mut target = page_at(doc, *to)?;
            let (from, frame) = (Frame::of(&source)?, Frame::of(&target)?);
            let kind = source.objects().get(*index as _).map_err(failed)?.object_type();
            if page == to || (kind != PdfPageObjectType::Image && kind != PdfPageObjectType::XObjectForm) {
                return Err(failed("o objeto não é uma imagem"));
            }
            let mut object = source.objects_mut().remove_object_at_index(*index as _).map_err(failed)?;
            // Continua em pé quando as páginas têm rotações diferentes.
            let turn = f32::from(frame.rotation) - f32::from(from.rotation);
            if turn != 0.0 {
                object.rotate_counter_clockwise_degrees(turn).map_err(failed)?;
            }
            let old = object.bounds().map_err(failed)?.to_rect();
            let (ow, oh) = (old.width().value.max(0.1), old.height().value.max(0.1));
            object
                .translate(PdfPoints::new(-old.left().value), PdfPoints::new(-old.bottom().value))
                .map_err(failed)?;
            object.scale(w / ow, h / oh).map_err(failed)?;
            object
                .translate(PdfPoints::new(frame.left + x), PdfPoints::new(frame.top - y - h))
                .map_err(failed)?;
            target.objects_mut().add_object(object).map_err(failed)?;
            source.regenerate_content().map_err(failed)?;
            target.regenerate_content().map_err(failed)?;
        }
        ContentOp::EditImage { page, index, rect, path, delete } => {
            let mut p = page_at(doc, *page)?;
            let frame = Frame::of(&p)?;
            let mut object = p.objects().get(*index as _).map_err(failed)?;
            let kind = object.object_type();
            if kind != PdfPageObjectType::Image && kind != PdfPageObjectType::XObjectForm {
                return Err(failed("o objeto não é uma imagem"));
            }
            if *delete {
                drop(object);
                p.objects_mut().remove_object_at_index(*index as _).map_err(failed)?;
            } else {
                if let Some(path) = path {
                    let image = read_image(Some(path), None)?;
                    let target = object.as_image_object_mut().ok_or_else(|| failed("imagem"))?;
                    target.set_image(&image).map_err(failed)?;
                }
                if let Some(rect) = rect {
                    let [x, y, w, h] = valid(*rect)?;
                    let old = object.bounds().map_err(failed)?.to_rect();
                    let (ow, oh) = (old.width().value.max(0.1), old.height().value.max(0.1));
                    object
                        .translate(PdfPoints::new(-old.left().value), PdfPoints::new(-old.bottom().value))
                        .map_err(failed)?;
                    // Esticar um objeto inclinado o deformaria: mantém a proporção.
                    let m = object.matrix().map_err(failed)?;
                    let tilted = m.b().abs() > 0.001 && m.a().abs() > 0.001;
                    let (sx, sy) = (w / ow, h / oh);
                    let (sx, sy) = if tilted { (sx.min(sy), sx.min(sy)) } else { (sx, sy) };
                    object.scale(sx, sy).map_err(failed)?;
                    object
                        .translate(PdfPoints::new(frame.left + x), PdfPoints::new(frame.top - y - h))
                        .map_err(failed)?;
                }
                drop(object);
            }
            p.regenerate_content().map_err(failed)?;
        }
        ContentOp::Stamps { pages, stamps, style, margin, first_number, date } => {
            let font = load_font(doc, fonts, &style.font, style.bold, style.italic)?;
            let paint = color(&style.color, 255)?;
            let size = style.size.clamp(4.0, 72.0);
            let total = (first_number + pages.len() as u32).saturating_sub(1);
            for (n, &page) in pages.iter().enumerate() {
                let mut p = page_at(doc, page)?;
                let (width, height) = Frame::of(&p)?.shown();
                for stamp in stamps {
                    let text = stamp
                        .text
                        .replace("{n}", &(first_number + n as u32).to_string())
                        .replace("{total}", &total.to_string())
                        .replace("{data}", date);
                    let mut chars = stamp.position.chars();
                    let v = if chars.next() == Some('t') { margin + size } else { height - margin };
                    let (u, align) = match chars.next() {
                        Some('l') => (*margin, 0.0),
                        Some('r') => (width - margin, 1.0),
                        _ => (width / 2.0, 0.5),
                    };
                    put_line(doc, &mut p, font, &text, size, paint, (u, v), align)?;
                }
            }
        }
        ContentOp::Watermark { pages, text, style, opacity, angle, position } => {
            let font = load_font(doc, fonts, &style.font, style.bold, style.italic)?;
            let paint = color(&style.color, (opacity.clamp(0.05, 1.0) * 255.0) as u8)?;
            let size = style.size.clamp(8.0, 400.0);
            for &page in pages {
                let mut p = page_at(doc, page)?;
                let frame = Frame::of(&p)?;
                let (width, height) = frame.shown();
                let mut object =
                    PdfPageTextObject::new(doc, text, font, PdfPoints::new(size)).map_err(failed)?;
                object.set_fill_color(paint).map_err(failed)?;
                let w = object.width().map_err(failed)?.value;
                // Metade da caixa que o texto girado ocupa na tela.
                let (s, c) = angle.to_radians().sin_cos();
                let ex = (w * c.abs() + size * s.abs()) / 2.0;
                let ey = (w * s.abs() + size * c.abs()) / 2.0;
                const MARGIN: f32 = 24.0;
                let (u, v) = match position.as_str() {
                    "tl" => (MARGIN + ex, MARGIN + ey),
                    "tr" => (width - MARGIN - ex, MARGIN + ey),
                    "bl" => (MARGIN + ex, height - MARGIN - ey),
                    "br" => (width - MARGIN - ex, height - MARGIN - ey),
                    _ => (width / 2.0, height / 2.0),
                };
                let total = f32::from(frame.rotation) + angle;
                // Leva o meio do texto ao ponto escolhido, depois de girar.
                let (sin, cos) = total.to_radians().sin_cos();
                let (dx, dy) = (w / 2.0, size * 0.35);
                let (cx, cy) = frame.user(u, v);
                object.rotate_counter_clockwise_degrees(total).map_err(failed)?;
                object
                    .translate(
                        PdfPoints::new(cx - (dx * cos - dy * sin)),
                        PdfPoints::new(cy - (dx * sin + dy * cos)),
                    )
                    .map_err(failed)?;
                p.objects_mut().add_text_object(object).map_err(failed)?;
            }
        }
        ContentOp::TextLayer { pages, visible } => text_layer(doc, fonts, pages, *visible)?,
        ContentOp::Sign { page, rect, signature, color: paint } => {
            sign(pdfium, doc, fonts, *page, valid(*rect)?, signature, color(paint, 255)?)?;
        }
    }
    Ok(())
}

fn text_layer(
    doc: &mut PdfDocument,
    fonts: &mut Fonts,
    pages: &[(u32, Vec<Word>)],
    visible: bool,
) -> Result<(), PdfError> {
    let font = load_font(doc, fonts, "Arial", false, false)?;
    for (page, words) in pages {
        let mut p = page_at(doc, *page)?;
        let frame = Frame::of(&p)?;
        // Altura comum por linha, para o texto visível não oscilar.
        let mut heights = std::collections::HashMap::<u32, f32>::new();
        for w in words {
            let h = heights.entry(w.line).or_default();
            *h = h.max(w.rect[3]);
        }
        for word in words.iter().filter(|w| !w.text.trim().is_empty()) {
            let [u, v, w, h] = valid(word.rect).unwrap_or([0.0, 0.0, 1.0, 1.0]);
            let size = heights.get(&word.line).copied().unwrap_or(h).clamp(3.0, 200.0);
            let (base_x, base_y) = frame.user(u, v + h * 0.82);
            let rotation = f32::from(frame.rotation);
            if visible {
                // Cobre a palavra da imagem antes de escrever.
                let corners = [(u, v), (u + w, v), (u + w, v + h), (u, v + h)].map(|(a, b)| frame.user(a, b));
                let mut cover = PdfPagePathObject::new(
                    doc,
                    PdfPoints::new(corners[0].0),
                    PdfPoints::new(corners[0].1),
                    None,
                    None,
                    Some(PdfColor::new(255, 255, 255, 255)),
                )
                .map_err(failed)?;
                for (x, y) in &corners[1..] {
                    cover.line_to(PdfPoints::new(*x), PdfPoints::new(*y)).map_err(failed)?;
                }
                cover.close_path().map_err(failed)?;
                p.objects_mut().add_path_object(cover).map_err(failed)?;
            }
            let mut object =
                PdfPageTextObject::new(doc, &word.text, font, PdfPoints::new(size)).map_err(failed)?;
            if !visible {
                object.set_render_mode(PdfPageTextRenderMode::Invisible).map_err(failed)?;
            }
            // Ajusta a largura para a seleção coincidir com a imagem.
            let natural = object.width().map_err(failed)?.value;
            if natural > 0.5 {
                object.scale((w / natural).clamp(0.2, 5.0), 1.0).map_err(failed)?;
            }
            object.rotate_counter_clockwise_degrees(rotation).map_err(failed)?;
            object.translate(PdfPoints::new(base_x), PdfPoints::new(base_y)).map_err(failed)?;
            p.objects_mut().add_text_object(object).map_err(failed)?;
        }
    }
    Ok(())
}

/// Largura que `text` ocupa, contando espaços nas pontas.
fn advance(doc: &PdfDocument, font: PdfFontToken, text: &str, size: f32) -> Result<f32, PdfError> {
    let width = |t: &str| -> Result<f32, PdfError> {
        let object = PdfPageTextObject::new(doc, t, font, PdfPoints::new(size)).map_err(failed)?;
        Ok(object.width().map_err(failed)?.value)
    };
    Ok((width(&format!("{text}|"))? - width("|")?).max(0.0))
}

/// Desenha trechos com estilos diferentes. `base` leva o espaço do texto
/// (origem na linha de base da primeira linha, y para cima) para a página.
fn write_runs<'a>(
    doc: &mut PdfDocument<'a>,
    fonts: &mut Fonts,
    page: u32,
    runs: &[Run],
    family: &str,
    size: f32,
    base: PdfMatrix,
) -> Result<(), PdfError> {
    if runs.iter().map(|r| r.text.chars().count()).sum::<usize>() > 20_000 {
        return Err(failed("texto grande demais"));
    }
    let mut loaded: Vec<((bool, bool), PdfFontToken)> = Vec::new();
    for run in runs {
        let key = (run.bold, run.italic);
        if !loaded.iter().any(|(k, _)| *k == key) {
            loaded.push((key, load_font(doc, fonts, family, run.bold, run.italic)?));
        }
    }
    let mut p = page_at(doc, page)?;
    let (mut x, mut y) = (0.0_f32, 0.0_f32);
    for run in runs {
        let font = loaded.iter().find(|(k, _)| *k == (run.bold, run.italic)).map(|(_, f)| *f);
        let font = font.ok_or_else(|| failed("fonte"))?;
        let paint = color(&run.color, 255)?;
        for (i, part) in run.text.split('\n').enumerate() {
            if i > 0 {
                x = 0.0;
                y -= size * 1.2;
            }
            if part.is_empty() {
                continue;
            }
            let width = advance(doc, font, part, size)?;
            // Espaços no começo não geram desenho: desloca o início.
            let visible = part.trim_start();
            if !visible.trim().is_empty() {
                let start = x + width - advance(doc, font, visible, size)?;
                let mut object =
                    PdfPageTextObject::new(doc, visible.trim_end(), font, PdfPoints::new(size)).map_err(failed)?;
                object.set_fill_color(paint).map_err(failed)?;
                object.translate(PdfPoints::new(start), PdfPoints::new(y)).map_err(failed)?;
                object.apply_matrix(base).map_err(failed)?;
                p.objects_mut().add_text_object(object).map_err(failed)?;
            }
            if run.underline {
                let low = y - size * 0.16;
                let mut line = PdfPagePathObject::new(
                    doc,
                    PdfPoints::new(x),
                    PdfPoints::new(low),
                    None,
                    None,
                    Some(PdfColor::new(paint.red(), paint.green(), paint.blue(), UNDERLINE_ALPHA)),
                )
                .map_err(failed)?;
                for (px, py) in [(x + width, low), (x + width, low + size * 0.06), (x, low + size * 0.06)] {
                    line.line_to(PdfPoints::new(px), PdfPoints::new(py)).map_err(failed)?;
                }
                line.close_path().map_err(failed)?;
                line.apply_matrix(base).map_err(failed)?;
                p.objects_mut().add_path_object(line).map_err(failed)?;
            }
            x += width;
        }
    }
    p.regenerate_content().map_err(failed)
}

#[allow(clippy::too_many_arguments)]
fn add_text(
    doc: &mut PdfDocument,
    fonts: &mut Fonts,
    page: u32,
    rect: Rect,
    runs: &[Run],
    family: &str,
    size: f32,
    rotate: f32,
) -> Result<(), PdfError> {
    let size = size.clamp(4.0, 400.0);
    let frame = Frame::of(&page_at(doc, page)?)?;
    let [u, v, _, _] = frame.displayed(rect);
    let (x, y) = frame.user(u, v + size);
    let angle = (f32::from(frame.rotation) - rotate).to_radians();
    let (sin, cos) = angle.sin_cos();
    let base = PdfMatrix::new(cos, sin, -sin, cos, x, y);
    write_runs(doc, fonts, page, runs, family, size, base)
}

/// Sublinhados criados pelo aplicativo junto de um texto. A comparação é feita
/// no espaço do próprio texto, valendo também para textos girados.
fn underlines(page: &PdfPage, object: &PdfPageObject) -> Vec<usize> {
    let Some(text) = object.as_text_object() else { return Vec::new() };
    let size = text.unscaled_font_size().value;
    let (Ok(m), Ok(bounds)) = (object.matrix(), object.bounds()) else { return Vec::new() };
    let det = m.a() * m.d() - m.b() * m.c();
    if det.abs() < 1e-6 {
        return Vec::new();
    }
    let local = |x: f32, y: f32| {
        let (x, y) = (x - m.e(), y - m.f());
        ((m.d() * x - m.c() * y) / det, (m.a() * y - m.b() * x) / det)
    };
    let b = bounds.to_rect();
    let (mut from, mut to) = (f32::MAX, f32::MIN);
    for x in [b.left().value, b.right().value] {
        for y in [b.bottom().value, b.top().value] {
            from = from.min(local(x, y).0);
            to = to.max(local(x, y).0);
        }
    }
    page.objects()
        .iter()
        .enumerate()
        .filter(|(_, o)| o.object_type() == PdfPageObjectType::Path)
        .filter(|(_, o)| o.fill_color().is_ok_and(|c| c.alpha() == UNDERLINE_ALPHA))
        .filter(|(_, o)| {
            o.bounds().is_ok_and(|line| {
                let r = line.to_rect();
                let (x, y) = local(
                    (r.left().value + r.right().value) / 2.0,
                    (r.bottom().value + r.top().value) / 2.0,
                );
                y > -size * 0.25 && y < -size * 0.02 && x > from - size * 0.3 && x < to + size * 0.3
            })
        })
        .map(|(i, _)| i)
        .collect()
}

fn transform(doc: &mut PdfDocument, page: u32, index: u32, dx: f32, dy: f32, rotate: f32) -> Result<(), PdfError> {
    if ![dx, dy, rotate].iter().all(|v| v.is_finite()) {
        return Err(failed("valores inválidos"));
    }
    let p = page_at(doc, page)?;
    let (bounds, mut targets) = {
        let object = p.objects().get(index as _).map_err(failed)?;
        (object.bounds().map_err(failed)?.to_rect(), underlines(&p, &object))
    };
    targets.push(index as usize);
    let cx = (bounds.left().value + bounds.right().value) / 2.0;
    let cy = (bounds.bottom().value + bounds.top().value) / 2.0;
    for i in targets {
        let mut object = p.objects().get(i as _).map_err(failed)?;
        if rotate != 0.0 {
            object.translate(PdfPoints::new(-cx), PdfPoints::new(-cy)).map_err(failed)?;
            object.rotate_clockwise_degrees(rotate).map_err(failed)?;
            object.translate(PdfPoints::new(cx), PdfPoints::new(cy)).map_err(failed)?;
        }
        object.translate(PdfPoints::new(dx), PdfPoints::new(-dy)).map_err(failed)?;
    }
    let mut p = p;
    p.regenerate_content().map_err(failed)
}

#[allow(clippy::too_many_arguments)]
fn edit_text(
    doc: &mut PdfDocument,
    fonts: &mut Fonts,
    page: u32,
    index: u32,
    runs: &[Run],
    size: Option<f32>,
    family: Option<&str>,
    rotate: f32,
) -> Result<(), PdfError> {
    let mut p = page_at(doc, page)?;
    let mut object = p.objects().get(index as _).map_err(failed)?;
    let Some(current) = object.as_text_object() else {
        return Err(failed("o objeto não é um texto"));
    };
    let old_text = current.text().replace('\u{a0}', " ").trim_end().to_string();
    let old_size = current.unscaled_font_size().value;
    let old_scaled = current.scaled_font_size().value;
    let font_name = current.font().family();
    let (bold, italic) = style_of(&current.font().name());
    let old_paint = object.fill_color().map_err(failed)?;
    let matrix = object.matrix().map_err(failed)?;
    let marks = underlines(&p, &object);

    let new_size = match size {
        // O tamanho pedido é o exibido; desconta a escala do objeto.
        Some(s) if old_scaled > 0.1 => s.clamp(2.0, 400.0) * old_size / old_scaled,
        _ => old_size,
    };
    let text: String = runs.iter().map(|r| r.text.as_str()).collect();

    // Sem mudança de estilo, linha ou tamanho, mantém a fonte do documento.
    // Fontes parciais só têm os caracteres já usados: um caractere novo exige
    // recriar o texto com uma fonte equivalente.
    let uniform = runs.first().is_some_and(|first| {
        runs.iter().all(|r| {
            r.color == first.color && r.bold == bold && r.italic == italic && r.underline != marks.is_empty()
        })
    });
    let keep = uniform
        && family.is_none()
        && (new_size - old_size).abs() < 0.01
        && !text.contains('\n')
        && text.chars().all(|c| c == ' ' || old_text.contains(c));

    if keep {
        object.set_fill_color(color(&runs[0].color, old_paint.alpha())?).map_err(failed)?;
        if text != old_text {
            let target = object.as_text_object_mut().ok_or_else(|| failed("texto"))?;
            target.set_text(&text).map_err(failed)?;
        }
        drop(object);
        p.regenerate_content().map_err(failed)?;
        if rotate != 0.0 {
            drop(p);
            transform(doc, page, index, 0.0, 0.0, rotate)?;
        }
        return Ok(());
    }

    drop(object);
    // De trás para frente, para os índices continuarem valendo.
    let mut remove = marks;
    remove.push(index as usize);
    remove.sort_unstable_by(|a, b| b.cmp(a));
    for i in remove {
        p.objects_mut().remove_object_at_index(i as _).map_err(failed)?;
    }
    p.regenerate_content().map_err(failed)?;
    drop(p);
    if text.is_empty() {
        return Ok(());
    }
    // Gira em torno do início do texto.
    let (sin, cos) = (-rotate).to_radians().sin_cos();
    let (a, b, c, d) = (matrix.a(), matrix.b(), matrix.c(), matrix.d());
    let base = PdfMatrix::new(
        a * cos - b * sin,
        a * sin + b * cos,
        c * cos - d * sin,
        c * sin + d * cos,
        matrix.e(),
        matrix.f(),
    );
    let family = family.map(str::to_string).unwrap_or(font_name);
    write_runs(doc, fonts, page, runs, &family, new_size, base)
}

/// Negrito e itálico a partir do nome da fonte.
fn style_of(name: &str) -> (bool, bool) {
    let name = name.to_lowercase();
    (name.contains("bold"), name.contains("italic") || name.contains("oblique"))
}

/// Desenha a assinatura numa página auxiliar e a coloca no documento como um
/// bloco único, que pode ser arrastado e redimensionado.
fn sign(
    pdfium: &'static Pdfium,
    doc: &mut PdfDocument<'static>,
    fonts: &mut Fonts,
    page: u32,
    rect: Rect,
    signature: &Signature,
    paint: PdfColor,
) -> Result<(), PdfError> {
    let frame = Frame::of(&page_at(doc, page)?)?;
    let [u, v, w, h] = frame.displayed(rect);
    let mut draft = pdfium.create_new_pdf().map_err(failed)?;
    {
        let size = PdfPagePaperSize::Custom(PdfPoints::new(w), PdfPoints::new(h));
        draft.pages_mut().create_page_at_end(size).map_err(failed)?;
    }
    draw_signature(&mut draft, fonts, [0.0, 0.0, w, h], signature, paint)?;
    let mut drawn = page_at(&draft, 0)?;
    // `objects_mut` mantém o tempo de vida do documento, exigido pela cópia.
    let mut block = drawn.objects_mut().copy_into_x_object_form_object(doc).map_err(failed)?;
    let (x, y) = frame.user(u, v + h);
    block.rotate_counter_clockwise_degrees(f32::from(frame.rotation)).map_err(failed)?;
    block.translate(PdfPoints::new(x), PdfPoints::new(y)).map_err(failed)?;
    page_at(doc, page)?.objects_mut().add_object(block).map_err(failed)?;
    Ok(())
}

/// Preenche a área `[0, 0, w, h]` da primeira página de `doc`.
fn draw_signature(
    doc: &mut PdfDocument,
    fonts: &mut Fonts,
    [_, _, w, h]: Rect,
    signature: &Signature,
    paint: PdfColor,
) -> Result<(), PdfError> {
    match signature {
        Signature::Draw { strokes } => {
            let points: Vec<(f32, f32)> =
                strokes.iter().flat_map(|s| s.as_chunks::<2>().0.iter().map(|p| (p[0], p[1]))).collect();
            if points.len() < 2 || points.iter().any(|p| !p.0.is_finite() || !p.1.is_finite()) {
                return Err(failed("assinatura vazia"));
            }
            let min = points.iter().fold((f32::MAX, f32::MAX), |a, p| (a.0.min(p.0), a.1.min(p.1)));
            let max = points.iter().fold((f32::MIN, f32::MIN), |a, p| (a.0.max(p.0), a.1.max(p.1)));
            let mut p = page_at(doc, 0)?;
            let (sw, sh) = ((max.0 - min.0).max(1.0), (max.1 - min.1).max(1.0));
            let scale = ((w - 3.0) / sw).min((h - 3.0) / sh);
            let place = |x: f32, y: f32| {
                (
                    PdfPoints::new((w - sw * scale) / 2.0 + (x - min.0) * scale),
                    PdfPoints::new(h - (h - sh * scale) / 2.0 - (y - min.1) * scale),
                )
            };
            for stroke in strokes.iter().filter(|s| s.len() >= 4) {
                let (x, y) = place(stroke[0], stroke[1]);
                let mut path = PdfPagePathObject::new(doc, x, y, Some(paint), Some(PdfPoints::new(1.5)), None)
                    .map_err(failed)?;
                path.set_line_cap(PdfPageObjectLineCap::Round).map_err(failed)?;
                path.set_line_join(PdfPageObjectLineJoin::Round).map_err(failed)?;
                for point in stroke[2..].as_chunks::<2>().0 {
                    let (x, y) = place(point[0], point[1]);
                    path.line_to(x, y).map_err(failed)?;
                }
                p.objects_mut().add_path_object(path).map_err(failed)?;
            }
        }
        Signature::Typed { name } => {
            if name.trim().is_empty() {
                return Err(failed("assinatura vazia"));
            }
            let font = load_font(doc, fonts, SIGNATURE_FONT, false, false)?;
            let mut p = page_at(doc, 0)?;
            // Maior tamanho em que o nome cabe na área.
            let probe = PdfPageTextObject::new(doc, name, font, PdfPoints::new(100.0)).map_err(failed)?;
            let probe_width = probe.width().map_err(failed)?.value.max(1.0);
            let size = (100.0 * w * 0.95 / probe_width).min(h * 0.65);
            put_line(doc, &mut p, font, name, size, paint, (w / 2.0, h * 0.68), 0.5)?;
        }
        Signature::Image { path, data } => {
            let mut image = read_image(path.as_ref(), data.as_deref())?.into_rgba8();
            for pixel in image.pixels_mut() {
                if pixel.0[..3].iter().all(|&c| c > 235) {
                    pixel.0[3] = 0;
                }
            }
            let mut p = page_at(doc, 0)?;
            put_image(doc, &mut p, [0.0, 0.0, w, h], &DynamicImage::ImageRgba8(image))?;
        }
    }
    Ok(())
}

/// Conteúdo da página como é exibida, para exportação.
pub(crate) fn page_data(doc: &PdfDocument, page: &PdfPage, fonts: &mut Fonts) -> Result<PageData, PdfError> {
    let frame = Frame::of(page)?;
    let (width, height) = frame.shown();
    let mut spans = Vec::new();
    let mut pictures = Vec::new();
    for item in list_objects(page, false)? {
        let rect = frame.displayed(item.rect);
        if item.kind == "text" {
            let object = page.objects().get(item.index as _).map_err(failed)?;
            let matrix = object.matrix().map_err(failed)?;
            // Só o texto que aparece na horizontal pode ser reposicionado.
            let angle = matrix.b().atan2(matrix.a()).to_degrees();
            let level = (angle - f32::from(frame.rotation)).rem_euclid(360.0);
            let baseline = (!(1.0..=359.0).contains(&level)).then(|| {
                let origin = [matrix.e() - frame.left, frame.top - matrix.f(), 0.0, 0.0];
                frame.displayed(origin)[1]
            });
            let letters = item.text.chars().count();
            let spacing = match fonts.width(&item.font, item.bold, item.italic, &item.text) {
                Some(natural) if letters >= 8 => ((rect[2] - natural * item.size) / letters as f32).clamp(-0.8, 1.5),
                _ => 0.0,
            };
            spans.push(Span {
                baseline,
                spacing,
                index: item.index,
                rect,
                text: item.text,
                size: item.size,
                font: item.font,
                color: item.color,
                bold: item.bold,
                italic: item.italic,
            });
        } else if item.kind == "image" && rect[2] > 8.0 && rect[3] > 8.0 && pictures.len() < 100 {
            let object = page.objects().get(item.index as _).map_err(failed)?;
            let Some(image) = object.as_image_object() else { continue };
            let Ok(bitmap) = image.get_processed_image(doc) else { continue };
            let mut png = Vec::new();
            if bitmap.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).is_ok() {
                pictures.push(Picture { rect, png });
            }
        }
    }
    Ok(PageData { width, height, spans, pictures, background: None, render: None })
}

/// Apaga os objetos de texto indicados (para desenhar só o fundo da página).
pub(crate) fn remove_objects(page: &mut PdfPage, mut indices: Vec<u32>) -> Result<(), PdfError> {
    indices.sort_unstable_by(|a, b| b.cmp(a));
    // Regravar o conteúdo a cada remoção levaria minutos; para desenhar nem
    // é preciso regravar.
    page.set_content_regeneration_strategy(PdfPageContentRegenerationStrategy::Manual);
    for index in indices {
        page.objects_mut().remove_object_at_index(index as _).map_err(failed)?;
    }
    Ok(())
}

/// PDF A4 com o texto quebrado em linhas e páginas.
pub(crate) fn text_document(pdfium: &'static Pdfium, fonts: &mut Fonts, text: &str) -> Result<Vec<u8>, PdfError> {
    const SIZE: f32 = 10.0;
    const MARGIN: f32 = 50.0;
    // Fonte de largura fixa: cada caractere tem 0,6 do tamanho.
    const COLUMNS: usize = ((595.0 - 2.0 * MARGIN) / (SIZE * 0.6)) as usize;
    const ROWS: usize = ((842.0 - 2.0 * MARGIN) / (SIZE * 1.25)) as usize;
    let mut lines = Vec::new();
    for line in text.replace('\t', "    ").lines() {
        let mut current = String::new();
        for word in line.split_inclusive(' ') {
            if !current.is_empty() && current.chars().count() + word.trim_end().chars().count() > COLUMNS {
                lines.push(std::mem::take(&mut current));
            }
            current.push_str(word);
            while current.chars().count() > COLUMNS {
                let rest = current.chars().skip(COLUMNS).collect();
                lines.push(current.chars().take(COLUMNS).collect());
                current = rest;
            }
        }
        lines.push(current);
    }
    let mut doc = pdfium.create_new_pdf().map_err(failed)?;
    let font = load_font(&mut doc, fonts, "Courier New", false, false)?;
    let paint = PdfColor::new(0, 0, 0, 255);
    for chunk in lines.chunks(ROWS).chain(lines.is_empty().then_some(&[][..])) {
        let size = PdfPagePaperSize::Custom(PdfPoints::new(595.0), PdfPoints::new(842.0));
        let mut page = doc.pages_mut().create_page_at_end(size).map_err(failed)?;
        for (i, line) in chunk.iter().enumerate() {
            let baseline = MARGIN + SIZE + i as f32 * SIZE * 1.25;
            put_line(&doc, &mut page, font, line.trim_end(), SIZE, paint, (MARGIN, baseline), 0.0)?;
        }
    }
    doc.save_to_bytes().map_err(failed)
}

/// Textos e imagens de uma página, para selecionar e editar.
pub fn objects(page: &PdfPage) -> Result<Vec<PageObject>, PdfError> {
    list_objects(page, true)
}

/// Procurar o sublinhado custa uma volta pela página por texto: a exportação
/// não precisa disso.
fn list_objects(page: &PdfPage, with_underline: bool) -> Result<Vec<PageObject>, PdfError> {
    let frame = Frame::of(page)?;
    let mut out = Vec::new();
    // Uma só leitura do texto da página: `text()` por objeto a refaria sempre.
    let words = page.text().map_err(failed)?;
    for (index, object) in page.objects().iter().enumerate().take(20_000) {
        let Ok(bounds) = object.bounds() else { continue };
        let b = bounds.to_rect();
        let rect = [b.left().value - frame.left, frame.top - b.top().value, b.width().value, b.height().value];
        let mut item = PageObject {
            index: index as u32,
            kind: "image".into(),
            rect,
            text: String::new(),
            size: 0.0,
            font: String::new(),
            color: "#000000".into(),
            bold: false,
            italic: false,
            underline: false,
        };
        if let Some(text) = object.as_text_object() {
            item.kind = "text".into();
            // O PDFium devolve o espaço de fontes incorporadas como não separável.
            // Também descarta o espaço que o PDFium supõe entre objetos vizinhos.
            item.text = words.for_object(text).replace('\u{a0}', " ").trim_end().to_string();
            item.size = (text.scaled_font_size().value * 10.0).round() / 10.0;
            item.font = text.font().family();
            (item.bold, item.italic) = style_of(&text.font().name());
            item.underline = with_underline && !underlines(page, &object).is_empty();
            if let Ok(c) = object.fill_color() {
                item.color = format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue());
            }
            if item.text.trim().is_empty() {
                continue;
            }
        } else {
            match object.object_type() {
                PdfPageObjectType::Image => {}
                PdfPageObjectType::XObjectForm => item.kind = "block".into(),
                _ => continue,
            }
        }
        out.push(item);
    }
    Ok(out)
}

/// Bloco traduzido: o texto novo ocupa o lugar do original em `rect`
/// (espaço da interface), começando em `size` pontos.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslatedBlock {
    pub page: u32,
    pub rect: Rect,
    pub size: f32,
    pub text: String,
}

/// Quebra o texto em linhas que caibam em `width`.
fn wrap(doc: &PdfDocument, font: PdfFontToken, text: &str, size: f32, width: f32) -> Result<Vec<String>, PdfError> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut current = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if current.is_empty() { word.to_string() } else { format!("{current} {word}") };
            if !current.is_empty() && advance(doc, font, &candidate, size)? > width {
                lines.push(std::mem::replace(&mut current, word.to_string()));
            } else {
                current = candidate;
            }
        }
        lines.push(current);
    }
    Ok(lines)
}

/// Troca o texto de cada bloco pela tradução, mantendo o restante da página
/// (fundo, imagens, linhas). Os objetos de texto cujo centro cai num bloco
/// saem; a tradução é escrita na mesma área, na cor e (quando há) na família
/// do original, diminuindo a letra até 60% para caber. Devolve as páginas em
/// que algum bloco não coube.
pub fn translate(doc: &mut PdfDocument, fonts: &mut Fonts, blocks: &[TranslatedBlock]) -> Result<Vec<u32>, PdfError> {
    if blocks.len() > 100_000 || blocks.iter().map(|b| b.text.len()).sum::<usize>() > 20_000_000 {
        return Err(failed("tradução grande demais"));
    }
    let mut pages: Vec<u32> = blocks.iter().map(|b| b.page).collect();
    pages.sort_unstable();
    pages.dedup();
    let mut overflow = Vec::new();
    let black = PdfColor::new(0, 0, 0, 255);
    for page in pages {
        let list: Vec<&TranslatedBlock> = blocks.iter().filter(|b| b.page == page && valid(b.rect).is_ok()).collect();
        let mut remove = Vec::new();
        let mut styles: Vec<(PdfColor, String)> = vec![(black, String::new()); list.len()];
        let mut seen = vec![false; list.len()];
        {
            let p = page_at(doc, page)?;
            let frame = Frame::of(&p)?;
            for (i, object) in p.objects().iter().enumerate() {
                let Some(text) = object.as_text_object() else { continue };
                let Ok(bounds) = object.bounds() else { continue };
                let r = bounds.to_rect();
                let cx = (r.left().value + r.right().value) / 2.0 - frame.left;
                let cy = frame.top - (r.top().value + r.bottom().value) / 2.0;
                let inside = |b: &&TranslatedBlock| {
                    let [x, y, w, h] = b.rect;
                    cx >= x - 1.0 && cx <= x + w + 1.0 && cy >= y - 1.0 && cy <= y + h + 1.0
                };
                if let Some(k) = list.iter().position(inside) {
                    remove.push(i as u32);
                    if !seen[k] {
                        seen[k] = true;
                        styles[k] = (object.fill_color().unwrap_or(black), text.font().family());
                    }
                }
            }
        }
        // Fontes antes de pegar a página: carregar pede o documento mutável.
        let mut tokens = Vec::with_capacity(list.len());
        for (_, family) in &styles {
            let token = load_font(doc, fonts, family, false, false)
                .or_else(|_| load_font(doc, fonts, "Liberation Sans", false, false))
                .or_else(|_| load_font(doc, fonts, "Arial", false, false))?;
            tokens.push(token);
        }
        let mut p = page_at(doc, page)?;
        remove_objects(&mut p, remove)?;
        let frame = Frame::of(&p)?;
        let mut fits = true;
        for ((block, (paint, _)), font) in list.iter().zip(&styles).zip(&tokens) {
            let [u, v, w, h] = frame.displayed(block.rect);
            let start = block.size.clamp(4.0, 72.0);
            let mut size = start;
            let mut lines = wrap(doc, *font, &block.text, size, w)?;
            while lines.len() as f32 * size * 1.15 > h + size * 0.3 && size > start * 0.6 {
                size = (size * 0.92).max(start * 0.6);
                lines = wrap(doc, *font, &block.text, size, w)?;
            }
            if lines.len() as f32 * size * 1.15 > h + size * 0.3 {
                fits = false;
            }
            for (i, line) in lines.iter().enumerate() {
                let baseline = v + size * 0.9 + i as f32 * size * 1.15;
                put_line(doc, &mut p, *font, line, size, *paint, (u, baseline), 0.0)?;
            }
        }
        p.regenerate_content().map_err(failed)?;
        if !fits {
            overflow.push(page);
        }
    }
    Ok(overflow)
}
