// SPDX-License-Identifier: GPL-3.0-or-later
//! Criação, exportação, OCR e PDF/A com o PDFium real. Os testes que usam
//! programas externos (Tesseract, Office, navegador) são pulados quando o
//! programa não existe ou ficam marcados com `ignore`.

use std::path::PathBuf;

use pdf_core::PdfEngine;
use pdf_core::archive::Level;
use pdf_core::content::ContentOp;
use pdf_core::convert::Format;
use pdf_core::edit::Operation;
use pdf_core::import::TempDir;
use pdf_core::scan::{ColorMode, Treatment};

fn raiz(caminho: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(caminho)
}

fn motor() -> &'static PdfEngine {
    static MOTOR: std::sync::OnceLock<PdfEngine> = std::sync::OnceLock::new();
    MOTOR.get_or_init(|| {
        let pasta = raiz("../../apps/desktop/src-tauri/pdfium");
        let fontes = raiz("../../apps/desktop/src-tauri/fontes");
        PdfEngine::start(vec![pasta], vec![fontes]).expect("PDFium não encontrado: rode scripts/obter-pdfium")
    })
}

/// PDF criado a partir de um texto com acentos.
fn documento(pasta: &TempDir) -> PathBuf {
    let texto = pasta.0.join("origem.txt");
    std::fs::write(&texto, "Relatório de conversão\n\nA ação começou às nove horas da manhã.\n").unwrap();
    let pdf = pasta.0.join("origem.pdf");
    motor().create_pdf(vec![texto], None, pdf.clone()).unwrap();
    pdf
}

fn modelos() -> Vec<PathBuf> {
    vec![raiz("../../apps/desktop/src-tauri/modelos")]
}

#[test]
fn cria_exporta_e_arquiva() {
    let pasta = TempDir::new().unwrap();
    let motor = motor();
    let doc = motor.open(documento(&pasta), None).unwrap();

    for (formato, nome) in [
        (Format::Png, "a.png"),
        (Format::Jpg, "a.jpg"),
        (Format::Tiff, "a.tiff"),
        (Format::Txt, "a.txt"),
        (Format::Html, "a.html"),
        (Format::Rtf, "a.rtf"),
        (Format::Docx, "a.docx"),
        (Format::DocxFlow, "b.docx"),
        (Format::Xlsx, "a.xlsx"),
        (Format::Pptx, "a.pptx"),
    ] {
        let destino = pasta.0.join(nome);
        motor.export(doc.id, formato, vec![], 100, destino.clone(), &modelos()).unwrap();
        assert!(std::fs::metadata(&destino).unwrap().len() > 20, "{nome} vazio");
    }
    let texto = std::fs::read_to_string(pasta.0.join("a.txt")).unwrap();
    assert!(texto.contains("A ação começou"), "texto exportado: {texto}");

    // Imagens (PNG, JPEG e TIFF) voltam a ser PDF, com tratamento ou não.
    let imagens = vec![pasta.0.join("a.png"), pasta.0.join("a.jpg"), pasta.0.join("a.tiff")];
    let das_imagens = pasta.0.join("imagens.pdf");
    motor.create_pdf(imagens, None, das_imagens.clone()).unwrap();
    let tratado = pasta.0.join("tratado.pdf");
    let tratamento = Treatment { crop: true, mode: ColorMode::BlackWhite };
    motor.create_pdf(vec![pasta.0.join("a.jpg")], Some(tratamento), tratado).unwrap();
    let varias = motor.open(das_imagens, None).unwrap();
    assert_eq!(varias.pages.len(), 3);

    // PDF/A: as fontes embutidas permitem converter sem programas externos.
    for (nivel, nome) in [(Level::A1b, "1b.pdf"), (Level::A2b, "2b.pdf")] {
        let destino = pasta.0.join(nome);
        motor.to_pdfa(doc.id, nivel, destino.clone()).unwrap();
        let arquivado = motor.open(destino, None).unwrap();
        assert!(arquivado.pdfa.is_some(), "{nome} sem identificação PDF/A");
        motor.close(arquivado.id).unwrap();
    }
    motor.close(varias.id).unwrap();
    motor.close(doc.id).unwrap();
}

#[test]
fn reconhece_texto_de_uma_pagina_em_imagem() {
    let pasta = TempDir::new().unwrap();
    let motor = motor();
    let doc = motor.open(documento(&pasta), None).unwrap();
    let imagem = pasta.0.join("pagina.png");
    motor.export(doc.id, Format::Png, vec![], 200, imagem.clone(), &[]).unwrap();
    let digitalizado = pasta.0.join("digitalizado.pdf");
    motor.create_pdf(vec![imagem], None, digitalizado.clone()).unwrap();
    let doc = motor.open(digitalizado, None).unwrap();
    assert!(motor.page_text(doc.id, 0).unwrap().is_empty());

    let paginas = match motor.recognize(doc.id, vec![0]) {
        Err(pdf_core::PdfError::OcrMissing) => return,
        r => r.unwrap(),
    };
    let camada = ContentOp::TextLayer { pages: paginas, visible: false };
    motor.edit(doc.id, Operation::Content { content: camada }).unwrap();
    let achados = motor.search(doc.id, "relatorio".into()).unwrap();
    assert_eq!(achados.hits.len(), 1, "OCR não deixou o texto pesquisável");
    motor.close(doc.id).unwrap();
}

