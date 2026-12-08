// SPDX-License-Identifier: GPL-3.0-or-later
//! Formulários AcroForm: listar, preencher, criar, excluir, calcular e
//! exportar os dados.
//!
//! Os cálculos são gravados no JavaScript padrão do PDF (`AFSimple_Calculate`),
//! que outros leitores executam. Aqui só essa forma é interpretada: nenhum
//! JavaScript do documento é executado.

use std::collections::HashMap;

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};

use crate::edit::visible_box;
use crate::error::PdfError;
use crate::fdf::{self, FormData, decode, field_type, form_fields, pdf_string};
use crate::types::Rect;

const READ_ONLY: i64 = 1;
const REQUIRED: i64 = 1 << 1;
const MULTILINE: i64 = 1 << 12;
const RADIO: i64 = 1 << 15;
const PUSH_BUTTON: i64 = 1 << 16;
const COMBO: i64 = 1 << 17;

#[derive(Debug, Clone, Copy, serde::Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum FieldKind {
    Text,
    Checkbox,
    Radio,
    Choice,
    Signature,
}

/// Um controle na tela. Botões de opção têm um por alternativa, com o mesmo nome.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldInfo {
    pub name: String,
    pub kind: FieldKind,
    pub page: u32,
    pub rect: Rect,
    pub value: String,
    /// Valor que este controle assume quando marcado.
    pub on_value: String,
    pub options: Vec<String>,
    pub required: bool,
    pub read_only: bool,
    pub multiline: bool,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct Calculation {
    /// "SUM", "PRD", "AVG", "MIN" ou "MAX".
    pub op: String,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewField {
    pub page: u32,
    pub rect: Rect,
    pub kind: FieldKind,
    pub name: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub multiline: bool,
    /// Valor inicial; em botões de opção, o valor desta alternativa.
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub calculation: Option<Calculation>,
}

fn failed(e: impl std::fmt::Display) -> PdfError {
    PdfError::Other(format!("formulário: {e}"))
}

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Object> {
    doc.dereference(o).ok().map(|(_, o)| o)
}

/// Atributo do campo, herdado dos pais.
fn attribute<'a>(doc: &'a Document, mut id: ObjectId, key: &[u8]) -> Option<&'a Object> {
    for _ in 0..32 {
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(v) = dict.get(key) {
            return resolve(doc, v);
        }
        id = dict.get(b"Parent").and_then(Object::as_reference).ok()?;
    }
    None
}

fn string_of(o: &Object) -> Option<String> {
    match o {
        Object::String(b, _) => Some(decode(b)),
        Object::Name(n) => Some(String::from_utf8_lossy(n).into_owned()),
        Object::Array(a) => a.first().and_then(string_of),
        _ => None,
    }
}

fn kind_of(doc: &Document, id: ObjectId) -> Option<FieldKind> {
    let flags = attribute(doc, id, b"Ff").and_then(|f| f.as_i64().ok()).unwrap_or(0);
    match field_type(doc, id).as_slice() {
        b"Tx" => Some(FieldKind::Text),
        b"Ch" => Some(FieldKind::Choice),
        b"Sig" => Some(FieldKind::Signature),
        b"Btn" if flags & PUSH_BUTTON != 0 => None,
        b"Btn" if flags & RADIO != 0 => Some(FieldKind::Radio),
        b"Btn" => Some(FieldKind::Checkbox),
        _ => None,
    }
}

fn on_state(doc: &Document, widget: ObjectId) -> Option<String> {
    let ap = resolve(doc, doc.get_dictionary(widget).ok()?.get(b"AP").ok()?)?.as_dict().ok()?;
    let normal = resolve(doc, ap.get(b"N").ok()?)?.as_dict().ok()?;
    normal.iter().find(|(k, _)| k.as_slice() != b"Off").map(|(k, _)| String::from_utf8_lossy(k).into_owned())
}

