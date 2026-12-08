// SPDX-License-Identifier: GPL-3.0-or-later
//! Acessibilidade de documentos: verificação, correções, marcação automática,
//! texto alternativo e ordem de leitura.
//!
//! A verificação cobre as regras mais comuns do PDF/UA; não substitui um
//! validador completo como o veraPDF.

use std::collections::{BTreeMap, HashMap, HashSet};

use lopdf::content::{Content, Operation as Op};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};

use crate::error::PdfError;
use crate::types::Rect;

fn failed(e: impl std::fmt::Display) -> PdfError {
    PdfError::Other(format!("acessibilidade: {e}"))
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Issue {
    pub code: std::borrow::Cow<'static, str>,
    /// `erro` impede o uso com leitor de tela; `aviso` atrapalha.
    pub severity: std::borrow::Cow<'static, str>,
    pub count: u32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub id: u32,
    pub role: String,
    pub depth: u32,
    pub alt: Option<String>,
    pub page: Option<u32>,
    pub text: String,
    pub rect: Option<Rect>,
}

/// Texto de uma string do PDF (UTF-16 com BOM, UTF-8 ou Latin-1).
fn read_text(o: &Object) -> Option<String> {
    let bytes = o.as_str().ok()?;
    if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        let units: Vec<u16> = rest.chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return Some(String::from_utf16_lossy(&units));
    }
    Some(String::from_utf8(bytes.to_vec()).unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect()))
}

fn text_object(s: &str) -> Object {
    let mut bytes = vec![0xfe, 0xff];
    bytes.extend(s.encode_utf16().flat_map(u16::to_be_bytes));
    Object::String(bytes, StringFormat::Hexadecimal)
}

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    doc.dereference(o).map_or(o, |(_, o)| o)
}

fn dict_of<'a>(doc: &'a Document, dict: &'a Dictionary, key: &[u8]) -> Option<&'a Dictionary> {
    resolve(doc, dict.get(key).ok()?).as_dict().ok()
}

fn catalog_id(doc: &Document) -> Result<ObjectId, PdfError> {
    doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(failed)
}

fn info_title(doc: &Document) -> Option<String> {
    let info = dict_of(doc, &doc.trailer, b"Info")?;
    read_text(info.get(b"Title").ok()?).filter(|t| !t.trim().is_empty())
}

// ---- Conteúdo das páginas ------------------------------------------------

