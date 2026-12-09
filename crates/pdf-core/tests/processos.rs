// SPDX-License-Identifier: GPL-3.0-or-later
//! Motor em processos isolados: cada documento no seu processo, operações
//! entre documentos e recuperação quando um processo cai.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use pdf_core::PdfError;
use pdf_core::edit::Operation;
use pdf_core::import::TempDir;
use pdf_core::remote::RemoteEngine;

fn raiz(caminho: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(caminho)
}

fn motor() -> RemoteEngine {
    let motor = RemoteEngine::start(
        PathBuf::from(env!("CARGO_BIN_EXE_pdf-worker")),
        Vec::new(),
        vec![raiz("../../apps/desktop/src-tauri/pdfium")],
        vec![raiz("../../apps/desktop/src-tauri/fontes")],
        Vec::new(),
    )
    .expect("PDFium não encontrado: rode scripts/obter-pdfium");
    assert!(motor.isolated(), "o motor deveria estar em processos isolados");
    motor
}

#[test]
fn documentos_em_processos_separados() {
    let motor = motor();
    let a = motor.open(raiz("tests/dados/duas-paginas.pdf"), None).unwrap();
    let b = motor.open(raiz("tests/dados/formulario.pdf"), None).unwrap();
    assert_ne!(a.id, b.id);
    assert_eq!(a.pages.len(), 2);

    let png = motor.render_png(a.id, 1, 300).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    assert!(!motor.page_text(a.id, 0).unwrap().is_empty());
    assert!(!motor.fields(b.id).unwrap().is_empty());

    // A edição devolve o documento com o número do aplicativo.
    let editado = motor.edit(a.id, Operation::Rotate { pages: vec![0], degrees: 90 }).unwrap();
    assert_eq!(editado.id, a.id);
    assert!(editado.modified);

    // Comparação entre documentos de processos diferentes.
    let c = motor.open(raiz("tests/dados/duas-paginas.pdf"), None).unwrap();
    let comparacao = motor.compare(a.id, c.id).unwrap();
    assert_eq!(comparacao.old_sizes.len(), 2);

    // Erros chegam com o mesmo tipo.
    assert!(matches!(motor.render_png(a.id, 99, 100), Err(PdfError::PageOutOfRange)));
    motor.close(b.id).unwrap();
    assert!(matches!(motor.info(b.id), Err(PdfError::UnknownDocument)));

    // Operações sem documento usam o processo geral.
    let pasta = TempDir::new().unwrap();
    let branco = pasta.0.join("branco.pdf");
    motor.create_blank(branco.clone()).unwrap();
    let juntos = pasta.0.join("juntos.pdf");
    motor.merge(&[branco, raiz("tests/dados/duas-paginas.pdf")], &juntos).unwrap();
    let j = motor.open(juntos, None).unwrap();
    assert_eq!(j.pages.len(), 3);
}

#[test]
fn queda_do_processo_fecha_so_aquele_documento() {
    let motor = motor();
    let (tx, rx) = mpsc::channel();
    motor.on_lost(move |id| {
        let _ = tx.send(id);
    });
    let a = motor.open(raiz("tests/dados/duas-paginas.pdf"), None).unwrap();
    let b = motor.open(raiz("tests/dados/duas-paginas.pdf"), None).unwrap();

    motor.simulate_crash(a.id);
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), a.id);
    assert!(matches!(motor.render_png(a.id, 0, 100), Err(PdfError::UnknownDocument)));

    // O outro documento continua funcionando, e é possível abrir de novo.
    assert!(motor.render_png(b.id, 0, 100).is_ok());
    let de_novo = motor.open(raiz("tests/dados/duas-paginas.pdf"), None).unwrap();
    assert!(motor.render_png(de_novo.id, 0, 100).is_ok());

    // Fechar normalmente não é tido como falha.
    motor.close(b.id).unwrap();
    assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());
}
