// SPDX-License-Identifier: GPL-3.0-or-later
//! Dados de formulário e comentários em arquivos FDF e XFDF.
//!
//! Os dois formatos viram a mesma estrutura ([`FormData`]), aplicada em memória
//! sobre o PDF de referência; nenhum arquivo é alterado. O conteúdo é tratado
//! como não confiável: só as chaves de anotação conhecidas são copiadas (sem
//! ações nem referências) e o PDF indicado não pode estar na rede.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use lopdf::{Dictionary, Document, Object, ObjectId, StringFormat, dictionary};

use crate::error::PdfError;

const MAX_FILE: u64 = 64 * 1024 * 1024;
const MAX_DEPTH: usize = 32;

/// Chaves copiadas das anotações. Nenhuma delas pode disparar ações.
const ANNOT_KEYS: [&[u8]; 17] = [
    b"Subtype", b"Rect", b"Contents", b"T", b"Subj", b"C", b"IC", b"CA", b"M", b"QuadPoints",
    b"InkList", b"L", b"Vertices", b"Name", b"F", b"DA", b"NM",
];

const ANNOT_KINDS: [&str; 12] = [
    "Text", "FreeText", "Highlight", "Underline", "StrikeOut", "Squiggly", "Square", "Circle",
    "Ink", "Line", "Polygon", "PolyLine",
];

#[derive(Debug, Default)]
pub struct FormData {
    /// Caminho do PDF de referência, como escrito no arquivo.
    pub pdf: Option<String>,
    /// Nome completo do campo e valores (mais de um em listas múltiplas).
    pub fields: Vec<(String, Vec<String>)>,
    /// Página (base 0) e dicionário da anotação.
    pub annots: Vec<(u32, Dictionary)>,
    /// Itens que não puderam ser interpretados.
    pub ignored: u32,
}

fn invalid() -> PdfError {
    PdfError::Open("arquivo FDF/XFDF inválido".into())
}

/// Texto PDF: UTF-16BE com marca, UTF-8 com marca ou, no restante, Latin-1.
pub(crate) fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    } else if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(rest).into_owned()
    } else {
        bytes.iter().map(|&b| b as char).collect()
    }
}

pub(crate) fn pdf_string(text: &str) -> Object {
    let bytes = if text.is_ascii() {
        text.as_bytes().to_vec()
    } else {
        [0xFEFF].into_iter().chain(text.encode_utf16()).flat_map(u16::to_be_bytes).collect()
    };
    Object::String(bytes, StringFormat::Literal)
}

pub fn read(path: &Path) -> Result<FormData, PdfError> {
    let size = std::fs::metadata(path).map_err(|_| PdfError::FileNotFound)?.len();
    if size > MAX_FILE {
        return Err(invalid());
    }
    let bytes = std::fs::read(path).map_err(|_| PdfError::FileNotFound)?;
    parse(&bytes)
}

pub fn parse(bytes: &[u8]) -> Result<FormData, PdfError> {
    if bytes.starts_with(b"%FDF") { parse_fdf(bytes) } else { parse_xfdf(bytes) }
}

/// Resolve o PDF indicado em relação à pasta do arquivo de dados. Endereços de
/// rede são recusados: abrir um FDF não pode provocar acesso externo.
pub fn referenced_pdf(data_file: &Path, reference: &str) -> Option<PathBuf> {
    let reference = reference.trim().replace('\\', "/");
    let lower = reference.to_ascii_lowercase();
    if reference.starts_with("//") || lower.contains("://") || !lower.ends_with(".pdf") {
        return None;
    }
    let absolute = PathBuf::from(&reference);
    if absolute.is_absolute() && absolute.is_file() {
        return Some(absolute);
    }
    // Caminho relativo, ou de outro computador: procura ao lado do arquivo.
    let folder = data_file.parent()?;
    [folder.join(&reference), folder.join(Path::new(&reference).file_name()?)]
        .into_iter()
        .find(|p| p.is_file())
}

// ---- FDF ------------------------------------------------------------------

/// Leitor da sintaxe de objetos PDF (o FDF não tem tabela de referências).
struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

