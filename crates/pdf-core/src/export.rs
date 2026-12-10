// SPDX-License-Identifier: GPL-3.0-or-later
//! Escrita dos formatos de exportação: TXT, HTML, RTF, DOCX, XLSX e PPTX.

use std::io::{Cursor, Write};

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::error::PdfError;
use crate::layout::{self, Block, Layout, Line, PageData, Span};

/// Unidades do Office por ponto: vigésimos de ponto e EMU.
const TWIPS: f32 = 20.0;
const EMU: f32 = 12_700.0;

fn failed(e: impl std::fmt::Display) -> PdfError {
    PdfError::Save(e.to_string())
}

/// Escapa texto para XML e HTML, descartando caracteres de controle.
fn xml(text: &str) -> String {
    text.chars()
        .filter(|&c| c >= ' ' || matches!(c, '\n' | '\t'))
        .filter(|&c| c != '\u{fffe}' && c != '\u{ffff}')
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn plain(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}

pub fn text(layout: &Layout) -> String {
    let mut out = String::new();
    for (n, page) in layout.pages.iter().enumerate() {
        if n > 0 {
            out.push('\u{c}');
            out.push('\n');
        }
        for block in &page.blocks {
            match block {
                Block::Title(s) | Block::Heading(s) | Block::Paragraph { spans: s, .. } => {
                    out += &plain(s);
                    out += "\n\n";
                }
                Block::ListItem { spans, .. } => out += &format!("- {}\n", plain(spans)),
                Block::Table(rows, _) => {
                    for row in rows {
                        out += &row.join("\t");
                        out.push('\n');
                    }
                    out.push('\n');
                }
                Block::Picture(_) => {}
            }
        }
    }
    out
}

fn base64(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let mut b = [0u8; 3];
        b[..chunk.len()].copy_from_slice(chunk);
        let n = u32::from_be_bytes([0, b[0], b[1], b[2]]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn html_spans(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|s| {
            let mut t = xml(&s.text);
            if s.bold {
                t = format!("<b>{t}</b>");
            }
            if s.italic {
                t = format!("<i>{t}</i>");
            }
            if s.color == "#000000" { t } else { format!("<span style=\"color:{}\">{t}</span>", s.color) }
        })
        .collect()
}

pub fn html(layout: &Layout, pages: &[PageData], title: &str) -> String {
    let mut out = format!(
        "<!DOCTYPE html>\n<html lang=\"pt-BR\">\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n\
         <style>body{{font-family:sans-serif;max-width:46rem;margin:2rem auto;padding:0 1rem;line-height:1.5}}\
         table{{border-collapse:collapse}}td{{border:1px solid #999;padding:4px 8px}}img{{max-width:100%}}</style>\n\
         </head>\n<body>\n",
        xml(title)
    );
    for (page, data) in layout.pages.iter().zip(pages) {
        out += "<section>\n";
        let mut list: Option<&str> = None;
        for block in &page.blocks {
            let wanted = match block {
                Block::ListItem { numbered, .. } => Some(if *numbered { "ol" } else { "ul" }),
                _ => None,
            };
            if list != wanted {
                if let Some(tag) = list {
                    out += &format!("</{tag}>\n");
                }
                if let Some(tag) = wanted {
                    out += &format!("<{tag}>\n");
                }
                list = wanted;
            }
            match block {
                Block::Title(s) => out += &format!("<h1>{}</h1>\n", html_spans(s)),
                Block::Heading(s) => out += &format!("<h2>{}</h2>\n", html_spans(s)),
                Block::Paragraph { spans, centered } => {
                    let style = if *centered { " style=\"text-align:center\"" } else { "" };
                    out += &format!("<p{style}>{}</p>\n", html_spans(spans));
                }
                Block::ListItem { spans, .. } => out += &format!("<li>{}</li>\n", html_spans(spans)),
                Block::Table(rows, _) => {
                    out += "<table>\n";
                    for row in rows {
                        let cells: String = row.iter().map(|c| format!("<td>{}</td>", xml(c))).collect();
                        out += &format!("<tr>{cells}</tr>\n");
                    }
                    out += "</table>\n";
                }
                Block::Picture(i) => {
                    let p = &data.pictures[*i];
                    out += &format!(
                        "<p><img alt=\"\" width=\"{}\" src=\"data:image/png;base64,{}\"></p>\n",
                        (p.rect[2] * 96.0 / 72.0) as u32,
                        base64(&p.png)
                    );
                }
            }
        }
        if let Some(tag) = list {
            out += &format!("</{tag}>\n");
        }
        out += "</section>\n";
    }
    out + "</body>\n</html>\n"
}

fn rtf_text(text: &str) -> String {
    let mut out = String::new();
    for unit in text.encode_utf16() {
        match unit {
            0x5c | 0x7b | 0x7d => {
                out.push('\\');
                out.push(unit as u8 as char);
            }
            0x20..=0x7e => out.push(unit as u8 as char),
            0x09 => out += "\\tab ",
            _ if unit < 0x20 => {}
            _ => out += &format!("\\u{}?", unit as i16),
        }
    }
    out
}

fn rtf_spans(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|s| {
            let mut mark = format!("\\fs{}", (s.size * 2.0).round() as u32);
            if s.bold {
                mark += "\\b";
            }
            if s.italic {
                mark += "\\i";
            }
            format!("{{{mark} {}}}", rtf_text(&s.text))
        })
        .collect()
}

pub fn rtf(layout: &Layout) -> String {
    let mut out = String::from("{\\rtf1\\ansi\\uc1\\deff0{\\fonttbl{\\f0 Calibri;}}\n");
    for (n, page) in layout.pages.iter().enumerate() {
        if n > 0 {
            out += "\\page\n";
        }
        for block in &page.blocks {
            match block {
                Block::Title(s) | Block::Heading(s) => out += &format!("\\pard\\sa160\\b {}\\b0\\par\n", rtf_spans(s)),
                Block::Paragraph { spans, centered } => {
                    let align = if *centered { "\\qc" } else { "" };
                    out += &format!("\\pard{align}\\sa120 {}\\par\n", rtf_spans(spans));
                }
                Block::ListItem { spans, .. } => {
                    out += &format!("\\pard\\fi-280\\li560 \\bullet\\tab {}\\par\n", rtf_spans(spans));
                }
                Block::Table(rows, _) => {
                    for row in rows {
                        out += "\\trowd";
                        for i in 0..row.len() {
                            out += &format!("\\clbrdrt\\brdrs\\clbrdrb\\brdrs\\clbrdrl\\brdrs\\clbrdrr\\brdrs\\cellx{}", 9000 * (i + 1) / row.len());
                        }
                        for cell in row {
                            out += &format!("\\pard\\intbl {}\\cell", rtf_text(cell));
                        }
                        out += "\\row\n";
                    }
                }
                Block::Picture(_) => {}
            }
        }
    }
    out + "}"
}

// ---- Pacotes do Office ----------------------------------------------------

struct Package {
    zip: ZipWriter<Cursor<Vec<u8>>>,
}

impl Package {
    fn new() -> Self {
        Self { zip: ZipWriter::new(Cursor::new(Vec::new())) }
    }

    fn file(&mut self, name: &str, content: &[u8]) -> Result<(), PdfError> {
        self.zip.start_file(name, SimpleFileOptions::default()).map_err(failed)?;
        self.zip.write_all(content).map_err(failed)
    }

    fn part(&mut self, name: &str, body: &str) -> Result<(), PdfError> {
        self.file(name, format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n{body}").as_bytes())
    }

    fn finish(self) -> Result<Vec<u8>, PdfError> {
        Ok(self.zip.finish().map_err(failed)?.into_inner())
    }
}

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const OFFICE: &str = "application/vnd.openxmlformats-officedocument";

fn relationships(items: &[(String, &str, String)]) -> String {
    let rows: String = items
        .iter()
        .map(|(id, kind, target)| format!("<Relationship Id=\"{id}\" Type=\"{REL}/{kind}\" Target=\"{target}\"/>"))
        .collect();
    format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rows}</Relationships>")
}

fn content_types(overrides: &[(String, String)]) -> String {
    let rows: String = overrides
        .iter()
        .map(|(part, kind)| format!("<Override PartName=\"{part}\" ContentType=\"{kind}\"/>"))
        .collect();
    format!(
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Default Extension=\"png\" ContentType=\"image/png\"/>\
         <Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>{rows}</Types>"
    )
}

// ---- Word -----------------------------------------------------------------

const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
    xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
    xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
    xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
    xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\" \
    xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"";

/// `flowing`: troca texto claro por preto, pois não há fundo.
fn run(span: &Span, spacing: Option<i32>, flowing: bool) -> String {
    let font = xml(&span.font);
    let mut props = format!("<w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\" w:cs=\"{font}\"/>");
    if span.bold {
        props += "<w:b/>";
    }
    if span.italic {
        props += "<w:i/>";
    }
    // No texto corrido não há fundo: texto claro ficaria invisível.
    let light = u32::from_str_radix(span.color.trim_start_matches('#'), 16)
        .is_ok_and(|c| (c >> 16 & 255) + (c >> 8 & 255) + (c & 255) > 660);
    if span.color != "#000000" && !(light && flowing) {
        props += &format!("<w:color w:val=\"{}\"/>", span.color.trim_start_matches('#'));
    }
    if let Some(value) = spacing {
        props += &format!("<w:spacing w:val=\"{value}\"/>");
    }
    props += &format!("<w:sz w:val=\"{}\"/>", (span.size * 2.0).round() as u32);
    format!("<w:r><w:rPr>{props}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", xml(&span.text))
}

fn paragraph(props: &str, spans: &[Span]) -> String {
    format!("<w:p><w:pPr>{props}</w:pPr>{}</w:p>", spans.iter().map(|s| run(s, None, true)).collect::<String>())
}

fn drawing(id: usize, relation: &str, width: f32, height: f32) -> String {
    let (cx, cy) = ((width * EMU) as i64, (height * EMU) as i64);
    format!(
        "<w:r><w:drawing><wp:inline><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{id}\" name=\"Imagem {id}\"/>\
         <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic>\
         <pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"img{id}.png\"/><pic:cNvPicPr/></pic:nvPicPr>\
         <pic:blipFill><a:blip r:embed=\"{relation}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
         <pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>\
         </wp:inline></w:drawing></w:r>"
    )
}

fn word_table(rows: &[Vec<String>], width: f32, size: f32) -> String {
    let half_points = (size.clamp(5.0, 12.0) * 2.0).round() as u32;
    let columns = rows.first().map_or(1, Vec::len).max(1);
    let cell_width = (width * TWIPS) as i64 / columns as i64;
    let border = |side: &str| format!("<w:{side} w:val=\"single\" w:sz=\"4\" w:color=\"808080\"/>");
    let borders: String = ["top", "left", "bottom", "right", "insideH", "insideV"].map(border).concat();
    let grid = format!("<w:gridCol w:w=\"{cell_width}\"/>").repeat(columns);
    let body: String = rows
        .iter()
        .map(|row| {
            let cells: String = row
                .iter()
                .map(|c| {
                    format!(
                        "<w:tc><w:tcPr><w:tcW w:w=\"{cell_width}\" w:type=\"dxa\"/></w:tcPr>\
                         <w:p><w:pPr><w:spacing w:after=\"0\"/></w:pPr><w:r><w:rPr><w:sz w:val=\"{half_points}\"/></w:rPr>\
                         <w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:tc>",
                        xml(c)
                    )
                })
                .collect();
            format!("<w:tr>{cells}</w:tr>")
        })
        .collect();
    format!("<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblBorders>{borders}</w:tblBorders></w:tblPr><w:tblGrid>{grid}</w:tblGrid>{body}</w:tbl><w:p/>")
}

/// Texto corrido, com estilos, listas e tabelas reais.
pub fn docx(layout: &Layout, pages: &[PageData]) -> Result<Vec<u8>, PdfError> {
    let mut package = Package::new();
    let mut relations = vec![
        ("rId1".to_string(), "styles", "styles.xml".to_string()),
        ("rId2".to_string(), "numbering", "numbering.xml".to_string()),
    ];
    let first = pages.first().ok_or(PdfError::PageOutOfRange)?;
    let margin = 56.0_f32.min(first.width * 0.1);
    let mut body = String::new();
    let mut images = 0;

    for (n, (page, data)) in layout.pages.iter().zip(pages).enumerate() {
        if n > 0 {
            body += "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>";
        }
        let mut picture = |i: usize, relations: &mut Vec<_>, package: &mut Package| -> Result<String, PdfError> {
            let p = &data.pictures[i];
            images += 1;
            package.file(&format!("word/media/img{images}.png"), &p.png)?;
            let id = format!("rImg{images}");
            relations.push((id.clone(), "image", format!("media/img{images}.png")));
            let scale = ((data.width - 2.0 * margin) / p.rect[2]).min(1.0);
            Ok(format!("<w:p>{}</w:p>", drawing(images, &id, p.rect[2] * scale, p.rect[3] * scale)))
        };
        for block in &page.blocks {
            match block {
                Block::Title(s) => body += &paragraph("<w:pStyle w:val=\"Heading1\"/>", s),
                Block::Heading(s) => body += &paragraph("<w:pStyle w:val=\"Heading2\"/>", s),
                Block::Paragraph { spans, centered } => {
                    body += &paragraph(if *centered { "<w:jc w:val=\"center\"/>" } else { "" }, spans);
                }
                Block::ListItem { spans, numbered } => {
                    let list = if *numbered { 2 } else { 1 };
                    let props = format!("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"{list}\"/></w:numPr>");
                    body += &paragraph(&props, spans);
                }
                Block::Table(rows, size) => body += &word_table(rows, data.width - 2.0 * margin, *size),
                Block::Picture(i) => body += &picture(*i, &mut relations, &mut package)?,
            }
        }
    }

    let mut section = String::new();
    let mut overrides = word_overrides();
    for (kind, tag, text) in [("header", "hdr", &layout.header), ("footer", "ftr", &layout.footer)] {
        if text.is_empty() {
            continue;
        }
        package.part(
            &format!("word/{kind}1.xml"),
            &format!("<w:{tag} {W}><w:p><w:r><w:t>{}</w:t></w:r></w:p></w:{tag}>", xml(text)),
        )?;
        let id = format!("r{kind}");
        relations.push((id.clone(), kind, format!("{kind}1.xml")));
        overrides.push((format!("/word/{kind}1.xml"), format!("{OFFICE}.wordprocessingml.{kind}+xml")));
        section += &format!("<w:{kind}Reference w:type=\"default\" r:id=\"{id}\"/>");
    }
    let orientation = if first.width > first.height { " w:orient=\"landscape\"" } else { "" };
    let m = (margin * TWIPS) as i64;
    section += &format!(
        "<w:pgSz w:w=\"{}\" w:h=\"{}\"{orientation}/><w:pgMar w:top=\"{m}\" w:right=\"{m}\" w:bottom=\"{m}\" \
         w:left=\"{m}\" w:header=\"360\" w:footer=\"360\" w:gutter=\"0\"/>",
        (first.width * TWIPS) as i64,
        (first.height * TWIPS) as i64
    );
    package.part("word/document.xml", &format!("<w:document {W}><w:body>{body}<w:sectPr>{section}</w:sectPr></w:body></w:document>"))?;

    word_package(package, &relations, &overrides)
}

/// Trechos de uma linha em Markdown simples: `**negrito**` e `*itálico*`.
fn markdown_runs(line: &str) -> String {
    let mut out = String::new();
    let (mut bold, mut italic) = (false, false);
    let mut text = String::new();
    let flush = |text: &mut String, out: &mut String, bold: bool, italic: bool| {
        if !text.is_empty() {
            let props = format!("{}{}", if bold { "<w:b/>" } else { "" }, if italic { "<w:i/>" } else { "" });
            *out += &format!("<w:r><w:rPr>{props}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", xml(text));
            text.clear();
        }
    };
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '*' && chars.peek() == Some(&'*') {
            chars.next();
            flush(&mut text, &mut out, bold, italic);
            bold = !bold;
        } else if c == '*' {
            flush(&mut text, &mut out, bold, italic);
            italic = !italic;
        } else {
            text.push(c);
        }
    }
    flush(&mut text, &mut out, bold, italic);
    out
}

