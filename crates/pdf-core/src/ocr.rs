// SPDX-License-Identifier: GPL-3.0-or-later
//! Reconhecimento de texto com o Tesseract (programa instalado no sistema).

use std::path::Path;
use std::process::Command;


use crate::error::PdfError;
use crate::import::{find_program, run};
use crate::types::Rect;

/// Palavra reconhecida, na página como é exibida (pontos, origem no topo).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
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

/// Reconhece o texto de uma imagem em português e inglês. Páginas coloridas são
/// lidas de novo só pelo canal verde, que realça texto vermelho (e de outras
/// cores) que o Tesseract deixa passar na imagem colorida. Imagens pequenas são
/// ampliadas, em dois tamanhos, porque o resultado varia com o tamanho da letra.
pub fn recognize(image: &Path, scale: f32) -> Result<Vec<Word>, PdfError> {
    let mut palavras = ler(image, scale)?;
    let Some(verde) = canal_verde(image) else { return Ok(palavras) };
    let maior = (LARGURA_BOA / verde.width() as f32).clamp(1.0, 2.0);
    let ampliacoes: &[f32] = if maior > 1.4 { &[maior, maior * 0.75] } else { &[maior] };
    for (n, &a) in ampliacoes.iter().enumerate() {
        let largura = (verde.width() as f32 * a) as u32;
        let altura = (verde.height() as f32 * a) as u32;
        let destino = image.with_extension(format!("verde{n}.png"));
        image::imageops::resize(&verde, largura, altura, image::imageops::FilterType::Lanczos3)
            .save(&destino)
            .map_err(|e| PdfError::Convert(e.to_string()))?;
        palavras = juntar(palavras, ler(&destino, scale / a)?);
    }
    Ok(palavras)
}

/// Largura em pixels a partir da qual a página não precisa ser ampliada.
const LARGURA_BOA: f32 = 2200.0;

/// O canal verde da imagem, se ela tiver cor que justifique.
fn canal_verde(image: &Path) -> Option<image::GrayImage> {
    let rgb = image::open(image).ok()?.into_rgb8();
    let coloridos = rgb.pixels().filter(|p| p.0.iter().max().unwrap_or(&0) - p.0.iter().min().unwrap_or(&0) > 60).count();
    // Menos de 0,5% de pixels coloridos: digitalização em preto e branco.
    if coloridos * 200 < (rgb.width() * rgb.height()) as usize {
        return None;
    }
    Some(image::GrayImage::from_fn(rgb.width(), rgb.height(), |x, y| image::Luma([rgb.get_pixel(x, y).0[1]])))
}

/// A área comum cobre boa parte da menor das duas palavras.
fn sobrepostas(a: &Rect, b: &Rect) -> bool {
    let largura = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
    let altura = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
    largura > 0.0 && altura > 0.0 && largura * altura > 0.3 * (a[2] * a[3]).min(b[2] * b[3])
}

/// Acrescenta à leitura o que só a nova achou, leu bem melhor ou leu inteiro.
fn juntar(mut base: Vec<Word>, extras: Vec<Word>) -> Vec<Word> {
    let primeira_linha = base.iter().map(|w| w.line + 1).max().unwrap_or(0);
    // Uma letra ou sinal solto, visto só aqui, costuma ser um marcador de lista
    // ou o resto de uma palavra partida.
    for mut extra in extras.into_iter().filter(|w| w.confidence >= 50.0 && w.text.chars().count() > 1) {
        let repetida = base.iter().any(|w| {
            let completa = extra.text.len() > w.text.len() && extra.text.starts_with(&w.text) && extra.confidence + 5.0 > w.confidence;
            sobrepostas(&w.rect, &extra.rect) && w.confidence + 20.0 > extra.confidence && !completa
        });
        if repetida {
            continue;
        }
        // A palavra nova fica na linha e no lugar da que substitui.
        match base.iter().position(|w| sobrepostas(&w.rect, &extra.rect)) {
            Some(i) => {
                extra.line = base[i].line;
                base.retain(|w| !sobrepostas(&w.rect, &extra.rect));
                base.insert(i.min(base.len()), extra);
            }
            None => {
                extra.line += primeira_linha;
                base.push(extra);
            }
        }
    }
    base
}

fn ler(image: &Path, scale: f32) -> Result<Vec<Word>, PdfError> {
    let tesseract = find_program(&["tesseract"], &["Tesseract-OCR"]).ok_or(PdfError::OcrMissing)?;
    let mut command = Command::new(&tesseract);
    // A cópia incluída no aplicativo traz os dados de idioma ao lado do programa.
    if let Some(dados) = tesseract.parent().map(|d| d.join("tessdata")).filter(|d| d.is_dir()) {
        command.env("TESSDATA_PREFIX", dados);
    }
    // A saída em TSV é pedida pela variável, e não pelo arquivo de configuração
    // "tsv": a cópia incluída no instalador do Windows não traz `tessdata/configs`,
    // e sem ele o Tesseract devolveria texto puro (nenhuma palavra reconhecida).
    command.arg(image).args(["stdout", "-l", "por+eng", "--psm", "3", "-c", "tessedit_create_tsv=1"]);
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
    fn junta_as_duas_leituras() {
        let palavra = |t: &str, x: f32, confidence: f32| Word { text: t.into(), rect: [x, 0.0, 10.0, 10.0], confidence, line: 0 };
        let juntas = juntar(
            vec![palavra("certa", 0.0, 90.0), palavra("lixo", 40.0, 10.0), palavra("Ba", 80.0, 92.0)],
            vec![palavra("cena", 1.0, 70.0), palavra("nova", 20.0, 80.0), palavra("boa", 40.0, 85.0), palavra("ruim", 60.0, 20.0), palavra("Bag", 80.0, 91.0), palavra("9", 100.0, 90.0)],
        );
        let textos: Vec<&str> = juntas.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(textos, ["certa", "boa", "Bag", "nova"]);
        assert_eq!(juntas[3].line, 1, "linhas da segunda leitura não se misturam com as da primeira");
    }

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
