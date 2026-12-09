// SPDX-License-Identifier: GPL-3.0-or-later
//! Alterações na estrutura do PDF (lopdf): organizar páginas, girar, cortar,
//! anotar, compactar e proteger com senha.

use std::collections::{BTreeMap, HashSet};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, GrayImage, ImageFormat, ImageReader, RgbImage, imageops};
use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{
    Dictionary, Document, EncryptionState, EncryptionVersion, Object, ObjectId, Permissions, Stream,
    StringFormat, dictionary,
};

use crate::content::ContentOp;
use crate::error::PdfError;
use crate::forms::{self, NewField};
use crate::types::{OutlineItem, Rect};

const MAX_PAGES: usize = 20_000;
/// Atributos que a página pode herdar da árvore de páginas.
const INHERITED: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// De onde vem cada página do resultado de uma reorganização.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(tag = "from", rename_all = "camelCase")]
pub enum PageSource {
    /// Página do documento aberto (base 0).
    Doc {
        page: u32,
        #[serde(default)]
        rotate: i32,
    },
    /// Página de outro arquivo, pelo índice em `files`.
    File {
        file: usize,
        page: u32,
        #[serde(default)]
        rotate: i32,
    },
    /// Página em branco, com tamanho em pontos.
    Blank { width: f32, height: f32 },
}

#[derive(Debug, Clone, Copy, serde::Deserialize, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AnnotationKind {
    Highlight,
    Underline,
    StrikeOut,
    Note,
    Ink,
    Square,
    Circle,
}

/// Anotação criada pelo usuário. Coordenadas no mesmo espaço da interface:
/// pontos, página sem rotação, origem no canto superior esquerdo.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAnnotation {
    pub page: u32,
    pub kind: AnnotationKind,
    /// Marcações de texto: um retângulo por trecho. Nota e formas: o primeiro.
    #[serde(default)]
    pub rects: Vec<Rect>,
    /// Desenho à mão livre: traços com pontos x, y alternados.
    #[serde(default)]
    pub strokes: Vec<Vec<f32>>,
    /// Cor "#rrggbb".
    pub color: String,
    #[serde(default)]
    pub contents: String,
    #[serde(default)]
    pub author: String,
    /// Data no formato PDF (`D:AAAAMMDDHHmmSS-03'00'`).
    #[serde(default)]
    pub date: String,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Operation {
    /// Nova sequência de páginas: cobre reordenar, excluir, duplicar, inserir,
    /// substituir e girar.
    Arrange {
        pages: Vec<PageSource>,
        #[serde(default)]
        files: Vec<PathBuf>,
    },
    Rotate { pages: Vec<u32>, degrees: i32 },
    /// Título e idioma, para leitores de tela.
    Describe { title: String, language: String },
    /// Cria a árvore de marcação.
    AutoTag,
    EditTag { id: u32, role: Option<String>, alt: Option<String>, shift: i32 },
    /// Margens a cortar, em pontos, na orientação em que a página aparece.
    Crop { pages: Vec<u32>, top: f32, right: f32, bottom: f32, left: f32 },
    Annotate { annotation: NewAnnotation },
    /// `index` é a posição na lista de anotações da página.
    DeleteAnnotation { page: u32, index: u32 },
    Compress { dpi: u32, quality: u8 },
    /// Link sobre uma área, para um endereço ou uma página.
    Link {
        page: u32,
        rects: Vec<Rect>,
        /// Acrescenta um sublinhado azul sob a área.
        #[serde(default)]
        underline: bool,
        #[serde(default)]
        url: String,
        #[serde(default)]
        target: Option<u32>,
    },
    Fill { values: Vec<(String, String)> },
    CreateField { field: NewField },
    DeleteField { name: String },
    /// Texto, imagens, carimbos e assinaturas: aplicados pelo PDFium.
    Content { content: ContentOp },
    /// Tarja real: áreas por página, no espaço sem rotação (aplicada pelo motor).
    /// `black` pinta de preto; senão as áreas recebem a cor do fundo ao redor.
    Redact {
        areas: Vec<(u32, Rect)>,
        #[serde(default)]
        black: bool,
    },
    /// Remove metadados, anexos, scripts e histórico.
    Sanitize {
        #[serde(default)]
        comments: bool,
    },
    /// Troca a árvore de marcadores inteira pela recebida.
    Outline { items: Vec<OutlineItem> },
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Protection {
    /// Senha para abrir; vazia deixa abrir sem senha, só com as restrições.
    pub open_password: String,
    /// Senha do proprietário, que libera as restrições.
    pub owner_password: String,
    pub print: bool,
    pub copy: bool,
    pub modify: bool,
    pub annotate: bool,
}

fn failed(e: impl std::fmt::Display) -> PdfError {
    PdfError::Other(format!("edição: {e}"))
}

pub fn load(bytes: &[u8]) -> Result<Document, PdfError> {
    let doc = Document::load_mem(bytes).map_err(failed)?;
    if doc.is_encrypted() {
        return Err(PdfError::ProtectedDocument);
    }
    Ok(doc)
}

pub fn save(doc: &mut Document) -> Result<Vec<u8>, PdfError> {
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).map_err(failed)?;
    Ok(bytes)
}

