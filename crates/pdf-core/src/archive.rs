// SPDX-License-Identifier: GPL-3.0-or-later
//! Conversão para PDF/A-1b, 2b e 3b (metadados XMP, perfil de cor sRGB e
//! remoção do que o padrão proíbe) e para PDF/X-1a e PDF/X-4 (cores CMYK e
//! perfil de saída, pelo Ghostscript). Fontes não incorporadas exigem o
//! Ghostscript. O resultado só é verificado por um validador externo.

use std::path::Path;
use std::process::Command;

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};

use crate::error::PdfError;
use crate::import::{TempDir, find_program, run, write_temp};

#[derive(Debug, Clone, Copy, serde::Deserialize, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    A1b,
    A2b,
    A3b,
    X1a,
    X4,
}

impl Level {
    fn part(self) -> u8 {
        match self {
            Level::A1b => 1,
            Level::A2b => 2,
            Level::A3b | Level::X1a | Level::X4 => 3,
        }
    }
}

fn failed(e: impl std::fmt::Display) -> PdfError {
    PdfError::Convert(e.to_string())
}

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Object> {
    doc.dereference(o).ok().map(|(_, o)| o)
}

fn name_is(dict: &Dictionary, key: &[u8], value: &[u8]) -> bool {
    dict.get(key).and_then(Object::as_name).is_ok_and(|n| n == value)
}

/// Nomes das fontes usadas que não estão dentro do arquivo.
pub fn missing_fonts(doc: &Document) -> Vec<String> {
    let mut missing: Vec<String> = doc
        .objects
        .values()
        .filter_map(|o| o.as_dict().ok())
        .filter(|d| name_is(d, b"Type", b"Font"))
        // Type0 é verificada pela fonte descendente; Type3 desenha os próprios glifos.
        .filter(|d| !name_is(d, b"Subtype", b"Type0") && !name_is(d, b"Subtype", b"Type3"))
        .filter(|d| {
            !d.get(b"FontDescriptor")
                .ok()
                .and_then(|f| resolve(doc, f)?.as_dict().ok())
                .is_some_and(|f| [&b"FontFile"[..], b"FontFile2", b"FontFile3"].iter().any(|k| f.has(k)))
        })
        .map(|d| {
            d.get(b"BaseFont")
                .and_then(Object::as_name)
                .map_or_else(|_| "?".into(), |n| String::from_utf8_lossy(n).into_owned())
        })
        .collect();
    missing.sort();
    missing.dedup();
    missing
}

fn has_transparency(doc: &Document) -> bool {
    doc.objects.values().any(|o| {
        let dict = match o {
            Object::Dictionary(d) => d,
            Object::Stream(s) => &s.dict,
            _ => return false,
        };
        dict.has(b"SMask") && !name_is(dict, b"SMask", b"None")
            || [&b"ca"[..], b"CA"].iter().any(|k| dict.get(k).and_then(Object::as_float).is_ok_and(|v| v < 1.0))
    })
}