pub fn list(doc: &Document) -> Vec<FieldInfo> {
    // Página de cada anotação.
    let mut pages = HashMap::new();
    for (number, page) in doc.get_pages() {
        let annots = doc
            .get_dictionary(page)
            .ok()
            .and_then(|d| d.get(b"Annots").ok())
            .and_then(|a| resolve(doc, a))
            .and_then(|a| a.as_array().ok());
        for annot in annots.into_iter().flatten() {
            if let Ok(id) = annot.as_reference() {
                pages.insert(id, (number - 1, page));
            }
        }
    }

    let mut out = Vec::new();
    for (name, id, widgets) in form_fields(doc) {
        let Some(kind) = kind_of(doc, id) else { continue };
        let flags = attribute(doc, id, b"Ff").and_then(|f| f.as_i64().ok()).unwrap_or(0);
        let value = attribute(doc, id, b"V").and_then(string_of).unwrap_or_default();
        let options: Vec<String> = attribute(doc, id, b"Opt")
            .and_then(|o| o.as_array().ok())
            .map(|a| a.iter().filter_map(|o| string_of(resolve(doc, o)?)).collect())
            .unwrap_or_default();
        for widget in widgets {
            let Some(&(page, page_id)) = pages.get(&widget) else { continue };
            let Some(r) = doc
                .get_dictionary(widget)
                .ok()
                .and_then(|d| d.get(b"Rect").ok())
                .and_then(|r| resolve(doc, r))
                .and_then(|r| r.as_array().ok())
            else {
                continue;
            };
            let v: Vec<f32> = r.iter().filter_map(|o| resolve(doc, o)?.as_float().ok()).collect();
            let [a, b, c, d] = v[..] else { continue };
            let [left, _, _, top] = visible_box(doc, page_id);
            out.push(FieldInfo {
                name: name.clone(),
                kind,
                page,
                rect: [a.min(c) - left, top - b.max(d), (c - a).abs(), (d - b).abs()],
                value: value.clone(),
                on_value: on_state(doc, widget).unwrap_or_else(|| "Yes".into()),
                options: options.clone(),
                required: flags & REQUIRED != 0,
                read_only: flags & READ_ONLY != 0,
                multiline: flags & MULTILINE != 0,
            });
        }
    }
    out.sort_by(|a, b| (a.page, a.rect[1] as i32, a.rect[0] as i32).cmp(&(b.page, b.rect[1] as i32, b.rect[0] as i32)));
    out
}

/// Preenche os campos e refaz os cálculos.
pub fn fill(doc: &mut Document, values: &[(String, String)]) -> Result<(), PdfError> {
    let data = FormData {
        fields: values.iter().map(|(n, v)| (n.clone(), vec![v.clone()])).collect(),
        ..FormData::default()
    };
    if fdf::apply(doc, &data)? > 0 {
        return Err(failed("campo inexistente"));
    }
    calculate(doc)
}

/// Lê número no formato brasileiro ("1.234,56") ou internacional.
fn parse_number(text: &str) -> Option<f64> {
    let t: String = text.chars().filter(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | '-')).collect();
    let t = if t.contains(',') { t.replace('.', "").replace(',', ".") } else { t };
    t.parse().ok().filter(|v: &f64| v.is_finite())
}

fn format_number(v: f64) -> String {
    let rounded = (v * 100.0).round() / 100.0;
    if rounded.fract() == 0.0 { format!("{rounded:.0}") } else { format!("{rounded:.2}").replace('.', ",") }
}

/// Operação e campos de um `AFSimple_Calculate("SUM", new Array("a", "b"));`.
fn parse_script(script: &str) -> Option<Calculation> {
    let rest = script.trim().strip_prefix("AFSimple_Calculate")?;
    // As partes ímpares são o que está entre aspas.
    let mut quoted = rest.split('"').skip(1).step_by(2).map(str::to_string);
    let op = quoted.next()?;
    let fields: Vec<String> = quoted.collect();
    (!fields.is_empty()).then_some(Calculation { op, fields })
}

fn script_of(doc: &Document, field: ObjectId) -> Option<String> {
    let aa = attribute(doc, field, b"AA")?.as_dict().ok()?;
    let c = resolve(doc, aa.get(b"C").ok()?)?.as_dict().ok()?;
    match resolve(doc, c.get(b"JS").ok()?)? {
        Object::String(b, _) => Some(decode(b)),
        Object::Stream(s) => s.decompressed_content().ok().map(|b| decode(&b)),
        _ => None,
    }
}