pub fn apply(doc: &mut Document, operation: &Operation) -> Result<(), PdfError> {
    match operation {
        Operation::Arrange { pages, files } => {
            let others = files
                .iter()
                .map(|f| {
                    let bytes = std::fs::read(f).map_err(|_| PdfError::FileNotFound)?;
                    load(&bytes)
                })
                .collect::<Result<Vec<_>, _>>()?;
            arrange(doc, pages, others)
        }
        Operation::Describe { title, language } => crate::access::describe(doc, title, language),
        Operation::AutoTag => crate::access::auto_tag(doc),
        Operation::EditTag { id, role, alt, shift } => {
            crate::access::edit_tag(doc, *id, role.as_deref(), alt.as_deref(), *shift)
        }
        Operation::Sanitize { comments } => crate::security::sanitize(doc, *comments),
        Operation::Redact { .. } => Err(failed("a tarja é aplicada pelo motor")),
        Operation::Rotate { pages, degrees } => {
            for id in selected(doc, pages)? {
                rotate(doc, id, *degrees)?;
            }
            Ok(())
        }
        Operation::Crop { pages, top, right, bottom, left } => {
            for id in selected(doc, pages)? {
                crop(doc, id, [*top, *right, *bottom, *left])?;
            }
            Ok(())
        }
        Operation::Annotate { annotation } => annotate(doc, annotation),
        Operation::DeleteAnnotation { page, index } => delete_annotation(doc, *page, *index),
        Operation::Compress { dpi, quality } => {
            compress(doc, *dpi, *quality);
            Ok(())
        }
        Operation::Link { page, rects, underline, url, target } => {
            if rects.is_empty() {
                return Err(failed("área não informada"));
            }
            for rect in rects {
                link(doc, *page, rect, url, *target)?;
            }
            if *underline {
                let mark = NewAnnotation {
                    page: *page,
                    kind: AnnotationKind::Underline,
                    rects: rects.clone(),
                    strokes: Vec::new(),
                    color: "#2563eb".into(),
                    contents: String::new(),
                    author: String::new(),
                    date: String::new(),
                };
                annotate(doc, &mark)?;
            }
            Ok(())
        }
        Operation::Fill { values } => forms::fill(doc, values),
        Operation::CreateField { field } => forms::create(doc, field),
        Operation::DeleteField { name } => forms::delete(doc, name),
        Operation::Content { .. } => Err(failed("conteúdo é aplicado pelo motor")),
        Operation::Outline { items } => set_outline(doc, items),
    }
}

// ---- Marcadores -----------------------------------------------------------