/// Perfil ICC sRGB mínimo (matriz e curva gama), gerado aqui para não depender
/// de arquivos de terceiros.
fn srgb_profile() -> Vec<u8> {
    let fixed = |v: f64| ((v * 65536.0).round() as i32).to_be_bytes();
    let xyz = |x: f64, y: f64, z: f64| [&b"XYZ \0\0\0\0"[..], &fixed(x), &fixed(y), &fixed(z)].concat();
    let text = b"sRGB\0";
    let mut desc = [&b"desc\0\0\0\0"[..], &(text.len() as u32).to_be_bytes(), text].concat();
    desc.resize(desc.len() + 4 + 4 + 2 + 1 + 67, 0);
    let copyright = b"text\0\0\0\0Dominio publico\0".to_vec();
    // curv com um único valor: gama 2,2 em formato u8Fixed8.
    let curve = b"curv\0\0\0\0\0\0\0\x01\x02\x33".to_vec();
    let tags: [(&[u8; 4], Vec<u8>); 9] = [
        (b"desc", desc),
        (b"cprt", copyright),
        (b"wtpt", xyz(0.9505, 1.0, 1.0891)),
        (b"rXYZ", xyz(0.4361, 0.2225, 0.0139)),
        (b"gXYZ", xyz(0.3851, 0.7169, 0.0971)),
        (b"bXYZ", xyz(0.1431, 0.0606, 0.7139)),
        (b"rTRC", curve.clone()),
        (b"gTRC", curve.clone()),
        (b"bTRC", curve),
    ];
    let mut table = (tags.len() as u32).to_be_bytes().to_vec();
    let mut data = Vec::new();
    let start = 128 + 4 + tags.len() * 12;
    for (name, content) in &tags {
        table.extend_from_slice(*name);
        table.extend_from_slice(&((start + data.len()) as u32).to_be_bytes());
        table.extend_from_slice(&(content.len() as u32).to_be_bytes());
        data.extend_from_slice(content);
        data.resize(data.len().next_multiple_of(4), 0);
    }
    let mut header = vec![0u8; 128];
    header[0..4].copy_from_slice(&((128 + table.len() + data.len()) as u32).to_be_bytes());
    header[8..12].copy_from_slice(&[2, 0x10, 0, 0]);
    header[12..24].copy_from_slice(b"mntrRGB XYZ ");
    header[24..26].copy_from_slice(&2026u16.to_be_bytes());
    header[27] = 1;
    header[29] = 1;
    header[36..40].copy_from_slice(b"acsp");
    header[68..80].copy_from_slice(&[fixed(0.9642), fixed(1.0), fixed(0.8249)].concat());
    [header, table, data].concat()
}

fn xmp(level: Level) -> Vec<u8> {
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
         <x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
         <rdf:Description rdf:about=\"\" xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\">\
         <pdfaid:part>{}</pdfaid:part><pdfaid:conformance>B</pdfaid:conformance></rdf:Description>\n\
         </rdf:RDF></x:xmpmeta>\n<?xpacket end=\"w\"?>",
        level.part()
    )
    .into_bytes()
}

/// Tira ações automáticas, JavaScript e, no 1b e 2b, os anexos.
fn clean(doc: &mut Document, level: Level) {
    let forbidden_actions: [&[u8]; 6] = [b"JavaScript", b"Launch", b"Sound", b"Movie", b"ResetForm", b"ImportData"];
    let bad: Vec<ObjectId> = doc
        .objects
        .iter()
        .filter(|(_, o)| {
            o.as_dict().is_ok_and(|d| d.get(b"S").and_then(Object::as_name).is_ok_and(|s| forbidden_actions.contains(&s)))
        })
        .map(|(&id, _)| id)
        .collect();
    for id in bad {
        doc.objects.insert(id, Object::Null);
    }
    for object in doc.objects.values_mut() {
        let dict = match object {
            Object::Dictionary(d) => d,
            Object::Stream(s) => &mut s.dict,
            _ => continue,
        };
        dict.remove(b"AA");
        dict.remove(b"JavaScript");
        dict.remove(b"NeedAppearances");
        dict.remove(b"XFA");
        if level != Level::A3b {
            dict.remove(b"EmbeddedFiles");
        }
        if dict.get(b"A").and_then(Object::as_dict).is_ok_and(|a| {
            a.get(b"S").and_then(Object::as_name).is_ok_and(|s| forbidden_actions.contains(&s))
        }) {
            dict.remove(b"A");
        }
        // Anotações precisam ser visíveis e imprimíveis.
        if name_is(dict, b"Type", b"Annot") && !name_is(dict, b"Subtype", b"Popup") {
            let flags = dict.get(b"F").and_then(Object::as_i64).unwrap_or(0);
            dict.set("F", (flags | 4) & !(1 | 2 | 32 | 256));
        }
        // Interpolação de imagem não é permitida.
        if name_is(dict, b"Subtype", b"Image") {
            dict.remove(b"Interpolate");
        }
        // Fonte CID TrueType precisa declarar o CIDToGIDMap (6.3.3.2 no
        // PDF/A-1, 6.2.11.3.2 no PDF/A-2 e 3). Sem ele vale Identity, que é o
        // que o PDFium grava nas fontes que cria: declarar não muda o desenho.
        if name_is(dict, b"Subtype", b"CIDFontType2") && !dict.has(b"CIDToGIDMap") {
            dict.set("CIDToGIDMap", Object::Name(b"Identity".to_vec()));
        }
    }
}