/// Documento do Word (A4) a partir de Markdown simples: títulos `#`, `##` e
/// `###`, listas com hífen, asterisco ou número, negrito e itálico.
pub fn docx_markdown(markdown: &str) -> Result<Vec<u8>, PdfError> {
    let mut body = String::new();
    for line in markdown.lines() {
        let line = line.trim_end();
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        let numbered = trimmed.split_once(". ").filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        let (props, text) = if let Some(t) = trimmed.strip_prefix("# ") {
            ("<w:pStyle w:val=\"Heading1\"/>".to_string(), t)
        } else if let Some(t) = trimmed.strip_prefix("## ").or_else(|| trimmed.strip_prefix("### ")) {
            ("<w:pStyle w:val=\"Heading2\"/>".to_string(), t)
        } else if let Some(t) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            ("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>".to_string(), t)
        } else if let Some((_, t)) = numbered {
            ("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"2\"/></w:numPr>".to_string(), t)
        } else {
            (String::new(), trimmed)
        };
        body += &format!("<w:p><w:pPr>{props}</w:pPr>{}</w:p>", markdown_runs(text));
    }
    let section = "<w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" \
                   w:left=\"1134\" w:header=\"360\" w:footer=\"360\" w:gutter=\"0\"/>";
    let mut package = Package::new();
    package.part("word/document.xml", &format!("<w:document {W}><w:body>{body}<w:sectPr>{section}</w:sectPr></w:body></w:document>"))?;
    let relations = [
        ("rId1".to_string(), "styles", "styles.xml".to_string()),
        ("rId2".to_string(), "numbering", "numbering.xml".to_string()),
    ];
    word_package(package, &relations, &word_overrides())
}

