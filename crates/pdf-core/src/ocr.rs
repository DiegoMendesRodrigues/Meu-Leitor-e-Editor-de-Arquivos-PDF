// SPDX-License-Identifier: GPL-3.0-or-later
//! Reconhecimento de texto com o Tesseract (programa instalado no sistema).

use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::PdfError;
use crate::import::{find_program, run};
use crate::types::Rect;

/// Palavra reconhecida, na página como é exibida (pontos, origem no topo).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    pub rect: Rect,
    /// Confiança de 0 a 100.
    #[serde(default)]
    pub confidence: f32,
    /// Número da linha dentro da página.
    #[serde(default)]
    pub line: u32,
}

/// Lê a saída TSV; `scale` converte pixels em pontos.
fn parse(tsv: &str, scale: f32) -> Vec<Word> {
    let mut words = Vec::new();
    let (mut line, mut previous) = (0, None);
    for row in tsv.lines().skip(1) {
        let c: Vec<&str> = row.splitn(12, '\t').collect();
        if c.len() < 12 || c[0] != "5" || c[11].trim().is_empty() {
            continue;
        }
        let number = |i: usize| c[i].parse::<f32>().unwrap_or(0.0);
        let key = (c[2], c[3], c[4]);
        if previous.is_some_and(|p| p != key) {
            line += 1;
        }
        previous = Some(key);
        words.push(Word {
            text: c[11].trim().to_string(),
            rect: [number(6) * scale, number(7) * scale, number(8) * scale, number(9) * scale],
            confidence: number(10),
            line,
        });
    }
    words
}

/// Reconhece o texto de uma imagem em português e inglês.
pub fn recognize(image: &Path, scale: f32) -> Result<Vec<Word>, PdfError> {
    let tesseract = find_program(&["tesseract"], &["Tesseract-OCR"]).ok_or(PdfError::OcrMissing)?;
    let mut command = Command::new(&tesseract);
    // A cópia incluída no aplicativo traz os dados de idioma ao lado do programa.
    if let Some(dados) = tesseract.parent().map(|d| d.join("tessdata")).filter(|d| d.is_dir()) {
        command.env("TESSDATA_PREFIX", dados);
    }
    command.arg(image).args(["stdout", "-l", "por+eng", "--psm", "3", "tsv"]);
    let output = run(command)?;
    if !output.status.success() {
        return Err(PdfError::OcrMissing);
    }
    Ok(parse(&String::from_utf8_lossy(&output.stdout), scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_a_saida_tsv() {
        let tsv = "level\tpage\tblock\tpar\tline\tword\tleft\ttop\twidth\theight\tconf\ttext\n\
                   5\t1\t1\t1\t1\t1\t10\t20\t30\t40\t96.5\tOlá\n\
                   5\t1\t1\t1\t2\t1\t10\t80\t30\t40\t40\tmundo\n";
        let words = parse(tsv, 0.5);
        assert_eq!(words.len(), 2);
        assert_eq!((words[0].rect, words[0].line, words[1].line), ([5.0, 10.0, 15.0, 20.0], 0, 1));
    }
}