type Matrix = [f32; 6];
const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn mul(a: Matrix, b: Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn number(o: &Object) -> f32 {
    o.as_float().unwrap_or(0.0)
}

fn matrix_of(ops: &[Object]) -> Matrix {
    let mut m = IDENTITY;
    for (slot, o) in m.iter_mut().zip(ops) {
        *slot = number(o);
    }
    m
}

/// Texto ou imagem desenhados por um operador.
struct Mark {
    /// Posição do operador no conteúdo.
    op: usize,
    /// `[x0, y0, x1, y1]` no espaço da página.
    area: [f32; 4],
    text: String,
    size: f32,
    mcid: Option<i64>,
}

/// Subtipo do XObject chamado por `Do`.
fn xobjects(doc: &Document, page: ObjectId) -> HashMap<Vec<u8>, Vec<u8>> {
    let mut map = HashMap::new();
    let mut node = doc.get_dictionary(page).ok();
    for _ in 0..16 {
        let Some(d) = node else { break };
        if let Some(x) = dict_of(doc, d, b"Resources").and_then(|r| dict_of(doc, r, b"XObject")) {
            for (name, value) in x.iter() {
                if let Ok(stream) = resolve(doc, value).as_stream()
                    && let Ok(kind) = stream.dict.get(b"Subtype").and_then(Object::as_name)
                {
                    map.insert(name.clone(), kind.to_vec());
                }
            }
            break;
        }
        node = dict_of(doc, d, b"Parent");
    }
    map
}

fn marks(doc: &Document, page: ObjectId, ops: &[Op]) -> Vec<Mark> {
    let fonts = doc.get_page_fonts(page).unwrap_or_default();
    let objects = xobjects(doc, page);
    let encodings: HashMap<&Vec<u8>, _> =
        fonts.iter().filter_map(|(name, f)| Some((name, f.get_font_encoding(doc).ok()?))).collect();
    let mut out = Vec::new();
    let mut ctm = IDENTITY;
    let mut stack = Vec::new();
    let (mut text, mut line) = (IDENTITY, IDENTITY);
    let (mut size, mut leading) = (1.0f32, 0.0f32);
    let mut font: Vec<u8> = Vec::new();
    let mut marked: Vec<Option<i64>> = Vec::new();
    for (index, op) in ops.iter().enumerate() {
        let a = &op.operands;
        let mcid = || marked.iter().rev().find_map(|m| *m);
        match op.operator.as_str() {
            "q" => stack.push(ctm),
            "Q" => ctm = stack.pop().unwrap_or(IDENTITY),
            "cm" => ctm = mul(matrix_of(a), ctm),
            "BDC" => {
                let id = a.get(1).and_then(|p| match p {
                    Object::Dictionary(d) => d.get(b"MCID").and_then(Object::as_i64).ok(),
                    _ => None,
                });
                marked.push(id);
            }
            "BMC" => marked.push(None),
            "EMC" => {
                marked.pop();
            }
            "BT" => (text, line) = (IDENTITY, IDENTITY),
            "Tf" => {
                font = a.first().and_then(|n| n.as_name().ok()).unwrap_or(b"").to_vec();
                size = a.get(1).map_or(1.0, number);
            }
            "TL" => leading = a.first().map_or(0.0, number),
            "Tm" => {
                line = matrix_of(a);
                text = line;
            }
            "Td" | "TD" | "T*" => {
                let (x, y) = if op.operator == "T*" {
                    (0.0, -leading)
                } else {
                    (a.first().map_or(0.0, number), a.get(1).map_or(0.0, number))
                };
                if op.operator == "TD" {
                    leading = -y;
                }
                line = mul([1.0, 0.0, 0.0, 1.0, x, y], line);
                text = line;
            }
            "Tj" | "TJ" | "'" | "\"" => {
                if matches!(op.operator.as_str(), "'" | "\"") {
                    line = mul([1.0, 0.0, 0.0, 1.0, 0.0, -leading], line);
                    text = line;
                }
                let mut content = String::new();
                let mut length = 0usize;
                let mut push = |o: &Object| {
                    if let Object::String(bytes, _) = o {
                        let s = encodings
                            .get(&font)
                            .and_then(|e| Document::decode_text(e, bytes).ok())
                            .unwrap_or_default();
                        length += if s.is_empty() { bytes.len() } else { s.chars().count() };
                        content.push_str(&s);
                    }
                };
                match a.last() {
                    Some(Object::Array(parts)) => parts.iter().for_each(&mut push),
                    Some(o) => push(o),
                    None => {}
                }
                let m = mul(text, ctm);
                let height = size * (m[2] * m[2] + m[3] * m[3]).sqrt();
                // Largura média de meio em: basta para destacar o bloco na tela.
                let advance = length as f32 * size * 0.5;
                let width = advance * (m[0] * m[0] + m[1] * m[1]).sqrt();
                out.push(Mark {
                    op: index,
                    area: [m[4], m[5] - height * 0.25, m[4] + width, m[5] + height * 0.8],
                    text: content,
                    size: height.abs(),
                    mcid: mcid(),
                });
                text = mul([1.0, 0.0, 0.0, 1.0, advance, 0.0], text);
            }
            "Do" => {
                let name = a.first().and_then(|n| n.as_name().ok()).unwrap_or(b"");
                if objects.get(name).is_some_and(|k| k == b"Image") {
                    let xs = [ctm[4], ctm[4] + ctm[0], ctm[4] + ctm[2], ctm[4] + ctm[0] + ctm[2]];
                    let ys = [ctm[5], ctm[5] + ctm[1], ctm[5] + ctm[3], ctm[5] + ctm[1] + ctm[3]];
                    let min = |v: [f32; 4]| v.into_iter().fold(f32::MAX, f32::min);
                    let max = |v: [f32; 4]| v.into_iter().fold(f32::MIN, f32::max);
                    out.push(Mark {
                        op: index,
                        area: [min(xs), min(ys), max(xs), max(ys)],
                        text: String::new(),
                        size: 0.0,
                        mcid: mcid(),
                    });
                }
            }
            _ => {}
        }
    }
    out
}

fn page_ops(doc: &Document, page: ObjectId) -> Result<Vec<Op>, PdfError> {
    let bytes = doc.get_page_content(page);
    Ok(Content::decode(&bytes).map_err(failed)?.operations)
}

fn union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

// ---- Árvore de marcação --------------------------------------------------

/// Filhos de um elemento: o `/K` pode ser um item só ou uma lista.
fn kids(doc: &Document, element: &Dictionary) -> Vec<Object> {
    match element.get(b"K") {
        Ok(k) => match resolve(doc, k) {
            Object::Array(a) => a.clone(),
            _ => vec![k.clone()],
        },
        Err(_) => Vec::new(),
    }
}

fn is_element(doc: &Document, o: &Object) -> Option<ObjectId> {
    let id = o.as_reference().ok()?;
    doc.get_dictionary(id).ok().filter(|d| d.has(b"S")).map(|_| id)
}

fn tree_root(doc: &Document) -> Option<ObjectId> {
    doc.catalog().ok()?.get(b"StructTreeRoot").ok()?.as_reference().ok()
}

/// Elementos em ordem de leitura, com a profundidade.
fn elements(doc: &Document) -> Vec<(ObjectId, u32)> {
    fn walk(doc: &Document, id: ObjectId, depth: u32, seen: &mut HashSet<ObjectId>, out: &mut Vec<(ObjectId, u32)>) {
        let Ok(dict) = doc.get_dictionary(id) else { return };
        for kid in kids(doc, dict) {
            if let Some(child) = is_element(doc, &kid)
                && depth < 32
                && seen.insert(child)
            {
                out.push((child, depth));
                walk(doc, child, depth + 1, seen, out);
            }
        }
    }
    let mut out = Vec::new();
    if let Some(root) = tree_root(doc) {
        walk(doc, root, 0, &mut HashSet::new(), &mut out);
    }
    out
}

fn role(doc: &Document, id: ObjectId) -> String {
    doc.get_dictionary(id)
        .and_then(|d| d.get(b"S"))
        .and_then(Object::as_name)
        .map(|n| String::from_utf8_lossy(n).into_owned())
        .unwrap_or_default()
}

pub fn tags(doc: &Document) -> Vec<Tag> {
    let pages: BTreeMap<ObjectId, u32> = doc.get_pages().into_iter().map(|(n, id)| (id, n - 1)).collect();
    let mut cache: HashMap<ObjectId, Vec<Mark>> = HashMap::new();
    elements(doc)
        .into_iter()
        .filter_map(|(id, depth)| {
            let dict = doc.get_dictionary(id).ok()?;
            let own_page = dict.get(b"Pg").and_then(Object::as_reference).ok();
            let mut content: Vec<(ObjectId, i64)> = Vec::new();
            for kid in kids(doc, dict) {
                match resolve(doc, &kid) {
                    Object::Integer(mcid) => content.extend(own_page.map(|p| (p, *mcid))),
                    Object::Dictionary(d) => {
                        let page = d.get(b"Pg").and_then(Object::as_reference).ok().or(own_page);
                        if let (Some(p), Ok(mcid)) = (page, d.get(b"MCID").and_then(Object::as_i64)) {
                            content.push((p, mcid));
                        }
                    }
                    _ => {}
                }
            }
            let page_id = content.first().map(|c| c.0).or(own_page);
            let mut text = String::new();
            let mut area: Option<[f32; 4]> = None;
            for (page, mcid) in content {
                let list = cache
                    .entry(page)
                    .or_insert_with(|| page_ops(doc, page).map(|ops| marks(doc, page, &ops)).unwrap_or_default());
                for mark in list.iter().filter(|m| m.mcid == Some(mcid)) {
                    if Some(page) == page_id {
                        area = Some(area.map_or(mark.area, |a| union(a, mark.area)));
                    }
                    if text.chars().count() < 120 && !mark.text.is_empty() {
                        if !text.is_empty() {
                            text.push(' ');
                        }
                        text.push_str(&mark.text);
                    }
                }
            }
            let rect = page_id.zip(area).map(|(p, a)| {
                let page_box = crate::edit::visible_box(doc, p);
                [a[0] - page_box[0], page_box[3] - a[3], a[2] - a[0], a[3] - a[1]]
            });
            Some(Tag {
                id: id.0,
                role: role(doc, id),
                depth,
                alt: dict.get(b"Alt").ok().and_then(read_text),
                page: page_id.and_then(|p| pages.get(&p).copied()),
                text: text.chars().take(120).collect(),
                rect,
            })
        })
        .collect()
}

pub const ROLES: [&str; 14] =
    ["P", "H1", "H2", "H3", "H4", "L", "LI", "Table", "TR", "TH", "TD", "Figure", "Caption", "Link"];

/// Altera tipo, texto alternativo ou a posição entre os irmãos (`shift`: -1 ou 1).
pub fn edit_tag(
    doc: &mut Document,
    id: u32,
    new_role: Option<&str>,
    alt: Option<&str>,
    shift: i32,
) -> Result<(), PdfError> {
    let target = elements(doc)
        .into_iter()
        .map(|(e, _)| e)
        .find(|e| e.0 == id)
        .ok_or_else(|| failed("elemento não encontrado"))?;
    {
        let dict = doc.get_dictionary_mut(target).map_err(failed)?;
        if let Some(r) = new_role {
            if !ROLES.contains(&r) {
                return Err(failed("tipo de marcação desconhecido"));
            }
            dict.set("S", Object::Name(r.as_bytes().to_vec()));
        }
        match alt {
            Some("") => {
                dict.remove(b"Alt");
            }
            Some(a) => dict.set("Alt", text_object(a)),
            None => {}
        }
    }
    if shift == 0 {
        return Ok(());
    }
    let root = tree_root(doc).ok_or_else(|| failed("sem marcação"))?;
    let parent = elements(doc)
        .into_iter()
        .map(|(e, _)| e)
        .chain([root])
        .find(|&p| doc.get_dictionary(p).is_ok_and(|d| kids(doc, d).iter().any(|k| k.as_reference().is_ok_and(|r| r == target))))
        .ok_or_else(|| failed("elemento sem pai"))?;
    let mut list = kids(doc, doc.get_dictionary(parent).map_err(failed)?);
    let at = list.iter().position(|k| k.as_reference().is_ok_and(|r| r == target)).ok_or_else(|| failed("elemento sem pai"))?;
    let other = at as i32 + shift.signum();
    if other >= 0 && (other as usize) < list.len() {
        list.swap(at, other as usize);
        doc.get_dictionary_mut(parent).map_err(failed)?.set("K", Object::Array(list));
    }
    Ok(())
}

// ---- Marcação automática -------------------------------------------------

struct Block {
    start: usize,
    /// Operador seguinte ao último do bloco.
    end: usize,
    figure: bool,
    size: f32,
    area: [f32; 4],
}

/// Blocos de texto (`BT`..`ET`) e imagens que serão marcados.
fn blocks(ops: &[Op], list: &[Mark]) -> Vec<Block> {
    let mut out = Vec::new();
    let mut open: Option<usize> = None;
    let mut nesting = 0i32;
    let mut balanced = true;
    for (i, op) in ops.iter().enumerate() {
        match op.operator.as_str() {
            "BT" => {
                open = Some(i);
                (nesting, balanced) = (0, true);
            }
            "BDC" | "BMC" if open.is_some() => nesting += 1,
            "EMC" if open.is_some() => {
                nesting -= 1;
                balanced &= nesting >= 0;
            }
            "ET" => {
                let Some(start) = open.take() else { continue };
                let inside: Vec<&Mark> = list.iter().filter(|m| m.op > start && m.op < i).collect();
                // Marcação que cruza o bloco ficaria mal aninhada.
                if inside.is_empty() || nesting != 0 || !balanced {
                    continue;
                }
                out.push(Block {
                    start,
                    end: i + 1,
                    figure: false,
                    size: inside.iter().map(|m| m.size).fold(0.0, f32::max),
                    area: inside.iter().map(|m| m.area).reduce(union).unwrap_or_default(),
                });
            }
            "Do" if open.is_none() => {
                if let Some(m) = list.iter().find(|m| m.op == i) {
                    out.push(Block { start: i, end: i + 1, figure: true, size: 0.0, area: m.area });
                }
            }
            _ => {}
        }
    }
    out
}

/// Cria a árvore de marcação de um documento que não tem uma.
pub fn auto_tag(doc: &mut Document) -> Result<(), PdfError> {
    if tree_root(doc).is_some() && !elements(doc).is_empty() {
        return Err(failed("o documento já tem marcação"));
    }
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    let mut parsed = Vec::new();
    // O tamanho mais comum, por caracteres, é o do corpo do texto.
    let mut sizes: HashMap<i32, usize> = HashMap::new();
    for &page in &pages {
        let ops = page_ops(doc, page)?;
        let list = marks(doc, page, &ops);
        for m in list.iter().filter(|m| m.size > 0.0) {
            *sizes.entry((m.size * 2.0).round() as i32).or_default() += m.text.chars().count().max(1);
        }
        let found = blocks(&ops, &list);
        parsed.push((page, ops, found));
    }
    let body = sizes.into_iter().max_by_key(|s| s.1).map_or(11.0, |s| s.0 as f32 / 2.0);
    let kind = |b: &Block| match () {
        _ if b.figure => "Figure",
        _ if b.size >= body * 1.6 => "H1",
        _ if b.size >= body * 1.2 => "H2",
        _ => "P",
    };

    let root = doc.new_object_id();
    let document = doc.new_object_id();
    let mut children = Vec::new();
    let mut parents = Vec::new();
    for (index, (page, mut ops, found)) in parsed.into_iter().enumerate() {
        // Linhas seguidas do mesmo parágrafo viram um elemento só.
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for (i, b) in found.iter().enumerate() {
            let joins = groups.last().and_then(|g| g.last()).is_some_and(|&p| {
                let prev = &found[p];
                let gap = prev.area[1] - b.area[3];
                !b.figure && !prev.figure && kind(prev) == kind(b) && gap > -b.size * 1.5 && gap < b.size * 0.9
            });
            match groups.last_mut() {
                Some(g) if joins => g.push(i),
                _ => groups.push(vec![i]),
            }
        }
        let mut owners = Vec::new();
        let mut mcid_of = vec![0i64; found.len()];
        for group in &groups {
            let element = doc.new_object_id();
            let ids: Vec<Object> = group
                .iter()
                .map(|&b| {
                    mcid_of[b] = owners.len() as i64;
                    owners.push(Object::Reference(element));
                    Object::Integer(mcid_of[b])
                })
                .collect();
            doc.objects.insert(
                element,
                Object::Dictionary(dictionary! {
                    "Type" => "StructElem", "S" => Object::Name(kind(&found[group[0]]).into()),
                    "P" => document, "Pg" => page, "K" => ids,
                }),
            );
            children.push(Object::Reference(element));
        }

        // Insere de trás para frente para não deslocar as posições.
        let in_block = |i: usize| found.iter().any(|b| i >= b.start && i < b.end);
        let mut inserts: Vec<(usize, Op)> = Vec::new();
        for (b, block) in found.iter().enumerate() {
            let props = Object::Dictionary(dictionary! { "MCID" => mcid_of[b] });
            inserts.push((block.start, Op::new("BDC", vec![Object::Name(kind(block).into()), props])));
            inserts.push((block.end, Op::new("EMC", vec![])));
        }
        // Linhas e preenchimentos são decoração: marcados como artefato.
        let mut path = None;
        for (i, op) in ops.iter().enumerate() {
            match op.operator.as_str() {
                "m" | "re" if path.is_none() && !in_block(i) => path = Some(i),
                "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "n" => {
                    if let Some(start) = path.take() {
                        inserts.push((start, Op::new("BMC", vec!["Artifact".into()])));
                        inserts.push((i + 1, Op::new("EMC", vec![])));
                    }
                }
                _ => {}
            }
        }
        // Na mesma posição, o fechamento vem antes da abertura.
        inserts.sort_by_key(|(at, op)| (*at, op.operator != "EMC"));
        for (at, op) in inserts.into_iter().rev() {
            ops.insert(at, op);
        }
        let encoded = Content { operations: ops }.encode().map_err(failed)?;
        let mut stream = Stream::new(Dictionary::new(), encoded);
        let _ = stream.compress();
        let stream = doc.add_object(stream);
        let dict = doc.get_dictionary_mut(page).map_err(failed)?;
        dict.set("Contents", stream);
        dict.set("StructParents", index as i64);
        dict.set("Tabs", "S");
        parents.push(Object::Integer(index as i64));
        parents.push(Object::Array(owners));
    }
    if children.is_empty() {
        return Err(failed("não há texto nem imagens para marcar; faça o OCR antes"));
    }
    let next = pages.len() as i64;
    let tree = doc.add_object(dictionary! { "Nums" => parents });
    doc.objects.insert(
        document,
        Object::Dictionary(dictionary! { "Type" => "StructElem", "S" => "Document", "P" => root, "K" => children }),
    );
    doc.objects.insert(
        root,
        Object::Dictionary(dictionary! {
            "Type" => "StructTreeRoot", "K" => document, "ParentTree" => tree, "ParentTreeNextKey" => next,
        }),
    );
    let catalog = catalog_id(doc)?;
    let dict = doc.get_dictionary_mut(catalog).map_err(failed)?;
    dict.set("StructTreeRoot", root);
    dict.set("MarkInfo", dictionary! { "Marked" => true });
    Ok(())
}