fn word_overrides() -> Vec<(String, String)> {
    ["document.main", "styles", "numbering"]
        .map(|kind| {
            let part = kind.split('.').next().unwrap_or(kind);
            (format!("/word/{part}.xml"), format!("{OFFICE}.wordprocessingml.{kind}+xml"))
        })
        .to_vec()
}

/// Estilos, numeração e índices comuns aos dois tipos de documento.
fn word_package(
    mut package: Package,
    relations: &[(String, &str, String)],
    overrides: &[(String, String)],
) -> Result<Vec<u8>, PdfError> {
    let style = |id: &str, name: &str, size: u32, level: u32| {
        format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/>\
             <w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"120\" w:after=\"60\"/>\
             <w:outlineLvl w:val=\"{level}\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"{size}\"/></w:rPr></w:style>"
        )
    };
    package.part(
        "word/styles.xml",
        &format!(
            "<w:styles {W}><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/>\
             <w:qFormat/><w:pPr><w:spacing w:after=\"60\"/></w:pPr><w:rPr><w:sz w:val=\"20\"/></w:rPr></w:style>{}{}</w:styles>",
            style("Heading1", "heading 1", 32, 0),
            style("Heading2", "heading 2", 26, 1)
        ),
    )?;
    let list = |id: u32, format: &str, text: &str| {
        format!(
            "<w:abstractNum w:abstractNumId=\"{id}\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/>\
             <w:lvlText w:val=\"{text}\"/><w:pPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr></w:lvl></w:abstractNum>"
        )
    };
    package.part(
        "word/numbering.xml",
        &format!(
            "<w:numbering {W}>{}{}<w:num w:numId=\"1\"><w:abstractNumId w:val=\"1\"/></w:num>\
             <w:num w:numId=\"2\"><w:abstractNumId w:val=\"2\"/></w:num></w:numbering>",
            list(1, "bullet", "•"),
            list(2, "decimal", "%1.")
        ),
    )?;
    package.part("word/_rels/document.xml.rels", &relationships(relations))?;
    package.part("_rels/.rels", &relationships(&[("rId1".into(), "officeDocument", "word/document.xml".into())]))?;
    package.part("[Content_Types].xml", &content_types(overrides))?;
    package.finish()
}

