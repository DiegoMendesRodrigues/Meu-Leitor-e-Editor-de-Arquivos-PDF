// SPDX-License-Identifier: GPL-3.0-or-later
//! Confere que o PDFium desenha com as fontes que acompanham o aplicativo.
//! Fica num arquivo próprio: o PDFium só aceita um motor por processo.

use std::path::PathBuf;

use pdf_core::PdfEngine;

/// O PDF pede "DancingScript" sem incorporá-la; ela não costuma estar instalada.
#[test]
fn desenha_com_a_fonte_embutida() {
    let raiz = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let app = raiz.join("../../apps/desktop/src-tauri");
    let motor = PdfEngine::start(vec![app.join("pdfium")], vec![app.join("fontes")]).unwrap();
    let doc = motor.open(raiz.join("tests/dados/sem-fonte.pdf"), None).unwrap();
    let imagem = motor.render_sheet(doc.id, vec![0], 1, (600, 200), true).unwrap();
    if let Ok(destino) = std::env::var("SALVAR_IMAGEM") {
        imagem.save(destino).unwrap();
    }
    assert!(imagem.pixels().any(|p| p.0[0] < 128));
}