const MAX_OUTLINE_ITEMS: usize = 10_000;
const MAX_OUTLINE_DEPTH: usize = 32;

fn count_outline(items: &[OutlineItem], depth: usize) -> Result<usize, PdfError> {
    if depth > MAX_OUTLINE_DEPTH {
        return Err(failed("marcadores aninhados demais"));
    }
    items.iter().try_fold(0, |n, i| Ok(n + 1 + count_outline(&i.children, depth + 1)?))
}

/// Grava os itens como filhos de `parent` e devolve o primeiro, o último e o
/// total de descendentes visíveis.
fn write_outline_level(
    doc: &mut Document,
    parent: ObjectId,
    items: &[OutlineItem],
    pages: &BTreeMap<u32, ObjectId>,
) -> Option<(ObjectId, ObjectId, i64)> {
    let ids: Vec<ObjectId> = items.iter().map(|_| doc.new_object_id()).collect();
    let mut total = 0;
    for (i, item) in items.iter().enumerate() {
        let mut dict = Dictionary::new();
        let title: String = item.title.chars().filter(|c| !c.is_control()).take(500).collect();
        dict.set("Title", text(&title));
        dict.set("Parent", parent);
        if i > 0 {
            dict.set("Prev", ids[i - 1]);
        }
        if let Some(next) = ids.get(i + 1) {
            dict.set("Next", *next);
        }
        if let Some(page) = item.page.and_then(|p| pages.get(&(p + 1))) {
            dict.set("Dest", vec![Object::Reference(*page), "Fit".into()]);
        }
        if let Some((first, last, count)) = write_outline_level(doc, ids[i], &item.children, pages) {
            dict.set("First", first);
            dict.set("Last", last);
            dict.set("Count", count);
            total += count;
        }
        total += 1;
        doc.objects.insert(ids[i], Object::Dictionary(dict));
    }
    Some((*ids.first()?, *ids.last()?, total))
}

fn set_outline(doc: &mut Document, items: &[OutlineItem]) -> Result<(), PdfError> {
    if count_outline(items, 0)? > MAX_OUTLINE_ITEMS {
        return Err(failed("marcadores demais"));
    }
    let root = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(failed)?;
    let pages = doc.get_pages();
    let outlines = doc.new_object_id();
    let mut dict = dictionary! { "Type" => "Outlines" };
    if let Some((first, last, count)) = write_outline_level(doc, outlines, items, &pages) {
        dict.set("First", first);
        dict.set("Last", last);
        dict.set("Count", count);
    }
    doc.objects.insert(outlines, Object::Dictionary(dict));
    let catalog = doc.get_dictionary_mut(root).map_err(failed)?;
    if items.is_empty() {
        catalog.remove(b"Outlines");
    } else {
        catalog.set("Outlines", outlines);
        if !catalog.has(b"PageMode") {
            catalog.set("PageMode", Object::Name(b"UseOutlines".to_vec()));
        }
    }
    // A árvore antiga fica sem referências e sai ao gravar.
    doc.prune_objects();
    Ok(())
}

fn selected(doc: &Document, pages: &[u32]) -> Result<Vec<ObjectId>, PdfError> {
    let all = doc.get_pages();
    pages.iter().map(|p| all.get(&(p + 1)).copied().ok_or(PdfError::PageOutOfRange)).collect()
}

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Object> {
    doc.dereference(o).ok().map(|(_, o)| o)
}

/// Valor de um atributo da página, procurando também nos pais.
fn inherited(doc: &Document, page: ObjectId, key: &[u8]) -> Option<Object> {
    let mut id = page;
    for _ in 0..64 {
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(value) = dict.get(key) {
            return Some(value.clone());
        }
        id = dict.get(b"Parent").and_then(Object::as_reference).ok()?;
    }
    None
}

