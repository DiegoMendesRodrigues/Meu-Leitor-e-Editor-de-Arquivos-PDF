// SPDX-License-Identifier: GPL-3.0-or-later
//! Tarja (redação) real, higienização e verificação de segurança.
//!
//! A página tarjada é redesenhada como imagem já com as áreas pretas, e recebe
//! uma camada de texto invisível só com as palavras fora delas. Nada do
//! conteúdo original da página (texto, imagens, anotações, campos) permanece.

use std::collections::HashSet;

use lopdf::content::{Content, Operation as Op};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};

use crate::error::PdfError;
use crate::types::Rect;

fn failed(e: impl std::fmt::Display) -> PdfError {
    PdfError::Other(format!("segurança: {e}"))
}

/// Página já redesenhada, no espaço em que ela aparece (pontos, origem no topo).
pub(crate) struct Flattened {
    pub page: u32,
    pub width: f32,
    pub height: f32,
    pub jpeg: Vec<u8>,
    pub pixels: (u32, u32),
    /// Palavras que continuam pesquisáveis.
    pub words: Vec<(String, Rect)>,
}

/// Texto em WinAnsi (os caracteres fora dela viram "?").
pub(crate) fn win_ansi(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c as u32 {
            0x20..=0x7e | 0xa0..=0xff => c as u8,
            0x2013 => 0x96,
            0x2014 => 0x97,
            0x2018 => 0x91,
            0x2019 => 0x92,
            0x201c => 0x93,
            0x201d => 0x94,
            0x2022 => 0x95,
            0x20ac => 0x80,
            _ => b'?',
        })
        .collect()
}

pub(crate) fn helvetica(doc: &mut Document) -> ObjectId {
    doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding",
    })
}

pub(crate) fn replace_pages(doc: &mut Document, pages: &[Flattened]) -> Result<(), PdfError> {
    let ids = doc.get_pages();
    let font = helvetica(doc);
    let mut widgets = HashSet::new();
    for flat in pages {
        let id = *ids.get(&(flat.page + 1)).ok_or(PdfError::PageOutOfRange)?;
        let image = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8, "Filter" => "DCTDecode",
                "Width" => i64::from(flat.pixels.0), "Height" => i64::from(flat.pixels.1),
            },
            flat.jpeg.clone(),
        ));
        let (w, h) = (flat.width, flat.height);
        let mut ops = vec![
            Op::new("q", vec![]),
            Op::new("cm", [w, 0.0, 0.0, h, 0.0, 0.0].map(Object::from).to_vec()),
            Op::new("Do", vec!["Pagina".into()]),
            Op::new("Q", vec![]),
            Op::new("BT", vec![]),
            Op::new("Tr", vec![3.into()]),
        ];
        for (word, [x, y, ww, wh]) in &flat.words {
            let size = wh.max(2.0);
            // Largura média da Helvetica: metade do tamanho por caractere.
            let natural = word.chars().count() as f32 * size * 0.5;
            ops.push(Op::new("Tf", vec!["F".into(), Object::from(size)]));
            ops.push(Op::new("Tz", vec![Object::from((ww / natural.max(0.1) * 100.0).clamp(10.0, 500.0))]));
            ops.push(Op::new("Tm", [1.0, 0.0, 0.0, 1.0, *x, h - y - wh * 0.8].map(Object::from).to_vec()));
            ops.push(Op::new("Tj", vec![Object::string_literal(win_ansi(word))]));
        }
        ops.push(Op::new("ET", vec![]));
        let stream = Stream::new(Dictionary::new(), Content { operations: ops }.encode().map_err(failed)?);
        let content = doc.add_object(stream);

        let old = doc.get_dictionary(id).map_err(failed)?;
        if let Ok(annots) = old.get(b"Annots").and_then(|a| doc.dereference(a)).and_then(|(_, a)| a.as_array()) {
            widgets.extend(annots.iter().filter_map(|a| a.as_reference().ok()));
        }
        let parent = old.get(b"Parent").map_err(failed)?.clone();
        // Página nova: nada da antiga é aproveitado.
        let page = dictionary! {
            "Type" => "Page",
            "Parent" => parent,
            "MediaBox" => vec![0.into(), 0.into(), Object::from(w), Object::from(h)],
            "CropBox" => vec![0.into(), 0.into(), Object::from(w), Object::from(h)],
            "Rotate" => 0,
            "Resources" => dictionary! {
                "XObject" => dictionary! { "Pagina" => image },
                "Font" => dictionary! { "F" => font },
            },
            "Contents" => content,
        };
        doc.objects.insert(id, page.into());
    }
    trim_shared_resources(doc)?;
    forget_widgets(doc, &widgets);
    // A estrutura de marcação pode repetir o texto retirado.
    let catalog = doc.catalog_mut().map_err(failed)?;
    catalog.remove(b"StructTreeRoot");
    catalog.remove(b"MarkInfo");
    doc.prune_objects();
    Ok(())
}

