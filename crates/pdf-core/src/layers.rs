// SPDX-License-Identifier: GPL-3.0-or-later
//! Higienização das camadas (conteúdo opcional): o que está oculto na
//! visualização padrão é apagado do arquivo e o restante deixa de ser camada.

use std::collections::HashSet;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use crate::error::PdfError;

fn failed(e: impl std::fmt::Display) -> PdfError {
    PdfError::Other(format!("camadas: {e}"))
}

fn dict_of<'a>(doc: &'a Document, value: &'a Object) -> Option<&'a Dictionary> {
    match doc.dereference(value).ok()?.1 {
        Object::Dictionary(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}

fn entry<'a>(doc: &'a Document, dict: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    doc.dereference(dict.get(key).ok()?).ok().map(|(_, v)| v)
}

fn references(doc: &Document, dict: &Dictionary, key: &[u8]) -> Vec<ObjectId> {
    match dict.get(key) {
        Ok(Object::Reference(id)) if doc.get_dictionary(*id).is_ok() => vec![*id],
        Ok(value) => doc
            .dereference(value)
            .ok()
            .and_then(|(_, v)| v.as_array().ok())
            .map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
            .unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

/// Camadas desligadas na configuração padrão.
fn switched_off(doc: &Document, properties: &Dictionary) -> HashSet<ObjectId> {
    let Some(view) = properties.get(b"D").ok().and_then(|d| dict_of(doc, d)) else { return HashSet::new() };
    if view.get(b"BaseState").and_then(Object::as_name).is_ok_and(|n| n == b"OFF") {
        let on: HashSet<ObjectId> = references(doc, view, b"ON").into_iter().collect();
        references(doc, properties, b"OCGs").into_iter().filter(|id| !on.contains(id)).collect()
    } else {
        references(doc, view, b"OFF").into_iter().collect()
    }
}

/// Visibilidade de uma expressão `VE` (E, OU, NÃO sobre camadas).
fn expression(doc: &Document, value: &Object, off: &HashSet<ObjectId>, depth: u8) -> bool {
    if let Object::Reference(id) = value {
        if doc.get_dictionary(*id).is_ok() {
            return !off.contains(id);
        }
    }
    let Some(parts) = doc.dereference(value).ok().and_then(|(_, v)| v.as_array().ok()) else { return true };
    if depth > 16 || parts.len() < 2 {
        return true;
    }
    let mut values = parts[1..].iter().map(|p| expression(doc, p, off, depth + 1));
    match parts[0].as_name().unwrap_or(b"") {
        b"And" => values.all(|v| v),
        b"Or" => values.any(|v| v),
        b"Not" => !values.next().unwrap_or(false),
        _ => true,
    }
}

/// `oc` aponta uma camada (OCG) ou um grupo delas (OCMD).
fn is_hidden(doc: &Document, oc: &Object, off: &HashSet<ObjectId>) -> bool {
    if let Object::Reference(id) = oc {
        if off.contains(id) {
            return true;
        }
    }
    let Some(dict) = dict_of(doc, oc).filter(|d| d.has_type(b"OCMD")) else { return false };
    if let Ok(ve) = dict.get(b"VE") {
        return !expression(doc, ve, off, 0);
    }
    let members = references(doc, dict, b"OCGs");
    if members.is_empty() {
        return false;
    }
    let on = |id: &ObjectId| !off.contains(id);
    let visible = match dict.get(b"P").and_then(Object::as_name).unwrap_or(b"AnyOn") {
        b"AllOn" => members.iter().all(on),
        b"AnyOff" => !members.iter().all(on),
        b"AllOff" => !members.iter().any(on),
        _ => members.iter().any(on),
    };
    !visible
}

struct Walk<'a> {
    doc: &'a Document,
    off: HashSet<ObjectId>,
    shown: HashSet<ObjectId>,
    removed: HashSet<ObjectId>,
    /// XObjects de formulário a limpar, com os recursos herdados.
    forms: Vec<(ObjectId, Dictionary)>,
}

impl Walk<'_> {
    fn resource(&self, resources: &Dictionary, kind: &[u8], name: &Object) -> Option<Object> {
        let all = entry(self.doc, resources, kind)?.as_dict().ok()?;
        all.get(name.as_name().ok()?).ok().cloned()
    }

    /// Devolve o conteúdo sem as marcas de camada e sem o desenho oculto. Os
    /// operadores de estado ficam, para o que vem depois não mudar de lugar.
    fn clean(&mut self, content: &[u8], resources: &Dictionary) -> Result<Option<Vec<u8>>, PdfError> {
        let operations = Content::decode(content).map_err(failed)?.operations;
        // Cada marca aberta: (é de camada, está oculta).
        let mut marks: Vec<(bool, bool)> = Vec::new();
        let mut out = Vec::with_capacity(operations.len());
        let mut changed = false;
        for op in operations {
            let hidden = marks.iter().any(|m| m.1);
            match op.operator.as_str() {
                "BDC" | "BMC" => {
                    let layer = op.operator == "BDC"
                        && op.operands.first().and_then(|o| o.as_name().ok()) == Some(b"OC".as_slice());
                    let off = layer
                        && op.operands.get(1).is_some_and(|name| {
                            self.resource(resources, b"Properties", name)
                                .is_some_and(|oc| is_hidden(self.doc, &oc, &self.off))
                        });
                    marks.push((layer, off));
                    if layer {
                        changed = true;
                    } else if hidden {
                        // Sem as propriedades: `ActualText` repetiria o texto oculto.
                        changed = true;
                        out.push(Operation::new("BMC", op.operands.into_iter().take(1).collect()));
                    } else {
                        out.push(op);
                    }
                }
                "EMC" => {
                    if !marks.pop().is_some_and(|m| m.0) {
                        out.push(op);
                    }
                }
                "Do" => {
                    let target = op.operands.first().and_then(|n| self.resource(resources, b"XObject", n));
                    let id = target.as_ref().and_then(|o| o.as_reference().ok());
                    let off = hidden
                        || target
                            .as_ref()
                            .and_then(|o| dict_of(self.doc, o))
                            .and_then(|d| d.get(b"OC").ok())
                            .is_some_and(|oc| is_hidden(self.doc, oc, &self.off));
                    if off {
                        changed = true;
                        self.removed.extend(id);
                    } else {
                        if let Some(id) = id.filter(|id| self.shown.insert(*id)) {
                            self.forms.push((id, resources.clone()));
                        }
                        out.push(op);
                    }
                }
                "Tj" | "TJ" if hidden => changed = true,
                "'" | "\"" if hidden => {
                    changed = true;
                    out.push(Operation::new("T*", vec![]));
                }
                "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" if hidden => {
                    changed = true;
                    out.push(Operation::new("n", vec![]));
                }
                "sh" | "BI" | "DP" | "MP" if hidden => changed = true,
                _ => out.push(op),
            }
        }
        changed.then(|| Content { operations: out }.encode().map_err(failed)).transpose()
    }
}

fn page_resources(doc: &Document, mut id: ObjectId) -> Dictionary {
    for _ in 0..64 {
        let Ok(dict) = doc.get_dictionary(id) else { break };
        if let Some(found) = entry(doc, dict, b"Resources").and_then(|r| r.as_dict().ok()) {
            return found.clone();
        }
        let Ok(parent) = dict.get(b"Parent").and_then(Object::as_reference) else { break };
        id = parent;
    }
    Dictionary::new()
}

/// Apaga das listas e dicionários as referências a `gone`.
fn forget(object: &mut Object, gone: &HashSet<ObjectId>) {
    let is_gone = |o: &Object| o.as_reference().is_ok_and(|r| gone.contains(&r));
    let dict = match object {
        Object::Array(a) => {
            a.retain(|o| !is_gone(o));
            return a.iter_mut().for_each(|o| forget(o, gone));
        }
        Object::Dictionary(d) => d,
        Object::Stream(s) => &mut s.dict,
        _ => return,
    };
    let keys: Vec<Vec<u8>> = dict.iter().filter(|(_, v)| is_gone(v)).map(|(k, _)| k.clone()).collect();
    for key in keys {
        dict.remove(&key);
    }
    dict.iter_mut().for_each(|(_, v)| forget(v, gone));
}

pub(crate) fn remove_hidden(doc: &mut Document) -> Result<(), PdfError> {
    let Some(properties) =
        doc.catalog().ok().and_then(|c| c.get(b"OCProperties").ok()).and_then(|p| dict_of(doc, p)).cloned()
    else {
        return Ok(());
    };
    let off = switched_off(doc, &properties);
    let mut walk = Walk { doc, off, shown: HashSet::new(), removed: HashSet::new(), forms: Vec::new() };
    let mut pages = Vec::new();
    let mut annotations = Vec::new();
    for page in doc.get_pages().into_values() {
        let resources = page_resources(doc, page);
        if let Some(content) = walk.clean(&doc.get_page_content(page), &resources)? {
            pages.push((page, content));
        }
        let Ok(dict) = doc.get_dictionary(page) else { continue };
        let Some(list) = entry(doc, dict, b"Annots").and_then(|a| a.as_array().ok()) else { continue };
        for annot in list {
            let Some(dict) = dict_of(doc, annot) else { continue };
            if dict.get(b"OC").is_ok_and(|oc| is_hidden(doc, oc, &walk.off)) {
                annotations.extend(annot.as_reference().ok());
            } else if let Some(looks) = entry(doc, dict, b"AP").and_then(|a| a.as_dict().ok()) {
                // As aparências são formulários e também podem ter camadas.
                for (_, look) in looks.iter() {
                    match look {
                        Object::Reference(id) if doc.get_object(*id).is_ok_and(|o| o.as_stream().is_ok()) => {
                            walk.forms.push((*id, Dictionary::new()));
                        }
                        other => {
                            if let Some(states) = dict_of(doc, other) {
                                for (_, state) in states.iter() {
                                    walk.forms.extend(state.as_reference().ok().map(|id| (id, Dictionary::new())));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut forms = Vec::new();
    let mut next = 0;
    while let Some((id, inherited)) = walk.forms.get(next).cloned() {
        next += 1;
        if next > 100_000 {
            return Err(failed("estrutura grande demais"));
        }
        let Ok(stream) = doc.get_object(id).and_then(Object::as_stream) else { continue };
        if stream.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|s| s != b"Form") {
            continue;
        }
        let own = entry(doc, &stream.dict, b"Resources").and_then(|r| r.as_dict().ok()).cloned();
        let content = stream.get_plain_content().map_err(failed)?;
        if let Some(content) = walk.clean(&content, &own.unwrap_or(inherited))? {
            forms.push((id, content));
        }
    }

    // Camadas e grupos somem junto; o que só era desenhado oculto também.
    let mut gone: HashSet<ObjectId> = walk.removed.difference(&walk.shown).copied().collect();
    gone.extend(annotations);
    gone.extend(doc.objects.iter().filter_map(|(id, o)| {
        let dict = o.as_dict().ok()?;
        (dict.has_type(b"OCG") || dict.has_type(b"OCMD")).then_some(*id)
    }));

    for (id, content) in forms {
        if let Ok(stream) = doc.get_object_mut(id).and_then(Object::as_stream_mut) {
            stream.dict.remove(b"Filter");
            stream.dict.remove(b"DecodeParms");
            stream.set_content(content);
        }
    }
    for (page, content) in pages {
        let stream = doc.add_object(Stream::new(Dictionary::new(), content));
        doc.get_dictionary_mut(page).map_err(failed)?.set("Contents", stream);
    }
    doc.catalog_mut().map_err(failed)?.remove(b"OCProperties");
    for object in doc.objects.values_mut() {
        match object {
            Object::Dictionary(d) => drop(d.remove(b"OC")),
            Object::Stream(s) => drop(s.dict.remove(b"OC")),
            _ => {}
        }
        forget(object, &gone);
    }
    for id in &gone {
        doc.objects.remove(id);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    #[test]
    fn apaga_so_o_que_esta_oculto() {
        let mut doc = Document::with_version("1.7");
        let hidden = doc.add_object(dictionary! { "Type" => "OCG", "Name" => Object::string_literal("Segredo") });
        let shown = doc.add_object(dictionary! { "Type" => "OCG", "Name" => Object::string_literal("Mapa") });
        let image = doc.add_object(Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Form", "OC" => hidden },
            b"BT (dentro) Tj ET".to_vec(),
        ));
        let content = doc.add_object(Stream::new(
            Dictionary::new(),
            b"/OC /h BDC BT (oculto) Tj ET 0 0 5 5 re f EMC /OC /v BDC BT (visivel) Tj ET EMC /X Do".to_vec(),
        ));
        let pages = doc.new_object_id();
        let page = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages, "Contents" => content,
            "Resources" => dictionary! {
                "Properties" => dictionary! { "h" => hidden, "v" => shown },
                "XObject" => dictionary! { "X" => image },
            },
        });
        doc.objects.insert(pages, dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }.into());
        let root = doc.add_object(dictionary! {
            "Type" => "Catalog", "Pages" => pages,
            "OCProperties" => dictionary! {
                "OCGs" => vec![hidden.into(), shown.into()],
                "D" => dictionary! { "OFF" => vec![hidden.into()] },
            },
        });
        doc.trailer.set("Root", root);

        remove_hidden(&mut doc).unwrap();
        doc.prune_objects();

        let text = String::from_utf8_lossy(&doc.get_page_content(page)).into_owned();
        assert!(text.contains("visivel") && !text.contains("oculto") && !text.contains("BDC"), "{text}");
        assert!(!text.contains("Do"), "{text}");
        assert!(doc.get_object(image).is_err() && doc.get_object(hidden).is_err());
        assert!(!doc.catalog().unwrap().has(b"OCProperties"));
    }
}