fn declare(doc: &mut Document, level: Level) -> Result<Vec<u8>, PdfError> {
    let profile = doc.add_object(Stream::new(dictionary! { "N" => 3 }, srgb_profile()));
    let label = Object::String(b"sRGB IEC61966-2.1".to_vec(), StringFormat::Literal);
    let intent = doc.add_object(dictionary! {
        "Type" => "OutputIntent", "S" => "GTS_PDFA1",
        "OutputConditionIdentifier" => label.clone(), "Info" => label,
        "DestOutputProfile" => profile,
    });
    let metadata = doc.add_object(
        Stream::new(dictionary! { "Type" => "Metadata", "Subtype" => "XML" }, xmp(level)).with_compression(false),
    );
    let root = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(failed)?;
    let catalog = doc.get_dictionary_mut(root).map_err(failed)?;
    catalog.set("OutputIntents", vec![intent.into()]);
    catalog.set("Metadata", metadata);
    catalog.remove(b"OpenAction");
    catalog.remove(b"OCProperties");
    // O dicionário de informações precisaria repetir o XMP: melhor não ter.
    doc.trailer.remove(b"Info");
    if !doc.trailer.has(b"ID") {
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(failed)?;
        let id = Object::String(random.to_vec(), StringFormat::Hexadecimal);
        doc.trailer.set("ID", vec![id.clone(), id]);
    }
    doc.version = if level == Level::A1b { "1.4" } else { "1.7" }.into();
    doc.reference_table.cross_reference_type = lopdf::xref::XrefType::CrossReferenceTable;
    doc.prune_objects();
    crate::edit::save(doc)
}

/// Reprocessa com o Ghostscript, que incorpora as fontes que faltam.
fn with_ghostscript(program: &Path, bytes: &[u8], level: Level) -> Result<Vec<u8>, PdfError> {
    let work = TempDir::new()?;
    let input = write_temp(&work, "entrada.pdf", bytes)?;
    let output = work.0.join("saida.pdf");
    let mut command = Command::new(program);
    command
        .args(["-dSAFER", "-dBATCH", "-dNOPAUSE", "-dQUIET", "-sDEVICE=pdfwrite", "-dEmbedAllFonts=true"])
        .arg(format!("-dPDFA={}", level.part()))
        .args(["-sColorConversionStrategy=RGB", "-dPDFACompatibilityPolicy=1"])
        .arg(format!("-sOutputFile={}", output.display()))
        .arg(input);
    run(command)?;
    std::fs::read(output).map_err(|_| failed("o Ghostscript não gerou o arquivo"))
}