/// Copia para a própria página o que ela herdava, para poder mudá-la de lugar.
fn flatten(doc: &mut Document) -> Result<Vec<ObjectId>, PdfError> {
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for &page in &pages {
        let values: Vec<_> = INHERITED.iter().filter_map(|k| Some((*k, inherited(doc, page, k)?))).collect();
        let dict = doc.get_dictionary_mut(page).map_err(failed)?;
        for (key, value) in values {
            dict.set(key.to_vec(), value);
        }
    }
    Ok(pages)
}

fn rotate(doc: &mut Document, page: ObjectId, degrees: i32) -> Result<(), PdfError> {
    if degrees % 90 != 0 {
        return Err(failed("a rotação deve ser múltipla de 90 graus"));
    }
    let current = inherited(doc, page, b"Rotate")
        .and_then(|o| resolve(doc, &o).and_then(|o| o.as_i64().ok()))
        .unwrap_or(0);
    let total = (current + i64::from(degrees)).rem_euclid(360);
    doc.get_dictionary_mut(page).map_err(failed)?.set("Rotate", total);
    Ok(())
}

fn number(doc: &Document, o: &Object) -> Option<f32> {
    resolve(doc, o)?.as_float().ok()
}

fn page_box(doc: &Document, page: ObjectId, key: &[u8]) -> Option<[f32; 4]> {
    let value = inherited(doc, page, key)?;
    let list = resolve(doc, &value)?.as_array().ok()?;
    let v: Vec<f32> = list.iter().filter_map(|o| number(doc, o)).collect();
    let [a, b, c, d] = v[..] else { return None };
    Some([a.min(c), b.min(d), a.max(c), b.max(d)])
}

/// Área visível da página: `[esquerda, base, direita, topo]`.
pub fn visible_box(doc: &Document, page: ObjectId) -> [f32; 4] {
    let media = page_box(doc, page, b"MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
    match page_box(doc, page, b"CropBox") {
        Some(c) => [c[0].max(media[0]), c[1].max(media[1]), c[2].min(media[2]), c[3].min(media[3])],
        None => media,
    }
}

fn crop(doc: &mut Document, page: ObjectId, margins: [f32; 4]) -> Result<(), PdfError> {
    if margins.iter().any(|m| !m.is_finite() || *m < 0.0) {
        return Err(failed("margens inválidas"));
    }
    let rotation = inherited(doc, page, b"Rotate")
        .and_then(|o| resolve(doc, &o).and_then(|o| o.as_i64().ok()))
        .unwrap_or(0)
        .rem_euclid(360);
    // As margens vêm na orientação exibida [topo, direita, base, esquerda];
    // cada 90 graus de rotação desloca um lado.
    let shift = (rotation / 90) as usize;
    let side = |i: usize| margins[(i + shift) % 4];
    let [top, right, bottom, left] = [side(0), side(1), side(2), side(3)];
    let [x0, y0, x1, y1] = visible_box(doc, page);
    let area = [x0 + left, y0 + bottom, x1 - right, y1 - top];
    if area[2] - area[0] < 36.0 || area[3] - area[1] < 36.0 {
        return Err(PdfError::CropTooLarge);
    }
    let values: Vec<Object> = area.iter().map(|&v| Object::Real(v.into())).collect();
    doc.get_dictionary_mut(page).map_err(failed)?.set("CropBox", values);
    Ok(())
}

// ---- Organização de páginas ----------------------------------------------

fn arrange(doc: &mut Document, sources: &[PageSource], others: Vec<Document>) -> Result<(), PdfError> {
    if sources.is_empty() || sources.len() > MAX_PAGES {
        return Err(failed("o documento precisa ter ao menos uma página"));
    }
    let own = flatten(doc)?;
    let root = doc.catalog().and_then(|c| c.get(b"Pages")).and_then(Object::as_reference).map_err(failed)?;

    // Traz os objetos dos outros arquivos, com numeração que não colide.
    let mut imported = Vec::with_capacity(others.len());
    for mut other in others {
        other.renumber_objects_with(doc.max_id + 1);
        imported.push(flatten(&mut other)?);
        doc.max_id = other.max_id;
        doc.objects.extend(other.objects);
    }

    let mut used = HashSet::new();
    let mut kids = Vec::with_capacity(sources.len());
    for source in sources {
        let (mut id, degrees) = match *source {
            PageSource::Doc { page, rotate } => {
                (*own.get(page as usize).ok_or(PdfError::PageOutOfRange)?, rotate)
            }
            PageSource::File { file, page, rotate } => {
                let pages = imported.get(file).ok_or(PdfError::PageOutOfRange)?;
                (*pages.get(page as usize).ok_or(PdfError::PageOutOfRange)?, rotate)
            }
            PageSource::Blank { width, height } => {
                let size = |v: f32| Object::Real(v.clamp(36.0, 14_400.0).into());
                let id = doc.add_object(dictionary! {
                    "Type" => "Page",
                    "MediaBox" => vec![0.into(), 0.into(), size(width), size(height)],
                    "Resources" => Dictionary::new(),
                });
                (id, 0)
            }
        };
        if !used.insert(id) {
            id = duplicate(doc, id)?;
        }
        doc.get_dictionary_mut(id).map_err(failed)?.set("Parent", root);
        if degrees != 0 {
            rotate(doc, id, degrees)?;
        }
        kids.push(Object::Reference(id));
    }

    // Páginas que ficaram de fora viram nulas, para não sobreviverem por causa
    // de marcadores ou links que apontavam para elas.
    for id in own.into_iter().chain(imported.into_iter().flatten()) {
        if !used.contains(&id) {
            doc.objects.insert(id, Object::Null);
        }
    }
    let count = kids.len() as i64;
    doc.objects.insert(
        root,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }),
    );
    doc.prune_objects();
    Ok(())
}

