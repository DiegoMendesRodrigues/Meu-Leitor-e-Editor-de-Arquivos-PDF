// SPDX-License-Identifier: GPL-3.0-or-later
//! Regras de impressão independentes do sistema: intervalo de páginas e
//! disposição de várias páginas por folha.

use crate::error::PdfError;

/// Quantidades de páginas por folha aceitas.
pub const PER_SHEET: [u32; 5] = [1, 2, 4, 6, 9];

/// Interpreta "1-3, 5, 8-" (páginas a partir de 1) e devolve índices a partir
/// de 0, na ordem digitada. Texto vazio significa todas as páginas.
pub fn parse_ranges(text: &str, total: u32) -> Result<Vec<u32>, PdfError> {
    if text.trim().is_empty() {
        return Ok((0..total).collect());
    }
    let number = |s: &str, default: u32| -> Result<u32, PdfError> {
        let s = s.trim();
        if s.is_empty() {
            return Ok(default);
        }
        s.parse::<u32>()
            .ok()
            .filter(|n| (1..=total).contains(n))
            .ok_or(PdfError::InvalidRange)
    };
    let mut pages = Vec::new();
    for part in text.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let (first, last) = match part.split_once('-') {
            Some((a, b)) if !(a.trim().is_empty() && b.trim().is_empty()) => {
                (number(a, 1)?, number(b, total)?)
            }
            Some(_) => return Err(PdfError::InvalidRange),
            None => {
                let n = number(part, 0)?;
                (n, n)
            }
        };
        if first > last || pages.len() > 100_000 {
            return Err(PdfError::InvalidRange);
        }
        pages.extend(first - 1..last);
    }
    if pages.is_empty() {
        return Err(PdfError::InvalidRange);
    }
    Ok(pages)
}

/// Onde desenhar uma página na folha, em pixels.
#[derive(Debug, PartialEq, Eq)]
pub struct Placement {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// Girar 90° para aproveitar melhor o espaço.
    pub rotate: bool,
}

/// Posiciona a página número `slot` de uma folha com `per_sheet` páginas.
/// `page` é o tamanho exibido da página, em qualquer unidade.
pub fn place(sheet: (u32, u32), per_sheet: u32, slot: u32, page: (f32, f32)) -> Placement {
    let (mut cols, mut rows) = match per_sheet {
        2 => (1, 2),
        4 => (2, 2),
        6 => (2, 3),
        9 => (3, 3),
        _ => (1, 1),
    };
    if sheet.0 > sheet.1 {
        std::mem::swap(&mut cols, &mut rows);
    }
    let (cell_w, cell_h) = (sheet.0 / cols, sheet.1 / rows);
    // Margem interna só quando há mais de uma página por folha.
    let gap = if cols * rows > 1 { cell_w.min(cell_h) / 40 } else { 0 };
    let (avail_w, avail_h) = ((cell_w - 2 * gap) as f32, (cell_h - 2 * gap) as f32);
    let (w, h) = (page.0.max(1.0), page.1.max(1.0));
    let upright = (avail_w / w).min(avail_h / h);
    let turned = (avail_w / h).min(avail_h / w);
    let rotate = turned > upright * 1.01;
    let (scale, w, h) = if rotate { (turned, h, w) } else { (upright, w, h) };
    let width = ((w * scale) as u32).max(1);
    let height = ((h * scale) as u32).max(1);
    Placement {
        x: (slot % cols) * cell_w + cell_w.saturating_sub(width) / 2,
        y: (slot / cols) * cell_h + cell_h.saturating_sub(height) / 2,
        width,
        height,
        rotate,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpreta_intervalos() {
        assert_eq!(parse_ranges("", 3).unwrap(), [0, 1, 2]);
        assert_eq!(parse_ranges("1-3, 5", 6).unwrap(), [0, 1, 2, 4]);
        assert_eq!(parse_ranges("5-; -2", 6).unwrap(), [4, 5, 0, 1]);
        for ruim in ["0", "7", "3-1", "a", "-", ","] {
            assert!(parse_ranges(ruim, 6).is_err(), "{ruim}");
        }
    }

    #[test]
    fn dispoe_paginas_na_folha() {
        let retrato = place((1000, 1400), 1, 0, (500.0, 700.0));
        assert_eq!(retrato, Placement { x: 0, y: 0, width: 1000, height: 1400, rotate: false });
        // Página paisagem em folha retrato é girada.
        assert!(place((1000, 1400), 1, 0, (700.0, 500.0)).rotate);
        // Duas por folha: a segunda fica na metade de baixo, deitada.
        let p = place((1000, 1400), 2, 1, (500.0, 700.0));
        assert!(p.rotate && p.y >= 700 && p.y + p.height <= 1400);
    }
}