/// Páginas costumam dividir um mesmo dicionário de recursos: sem isto, uma
/// imagem da página tarjada continuaria no arquivo por causa das outras.
fn trim_shared_resources(doc: &mut Document) -> Result<(), PdfError> {
    let mut changes = Vec::new();
    for id in doc.get_pages().into_values() {
        let Some(mut resources) = inherited(doc, id, b"Resources").and_then(|r| r.as_dict().ok().cloned()) else {
            continue;
        };
        let Some(xobjects) = resources.get(b"XObject").ok().and_then(|x| doc.dereference(x).ok()) else { continue };
        let Ok(xobjects) = xobjects.1.as_dict() else { continue };
        let Ok(content) = doc.get_and_decode_page_content(id) else { continue };
        let used: HashSet<&[u8]> =
            content.operations.iter().filter(|o| o.operator == "Do").filter_map(|o| o.operands.first()?.as_name().ok()).collect();
        let mut kept = Dictionary::new();
        for (name, value) in xobjects.iter().filter(|(name, _)| used.contains(name.as_slice())) {
            kept.set(name.clone(), value.clone());
        }
        resources.set("XObject", kept);
        changes.push((id, resources));
    }
    // Os nós da árvore de páginas deixam de oferecer recursos herdados.
    let nodes: Vec<ObjectId> = doc
        .objects
        .iter()
        .filter(|(_, o)| o.as_dict().is_ok_and(|d| d.has_type(b"Pages")))
        .map(|(id, _)| *id)
        .collect();
    for (id, resources) in changes {
        doc.get_dictionary_mut(id).map_err(failed)?.set("Resources", resources);
    }
    for id in nodes {
        doc.get_dictionary_mut(id).map_err(failed)?.remove(b"Resources");
    }
    Ok(())
}