/// Cópia independente da página: as anotações também são copiadas.
fn duplicate(doc: &mut Document, page: ObjectId) -> Result<ObjectId, PdfError> {
    let mut dict = doc.get_dictionary(page).map_err(failed)?.clone();
    let annots = dict
        .get(b"Annots")
        .ok()
        .and_then(|a| resolve(doc, a))
        .and_then(|a| a.as_array().ok())
        .cloned();
    let id = doc.new_object_id();
    if let Some(annots) = annots {
        let copies: Vec<Object> = annots
            .iter()
            .filter_map(|a| resolve(doc, a).and_then(|a| a.as_dict().ok()).cloned())
            .collect::<Vec<_>>()
            .into_iter()
            .map(|mut a| {
                a.set("P", id);
                Object::Reference(doc.add_object(a))
            })
            .collect();
        dict.set("Annots", copies);
    }
    doc.objects.insert(id, Object::Dictionary(dict));
    Ok(id)
}

// ---- Anotações ------------------------------------------------------------

fn text(value: &str) -> Object {
    let bytes = if value.is_ascii() {
        value.as_bytes().to_vec()
    } else {
        [0xFEFF].into_iter().chain(value.encode_utf16()).flat_map(u16::to_be_bytes).collect()
    };
    Object::String(bytes, StringFormat::Literal)
}

fn reals(values: impl IntoIterator<Item = f32>) -> Object {
    Object::Array(values.into_iter().map(|v| Object::Real(v.into())).collect())
}

fn rgb(color: &str) -> Result<Object, PdfError> {
    let value = color
        .strip_prefix('#')
        .filter(|h| h.len() == 6)
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .ok_or_else(|| failed("cor inválida"))?;
    Ok(reals([16, 8, 0].map(|s| ((value >> s) & 255) as f32 / 255.0)))
}

fn page_annots(doc: &Document, page: ObjectId) -> Vec<Object> {
    doc.get_dictionary(page)
        .ok()
        .and_then(|d| d.get(b"Annots").ok())
        .and_then(|a| resolve(doc, a))
        .and_then(|a| a.as_array().ok())
        .cloned()
        .unwrap_or_default()
}