// ---- Word igual ao original -------------------------------------------------

/// Trechos de uma linha separados por espaços largos (colunas de tabela).
fn segments(line: Line) -> Vec<Vec<Span>> {
    let mut out: Vec<Vec<Span>> = Vec::new();
    let mut end = f32::MIN;
    for mut span in line.spans {
        let right = span.rect[0] + span.rect[2];
        if out.is_empty() || span.rect[0] - end > span.size {
            span.text = span.text.trim_start().to_string();
            out.push(vec![span]);
        } else if let Some(last) = out.last_mut() {
            last.push(span);
        }
        end = right;
    }
    out
}

/// Bloco de linhas alinhadas à esquerda, com o mesmo corpo e entrelinha.
struct TextBox {
    x: f32,
    size: f32,
    first: f32,
    last: f32,
    pitch: Option<f32>,
    width: f32,
    lines: Vec<Vec<Span>>,
    stack: bool,
}

fn text_boxes(spans: &[Span]) -> Vec<TextBox> {
    let level: Vec<Span> = spans.iter().filter(|s| s.baseline.is_some()).cloned().collect();
    let mut boxes: Vec<TextBox> = Vec::new();
    for line in layout::lines(&level) {
        let parts = segments(line);
        let edges: Vec<(f32, f32)> = parts
            .iter()
            .map(|p| (p[0].rect[0], p.iter().map(|s| s.rect[0] + s.rect[2]).fold(0.0, f32::max)))
            .collect();
        for (n, segment) in parts.into_iter().enumerate() {
            // Pedaços de uma linha justificada ficam cada um na sua caixa:
            // empilhá-los com outras linhas deslocaria as palavras.
            let near = segment[0].size * 4.0;
            let alone = (n == 0 || edges[n].0 - edges[n - 1].1 > near)
                && edges.get(n + 1).is_none_or(|next| next.0 - edges[n].1 > near);
            let x = segment[0].rect[0];
            let size = segment.iter().map(|s| s.size).fold(0.0, f32::max);
            let baseline = segment[0].baseline.unwrap_or(segment[0].rect[1] + size);
            let width = segment.iter().map(|s| s.rect[0] + s.rect[2]).fold(x, f32::max) - x;
            let found = boxes.iter_mut().rev().filter(|_| alone).find(|b| {
                let step = baseline - b.last;
                b.stack
                    && (b.x - x).abs() < 1.5
                    && (b.size - size).abs() < 0.6
                    && step > size * 0.9
                    && step < size * 1.9
                    && b.pitch.is_none_or(|p| (b.first + p * b.lines.len() as f32 - baseline).abs() < 0.7)
            });
            match found {
                Some(b) => {
                    b.pitch = Some((baseline - b.first) / b.lines.len() as f32);
                    b.last = baseline;
                    b.width = b.width.max(width);
                    b.lines.push(segment);
                }
                None => boxes.push(TextBox {
                    x,
                    size,
                    first: baseline,
                    last: baseline,
                    pitch: None,
                    width,
                    lines: vec![segment],
                    stack: alone,
                }),
            }
        }
    }
    boxes
}

