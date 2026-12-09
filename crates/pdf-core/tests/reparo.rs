// SPDX-License-Identifier: GPL-3.0-or-later
//! PDF danificado que o PDFium não abre: o qpdf repara, se instalado.

use std::path::PathBuf;

use pdf_core::import::TempDir;
use pdf_core::{PdfEngine, PdfError};

fn raiz(caminho: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(caminho)
}

#[test]
fn repara_pdf_danificado_com_o_qpdf() {
    // O qpdf incluído no aplicativo (Windows), se já baixado.
    pdf_core::import::set_bundled_dirs(vec![raiz("../../apps/desktop/src-tauri/qpdf")]);
    let motor = PdfEngine::start(vec![raiz("../../apps/desktop/src-tauri/pdfium")], Vec::new())
        .expect("PDFium não encontrado: rode scripts/obter-pdfium");
    let pasta = TempDir::new().unwrap();
    // Lixo antes do cabeçalho: o PDFium recusa o arquivo.
    let mut bytes = vec![b'X'; 2000];
    bytes.extend(std::fs::read(raiz("tests/dados/duas-paginas.pdf")).unwrap());
    let danificado = pasta.0.join("danificado.pdf");
    std::fs::write(&danificado, bytes).unwrap();

    let resultado = motor.open(danificado.clone(), None);
    if pdf_core::import::find_program(&["qpdf"], &[]).is_none() {
        eprintln!("qpdf ausente: só confere que o erro é de abertura");
        assert!(matches!(resultado, Err(PdfError::Open(_))));
        return;
    }
    let info = resultado.expect("o qpdf deveria ter reparado o arquivo");
    assert!(info.repaired && info.modified);
    assert_eq!(info.pages.len(), 2);
    assert!(!motor.page_text(info.id, 0).unwrap().is_empty());

    // Salvar grava o conteúdo reparado, que abre normalmente.
    let salvo = motor.save(info.id, None).unwrap();
    assert!(!salvo.modified);
    let de_novo = motor.open(danificado, None).unwrap();
    assert!(!de_novo.repaired);
    assert_eq!(de_novo.pages.len(), 2);
}