fn annotate(doc: &mut Document, new: &NewAnnotation) -> Result<(), PdfError> {
    let page = selected(doc, &[new.page])?[0];
    let [x0, _, _, y1] = visible_box(doc, page);
    let point = |x: f32, y: f32| [x0 + x, y1 - y];
    // [esquerda, base, direita, topo]
    let area = |r: &Rect| {
        let [left, top] = point(r[0], r[1]);
        [left, top - r[3], left + r[2], top]
    };

    let numbers = new.rects.iter().flatten().chain(new.strokes.iter().flatten());
    if numbers.clone().any(|v| !v.is_finite()) {
        return Err(failed("coordenadas inválidas"));
    }

    let areas: Vec<[f32; 4]> = new.rects.iter().map(area).collect();
    let mut dict = dictionary! { "Type" => "Annot", "F" => 4, "P" => page, "C" => rgb(&new.color)? };
    let mut points: Vec<[f32; 2]> = areas.iter().flat_map(|a| [[a[0], a[1]], [a[2], a[3]]]).collect();
    let first = areas.first().copied();
    let required = || first.ok_or_else(|| failed("área não informada"));

    match new.kind {
        AnnotationKind::Highlight | AnnotationKind::Underline | AnnotationKind::StrikeOut => {
            required()?;
            let name = match new.kind {
                AnnotationKind::Highlight => "Highlight",
                AnnotationKind::Underline => "Underline",
                _ => "StrikeOut",
            };
            dict.set("Subtype", name);
            dict.set(
                "QuadPoints",
                reals(areas.iter().flat_map(|&[l, b, r, t]| [l, t, r, t, l, b, r, b])),
            );
        }
        AnnotationKind::Note => {
            let [left, _, _, top] = required()?;
            dict.set("Subtype", "Text");
            dict.set("Name", "Comment");
            points = vec![[left, top - 20.0], [left + 20.0, top]];
        }
        AnnotationKind::Square | AnnotationKind::Circle => {
            required()?;
            dict.set("Subtype", if new.kind == AnnotationKind::Square { "Square" } else { "Circle" });
            dict.set("BS", dictionary! { "W" => 2 });
        }
        AnnotationKind::Ink => {
            points.clear();
            let strokes: Vec<Object> = new
                .strokes
                .iter()
                .filter(|s| s.len() >= 4)
                .map(|s| {
                    let line: Vec<[f32; 2]> = s.as_chunks::<2>().0.iter().map(|p| point(p[0], p[1])).collect();
                    points.extend(&line);
                    reals(line.into_iter().flatten())
                })
                .collect();
            if strokes.is_empty() {
                return Err(failed("desenho vazio"));
            }
            dict.set("Subtype", "Ink");
            dict.set("InkList", strokes);
            dict.set("BS", dictionary! { "W" => 2 });
        }
    }

    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for [x, y] in points {
        bounds = [bounds[0].min(x), bounds[1].min(y), bounds[2].max(x), bounds[3].max(y)];
    }
    let margin = if new.kind == AnnotationKind::Ink { 2.0 } else { 0.0 };
    dict.set("Rect", reals([bounds[0] - margin, bounds[1] - margin, bounds[2] + margin, bounds[3] + margin]));
    for (key, value) in [("Contents", &new.contents), ("T", &new.author), ("M", &new.date)] {
        if !value.is_empty() {
            dict.set(key, text(value));
        }
    }

    let id = doc.add_object(dict);
    let mut list = page_annots(doc, page);
    list.push(id.into());
    doc.get_dictionary_mut(page).map_err(failed)?.set("Annots", list);
    Ok(())
}