/// Objeto preso a uma posição da página.
fn anchor(id: usize, rect: [f32; 4], behind: bool, kind: &str, graphic: &str) -> String {
    let [x, y, w, h] = rect.map(|v| (v * EMU) as i64);
    format!(
        "<w:r><w:drawing><wp:anchor distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\" simplePos=\"0\" relativeHeight=\"{id}\" \
         behindDoc=\"{}\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/>\
         <wp:positionH relativeFrom=\"page\"><wp:posOffset>{x}</wp:posOffset></wp:positionH>\
         <wp:positionV relativeFrom=\"page\"><wp:posOffset>{y}</wp:posOffset></wp:positionV>\
         <wp:extent cx=\"{w}\" cy=\"{h}\"/><wp:wrapNone/><wp:docPr id=\"{id}\" name=\"Objeto {id}\"/>\
         <a:graphic><a:graphicData uri=\"{kind}\">{graphic}</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>",
        u8::from(behind)
    )
}

fn box_xml(id: usize, text: &TextBox) -> String {
    // Proporção da Segoe UI e semelhantes: altura 1,33 e ascendente a 81%.
    let pitch = text.pitch.unwrap_or(text.size * 1.33);
    let rect = [
        text.x,
        text.first - pitch * 0.5 - text.size * 0.41,
        text.width * 1.1 + text.size,
        pitch * text.lines.len() as f32 + 2.0,
    ];
    let paragraphs: String = text
        .lines
        .iter()
        .map(|line| {
            let runs: String = line
                .iter()
                .map(|s| {
                    let spacing = (s.spacing * TWIPS).round() as i32;
                    run(s, if spacing == 0 { None } else { Some(spacing) }, false)
                })
                .collect();
            format!(
                "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"{}\" w:lineRule=\"exact\"/></w:pPr>{runs}</w:p>",
                (pitch * TWIPS).round() as i64
            )
        })
        .collect();
    let (cx, cy) = ((rect[2] * EMU) as i64, (rect[3] * EMU) as i64);
    let shape = format!(
        "<wps:wsp><wps:cNvSpPr txBox=\"1\"/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></wps:spPr>\
         <wps:txbx><w:txbxContent>{paragraphs}</w:txbxContent></wps:txbx>\
         <wps:bodyPr wrap=\"none\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\"><a:noAutofit/></wps:bodyPr></wps:wsp>"
    );
    anchor(id, rect, false, "http://schemas.microsoft.com/office/word/2010/wordprocessingShape", &shape)
}