fn inherited(doc: &Document, mut id: ObjectId, key: &[u8]) -> Option<Object> {
    for _ in 0..64 {
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(value) = dict.get(key) {
            return doc.dereference(value).ok().map(|(_, v)| v.clone());
        }
        id = dict.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

/// Tira do formulário os campos que estavam nas páginas removidas.
fn forget_widgets(doc: &mut Document, widgets: &HashSet<ObjectId>) {
    if widgets.is_empty() {
        return;
    }
    // Campos com várias caixas guardam o valor no pai.
    let parents: HashSet<ObjectId> = widgets
        .iter()
        .filter_map(|id| doc.get_dictionary(*id).ok()?.get(b"Parent").ok()?.as_reference().ok())
        .collect();
    for id in widgets.iter().chain(&parents) {
        if let Ok(field) = doc.get_dictionary_mut(*id) {
            for key in [b"V".as_slice(), b"DV", b"AP", b"Contents", b"RC"] {
                field.remove(key);
            }
        }
    }
    let Ok(form) = doc.catalog().and_then(|c| c.get(b"AcroForm")).cloned() else { return };
    let (id, mut form) = match form {
        Object::Reference(id) => (Some(id), doc.get_dictionary(id).cloned().unwrap_or_default()),
        other => (None, other.as_dict().cloned().unwrap_or_default()),
    };
    if let Ok(fields) = form.get(b"Fields").and_then(|f| doc.dereference(f)).and_then(|(_, f)| f.as_array()) {
        let kept: Vec<Object> =
            fields.iter().filter(|f| !f.as_reference().is_ok_and(|r| widgets.contains(&r))).cloned().collect();
        form.set("Fields", kept);
    }
    form.remove(b"XFA");
    match id {
        Some(id) => doc.objects.insert(id, form.into()).map(drop).unwrap_or_default(),
        None => {
            if let Ok(catalog) = doc.catalog_mut() {
                catalog.set("AcroForm", form);
            }
        }
    }
}

/// Remove metadados, anexos, scripts, camadas ocultas e outras informações ocultas.
/// `comments` também apaga comentários e marcações.
pub fn sanitize(doc: &mut Document, comments: bool) -> Result<(), PdfError> {
    doc.trailer.remove(b"Info");
    crate::layers::remove_hidden(doc)?;
    let names = doc.catalog().ok().and_then(|c| c.get(b"Names").ok().cloned());
    if let Some(Object::Reference(id)) = names {
        if let Ok(names) = doc.get_dictionary_mut(id) {
            names.remove(b"EmbeddedFiles");
            names.remove(b"JavaScript");
        }
    }
    let catalog = doc.catalog_mut().map_err(failed)?;
    if let Ok(names) = catalog.get_mut(b"Names").and_then(|n| n.as_dict_mut()) {
        names.remove(b"EmbeddedFiles");
        names.remove(b"JavaScript");
    }
    for key in [b"OpenAction".as_slice(), b"Outlines", b"AF", b"Collection"] {
        // Os marcadores só saem junto com os comentários, a pedido.
        if key != b"Outlines" || comments {
            catalog.remove(key);
        }
    }
    for id in doc.get_pages().into_values() {
        let annots = doc
            .get_dictionary(id)
            .ok()
            .and_then(|p| p.get(b"Annots").ok())
            .and_then(|a| doc.dereference(a).ok())
            .and_then(|(_, a)| a.as_array().ok().cloned());
        let Some(annots) = annots else { continue };
        let kept: Vec<Object> = annots
            .into_iter()
            .filter(|a| {
                let Ok((_, a)) = doc.dereference(a) else { return false };
                let kind = a.as_dict().and_then(|d| d.get(b"Subtype")).and_then(Object::as_name).unwrap_or(b"");
                match kind {
                    b"Link" | b"Widget" => true,
                    b"FileAttachment" => false,
                    _ => !comments,
                }
            })
            .collect();
        doc.get_dictionary_mut(id).map_err(failed)?.set("Annots", kept);
    }
    for object in doc.objects.values_mut() {
        let dict = match object {
            Object::Dictionary(d) => d,
            Object::Stream(s) => &mut s.dict,
            _ => continue,
        };
        for key in [b"Metadata".as_slice(), b"PieceInfo", b"Thumb", b"AA", b"LastModified"] {
            dict.remove(key);
        }
        let risky = dict
            .get(b"A")
            .ok()
            .and_then(|a| a.as_dict().ok())
            .and_then(|a| a.get(b"S").ok()?.as_name().ok())
            .is_some_and(|s| s != b"URI" && s != b"GoTo");
        if risky {
            dict.remove(b"A");
        }
    }
    // Só o que continua ligado ao documento é gravado: o histórico some.
    doc.prune_objects();
    Ok(())
}

/// Um item encontrado pela verificação. `code` escolhe o texto na interface.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Finding {
    pub code: std::borrow::Cow<'static, str>,
    pub count: u32,
}

const DANGEROUS: [&str; 12] =
    ["exe", "bat", "cmd", "com", "scr", "js", "vbs", "ps1", "msi", "jar", "sh", "lnk"];

pub fn check(doc: &Document) -> Vec<Finding> {
    let mut counts = [
        ("javascript", 0),
        ("abrirPrograma", 0),
        ("linkExterno", 0),
        ("anexo", 0),
        ("anexoExecutavel", 0),
        ("metadados", 0),
        ("camadas", 0),
    ];
    let mut add = |code: &str| {
        if let Some(c) = counts.iter_mut().find(|c| c.0 == code) {
            c.1 += 1;
        }
    };
    fn walk(dict: &Dictionary, depth: u8, add: &mut impl FnMut(&str)) {
        match dict.get(b"S").and_then(Object::as_name) {
            Ok(b"JavaScript") => add("javascript"),
            Ok(b"Launch") => add("abrirPrograma"),
            Ok(b"URI") => add("linkExterno"),
            _ => {}
        }
        if dict.has_type(b"Filespec") {
            add("anexo");
            let name = dict.get(b"UF").or_else(|_| dict.get(b"F")).and_then(Object::as_str).unwrap_or(b"");
            let name = String::from_utf8_lossy(name).replace('\0', "").to_lowercase();
            if name.rsplit_once('.').is_some_and(|(_, e)| DANGEROUS.contains(&e)) {
                add("anexoExecutavel");
            }
        }
        if depth < 8 {
            for (_, value) in dict.iter() {
                match value {
                    Object::Dictionary(d) => walk(d, depth + 1, add),
                    Object::Array(a) => a.iter().filter_map(|o| o.as_dict().ok()).for_each(|d| walk(d, depth + 1, add)),
                    _ => {}
                }
            }
        }
    }
    for object in doc.objects.values() {
        match object {
            Object::Dictionary(d) => walk(d, 0, &mut add),
            Object::Stream(s) => walk(&s.dict, 0, &mut add),
            _ => {}
        }
    }
    if doc.trailer.get(b"Info").is_ok() || doc.catalog().is_ok_and(|c| c.has(b"Metadata")) {
        add("metadados");
    }
    if doc.catalog().is_ok_and(|c| c.has(b"OCProperties")) {
        add("camadas");
    }
    counts.into_iter().filter(|c| c.1 > 0).map(|(code, count)| Finding { code: code.into(), count }).collect()
}