fn delete_annotation(doc: &mut Document, page: u32, index: u32) -> Result<(), PdfError> {
    let page = selected(doc, &[page])?[0];
    let mut list = page_annots(doc, page);
    if index as usize >= list.len() {
        return Err(failed("anotação inexistente"));
    }
    let removed = list.remove(index as usize);
    if let Ok(id) = removed.as_reference() {
        // A janela de texto (popup) da anotação sai junto.
        let popup = doc.get_dictionary(id).ok().and_then(|d| d.get(b"Popup").and_then(Object::as_reference).ok());
        if let Some(popup) = popup {
            list.retain(|a| a.as_reference().ok() != Some(popup));
            doc.objects.remove(&popup);
        }
        doc.objects.remove(&id);
    }
    doc.get_dictionary_mut(page).map_err(failed)?.set("Annots", list);
    Ok(())
}

fn link(doc: &mut Document, page: u32, rect: &Rect, url: &str, target: Option<u32>) -> Result<(), PdfError> {
    let page = selected(doc, &[page])?[0];
    let [x, y, w, h] = *rect;
    if !rect.iter().all(|v| v.is_finite()) || w < 1.0 || h < 1.0 {
        return Err(failed("área inválida"));
    }
    let [left, _, _, top] = visible_box(doc, page);
    let action = match target {
        Some(t) => {
            let destination = selected(doc, &[t])?[0];
            dictionary! { "S" => "GoTo", "D" => vec![destination.into(), "Fit".into()] }
        }
        None => {
            let lower = url.trim().to_ascii_lowercase();
            // Nada de "file:" ou "javascript:" em links criados pelo aplicativo.
            if !["http://", "https://", "mailto:"].iter().any(|s| lower.starts_with(s)) {
                return Err(PdfError::InvalidLink);
            }
            dictionary! { "S" => "URI", "URI" => Object::String(url.trim().into(), StringFormat::Literal) }
        }
    };
    let id = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Link", "P" => page, "A" => action,
        "Border" => vec![0.into(), 0.into(), 0.into()],
        "Rect" => reals([left + x, top - y - h, left + x + w, top - y]),
    });
    let mut list = page_annots(doc, page);
    list.push(id.into());
    doc.get_dictionary_mut(page).map_err(failed)?.set("Annots", list);
    Ok(())
}

// ---- Compactação ----------------------------------------------------------