/// Cada página do PDF vira uma página: os desenhos e imagens ficam ao fundo e
/// o texto, editável, em caixas nas posições originais.
pub fn docx_faithful(pages: &[PageData]) -> Result<Vec<u8>, PdfError> {
    let mut package = Package::new();
    let mut relations = vec![
        ("rId1".to_string(), "styles", "styles.xml".to_string()),
        ("rId2".to_string(), "numbering", "numbering.xml".to_string()),
    ];
    let mut body = String::new();
    let mut id = 0;
    for (n, page) in pages.iter().enumerate() {
        let mut anchors = String::new();
        if let Some((data, extension)) = &page.background {
            id += 1;
            let name = format!("fundo{n}.{extension}");
            package.file(&format!("word/media/{name}"), data)?;
            relations.push((format!("rFundo{n}"), "image", format!("media/{name}")));
            let (cx, cy) = ((page.width * EMU) as i64, (page.height * EMU) as i64);
            let picture = format!(
                "<pic:pic><pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"{name}\"/><pic:cNvPicPr/></pic:nvPicPr>\
                 <pic:blipFill><a:blip r:embed=\"rFundo{n}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
                 <pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>\
                 <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"
            );
            let rect = [0.0, 0.0, page.width, page.height];
            anchors += &anchor(id, rect, true, "http://schemas.openxmlformats.org/drawingml/2006/picture", &picture);
        }
        for text in text_boxes(&page.spans) {
            id += 1;
            anchors += &box_xml(id, &text);
        }
        let orientation = if page.width > page.height { " w:orient=\"landscape\"" } else { "" };
        let section = format!(
            "<w:sectPr><w:pgSz w:w=\"{}\" w:h=\"{}\"{orientation}/><w:pgMar w:top=\"0\" w:right=\"0\" w:bottom=\"0\" \
             w:left=\"0\" w:header=\"0\" w:footer=\"0\" w:gutter=\"0\"/></w:sectPr>",
            (page.width * TWIPS) as i64,
            (page.height * TWIPS) as i64
        );
        // Cada página é uma seção; a última fecha o corpo do documento.
        let spacing = "<w:spacing w:before=\"0\" w:after=\"0\"/>";
        if n + 1 < pages.len() {
            body += &format!("<w:p><w:pPr>{spacing}{section}</w:pPr>{anchors}</w:p>");
        } else {
            body += &format!("<w:p><w:pPr>{spacing}</w:pPr>{anchors}</w:p>{section}");
        }
    }
    package.part("word/document.xml", &format!("<w:document {W}><w:body>{body}</w:body></w:document>"))?;
    word_package(package, &relations, &word_overrides())
}

// ---- Excel ----------------------------------------------------------------

fn column_name(mut i: usize) -> String {
    let mut name = String::new();
    loop {
        name.insert(0, (b'A' + (i % 26) as u8) as char);
        if i < 26 {
            return name;
        }
        i = i / 26 - 1;
    }
}

/// Número no formato brasileiro, para virar célula numérica.
fn number(text: &str) -> Option<f64> {
    let t = text.trim();
    let digits = t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-'));
    // Zeros à esquerda (códigos, CEP) continuam como texto.
    if !digits || (t.len() > 1 && t.starts_with('0') && !t.starts_with("0,")) {
        return None;
    }
    t.replace('.', "").replace(',', ".").parse().ok()
}

