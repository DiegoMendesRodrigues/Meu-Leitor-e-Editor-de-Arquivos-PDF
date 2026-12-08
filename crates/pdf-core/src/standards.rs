// SPDX-License-Identifier: GPL-3.0-or-later
//! Verificação das exigências principais de PDF/A, PDF/X-1a e PDF/X-4.
//!
//! São verificações próprias, úteis para achar os problemas mais comuns antes
//! de enviar para a gráfica; não valem como certificação de conformidade.

use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object};

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Standard {
    Pdfa,
    Pdfx1a,
    Pdfx4,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Problem {
    pub code: std::borrow::Cow<'static, str>,
    pub count: u32,
}

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    doc.dereference(o).map_or(o, |(_, o)| o)
}

/// Visita todos os dicionários, inclusive os embutidos em outros.
fn each_dict(doc: &Document, mut f: impl FnMut(&Dictionary)) {
    fn walk(o: &Object, depth: u8, f: &mut impl FnMut(&Dictionary)) {
        if depth > 8 {
            return;
        }
        let dict = match o {
            Object::Dictionary(d) => d,
            Object::Stream(s) => &s.dict,
            Object::Array(a) => return a.iter().for_each(|o| walk(o, depth + 1, f)),
            _ => return,
        };
        f(dict);
        dict.iter().for_each(|(_, v)| walk(v, depth + 1, f));
    }
    doc.objects.values().for_each(|o| walk(o, 0, &mut f));
}

fn uses_rgb(doc: &Document, space: &Object) -> bool {
    match resolve(doc, space) {
        Object::Name(n) => matches!(n.as_slice(), b"DeviceRGB" | b"CalRGB" | b"Lab" | b"RGB"),
        Object::Array(a) => match a.first().and_then(|o| o.as_name().ok()) {
            Some(b"CalRGB" | b"Lab") => true,
            Some(b"ICCBased") => a.get(1).is_some_and(|s| {
                resolve(doc, s).as_stream().is_ok_and(|s| s.dict.get(b"N").and_then(Object::as_i64).is_ok_and(|n| n == 3))
            }),
            Some(b"Indexed") => a.get(1).is_some_and(|base| uses_rgb(doc, base)),
            _ => false,
        },
        _ => false,
    }
}

pub fn check(doc: &Document, standard: Standard) -> Vec<Problem> {
    let x = standard != Standard::Pdfa;
    let x1a = standard == Standard::Pdfx1a;
    let mut problems = Vec::new();
    let mut add = |code: &'static str, count: u32| {
        if count > 0 {
            problems.push(Problem { code: code.into(), count });
        }
    };
    let catalog = doc.catalog().ok();
    add("criptografado", u32::from(doc.is_encrypted() || doc.trailer.has(b"Encrypt")));
    add("fonteNaoIncorporada", crate::archive::missing_fonts(doc).len() as u32);

    let intent: &[u8] = if x { b"GTS_PDFX" } else { b"GTS_PDFA1" };
    let has_intent = catalog
        .and_then(|c| c.get(b"OutputIntents").ok())
        .and_then(|o| resolve(doc, o).as_array().ok())
        .is_some_and(|a| {
            a.iter()
                .filter_map(|o| resolve(doc, o).as_dict().ok())
                .any(|d| d.get(b"S").and_then(Object::as_name).is_ok_and(|n| n == intent))
        });
    add("semPerfilDeSaida", u32::from(!has_intent));

    let (mut scripts, mut programs, mut rgb, mut transparency, mut attachments) = (0, 0, 0, 0, 0);
    each_dict(doc, |d| {
        match d.get(b"S").and_then(Object::as_name) {
            Ok(b"JavaScript") => scripts += 1,
            Ok(b"Launch") => programs += 1,
            _ => {}
        }
        if d.has_type(b"Filespec") && d.has(b"EF") {
            attachments += 1;
        }
        if d.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Image")
            && d.get(b"ColorSpace").is_ok_and(|c| uses_rgb(doc, c))
        {
            rgb += 1;
        }
        let alpha = [b"ca".as_slice(), b"CA"].iter().any(|k| d.get(k).and_then(Object::as_float).is_ok_and(|v| v < 1.0));
        let mask = d.get(b"SMask").is_ok_and(|m| m.as_name().map_or(true, |n| n != b"None"));
        let group = d.get(b"S").and_then(Object::as_name).is_ok_and(|n| n == b"Transparency");
        if alpha || mask || group {
            transparency += 1;
        }
    });
    add("javascript", scripts);
    add("abrirPrograma", programs);
    if standard == Standard::Pdfa {
        add("semXmp", u32::from(!catalog.is_some_and(|c| c.has(b"Metadata"))));
    }

    if x {
        add("anexo", attachments);
        let info = doc.trailer.get(b"Info").ok().and_then(|i| resolve(doc, i).as_dict().ok());
        let has = |key: &[u8]| info.is_some_and(|i| i.has(key));
        add("semVersaoPdfx", u32::from(!has(b"GTS_PDFXVersion") && !catalog.is_some_and(|c| c.has(b"Metadata"))));
        add("semTitulo", u32::from(!has(b"Title")));
        let trapped = info.and_then(|i| i.get(b"Trapped").ok()).and_then(|t| t.as_name().ok());
        add("semTrapped", u32::from(!matches!(trapped, Some(b"True" | b"False"))));
        let limit = if x1a { "1.4" } else { "1.6" };
        add("versaoNova", u32::from(doc.version.as_str() > limit));

        let (mut no_trim, mut both, mut annotations, mut content_rgb) = (0, 0, 0, 0);
        for page in doc.get_pages().into_values() {
            let Ok(dict) = doc.get_dictionary(page) else { continue };
            match (dict.has(b"TrimBox"), dict.has(b"ArtBox")) {
                (false, false) => no_trim += 1,
                (true, true) => both += 1,
                _ => {}
            }
            if let Some(list) = dict.get(b"Annots").ok().and_then(|a| resolve(doc, a).as_array().ok()) {
                annotations += list
                    .iter()
                    .filter_map(|a| resolve(doc, a).as_dict().ok())
                    .filter(|a| {
                        !matches!(a.get(b"Subtype").and_then(Object::as_name), Ok(b"PrinterMark" | b"TrapNet"))
                    })
                    .count() as u32;
            }
            if x1a {
                let ops = Content::decode(&doc.get_page_content(page)).ok();
                if ops.is_some_and(|c| {
                    c.operations.iter().any(|op| {
                        matches!(op.operator.as_str(), "rg" | "RG")
                            || (matches!(op.operator.as_str(), "cs" | "CS")
                                && op.operands.first().is_some_and(|o| uses_rgb(doc, o)))
                    })
                }) {
                    content_rgb += 1;
                }
            }
        }
        add("semAreaDeCorte", no_trim);
        add("caixasConflitantes", both);
        add("anotacoes", annotations);
        if x1a {
            add("corRgb", rgb + content_rgb);
            add("transparencia", transparency);
        }
    }
    problems
}
