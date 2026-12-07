// SPDX-License-Identifier: GPL-3.0-or-later
//! Teste de integração com o PDFium real (baixado por scripts/obter-pdfium).

use std::path::PathBuf;

use pdf_core::PdfEngine;

#[test]
fn abre_renderiza_extrai_e_pesquisa() {
    let raiz = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let motor = PdfEngine::start(vec![raiz.join("../../apps/desktop/src-tauri/pdfium")], Vec::new())
        .expect("PDFium não encontrado: rode scripts/obter-pdfium");

    let doc = motor
        .open(raiz.join("tests/dados/duas-paginas.pdf"), None)
        .unwrap();
    assert_eq!(doc.pages.len(), 2);

    let png = motor.render_png(doc.id, 0, 400).unwrap();
    assert!(png.starts_with(b"\x89PNG"));

    let texto: String = motor
        .page_text(doc.id, 1)
        .unwrap()
        .into_iter()
        .map(|t| t.text)
        .collect();
    assert!(texto.contains("Pagina 2"), "texto extraído: {texto}");

    // A busca ignora acentos e maiúsculas.
    let achados = motor.search(doc.id, "CONFIGURAÇÃO".into()).unwrap();
    assert_eq!(achados.hits.len(), 2);

    // Impressão: duas páginas numa folha, e a folha não sai em branco.
    let paginas = motor.print_pages(doc.id, String::new()).unwrap();
    let folha = motor.render_sheet(doc.id, paginas.clone(), 2, (600, 850), true).unwrap();
    assert!(folha.pixels().any(|p| p.0[0] < 128));

    let pdf = motor.print_pdf(doc.id, paginas, 2, true).unwrap();
    let temporario = std::env::temp_dir().join("meu-leitor-teste-folhas.pdf");
    std::fs::write(&temporario, pdf).unwrap();
    let folhas = motor.open(temporario.clone(), None).unwrap();
    assert_eq!(folhas.pages.len(), 1);
    let imagem = motor.render_sheet(folhas.id, vec![0], 1, (600, 850), true).unwrap();
    assert!(imagem.pixels().any(|p| p.0[0] < 128));
    motor.close(folhas.id).unwrap();
    let _ = std::fs::remove_file(temporario);

    motor.close(doc.id).unwrap();
}

#[test]
fn aplica_xfdf_ao_pdf_de_referencia() {
    let raiz = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let motor = PdfEngine::start(vec![raiz.join("../../apps/desktop/src-tauri/pdfium")], Vec::new()).unwrap();
    let doc = motor.open_data(raiz.join("tests/dados/preenchido.xfdf"), None).unwrap();
    assert_eq!(doc.ignored_data, Some(1));
    assert_eq!(motor.annotations(doc.id).unwrap().len(), 2);

    // Página de 300 pt em 300 px: confere se cada item foi desenhado.
    let folha = motor.render_sheet(doc.id, vec![0], 1, (300, 300), true).unwrap();
    let escuro = |x0: u32, y0: u32, x1: u32, y1: u32| {
        (x0..x1).any(|x| (y0..y1).any(|y| folha.get_pixel(x, y).0[0] < 128))
    };
    assert!(escuro(22, 62, 278, 98), "texto do campo não apareceu");
    assert!(escuro(30, 170, 50, 190), "caixa de seleção não marcada");
    assert!(escuro(230, 240, 250, 260), "retângulo não apareceu");
    motor.close(doc.id).unwrap();
}