/// Uma planilha por página, com as colunas deduzidas do alinhamento.
pub fn xlsx(pages: &[PageData]) -> Result<Vec<u8>, PdfError> {
    let mut package = Package::new();
    let mut overrides =
        vec![("/xl/workbook.xml".to_string(), format!("{OFFICE}.spreadsheetml.sheet.main+xml"))];
    let mut relations = Vec::new();
    let mut sheets = String::new();
    for (n, page) in pages.iter().enumerate() {
        let id = n + 1;
        let mut data = String::new();
        for (r, row) in layout::table(&layout::lines(&page.spans)).iter().enumerate() {
            let cells: String = row
                .iter()
                .enumerate()
                .filter(|(_, v)| !v.is_empty())
                .map(|(c, v)| {
                    let at = format!("{}{}", column_name(c), r + 1);
                    match number(v) {
                        Some(value) => format!("<c r=\"{at}\"><v>{value}</v></c>"),
                        None => format!("<c r=\"{at}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", xml(v)),
                    }
                })
                .collect();
            data += &format!("<row r=\"{}\">{cells}</row>", r + 1);
        }
        package.part(
            &format!("xl/worksheets/sheet{id}.xml"),
            &format!("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>{data}</sheetData></worksheet>"),
        )?;
        sheets += &format!("<sheet name=\"Página {id}\" sheetId=\"{id}\" r:id=\"rId{id}\"/>");
        relations.push((format!("rId{id}"), "worksheet", format!("worksheets/sheet{id}.xml")));
        overrides.push((format!("/xl/worksheets/sheet{id}.xml"), format!("{OFFICE}.spreadsheetml.worksheet+xml")));
    }
    package.part(
        "xl/workbook.xml",
        &format!("<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"{REL}\"><sheets>{sheets}</sheets></workbook>"),
    )?;
    package.part("xl/_rels/workbook.xml.rels", &relationships(&relations))?;
    package.part("_rels/.rels", &relationships(&[("rId1".into(), "officeDocument", "xl/workbook.xml".into())]))?;
    package.part("[Content_Types].xml", &content_types(&overrides))?;
    package.finish()
}

// ---- PowerPoint -----------------------------------------------------------

const P: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
    xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
    xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";

const TREE: &str = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>";

fn transform(rect: [f32; 4]) -> String {
    format!(
        "<a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>",
        (rect[0] * EMU) as i64,
        (rect[1] * EMU) as i64,
        (rect[2].max(1.0) * EMU) as i64,
        (rect[3].max(1.0) * EMU) as i64
    )
}

fn theme() -> String {
    let color = |name: &str, value: &str| format!("<a:{name}><a:srgbClr val=\"{value}\"/></a:{name}>");
    let colors: String = [
        ("dk1", "000000"), ("lt1", "FFFFFF"), ("dk2", "1F2937"), ("lt2", "F3F4F6"), ("accent1", "2563EB"),
        ("accent2", "DC2626"), ("accent3", "16A34A"), ("accent4", "9333EA"), ("accent5", "0891B2"),
        ("accent6", "EA580C"), ("hlink", "2563EB"), ("folHlink", "7C3AED"),
    ]
    .map(|(n, v)| color(n, v))
    .concat();
    let font = "<a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>";
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>".repeat(3);
    let line = format!("<a:ln w=\"9525\">{}</a:ln>", "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>").repeat(3);
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    format!(
        "<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Tema\"><a:themeElements>\
         <a:clrScheme name=\"Cores\">{colors}</a:clrScheme><a:fontScheme name=\"Fontes\"><a:majorFont>{font}</a:majorFont>\
         <a:minorFont>{font}</a:minorFont></a:fontScheme><a:fmtScheme name=\"Formato\"><a:fillStyleLst>{fill}</a:fillStyleLst>\
         <a:lnStyleLst>{line}</a:lnStyleLst><a:effectStyleLst>{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}</a:bgFillStyleLst>\
         </a:fmtScheme></a:themeElements></a:theme>"
    )
}