// ---- Correções e verificação ---------------------------------------------

/// Título, idioma e as opções que o leitor de tela usa.
pub fn describe(doc: &mut Document, title: &str, language: &str) -> Result<(), PdfError> {
    if title.trim().is_empty() || language.trim().is_empty() {
        return Err(failed("informe o título e o idioma"));
    }
    let info = match doc.trailer.get(b"Info").and_then(Object::as_reference) {
        Ok(id) => id,
        Err(_) => {
            let id = doc.add_object(Dictionary::new());
            doc.trailer.set("Info", id);
            id
        }
    };
    doc.get_dictionary_mut(info).map_err(failed)?.set("Title", text_object(title.trim()));
    let catalog = catalog_id(doc)?;
    let mut preferences = doc
        .catalog()
        .ok()
        .and_then(|c| dict_of(doc, c, b"ViewerPreferences").cloned())
        .unwrap_or_default();
    preferences.set("DisplayDocTitle", true);
    let dict = doc.get_dictionary_mut(catalog).map_err(failed)?;
    dict.set("ViewerPreferences", preferences);
    dict.set("Lang", Object::string_literal(language.trim()));
    for page in doc.get_pages().into_values().collect::<Vec<_>>() {
        doc.get_dictionary_mut(page).map_err(failed)?.set("Tabs", "S");
    }
    Ok(())
}