fn is_space(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_delimiter(b: u8) -> bool {
    is_space(b) || b"()<>[]{}/%".contains(&b)
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    fn skip(&mut self) {
        while let Some(b) = self.peek() {
            if b == b'%' {
                while !matches!(self.peek(), None | Some(b'\n' | b'\r')) {
                    self.pos += 1;
                }
            } else if is_space(b) {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn word(&mut self) -> &[u8] {
        let start = self.pos;
        while self.peek().is_some_and(|b| !is_delimiter(b)) {
            self.pos += 1;
        }
        &self.data[start..self.pos]
    }

    fn object(&mut self, depth: usize) -> Option<Object> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.skip();
        match self.peek()? {
            b'/' => {
                self.pos += 1;
                let raw = self.word();
                let mut name = Vec::with_capacity(raw.len());
                let mut i = 0;
                while i < raw.len() {
                    let hex = (raw[i] == b'#')
                        .then(|| raw.get(i + 1..i + 3))
                        .flatten()
                        .and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
                    name.push(hex.unwrap_or(raw[i]));
                    i += if hex.is_some() { 3 } else { 1 };
                }
                Some(Object::Name(name))
            }
            b'(' => self.literal(),
            b'<' if self.data.get(self.pos + 1) == Some(&b'<') => {
                self.pos += 2;
                let mut dict = Dictionary::new();
                loop {
                    self.skip();
                    if self.data[self.pos..].starts_with(b">>") {
                        self.pos += 2;
                        return Some(Object::Dictionary(dict));
                    }
                    let Object::Name(key) = self.object(depth + 1)? else { return None };
                    let value = self.object(depth + 1)?;
                    dict.set(key, value);
                }
            }
            b'<' => {
                self.pos += 1;
                let mut digits = Vec::new();
                loop {
                    let b = self.peek()?;
                    self.pos += 1;
                    if b == b'>' {
                        break;
                    }
                    if let Some(d) = (b as char).to_digit(16) {
                        digits.push(d as u8);
                    }
                }
                let bytes = digits.chunks(2).map(|c| c[0] << 4 | c.get(1).unwrap_or(&0)).collect();
                Some(Object::String(bytes, StringFormat::Hexadecimal))
            }
            b'[' => {
                self.pos += 1;
                let mut items = Vec::new();
                loop {
                    self.skip();
                    if self.peek()? == b']' {
                        self.pos += 1;
                        return Some(Object::Array(items));
                    }
                    items.push(self.object(depth + 1)?);
                }
            }
            _ => self.scalar(),
        }
    }

    fn scalar(&mut self) -> Option<Object> {
        let word = std::str::from_utf8(self.word()).ok()?.to_string();
        match word.as_str() {
            "true" => Some(Object::Boolean(true)),
            "false" => Some(Object::Boolean(false)),
            "null" => Some(Object::Null),
            _ => {
                if let Ok(n) = word.parse::<i64>() {
                    // Pode ser uma referência: "12 0 R".
                    let after = self.pos;
                    self.skip();
                    if let Ok(generation) = std::str::from_utf8(self.word()).unwrap_or("").parse::<u16>() {
                        self.skip();
                        if self.word() == b"R" {
                            return Some(Object::Reference((u32::try_from(n).ok()?, generation)));
                        }
                    }
                    self.pos = after;
                    Some(Object::Integer(n))
                } else {
                    word.parse::<f64>().ok().map(Object::Real)
                }
            }
        }
    }

    fn literal(&mut self) -> Option<Object> {
        self.pos += 1;
        let mut out = Vec::new();
        let mut open = 1;
        loop {
            let b = self.peek()?;
            self.pos += 1;
            match b {
                b'(' => open += 1,
                b')' => {
                    open -= 1;
                    if open == 0 {
                        return Some(Object::String(out, StringFormat::Literal));
                    }
                }
                b'\\' => {
                    let e = self.peek()?;
                    self.pos += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'0'..=b'7' => {
                            let mut n = u32::from(e - b'0');
                            for _ in 0..2 {
                                let Some(d @ b'0'..=b'7') = self.peek() else { break };
                                n = n * 8 + u32::from(d - b'0');
                                self.pos += 1;
                            }
                            out.push(n as u8);
                        }
                        b'\r' => {
                            if self.peek() == Some(b'\n') {
                                self.pos += 1;
                            }
                        }
                        b'\n' => {}
                        other => out.push(other),
                    }
                    continue;
                }
                _ => {}
            }
            out.push(b);
        }
    }
}

/// Todos os objetos `N G obj` do arquivo.
fn fdf_objects(data: &[u8]) -> std::collections::HashMap<ObjectId, Object> {
    let mut objects = std::collections::HashMap::new();
    let mut r = Reader { data, pos: 0 };
    let mut numbers: Vec<u32> = Vec::new();
    while r.pos < data.len() {
        r.skip();
        let start = r.pos;
        let word = r.word();
        if word == b"obj" && numbers.len() >= 2 {
            let id = (numbers[numbers.len() - 2], numbers[numbers.len() - 1] as u16);
            if let Some(object) = r.object(0) {
                objects.insert(id, object);
            }
            numbers.clear();
        } else if let Some(n) = std::str::from_utf8(word).ok().and_then(|w| w.parse().ok()) {
            numbers.push(n);
        } else {
            numbers.clear();
        }
        if r.pos == start {
            r.pos += 1;
        }
    }
    objects
}

fn parse_fdf(data: &[u8]) -> Result<FormData, PdfError> {
    let objects = fdf_objects(data);
    let get = |o: &Object| -> Object {
        match o {
            Object::Reference(id) => objects.get(id).cloned().unwrap_or(Object::Null),
            other => other.clone(),
        }
    };
    let fdf = objects
        .values()
        .filter_map(|o| o.as_dict().ok())
        .find_map(|d| d.get(b"FDF").ok())
        .map(get)
        .ok_or_else(invalid)?;
    let fdf = fdf.as_dict().map_err(|_| invalid())?;
    let mut out = FormData::default();

    if let Ok(f) = fdf.get(b"F").map(get) {
        let name = match &f {
            Object::Dictionary(d) => d.get(b"UF").or_else(|_| d.get(b"F")).map(get).ok(),
            other => Some(other.clone()),
        };
        out.pdf = name.and_then(|n| n.as_str().ok().map(decode));
    }

    // Campos formam uma árvore: o nome completo junta os nomes com pontos.
    let mut pending: Vec<(String, Object, usize)> = Vec::new();
    if let Ok(Object::Array(fields)) = fdf.get(b"Fields").map(get) {
        pending.extend(fields.into_iter().rev().map(|f| (String::new(), f, 0)));
    }
    let mut visited = 0;
    while let Some((prefix, node, depth)) = pending.pop() {
        visited += 1;
        if visited > 100_000 {
            return Err(invalid());
        }
        let Ok(node) = get(&node).as_dict().cloned() else { continue };
        let part = node.get(b"T").map(get).ok().and_then(|t| t.as_str().ok().map(decode));
        let name = match part {
            Some(p) if prefix.is_empty() => p,
            Some(p) => format!("{prefix}.{p}"),
            None => prefix,
        };
        if let Ok(Object::Array(kids)) = node.get(b"Kids").map(get) {
            if depth < MAX_DEPTH {
                pending.extend(kids.into_iter().rev().map(|k| (name.clone(), k, depth + 1)));
            }
        } else if let Ok(value) = node.get(b"V").map(get) {
            let text = |o: &Object| match o {
                Object::String(s, _) => Some(decode(s)),
                Object::Name(n) => Some(String::from_utf8_lossy(n).into_owned()),
                _ => None,
            };
            let values: Option<Vec<String>> = match &value {
                Object::Array(items) => items.iter().map(|i| text(&get(i))).collect(),
                other => text(other).map(|v| vec![v]),
            };
            match values {
                Some(v) => out.fields.push((name, v)),
                None => out.ignored += 1,
            }
        }
    }

    if let Ok(Object::Array(annots)) = fdf.get(b"Annots").map(get) {
        for annot in annots.iter().map(get) {
            let Ok(source) = annot.as_dict() else { continue };
            let page = source.get(b"Page").map(get).ok().and_then(|p| p.as_i64().ok());
            let mut dict = Dictionary::new();
            for key in ANNOT_KEYS {
                if let Ok(value) = source.get(key) {
                    let value = get(value);
                    if is_plain(&value, 0) {
                        dict.set(key.to_vec(), value);
                    }
                }
            }
            match page.and_then(|p| u32::try_from(p).ok()) {
                Some(page) if known_kind(&dict) => out.annots.push((page, dict)),
                _ => out.ignored += 1,
            }
        }
    }
    Ok(out)
}

/// Valor simples: sem referências nem dicionários.
fn is_plain(o: &Object, depth: usize) -> bool {
    match o {
        Object::Reference(_) | Object::Dictionary(_) | Object::Stream(_) => false,
        Object::Array(items) => depth < 4 && items.iter().all(|i| is_plain(i, depth + 1)),
        _ => true,
    }
}

fn known_kind(dict: &Dictionary) -> bool {
    dict.has(b"Rect")
        && dict
            .get(b"Subtype")
            .and_then(Object::as_name)
            .is_ok_and(|n| ANNOT_KINDS.iter().any(|k| k.as_bytes() == n))
}

// ---- XFDF -----------------------------------------------------------------

fn parse_xfdf(data: &[u8]) -> Result<FormData, PdfError> {
    let text = std::str::from_utf8(data).map_err(|_| invalid())?;
    // O roxmltree recusa DTDs, o que evita expansão de entidades.
    let xml = roxmltree::Document::parse(text.trim_start_matches('\u{feff}')).map_err(|_| invalid())?;
    let root = xml.root_element();
    if root.tag_name().name() != "xfdf" {
        return Err(invalid());
    }
    let mut out = FormData::default();
    for section in root.children().filter(roxmltree::Node::is_element) {
        match section.tag_name().name() {
            "f" => out.pdf = section.attribute("href").map(str::to_string),
            "fields" => xfdf_fields(section, "", 0, &mut out),
            "annots" => {
                for node in section.children().filter(roxmltree::Node::is_element) {
                    match xfdf_annot(node) {
                        Some(annot) => out.annots.push(annot),
                        None => out.ignored += 1,
                    }
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

fn xfdf_fields(parent: roxmltree::Node, prefix: &str, depth: usize, out: &mut FormData) {
    for field in parent.children().filter(|n| n.tag_name().name() == "field") {
        let Some(part) = field.attribute("name") else { continue };
        let name = if prefix.is_empty() { part.to_string() } else { format!("{prefix}.{part}") };
        let values: Vec<String> = field
            .children()
            .filter(|n| n.tag_name().name() == "value")
            .map(|n| n.text().unwrap_or("").to_string())
            .collect();
        if !values.is_empty() {
            out.fields.push((name, values));
        } else if depth < MAX_DEPTH {
            xfdf_fields(field, &name, depth + 1, out);
        }
    }
}

fn numbers(text: &str) -> Option<Vec<Object>> {
    text.split([',', ';'])
        .map(|n| n.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(Object::Real))
        .collect()
}

fn color(text: &str) -> Option<Object> {
    let hex = text.strip_prefix('#').filter(|h| h.len() == 6)?;
    let value = u32::from_str_radix(hex, 16).ok()?;
    Some(Object::Array(
        [16, 8, 0].map(|s| Object::Real(((value >> s) & 255) as f64 / 255.0)).into(),
    ))
}

fn xfdf_annot(node: roxmltree::Node) -> Option<(u32, Dictionary)> {
    let tag = node.tag_name().name();
    let kind = ANNOT_KINDS.iter().find(|k| k.eq_ignore_ascii_case(tag))?;
    let page: u32 = node.attribute("page")?.parse().ok()?;
    let mut dict = dictionary! { "Subtype" => *kind, "Rect" => numbers(node.attribute("rect")?)? };

    for (attribute, key) in [("title", "T"), ("subject", "Subj"), ("date", "M"), ("name", "NM")] {
        if let Some(v) = node.attribute(attribute) {
            dict.set(key, pdf_string(v));
        }
    }
    for (attribute, key) in [("color", "C"), ("interior-color", "IC")] {
        if let Some(c) = node.attribute(attribute).and_then(color) {
            dict.set(key, c);
        }
    }
    if let Some(o) = node.attribute("opacity").and_then(|v| v.parse::<f64>().ok()) {
        dict.set("CA", Object::Real(o));
    }
    if let Some(q) = node.attribute("coords").and_then(numbers) {
        dict.set("QuadPoints", q);
    }
    if let (Some(a), Some(b)) = (node.attribute("start"), node.attribute("end")) {
        dict.set("L", numbers(&format!("{a},{b}"))?);
    }
    let children = |name: &'static str| node.children().filter(move |n| n.tag_name().name() == name);
    if let Some(contents) = children("contents").next().and_then(|n| n.text()) {
        dict.set("Contents", pdf_string(contents));
    }
    if let Some(vertices) = children("vertices").next().and_then(|n| n.text()).and_then(numbers) {
        dict.set("Vertices", vertices);
    }
    if let Some(list) = children("inklist").next() {
        let strokes: Option<Vec<Object>> = list
            .children()
            .filter(|n| n.tag_name().name() == "gesture")
            .map(|g| g.text().and_then(numbers).map(Object::Array))
            .collect();
        dict.set("InkList", strokes?);
    }
    if *kind == "FreeText" {
        dict.set("DA", pdf_string("0 0 0 rg /Helv 12 Tf"));
    }
    Some((page, dict))
}

// ---- Aplicação sobre o PDF ------------------------------------------------

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Object> {
    doc.dereference(o).ok().map(|(_, o)| o)
}

/// Campos finais do formulário: nome completo, id e ids dos controles na tela.
pub(crate) fn form_fields(doc: &Document) -> Vec<(String, ObjectId, Vec<ObjectId>)> {
    let roots = doc
        .catalog()
        .ok()
        .and_then(|c| c.get(b"AcroForm").ok())
        .and_then(|f| resolve(doc, f))
        .and_then(|f| f.as_dict().ok())
        .and_then(|f| f.get(b"Fields").ok())
        .and_then(|f| resolve(doc, f))
        .and_then(|f| f.as_array().ok());
    let mut pending: Vec<(String, ObjectId)> = roots
        .into_iter()
        .flatten()
        .filter_map(|o| Some((String::new(), o.as_reference().ok()?)))
        .collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    while let Some((prefix, id)) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Ok(dict) = doc.get_dictionary(id) else { continue };
        let part = dict.get(b"T").ok().and_then(|t| t.as_str().ok()).map(decode);
        let name = match part {
            Some(p) if prefix.is_empty() => p,
            Some(p) => format!("{prefix}.{p}"),
            None => prefix,
        };
        let kids: Vec<ObjectId> = dict
            .get(b"Kids")
            .ok()
            .and_then(|k| resolve(doc, k))
            .and_then(|k| k.as_array().ok())
            .map(|k| k.iter().filter_map(|o| o.as_reference().ok()).collect())
            .unwrap_or_default();
        // Filhos com nome próprio são subcampos; sem nome são os controles.
        let subfields = kids.iter().any(|&k| doc.get_dictionary(k).is_ok_and(|d| d.has(b"T")));
        if subfields {
            pending.extend(kids.into_iter().map(|k| (name.clone(), k)));
        } else {
            let widgets = if kids.is_empty() { vec![id] } else { kids };
            out.push((name, id, widgets));
        }
    }
    out
}

/// `/FT` é herdado dos campos pais.
pub(crate) fn field_type(doc: &Document, mut id: ObjectId) -> Vec<u8> {
    for _ in 0..MAX_DEPTH {
        let Ok(dict) = doc.get_dictionary(id) else { break };
        if let Ok(ft) = dict.get(b"FT").and_then(Object::as_name) {
            return ft.to_vec();
        }
        match dict.get(b"Parent").and_then(Object::as_reference) {
            Ok(parent) => id = parent,
            Err(_) => break,
        }
    }
    Vec::new()
}

/// O controle tem um desenho para este estado do botão?
fn has_state(doc: &Document, widget: ObjectId, state: &[u8]) -> bool {
    doc.get_dictionary(widget)
        .ok()
        .and_then(|d| d.get(b"AP").ok())
        .and_then(|ap| resolve(doc, ap))
        .and_then(|ap| ap.as_dict().ok()?.get(b"N").ok())
        .and_then(|n| resolve(doc, n))
        .and_then(|n| n.as_dict().ok())
        .is_some_and(|n| n.has(state))
}

/// Preenche os campos e acrescenta as anotações. Devolve quantos itens ficaram
/// de fora.
pub fn apply(doc: &mut Document, data: &FormData) -> Result<u32, PdfError> {
    let failed = |e: lopdf::Error| PdfError::Open(format!("aplicar dados: {e}"));
    let mut ignored = data.ignored;
    let fields = form_fields(doc);
    let mut regenerate = false;

    for (name, values) in &data.fields {
        let Some((_, id, widgets)) = fields.iter().find(|(n, _, _)| n == name) else {
            ignored += 1;
            continue;
        };
        if field_type(doc, *id) == b"Btn" {
            let state = values.first().map_or("Off", String::as_str).as_bytes().to_vec();
            for &widget in widgets {
                let shown = if has_state(doc, widget, &state) { state.clone() } else { b"Off".to_vec() };
                doc.get_dictionary_mut(widget).map_err(failed)?.set("AS", Object::Name(shown));
            }
            doc.get_dictionary_mut(*id).map_err(failed)?.set("V", Object::Name(state));
        } else {
            let value = match values.as_slice() {
                [one] => pdf_string(one),
                many => Object::Array(many.iter().map(|v| pdf_string(v)).collect()),
            };
            let field = doc.get_dictionary_mut(*id).map_err(failed)?;
            field.set("V", value);
            field.remove(b"I");
            // Sem o desenho antigo, o leitor redesenha com o valor novo.
            for &widget in widgets {
                doc.get_dictionary_mut(widget).map_err(failed)?.remove(b"AP");
            }
            regenerate = true;
        }
    }

    if regenerate {
        let root = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(failed)?;
        let form = doc.get_dictionary(root).and_then(|c| c.get(b"AcroForm")).map_err(failed)?.clone();
        let form = match form {
            Object::Reference(id) => doc.get_dictionary_mut(id).map_err(failed)?,
            _ => doc
                .get_dictionary_mut(root)
                .and_then(|c| c.get_mut(b"AcroForm"))
                .and_then(Object::as_dict_mut)
                .map_err(failed)?,
        };
        form.set("NeedAppearances", true);
    }

    let pages = doc.get_pages();
    for (page, annot) in &data.annots {
        let Some(&page_id) = pages.get(&(page + 1)) else {
            ignored += 1;
            continue;
        };
        let mut annot = annot.clone();
        annot.set("Type", "Annot");
        // Sem a marca "imprimir" a anotação some do papel.
        if !annot.has(b"F") {
            annot.set("F", 4);
        }
        annot.set("P", page_id);
        let annot_id = doc.add_object(annot);
        let existing = doc.get_dictionary(page_id).map_err(failed)?.get(b"Annots").ok().cloned();
        let mut list = existing
            .as_ref()
            .and_then(|a| resolve(doc, a))
            .and_then(|a| a.as_array().ok())
            .cloned()
            .unwrap_or_default();
        list.push(annot_id.into());
        doc.get_dictionary_mut(page_id).map_err(failed)?.set("Annots", list);
    }
    Ok(ignored)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FDF: &[u8] = b"%FDF-1.2\n1 0 obj\n<</FDF<</F(form.pdf)/Fields[<</T(pessoa)/Kids[<</T(nome)/V(Jo\\343o \\(J\\))>>]>><</T(aceito)/V/Sim>>]/Annots[2 0 R]>>>>\nendobj\n2 0 obj\n<</Type/Annot/Subtype/Highlight/Page 0/Rect[1 2 3 4]/A<</S/JavaScript>>>>\nendobj\ntrailer\n<</Root 1 0 R>>\n%%EOF";

    #[test]
    fn le_fdf_sem_copiar_acoes() {
        let d = parse(FDF).unwrap();
        assert_eq!(d.pdf.as_deref(), Some("form.pdf"));
        assert_eq!(d.fields[0], ("pessoa.nome".into(), vec!["João (J)".into()]));
        assert_eq!(d.fields[1], ("aceito".into(), vec!["Sim".into()]));
        assert_eq!(d.annots.len(), 1);
        assert!(!d.annots[0].1.has(b"A"));
    }

    #[test]
    fn le_xfdf() {
        let d = parse(r##"<?xml version="1.0" encoding="UTF-8"?>
<xfdf xmlns="http://ns.adobe.com/xfdf/"><f href="form.pdf"/>
<fields><field name="pessoa"><field name="nome"><value>João</value></field></field></fields>
<annots><text page="0" rect="10,10,30,30" color="#FF0000" title="Ana"><contents>Revisar</contents></text>
<sound page="0" rect="1,1,2,2"/></annots></xfdf>"##.as_bytes())
        .unwrap();
        assert_eq!(d.fields, [("pessoa.nome".to_string(), vec!["João".to_string()])]);
        assert_eq!((d.annots.len(), d.ignored), (1, 1));
    }

    #[test]
    fn recusa_entrada_hostil() {
        assert!(parse(b"<!DOCTYPE x [<!ENTITY a \"a\">]><xfdf/>").is_err());
        assert!(parse(b"%FDF-1.2\n1 0 obj\n[[[[").is_err());
        let aqui = Path::new("x/dados.fdf");
        assert_eq!(referenced_pdf(aqui, r"\\servidor\pasta\a.pdf"), None);
        assert_eq!(referenced_pdf(aqui, "https://exemplo.com/a.pdf"), None);
    }
}