/// Define o perfil de saída CMYK que o Ghostscript traz embutido.
const PDFX_DEF: &str = "%!
[/_objdef {icc_PDFX} /type /stream /OBJ pdfmark
[{icc_PDFX} << /N 4 >> /PUT pdfmark
[{icc_PDFX} (%rom%iccprofiles/default_cmyk.icc) (r) file /PUT pdfmark
[/_objdef {OutputIntent_PDFX} /type /dict /OBJ pdfmark
[{OutputIntent_PDFX} << /Type /OutputIntent /S /GTS_PDFX /OutputCondition (CMYK) /Info (Ghostscript default CMYK) /OutputConditionIdentifier (Custom) /RegistryName (http://www.color.org) /DestOutputProfile {icc_PDFX} >> /PUT pdfmark
[{Catalog} << /OutputIntents [ {OutputIntent_PDFX} ] >> /PUT pdfmark
";

/// PDF/X: o Ghostscript converte as cores para CMYK, incorpora as fontes,
/// desenha as anotações na página e, no X-1a, achata a transparência. Depois
/// completam-se as chaves de identificação que ele não grava.
fn to_pdfx(bytes: &[u8], level: Level) -> Result<Vec<u8>, PdfError> {
    let gs = find_program(&["gswin64c", "gs"], &[]).ok_or(PdfError::ConverterMissing)?;
    let x1a = level == Level::X1a;
    let work = TempDir::new()?;
    let input = write_temp(&work, "entrada.pdf", bytes)?;
    let def = write_temp(&work, "pdfx_def.ps", PDFX_DEF.as_bytes())?;
    let output = work.0.join("saida.pdf");
    let mut command = Command::new(gs);
    command
        .args(["-dSAFER", "-dBATCH", "-dNOPAUSE", "-dQUIET", "-sDEVICE=pdfwrite"])
        .arg(if x1a { "-dPDFX=3" } else { "-dPDFX=4" })
        .arg(if x1a { "-dCompatibilityLevel=1.3" } else { "-dCompatibilityLevel=1.6" })
        .args(["-dPreserveAnnots=false", "-dEmbedAllFonts=true", "-dSubsetFonts=true"])
        .args(["-sColorConversionStrategy=CMYK", "-sProcessColorModel=DeviceCMYK"])
        .arg(format!("-sOutputFile={}", output.display()))
        .arg(def)
        .arg(input);
    run(command)?;
    let converted = std::fs::read(output).map_err(|_| failed("o Ghostscript não gerou o arquivo"))?;
    let mut doc = crate::edit::load(&converted)?;

    for object in doc.objects.values_mut() {
        let dict = match object {
            Object::Dictionary(d) => d,
            Object::Stream(s) => &mut s.dict,
            _ => continue,
        };
        dict.remove(b"AA");
        dict.remove(b"JavaScript");
        dict.remove(b"EmbeddedFiles");
        // TrimBox e ArtBox juntas não são permitidas: fica a TrimBox.
        if dict.has(b"TrimBox") {
            dict.remove(b"ArtBox");
        }
    }
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for page in pages {
        let dict = doc.get_dictionary_mut(page).map_err(failed)?;
        dict.remove(b"Annots");
        if !dict.has(b"TrimBox") {
            if let Ok(media) = dict.get(b"MediaBox").cloned() {
                dict.set("TrimBox", media);
            }
        }
    }
    let version = if x1a { "PDF/X-1a:2001" } else { "PDF/X-4" };
    let text = |s: &str| Object::String(s.as_bytes().to_vec(), StringFormat::Literal);
    let info_id = match doc.trailer.get(b"Info").and_then(Object::as_reference) {
        Ok(id) => id,
        Err(_) => {
            let id = doc.add_object(Dictionary::new());
            doc.trailer.set("Info", id);
            id
        }
    };
    let info = doc.get_dictionary_mut(info_id).map_err(failed)?;
    info.set("GTS_PDFXVersion", text(version));
    if x1a {
        info.set("GTS_PDFXConformance", text(version));
    }
    info.set("Trapped", Object::Name(b"False".to_vec()));
    if !info.get(b"Title").and_then(Object::as_str).is_ok_and(|t| !t.is_empty()) {
        info.set("Title", text("Documento"));
    }
    let root = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(failed)?;
    let catalog = doc.get_dictionary_mut(root).map_err(failed)?;
    catalog.remove(b"OpenAction");
    catalog.remove(b"AcroForm");
    doc.version = if x1a { "1.3" } else { "1.6" }.into();
    doc.reference_table.cross_reference_type = lopdf::xref::XrefType::CrossReferenceTable;
    doc.prune_objects();
    crate::edit::save(&mut doc)
}

pub fn convert(bytes: &[u8], level: Level) -> Result<Vec<u8>, PdfError> {
    if matches!(level, Level::X1a | Level::X4) {
        return to_pdfx(bytes, level);
    }
    let mut doc = crate::edit::load(bytes)?;
    let missing = missing_fonts(&doc);
    if !missing.is_empty() || (level == Level::A1b && has_transparency(&doc)) {
        match find_program(&["gswin64c", "gs"], &[]) {
            Some(gs) => doc = crate::edit::load(&with_ghostscript(&gs, bytes, level)?)?,
            None if !missing.is_empty() => return Err(PdfError::ArchiveFonts(missing.join(", "))),
            None => return Err(PdfError::ArchiveTransparency),
        }
    }
    clean(&mut doc, level);
    declare(&mut doc, level)
}
