// SPDX-License-Identifier: GPL-3.0-or-later
//! Marcação automática, correções e verificação de padrões.

use lopdf::content::{Content, Operation as Op};
use lopdf::{Document, Object, Stream, dictionary};
use pdf_core::standards::{Standard, check as standards};
use pdf_core::{access, edit};

fn sample() -> Document {
    let mut doc = Document::with_version("1.7");
    let pages = doc.new_object_id();
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding",
    });
    let image = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 1, "Height" => 1,
            "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 },
        vec![0, 0, 0],
    ));
    let line = |y: i64, size: i64, text: &str| {
        vec![
            Op::new("BT", vec![]),
            Op::new("Tf", vec!["F".into(), size.into()]),
            Op::new("Td", vec![50.into(), y.into()]),
            Op::new("Tj", vec![Object::string_literal(text)]),
            Op::new("ET", vec![]),
        ]
    };
    let mut ops = line(750, 24, "Titulo");
    ops.extend(line(700, 11, "Primeira linha do paragrafo com bastante texto"));
    ops.extend(line(687, 11, "segunda linha do mesmo paragrafo"));
    ops.push(Op::new("re", [10, 10, 5, 5].map(Object::from).to_vec()));
    ops.push(Op::new("f", vec![]));
    ops.push(Op::new("q", vec![]));
    ops.push(Op::new("cm", [100, 0, 0, 100, 50, 400].map(Object::from).to_vec()));
    ops.push(Op::new("Do", vec!["I".into()]));
    ops.push(Op::new("Q", vec![]));
    let content = doc.add_object(Stream::new(dictionary! {}, Content { operations: ops }.encode().unwrap()));
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Contents" => content,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => dictionary! { "Font" => dictionary!{ "F" => font }, "XObject" => dictionary!{ "I" => image } },
    });
    doc.objects.insert(pages, dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }.into());
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    doc
}

#[test]
fn marca_corrige_e_reordena() {
    let mut doc = sample();
    let before: Vec<String> = access::check(&doc).iter().map(|i| i.code.to_string()).collect();
    assert!(before.iter().any(|c| c == "semMarcacao") && before.iter().any(|c| c == "semIdioma"));

    access::auto_tag(&mut doc).unwrap();
    access::describe(&mut doc, "Relatório", "pt-BR").unwrap();
    let mut doc = edit::load(&edit::save(&mut doc).unwrap()).unwrap();

    let tags = access::tags(&doc);
    let roles: Vec<&str> = tags.iter().map(|t| t.role.as_str()).collect();
    assert_eq!(roles, ["Document", "H1", "P", "Figure"]);
    assert!(tags[2].text.contains("segunda linha"), "{}", tags[2].text);
    assert!(tags[3].rect.is_some());
    let codes: Vec<String> = access::check(&doc).iter().map(|i| i.code.to_string()).collect();
    assert!(codes.iter().any(|c| c == "figuraSemTexto"));
    assert!(!codes.iter().any(|c| c == "semMarcacao") && !codes.iter().any(|c| c == "semTitulo"));

    access::edit_tag(&mut doc, tags[3].id, None, Some("Gráfico de vendas"), -1).unwrap();
    let tags = access::tags(&doc);
    assert_eq!(tags[2].role, "Figure");
    assert_eq!(tags[2].alt.as_deref(), Some("Gráfico de vendas"));
    assert!(access::auto_tag(&mut doc).is_err());
}

#[test]
fn aponta_problemas_de_pdfx() {
    let codes: Vec<String> = standards(&sample(), Standard::Pdfx1a).iter().map(|p| p.code.to_string()).collect();
    for expected in ["semPerfilDeSaida", "semAreaDeCorte", "corRgb", "versaoNova", "fonteNaoIncorporada"] {
        assert!(codes.iter().any(|c| c == expected), "faltou {expected}: {codes:?}");
    }
    let x4: Vec<String> = standards(&sample(), Standard::Pdfx4).iter().map(|p| p.code.to_string()).collect();
    assert!(!x4.iter().any(|c| c == "corRgb"));
}

/// Com o PDFium real: marcar não muda a aparência, mesmo com imagem no conteúdo.
#[test]
fn marcacao_preserva_a_aparencia() {
    let engine = motor();
    let dir = pdf_core::import::TempDir::new().unwrap();

    let mut doc = sample();
    let page = doc.get_pages()[&1];
    let mut content = doc.get_page_content(page);
    content.extend_from_slice(b"\nq 80 0 0 80 300 300 cm BI /W 2 /H 2 /CS /G /BPC 8 ID \x00\xff\xff\x00 EI Q\n");
    let stream = doc.add_object(Stream::new(dictionary! {}, content));
    doc.get_dictionary_mut(page).unwrap().set("Contents", stream);
    let path = dir.0.join("a.pdf");
    doc.save(&path).unwrap();

    let info = engine.open(path, None).unwrap();
    let before = engine.render_png(info.id, 0, 600).unwrap();
    engine.edit(info.id, edit::Operation::AutoTag).unwrap();
    assert!(engine.render_png(info.id, 0, 600).unwrap() == before, "a página mudou");
    assert!(engine.tags(info.id).unwrap().len() >= 4);
}

/// O PDFium só pode ser iniciado uma vez por processo: os testes dividem o motor.
fn motor() -> &'static pdf_core::PdfEngine {
    static MOTOR: std::sync::OnceLock<pdf_core::PdfEngine> = std::sync::OnceLock::new();
    MOTOR.get_or_init(|| {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri");
        pdf_core::PdfEngine::start(vec![root.join("pdfium")], vec![root.join("fontes")]).unwrap()
    })
}

/// Palavra desenhada em pedaços separados é lida inteira.
#[test]
fn texto_em_pedacos_forma_palavras() {
    let engine = motor();
    let dir = pdf_core::import::TempDir::new().unwrap();

    let mut doc = sample();
    let page = doc.get_pages()[&1];
    // "Nossas atividades", com cada pedaço posicionado à parte.
    let content = b"BT /F 11 Tf 50 600 Td (N) Tj ET BT /F 11 Tf 58 600 Td (ossas) Tj ET BT /F 11 Tf 89 600 Td (ati) Tj ET BT /F 11 Tf 101.3 600 Td (vidades) Tj ET";
    let stream = doc.add_object(Stream::new(dictionary! {}, content.to_vec()));
    doc.get_dictionary_mut(page).unwrap().set("Contents", stream);
    let path = dir.0.join("b.pdf");
    doc.save(&path).unwrap();

    let info = engine.open(path, None).unwrap();
    let spans = engine.page_text(info.id, 0).unwrap();
    let text: Vec<&str> = spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(text, ["Nossas atividades"]);
}