fn calculate(doc: &mut Document) -> Result<(), PdfError> {
    let fields = form_fields(doc);
    let calculated: Vec<(String, Calculation)> = fields
        .iter()
        .filter_map(|(name, id, _)| Some((name.clone(), parse_script(&script_of(doc, *id)?)?)))
        .collect();
    // Duas passadas resolvem cálculos que dependem de outros cálculos.
    for _ in 0..2 {
        for (name, calc) in &calculated {
            let numbers: Vec<f64> = fields
                .iter()
                .filter(|(n, _, _)| calc.fields.contains(n))
                .map(|(_, id, _)| attribute(doc, *id, b"V").and_then(string_of).and_then(|v| parse_number(&v)).unwrap_or(0.0))
                .collect();
            if numbers.is_empty() {
                continue;
            }
            let result = match calc.op.as_str() {
                "SUM" => numbers.iter().sum(),
                "PRD" => numbers.iter().product(),
                "AVG" => numbers.iter().sum::<f64>() / numbers.len() as f64,
                "MIN" => numbers.iter().copied().fold(f64::INFINITY, f64::min),
                "MAX" => numbers.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                _ => continue,
            };
            let data = FormData { fields: vec![(name.clone(), vec![format_number(result)])], ..FormData::default() };
            fdf::apply(doc, &data)?;
        }
    }
    Ok(())
}

/// Dicionário `AcroForm`, criado se não existir, sempre como objeto próprio.
fn acroform(doc: &mut Document) -> Result<ObjectId, PdfError> {
    let root = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(failed)?;
    let current = doc.get_dictionary(root).map_err(failed)?.get(b"AcroForm").ok().cloned();
    let id = match current {
        Some(Object::Reference(id)) => id,
        other => {
            let dict = other.and_then(|o| o.as_dict().ok().cloned()).unwrap_or_default();
            let id = doc.add_object(dict);
            doc.get_dictionary_mut(root).map_err(failed)?.set("AcroForm", id);
            id
        }
    };
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding",
    });
    let mut form = doc.get_dictionary(id).map_err(failed)?.clone();
    let owned = |doc: &Document, dict: &Dictionary, key: &[u8]| {
        dict.get(key).ok().and_then(|o| resolve(doc, o)?.as_dict().ok().cloned()).unwrap_or_default()
    };
    let mut resources = owned(doc, &form, b"DR");
    let mut fonts = owned(doc, &resources, b"Font");
    if !fonts.has(b"Helv") {
        fonts.set("Helv", font);
    }
    resources.set("Font", fonts);
    form.set("DR", resources);
    if !form.has(b"Fields") {
        form.set("Fields", Vec::<Object>::new());
    }
    form.set("NeedAppearances", true);
    doc.objects.insert(id, Object::Dictionary(form));
    Ok(id)
}

/// Acrescenta uma referência à lista `key` do dicionário `id`.
fn push(doc: &mut Document, id: ObjectId, key: &str, item: ObjectId) -> Result<(), PdfError> {
    let mut list = doc
        .get_dictionary(id)
        .map_err(failed)?
        .get(key.as_bytes())
        .ok()
        .and_then(|a| resolve(doc, a))
        .and_then(|a| a.as_array().ok())
        .cloned()
        .unwrap_or_default();
    list.push(item.into());
    doc.get_dictionary_mut(id).map_err(failed)?.set(key, list);
    Ok(())
}