#[test]
fn carrega_o_modelo_de_layout_se_baixado() {
    if !raiz("../../apps/desktop/src-tauri/modelos/layout.onnx").is_file() {
        return;
    }
    let detector = pdf_core::layout::Detector::load(&modelos()).expect("modelo não carregou");
    // Cada exportação carrega o modelo de novo.
    pdf_core::layout::Detector::load(&modelos()).expect("segunda carga falhou");
    // Uma barra preta no alto de uma página branca deve gerar caixas válidas.
    let pagina = image::RgbImage::from_fn(595, 842, |x, y| {
        image::Rgb(if (60..400).contains(&x) && (60..90).contains(&y) { [0; 3] } else { [255; 3] })
    });
    for r in detector.detect(&pagina, 595.0, 842.0).unwrap() {
        assert!(r.rect[0] >= -5.0 && r.rect[0] + r.rect[2] <= 600.0 && r.rect[1] + r.rect[3] <= 848.0, "{:?}", r.rect);
    }
}

/// Os arquivos exportados abrem no Microsoft Office (ou LibreOffice).
#[test]
#[ignore = "precisa do Office ou do LibreOffice"]
fn office_abre_os_arquivos_exportados() {
    let pasta = TempDir::new().unwrap();
    let motor = motor();
    let doc = motor.open(documento(&pasta), None).unwrap();
    for (formato, nome) in [
        (Format::Docx, "a.docx"),
        (Format::DocxFlow, "b.docx"),
        (Format::Rtf, "c.rtf"),
        (Format::Doc, "f.doc"),
        (Format::DocxWord, "g.docx"),
        (Format::Xlsx, "d.xlsx"),
        (Format::Pptx, "e.pptx"),
    ] {
        let destino = pasta.0.join(nome);
        motor.export(doc.id, formato, vec![], 100, destino.clone(), &modelos()).unwrap();
        let volta = pasta.0.join(format!("{nome}.pdf"));
        motor.create_pdf(vec![destino], None, volta.clone()).unwrap_or_else(|e| panic!("{nome}: {e}"));
        let aberto = motor.open(volta, None).unwrap();
        let achados = motor.search(aberto.id, "horas".into()).unwrap();
        assert!(!achados.hits.is_empty(), "{nome} perdeu o texto");
        motor.close(aberto.id).unwrap();
    }
}

#[test]
#[ignore = "precisa de navegador e de rede"]
fn converte_pagina_web() {
    let pasta = TempDir::new().unwrap();
    let destino = pasta.0.join("web.pdf");
    pdf_core::import::web_to_pdf("https://example.com", &destino).unwrap();
    assert!(std::fs::metadata(destino).unwrap().len() > 1000);
}

#[test]
fn leva_imagem_para_outra_pagina() {
    let pasta = TempDir::new().unwrap();
    let motor = motor();
    let figura = pasta.0.join("figura.png");
    image::RgbImage::from_pixel(80, 40, image::Rgb([200, 0, 0])).save(&figura).unwrap();
    let pdf = pasta.0.join("duas.pdf");
    motor.create_pdf(vec![documento(&pasta), documento(&pasta)], None, pdf.clone()).unwrap();
    let doc = motor.open(pdf, None).unwrap();
    let nova = ContentOp::AddImage { page: 0, rect: [100.0, 300.0, 80.0, 40.0], path: figura };
    motor.edit(doc.id, Operation::Content { content: nova }).unwrap();
    let imagem = motor.page_objects(doc.id, 0).unwrap().into_iter().find(|o| o.kind == "image").unwrap();

    let levar = ContentOp::MoveImage { page: 0, index: imagem.index, to: 1, rect: [200.0, 500.0, 80.0, 40.0] };
    motor.edit(doc.id, Operation::Content { content: levar }).unwrap();
    assert!(motor.page_objects(doc.id, 0).unwrap().iter().all(|o| o.kind != "image"));
    let movida = motor.page_objects(doc.id, 1).unwrap().into_iter().find(|o| o.kind == "image").unwrap();
    assert!((movida.rect[0] - 200.0).abs() < 1.0 && (movida.rect[1] - 500.0).abs() < 1.0, "{:?}", movida.rect);
    // A imagem aparece desenhada no destino depois de regravar.
    let png = motor.render_png(doc.id, 1, 595).unwrap();
    let pagina = image::load_from_memory(&png).unwrap().into_rgb8();
    let cor = pagina.get_pixel(240, 520).0;
    assert!(cor[0] > 150 && cor[1] < 80, "{cor:?}");
    motor.close(doc.id).unwrap();
}

#[test]
fn converte_para_pdfx() {
    pdf_core::import::set_bundled_dirs(vec![raiz("../../apps/desktop/src-tauri/ghostscript")]);
    if pdf_core::import::find_program(&["gswin64c", "gs"], &[]).is_none() {
        eprintln!("Ghostscript ausente: teste de PDF/X pulado");
        return;
    }
    let pasta = TempDir::new().unwrap();
    let origem = std::fs::read(documento(&pasta)).unwrap();
    for (nivel, padrao) in [(Level::X1a, pdf_core::standards::Standard::Pdfx1a), (Level::X4, pdf_core::standards::Standard::Pdfx4)] {
        let saida = pdf_core::archive::convert(&origem, nivel).unwrap();
        let doc = lopdf::Document::load_mem(&saida).unwrap();
        let problemas = pdf_core::standards::check(&doc, padrao);
        assert!(problemas.is_empty(), "{nivel:?}: {problemas:?}");
    }
}
