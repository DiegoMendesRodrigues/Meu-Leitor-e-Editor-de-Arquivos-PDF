// SPDX-License-Identifier: GPL-3.0-or-later
//! Valida com o veraPDF os PDF/A gerados pelo aplicativo (1b, 2b e 3b),
//! a partir de documentos de origens diferentes.
//!
//! Requer o veraPDF: `VERAPDF` com o caminho do programa (verapdf ou
//! verapdf.bat) ou `verapdf` no PATH. Rode com
//! `cargo test -p pdf-core --test verapdf -- --ignored`.

use std::path::{Path, PathBuf};
use std::process::Command;

use pdf_core::PdfEngine;
use pdf_core::archive::Level;
use pdf_core::import::TempDir;

fn raiz(caminho: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(caminho)
}

fn motor() -> PdfEngine {
    let pasta = raiz("../../apps/desktop/src-tauri/pdfium");
    let fontes = raiz("../../apps/desktop/src-tauri/fontes");
    PdfEngine::start(vec![pasta], vec![fontes]).expect("PDFium não encontrado: rode scripts/obter-pdfium")
}

fn verapdf() -> PathBuf {
    if let Some(p) = std::env::var_os("VERAPDF") {
        return PathBuf::from(p);
    }
    let nomes: &[&str] = if cfg!(windows) { &["verapdf.bat", "verapdf"] } else { &["verapdf"] };
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .flat_map(|d| nomes.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
        .expect("veraPDF não encontrado: defina VERAPDF ou coloque o verapdf no PATH")
}

/// Valida com o perfil do nível pedido; devolve o relatório quando falha.
fn validar(programa: &Path, arquivo: &Path, nivel: Level) -> Result<(), String> {
    let perfil = match nivel {
        Level::A1b => "1b",
        Level::A2b => "2b",
        Level::A3b => "3b",
        // veraPDF valida PDF/A, não PDF/X (o PDF/X é conferido no preflight da gráfica).
        Level::X1a | Level::X4 => return Err(format!("{nivel:?} não é validado pelo veraPDF")),
    };
    let saida = Command::new(programa)
        .args(["--flavour", perfil, "--format", "text", "--verbose"])
        .arg(arquivo)
        .output()
        .expect("falha ao rodar o veraPDF");
    let texto = String::from_utf8_lossy(&saida.stdout).into_owned();
    if texto.lines().any(|l| l.trim_start().starts_with("PASS")) {
        Ok(())
    } else {
        Err(format!("{texto}{}", String::from_utf8_lossy(&saida.stderr)))
    }
}

#[test]
#[ignore = "requer o veraPDF"]
fn pdfa_gerados_passam_no_verapdf() {
    let programa = verapdf();
    // O Ghostscript incluído no aplicativo (Windows), se já baixado.
    pdf_core::import::set_bundled_dirs(vec![raiz("../../apps/desktop/src-tauri/ghostscript")]);
    let pasta = TempDir::new().unwrap();
    let motor = motor();

    // Origens: texto convertido, imagem, formulário e um PDF de duas páginas.
    let texto = pasta.0.join("origem.txt");
    std::fs::write(&texto, "Relatório de arquivamento\n\nAção, coração e acentuação: çãõéíú.\n").unwrap();
    let do_texto = pasta.0.join("texto.pdf");
    motor.create_pdf(vec![texto], None, do_texto.clone()).unwrap();
    let doc = motor.open(do_texto.clone(), None).unwrap();
    let imagem = pasta.0.join("pagina.png");
    motor.export(doc.id, pdf_core::convert::Format::Png, vec![], 100, imagem.clone(), &[]).unwrap();
    motor.close(doc.id).unwrap();
    let da_imagem = pasta.0.join("imagem.pdf");
    motor.create_pdf(vec![imagem], None, da_imagem.clone()).unwrap();

    let mut origens = vec![
        do_texto,
        da_imagem,
        raiz("tests/dados/duas-paginas.pdf"),
        raiz("tests/dados/formulario.pdf"),
    ];
    // Fontes não embutidas: a conversão passa pelo Ghostscript, se houver.
    if pdf_core::import::find_program(&["gswin64c", "gs"], &[]).is_some() {
        origens.push(raiz("tests/dados/sem-fonte.pdf"));
    } else {
        eprintln!("Ghostscript ausente: sem-fonte.pdf não foi testado");
    }
    let mut falhas = Vec::new();
    for origem in &origens {
        let doc = motor.open(origem.clone(), None).unwrap();
        for nivel in [Level::A1b, Level::A2b, Level::A3b] {
            let nome = format!("{}-{:?}.pdf", origem.file_stem().unwrap().to_string_lossy(), nivel);
            let destino = pasta.0.join(&nome);
            if let Err(e) = motor.to_pdfa(doc.id, nivel, destino.clone()) {
                falhas.push(format!("{nome}: a conversão falhou: {e}"));
                continue;
            }
            if let Err(relatorio) = validar(&programa, &destino, nivel) {
                falhas.push(format!("{nome}:\n{relatorio}"));
            }
        }
        motor.close(doc.id).unwrap();
    }
    assert!(falhas.is_empty(), "PDF/A reprovados pelo veraPDF:\n\n{}", falhas.join("\n\n"));
}