pub fn check(doc: &Document) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut add = |code: &'static str, severity: &'static str, count: u32| {
        if count > 0 {
            issues.push(Issue { code: code.into(), severity: severity.into(), count });
        }
    };
    let catalog = doc.catalog().ok();
    let tagged = !elements(doc).is_empty();
    add("semMarcacao", "erro", u32::from(!tagged));
    add("semIdioma", "erro", u32::from(!catalog.is_some_and(|c| c.has(b"Lang"))));
    add("semTitulo", "erro", u32::from(info_title(doc).is_none()));
    let shows_title = catalog
        .and_then(|c| dict_of(doc, c, b"ViewerPreferences"))
        .is_some_and(|v| v.get(b"DisplayDocTitle").and_then(Object::as_bool).unwrap_or(false));
    add("tituloOculto", "aviso", u32::from(!shows_title));

    let figures = elements(doc)
        .into_iter()
        .filter(|&(id, _)| role(doc, id) == "Figure" && !doc.get_dictionary(id).is_ok_and(|d| d.has(b"Alt")))
        .count();
    add("figuraSemTexto", "erro", figures as u32);

    let (mut images_only, mut no_tabs, mut links, mut fields, mut notes) = (0, 0, 0, 0, 0);
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for &page in &pages {
        let list = page_ops(doc, page).map(|ops| marks(doc, page, &ops)).unwrap_or_default();
        if !list.is_empty() && list.iter().all(|m| m.size == 0.0) {
            images_only += 1;
        }
        let Ok(dict) = doc.get_dictionary(page) else { continue };
        let annotations = dict.get(b"Annots").ok().and_then(|a| resolve(doc, a).as_array().ok());
        let Some(annotations) = annotations else { continue };
        if !annotations.is_empty() && !dict.get(b"Tabs").and_then(Object::as_name).is_ok_and(|t| t == b"S") {
            no_tabs += 1;
        }
        for a in annotations.iter().filter_map(|a| resolve(doc, a).as_dict().ok()) {
            let described = a.get(b"Contents").ok().and_then(read_text).is_some_and(|t| !t.is_empty());
            match a.get(b"Subtype").and_then(Object::as_name) {
                Ok(b"Link") if !described => links += 1,
                Ok(b"Widget") => {
                    let parent = dict_of(doc, a, b"Parent");
                    if !a.has(b"TU") && !parent.is_some_and(|p| p.has(b"TU")) {
                        fields += 1;
                    }
                }
                Ok(b"Stamp" | b"Square" | b"Circle" | b"Ink") if !described => notes += 1,
                _ => {}
            }
        }
    }
    add("paginaSemTexto", "erro", images_only);
    add("ordemTabulacao", "aviso", no_tabs);
    add("linkSemDescricao", "aviso", links);
    add("campoSemDescricao", "erro", fields);
    add("anotacaoSemDescricao", "aviso", notes);
    add("fonteNaoIncorporada", "aviso", crate::archive::missing_fonts(doc).len() as u32);
    add("semMarcadores", "aviso", u32::from(pages.len() > 20 && !catalog.is_some_and(|c| c.has(b"Outlines"))));
    issues
}