/// Reamostra e recomprime imagens, descarta o que não é usado e compacta os
/// fluxos. Uma imagem só é trocada se ficar menor.
fn compress(doc: &mut Document, dpi: u32, quality: u8) {
    let dpi = dpi.clamp(50, 600);
    // Sem calcular onde cada imagem é desenhada, o limite é o maior lado de
    // página: nenhuma imagem precisa de mais pontos que isso na resolução pedida.
    let longest = doc
        .get_pages()
        .into_values()
        .map(|p| {
            let b = visible_box(doc, p);
            (b[2] - b[0]).max(b[3] - b[1])
        })
        .fold(72.0_f32, f32::max);
    let max_side = (longest / 72.0 * dpi as f32) as u32;

    let images: Vec<ObjectId> = doc
        .objects
        .iter()
        .filter(|(_, o)| {
            o.as_stream()
                .is_ok_and(|s| s.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Image"))
        })
        .map(|(&id, _)| id)
        .collect();
    for id in images {
        let smaller = doc
            .get_object(id)
            .and_then(Object::as_stream)
            .ok()
            .and_then(|s| recompress(doc, s, max_side, quality.clamp(20, 95)));
        if let Some(stream) = smaller {
            doc.objects.insert(id, Object::Stream(stream));
        }
    }

    for object in doc.objects.values_mut() {
        if let Ok(dict) = object.as_dict_mut() {
            dict.remove(b"Thumb");
            dict.remove(b"PieceInfo");
        }
    }
    doc.prune_objects();
    doc.compress();
}

/// Só imagens RGB ou cinza de 8 bits em JPEG ou Flate; as demais ficam como estão.
fn recompress(doc: &Document, stream: &Stream, max_side: u32, quality: u8) -> Option<Stream> {
    let dict = &stream.dict;
    let int = |key: &[u8]| dict.get(key).ok().and_then(|o| resolve(doc, o)?.as_i64().ok());
    let (width, height) = (u32::try_from(int(b"Width")?).ok()?, u32::try_from(int(b"Height")?).ok()?);
    if int(b"BitsPerComponent")? != 8 || dict.has(b"ImageMask") || dict.has(b"Decode") || dict.has(b"Mask") {
        return None;
    }
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 100_000_000 {
        return None;
    }
    let color = resolve(doc, dict.get(b"ColorSpace").ok()?)?.as_name().ok()?;
    let channels = match color {
        b"DeviceRGB" => 3,
        b"DeviceGray" => 1,
        _ => return None,
    };
    let filter = match resolve(doc, dict.get(b"Filter").ok()?)? {
        Object::Name(n) => n.clone(),
        Object::Array(a) if a.len() == 1 => a[0].as_name().ok()?.to_vec(),
        _ => return None,
    };

    let decoded = match filter.as_slice() {
        b"DCTDecode" => ImageReader::with_format(Cursor::new(&stream.content), ImageFormat::Jpeg).decode().ok()?,
        b"FlateDecode" => {
            let size = width as usize * height as usize * channels;
            let raw = stream.decompressed_content_with_limit(size + height as usize).ok()?;
            if raw.len() != size {
                return None;
            }
            if channels == 3 {
                DynamicImage::ImageRgb8(RgbImage::from_raw(width, height, raw)?)
            } else {
                DynamicImage::ImageLuma8(GrayImage::from_raw(width, height, raw)?)
            }
        }
        _ => return None,
    };

    let decoded = if width.max(height) > max_side {
        decoded.resize(max_side, max_side, imageops::FilterType::Triangle)
    } else {
        decoded
    };
    let decoded = if channels == 3 {
        DynamicImage::ImageRgb8(decoded.into_rgb8())
    } else {
        DynamicImage::ImageLuma8(decoded.into_luma8())
    };
    let mut jpeg = Vec::new();
    decoded.write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, quality)).ok()?;
    // Exige ganho real, para não degradar a imagem à toa.
    if jpeg.len() * 10 > stream.content.len() * 9 {
        return None;
    }
    let mut dict = dict.clone();
    dict.set("Width", i64::from(decoded.width()));
    dict.set("Height", i64::from(decoded.height()));
    dict.set("Filter", "DCTDecode");
    dict.remove(b"DecodeParms");
    Some(Stream::new(dict, jpeg).with_compression(false))
}

// ---- Proteção -------------------------------------------------------------

/// Criptografa com AES-256 (PDF 2.0).
pub fn protect(bytes: &[u8], protection: &Protection) -> Result<Vec<u8>, PdfError> {
    if protection.owner_password.is_empty() || protection.owner_password == protection.open_password {
        return Err(PdfError::OwnerPasswordRequired);
    }
    let mut doc = load(bytes)?;
    // A criptografia exige um identificador de arquivo.
    let mut random = [0u8; 48];
    getrandom::fill(&mut random).map_err(failed)?;
    let (key, id) = random.split_at(32);
    if !doc.trailer.has(b"ID") {
        let id = Object::String(id.to_vec(), StringFormat::Hexadecimal);
        doc.trailer.set("ID", vec![id.clone(), id]);
    }

    let mut permissions = Permissions::COPYABLE_FOR_ACCESSIBILITY;
    if protection.print {
        permissions |= Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY;
    }
    if protection.copy {
        permissions |= Permissions::COPYABLE;
    }
    if protection.modify {
        permissions |= Permissions::MODIFIABLE | Permissions::ASSEMBLABLE;
    }
    if protection.annotate {
        permissions |= Permissions::ANNOTABLE | Permissions::FILLABLE;
    }

    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: &protection.owner_password,
        user_password: &protection.open_password,
        permissions,
    })
    .map_err(failed)?;
    doc.version = "2.0".into();
    doc.encrypt(&state).map_err(failed)?;
    save(&mut doc)
}
