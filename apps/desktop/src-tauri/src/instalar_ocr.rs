// SPDX-License-Identifier: GPL-3.0-or-later
//! Instalação guiada do Tesseract (OCR): abre o instalador do sistema para o
//! usuário confirmar. Nada é instalado sem essa confirmação.

use std::process::Command;

use crate::erro::{Erro, erro};

/// Windows: o `winget` abre o instalador com a escolha dos idiomas.
#[cfg(windows)]
pub fn instalar() -> Result<(), Erro> {
    use std::os::windows::process::CommandExt;
    Command::new("winget")
        .args(["install", "-e", "--id", "UB-Mannheim.TesseractOCR", "--interactive"])
        .creation_flags(0x0000_0010) // CREATE_NEW_CONSOLE
        .spawn()
        .map(drop)
        .map_err(|_| erro("ocrInstalar", "https://github.com/UB-Mannheim/tesseract/wiki"))
}

/// Linux: abre um terminal, e o usuário confirma com a própria senha.
#[cfg(not(windows))]
pub fn instalar() -> Result<(), Erro> {
    const APT: &str = "sudo apt-get install -y tesseract-ocr tesseract-ocr-por tesseract-ocr-eng";
    const DNF: &str = "sudo dnf install -y tesseract tesseract-langpack-por tesseract-langpack-eng";
    let comando = if std::path::Path::new("/usr/bin/apt-get").is_file() { APT } else { DNF };
    let script = format!("{comando}; echo; echo 'Enter…'; read _");
    let terminais: [(&str, &[&str]); 5] = [
        ("x-terminal-emulator", &["-e", "sh", "-c"]),
        ("gnome-terminal", &["--", "sh", "-c"]),
        ("konsole", &["-e", "sh", "-c"]),
        ("xfce4-terminal", &["-x", "sh", "-c"]),
        ("xterm", &["-e", "sh", "-c"]),
    ];
    for (programa, args) in terminais {
        if Command::new(programa).args(args).arg(&script).spawn().is_ok() {
            return Ok(());
        }
    }
    Err(erro("ocrInstalar", comando))
}