/// Cada página vira um slide com caixas de texto e imagens nas mesmas posições.
pub fn pptx(pages: &[PageData]) -> Result<Vec<u8>, PdfError> {
    let first = pages.first().ok_or(PdfError::PageOutOfRange)?;
    let mut package = Package::new();
    let mut overrides = vec![
        ("/ppt/presentation.xml".to_string(), format!("{OFFICE}.presentationml.presentation.main+xml")),
        ("/ppt/slideMasters/slideMaster1.xml".to_string(), format!("{OFFICE}.presentationml.slideMaster+xml")),
        ("/ppt/slideLayouts/slideLayout1.xml".to_string(), format!("{OFFICE}.presentationml.slideLayout+xml")),
        ("/ppt/theme/theme1.xml".to_string(), format!("{OFFICE}.theme+xml")),
    ];
    let mut relations = vec![("rId1".to_string(), "slideMaster", "slideMasters/slideMaster1.xml".to_string())];
    let mut slides = String::new();
    let mut images = 0;
    for (n, page) in pages.iter().enumerate() {
        let id = n + 1;
        let mut shapes = String::new();
        let mut links = vec![("rId1".to_string(), "slideLayout", "../slideLayouts/slideLayout1.xml".to_string())];
        let mut shape = 1;
        let whole = page.background.as_ref().map(|(data, ext)| (data, *ext, [0.0, 0.0, page.width, page.height]));
        let loose = page.pictures.iter().filter(|_| whole.is_none()).map(|p| (&p.png, "png", p.rect));
        for (data, extension, area) in whole.into_iter().chain(loose) {
            images += 1;
            shape += 1;
            package.file(&format!("ppt/media/img{images}.{extension}"), data)?;
            let rel = format!("rIdImg{images}");
            links.push((rel.clone(), "image", format!("../media/img{images}.{extension}")));
            shapes += &format!(
                "<p:pic><p:nvPicPr><p:cNvPr id=\"{shape}\" name=\"Imagem {shape}\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>\
                 <p:blipFill><a:blip r:embed=\"{rel}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>\
                 <p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>",
                transform(area)
            );
        }
        for line in layout::lines(&page.spans) {
            shape += 1;
            let runs: String = line
                .spans
                .iter()
                .map(|s| {
                    format!(
                        "<a:r><a:rPr lang=\"pt-BR\" sz=\"{}\" b=\"{}\" i=\"{}\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>\
                         <a:latin typeface=\"{}\"/></a:rPr><a:t>{}</a:t></a:r>",
                        (s.size * 100.0).round() as u32,
                        u8::from(s.bold),
                        u8::from(s.italic),
                        s.color.trim_start_matches('#'),
                        xml(&s.font),
                        xml(&s.text)
                    )
                })
                .collect();
            let rect = [line.rect[0], line.rect[1] - line.size() * 0.2, line.rect[2] * 1.05 + 4.0, line.size() * 1.3];
            shapes += &format!(
                "<p:sp><p:nvSpPr><p:cNvPr id=\"{shape}\" name=\"Texto {shape}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
                 <p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody>\
                 <a:bodyPr wrap=\"none\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\"/><a:lstStyle/><a:p>{runs}</a:p></p:txBody></p:sp>",
                transform(rect)
            );
        }
        package.part(&format!("ppt/slides/slide{id}.xml"), &format!("<p:sld {P}><p:cSld><p:spTree>{TREE}{shapes}</p:spTree></p:cSld></p:sld>"))?;
        package.part(&format!("ppt/slides/_rels/slide{id}.xml.rels"), &relationships(&links))?;
        overrides.push((format!("/ppt/slides/slide{id}.xml"), format!("{OFFICE}.presentationml.slide+xml")));
        relations.push((format!("rId{}", id + 1), "slide", format!("slides/slide{id}.xml")));
        slides += &format!("<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 255 + id, id + 1);
    }
    package.part(
        "ppt/presentation.xml",
        &format!(
            "<p:presentation {P}><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>\
             <p:sldIdLst>{slides}</p:sldIdLst><p:sldSz cx=\"{}\" cy=\"{}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>",
            (first.width * EMU) as i64,
            (first.height * EMU) as i64
        ),
    )?;
    package.part("ppt/_rels/presentation.xml.rels", &relationships(&relations))?;
    package.part(
        "ppt/slideMasters/slideMaster1.xml",
        &format!(
            "<p:sldMaster {P}><p:cSld><p:spTree>{TREE}</p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" \
             tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" \
             accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" \
             r:id=\"rId1\"/></p:sldLayoutIdLst></p:sldMaster>"
        ),
    )?;
    package.part(
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        &relationships(&[
            ("rId1".into(), "slideLayout", "../slideLayouts/slideLayout1.xml".into()),
            ("rId2".into(), "theme", "../theme/theme1.xml".into()),
        ]),
    )?;
    package.part(
        "ppt/slideLayouts/slideLayout1.xml",
        &format!("<p:sldLayout {P} type=\"blank\"><p:cSld><p:spTree>{TREE}</p:spTree></p:cSld></p:sldLayout>"),
    )?;
    package.part(
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        &relationships(&[("rId1".into(), "slideMaster", "../slideMasters/slideMaster1.xml".into())]),
    )?;
    package.part("ppt/theme/theme1.xml", &theme())?;
    package.part("_rels/.rels", &relationships(&[("rId1".into(), "officeDocument", "ppt/presentation.xml".into())]))?;
    package.part("[Content_Types].xml", &content_types(&overrides))?;
    package.finish()
}

#[cfg(test)]
mod testes_markdown {
    use std::io::Read;

    #[test]
    fn docx_de_markdown() {
        let bytes = super::docx_markdown("# Relatório\n\nTexto com **negrito** e *itálico* & <tag>.\n\n- item\n1. primeiro\n").unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut doc = String::new();
        zip.by_name("word/document.xml").unwrap().read_to_string(&mut doc).unwrap();
        assert!(doc.contains("Heading1") && doc.contains("<w:b/>") && doc.contains("<w:i/>"));
        assert!(doc.contains("&amp; &lt;tag&gt;") && doc.contains("w:numId w:val=\"2\""));
        assert!(zip.by_name("word/styles.xml").is_ok() && zip.by_name("[Content_Types].xml").is_ok());
    }
}