/// Desenho de caixa de seleção ou botão de opção, marcado ou não.
fn button_look(doc: &mut Document, w: f32, h: f32, radio: bool, on: bool) -> ObjectId {
    let circle = |r: f32| {
        let (cx, cy, k) = (w / 2.0, h / 2.0, r * 0.5523);
        format!(
            "{} {cy} m {} {} {} {} {cx} {} c {} {} {} {} {} {cy} c {} {} {} {} {cx} {} c {} {} {} {} {} {cy} c ",
            cx + r, cx + r, cy + k, cx + k, cy + r, cy + r, cx - k, cy + r, cx - r, cy + k, cx - r,
            cx - r, cy - k, cx - k, cy - r, cy - r, cx + k, cy - r, cx + r, cy - k, cx + r,
        )
    };
    let side = w.min(h);
    let mut ops = String::from("q 1 w 0 G 0 g ");
    if radio {
        ops += &format!("{}S ", circle(side / 2.0 - 1.0));
        if on {
            ops += &format!("{}f ", circle(side / 4.0));
        }
    } else {
        ops += &format!("0.5 0.5 {} {} re S ", w - 1.0, h - 1.0);
        if on {
            ops += &format!("2 w {} {} m {} {} l {} {} l S ", w * 0.2, h * 0.5, w * 0.42, h * 0.25, w * 0.8, h * 0.75);
        }
    }
    ops += "Q";
    let dict = dictionary! {
        "Type" => "XObject", "Subtype" => "Form",
        "BBox" => vec![0.into(), 0.into(), Object::Real(w.into()), Object::Real(h.into())],
        "Resources" => Dictionary::new(),
    };
    doc.add_object(Stream::new(dict, ops.into_bytes()))
}

pub fn create(doc: &mut Document, new: &NewField) -> Result<(), PdfError> {
    let name = new.name.trim();
    if name.is_empty() || name.contains('.') {
        return Err(PdfError::FieldName);
    }
    let [x, y, w, h] = new.rect;
    if !new.rect.iter().all(|v| v.is_finite()) || w < 6.0 || h < 6.0 {
        return Err(failed("área inválida"));
    }
    let page = *doc.get_pages().get(&(new.page + 1)).ok_or(PdfError::PageOutOfRange)?;
    let [left, _, _, top] = visible_box(doc, page);
    let rect: Vec<Object> = [left + x, top - y - h, left + x + w, top - y].map(|v| Object::Real(v.into())).to_vec();

    let existing = form_fields(doc).into_iter().find(|(n, _, _)| n == name);
    let form = acroform(doc)?;
    let radio = new.kind == FieldKind::Radio;
    let mut widget = dictionary! {
        "Type" => "Annot", "Subtype" => "Widget", "F" => 4, "P" => page, "Rect" => rect,
        "MK" => dictionary! { "BC" => vec![0.5.into(), 0.5.into(), 0.5.into()] },
    };
    if matches!(new.kind, FieldKind::Checkbox | FieldKind::Radio) {
        let state = if radio && !new.value.trim().is_empty() { new.value.trim() } else { "Yes" };
        let on = button_look(doc, w, h, radio, true);
        let off = button_look(doc, w, h, radio, false);
        let mut normal = Dictionary::new();
        normal.set(state.as_bytes().to_vec(), on);
        normal.set("Off", off);
        widget.set("AP", dictionary! { "N" => normal });
        widget.set("AS", Object::Name(b"Off".to_vec()));
    }

    // Uma nova alternativa de um grupo de opções entra no campo existente.
    if let Some((_, parent, widgets)) = existing {
        if !radio || kind_of(doc, parent) != Some(FieldKind::Radio) {
            return Err(PdfError::FieldName);
        }
        if widgets == [parent] {
            return Err(failed("o grupo existente não aceita novas alternativas"));
        }
        widget.set("Parent", parent);
        let id = doc.add_object(widget);
        push(doc, parent, "Kids", id)?;
        return push(doc, page, "Annots", id);
    }

    let mut flags = if new.required { REQUIRED } else { 0 };
    let mut field = dictionary! { "T" => pdf_string(name) };
    match new.kind {
        FieldKind::Text => {
            field.set("FT", "Tx");
            if new.multiline {
                flags |= MULTILINE;
            }
        }
        FieldKind::Choice => {
            field.set("FT", "Ch");
            flags |= COMBO;
            field.set("Opt", new.options.iter().map(|o| pdf_string(o)).collect::<Vec<_>>());
        }
        FieldKind::Checkbox => field.set("FT", "Btn"),
        FieldKind::Radio => {
            field.set("FT", "Btn");
            flags |= RADIO;
        }
        FieldKind::Signature => field.set("FT", "Sig"),
    }
    field.set("Ff", flags);
    if matches!(new.kind, FieldKind::Text | FieldKind::Choice) {
        field.set("DA", Object::String(b"/Helv 11 Tf 0 g".to_vec(), StringFormat::Literal));
        if !new.value.is_empty() {
            field.set("V", pdf_string(&new.value));
            field.set("DV", pdf_string(&new.value));
        }
    }
    if let Some(calc) = new.calculation.as_ref().filter(|c| !c.fields.is_empty()) {
        if !["SUM", "PRD", "AVG", "MIN", "MAX"].contains(&calc.op.as_str())
            || calc.fields.iter().any(|f| f.contains(['"', '\\']))
        {
            return Err(failed("cálculo inválido"));
        }
        let names: Vec<String> = calc.fields.iter().map(|f| format!("\"{f}\"")).collect();
        let script = format!("AFSimple_Calculate(\"{}\", new Array({}));", calc.op, names.join(", "));
        field.set("AA", dictionary! { "C" => dictionary! { "S" => "JavaScript", "JS" => pdf_string(&script) } });
    }

    let field_id = if radio {
        let parent = doc.add_object(field);
        widget.set("Parent", parent);
        let id = doc.add_object(widget);
        push(doc, parent, "Kids", id)?;
        push(doc, page, "Annots", id)?;
        parent
    } else {
        for (key, value) in widget.iter() {
            field.set(key.clone(), value.clone());
        }
        let id = doc.add_object(field);
        push(doc, page, "Annots", id)?;
        id
    };
    push(doc, form, "Fields", field_id)?;
    if new.calculation.is_some() {
        push(doc, form, "CO", field_id)?;
        calculate(doc)?;
    }
    Ok(())
}

pub fn delete(doc: &mut Document, name: &str) -> Result<(), PdfError> {
    let (_, field, widgets) = form_fields(doc)
        .into_iter()
        .find(|(n, _, _)| n == name)
        .ok_or_else(|| failed("campo inexistente"))?;
    // Referências em páginas, listas de campos e ordem de cálculo.
    for id in widgets.into_iter().chain([field]) {
        doc.objects.insert(id, Object::Null);
        for object in doc.objects.values_mut() {
            remove_reference(object, id);
        }
    }
    doc.prune_objects();
    Ok(())
}

fn remove_reference(object: &mut Object, target: ObjectId) {
    match object {
        Object::Array(a) => {
            a.retain(|o| o.as_reference().ok() != Some(target));
            a.iter_mut().for_each(|o| remove_reference(o, target));
        }
        Object::Dictionary(d) => d.iter_mut().for_each(|(_, o)| remove_reference(o, target)),
        _ => {}
    }
}

fn escape(text: &str) -> String {
    text.chars()
        .filter(|&c| c >= ' ' || matches!(c, '\n' | '\r' | '\t'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Dados do formulário em XFDF.
pub fn export_xfdf(doc: &Document, pdf_name: &str) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xfdf xmlns=\"http://ns.adobe.com/xfdf/\" xml:space=\"preserve\">\n<fields>\n",
    );
    let mut seen = std::collections::HashSet::new();
    for field in list(doc) {
        if field.kind != FieldKind::Signature && seen.insert(field.name.clone()) {
            out += &format!(
                "<field name=\"{}\"><value>{}</value></field>\n",
                escape(&field.name),
                escape(&field.value)
            );
        }
    }
    out + &format!("</fields>\n<f href=\"{}\"/>\n</xfdf>\n", escape(pdf_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_numeros_e_scripts() {
        assert_eq!(parse_number("R$ 1.234,50"), Some(1234.5));
        assert_eq!(format_number(1234.5), "1234,50");
        let c = parse_script("AFSimple_Calculate(\"SUM\", new Array(\"a\", \"b\"));").unwrap();
        assert_eq!((c.op.as_str(), c.fields.len()), ("SUM", 2));
        assert!(parse_script("app.alert(1)").is_none());
    }
}
