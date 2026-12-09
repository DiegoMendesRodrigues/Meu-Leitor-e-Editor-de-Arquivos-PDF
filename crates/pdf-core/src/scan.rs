// SPDX-License-Identifier: GPL-3.0-or-later
//! Tratamento de fotos de documentos: recorte automático das bordas, correção
//! de perspectiva e ajuste de contraste ou preto e branco.

use image::{DynamicImage, GrayImage, Luma, Rgb, RgbImage};

#[derive(Debug, Clone, Copy, serde::Deserialize, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ColorMode {
    Color,
    Gray,
    BlackWhite,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct Treatment {
    /// Detectar o papel na foto e corrigir a perspectiva.
    pub crop: bool,
    pub mode: ColorMode,
}

/// Limiar de Otsu: separa melhor os tons claros dos escuros.
fn otsu(gray: &GrayImage) -> u8 {
    let mut histogram = [0u64; 256];
    for p in gray.pixels() {
        histogram[p.0[0] as usize] += 1;
    }
    let total: u64 = histogram.iter().sum();
    let sum: u64 = histogram.iter().enumerate().map(|(i, n)| i as u64 * n).sum();
    let (mut below, mut sum_below, mut best, mut threshold) = (0u64, 0u64, 0.0, 127u8);
    for (i, n) in histogram.iter().enumerate() {
        below += n;
        sum_below += i as u64 * n;
        if below == 0 || below == total {
            continue;
        }
        let a = sum_below as f64 / below as f64;
        let b = (sum - sum_below) as f64 / (total - below) as f64;
        let variance = below as f64 * (total - below) as f64 * (a - b) * (a - b);
        if variance > best {
            best = variance;
            threshold = i as u8;
        }
    }
    threshold
}

/// Cantos (superior esquerdo, superior direito, inferior direito, inferior
/// esquerdo) da maior área clara, se parecer uma folha sobre um fundo escuro.
fn corners(image: &DynamicImage) -> Option<[(f32, f32); 4]> {
    let small = image.thumbnail(500, 500).to_luma8();
    let (w, h) = small.dimensions();
    let threshold = otsu(&small);
    let light = |x: u32, y: u32| small.get_pixel(x, y).0[0] > threshold;
    let mut seen = vec![false; (w * h) as usize];
    let mut best: Vec<(u32, u32)> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if seen[(y * w + x) as usize] || !light(x, y) {
                continue;
            }
            seen[(y * w + x) as usize] = true;
            let mut area = vec![(x, y)];
            let mut next = 0;
            while next < area.len() {
                let (cx, cy) = area[next];
                next += 1;
                for (nx, ny) in [(cx.wrapping_sub(1), cy), (cx + 1, cy), (cx, cy.wrapping_sub(1)), (cx, cy + 1)] {
                    if nx < w && ny < h && !seen[(ny * w + nx) as usize] && light(nx, ny) {
                        seen[(ny * w + nx) as usize] = true;
                        area.push((nx, ny));
                    }
                }
            }
            if area.len() > best.len() {
                best = area;
            }
        }
    }
    let share = best.len() as f32 / (w * h) as f32;
    // Pequena demais não é o documento; quase tudo significa que não há fundo.
    if !(0.2..0.92).contains(&share) {
        return None;
    }
    let key = |f: fn(i64, i64) -> i64| best.iter().min_by_key(|p| f(i64::from(p.0), i64::from(p.1))).copied();
    let scale = image.width() as f32 / w as f32;
    let found = [key(|x, y| x + y)?, key(|x, y| y - x)?, key(|x, y| -x - y)?, key(|x, y| x - y)?];
    Some(found.map(|(x, y)| (x as f32 * scale, y as f32 * scale)))
}

/// Resolve um sistema 8×8 por eliminação de Gauss.
fn solve(mut m: [[f64; 9]; 8]) -> Option<[f64; 8]> {
    for c in 0..8 {
        let pivot = (c..8).max_by(|&a, &b| m[a][c].abs().total_cmp(&m[b][c].abs()))?;
        if m[pivot][c].abs() < 1e-9 {
            return None;
        }
        m.swap(c, pivot);
        for r in 0..8 {
            if r != c {
                let factor = m[r][c] / m[c][c];
                for k in c..9 {
                    m[r][k] -= factor * m[c][k];
                }
            }
        }
    }
    Some(std::array::from_fn(|i| m[i][8] / m[i][i]))
}

/// Retifica o quadrilátero dado para um retângulo.
fn rectify(source: &RgbImage, quad: [(f32, f32); 4]) -> Option<RgbImage> {
    let length = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
    let width = length(quad[0], quad[1]).max(length(quad[3], quad[2])).round() as u32;
    let height = length(quad[0], quad[3]).max(length(quad[1], quad[2])).round() as u32;
    if width < 50 || height < 50 || width > 20_000 || height > 20_000 {
        return None;
    }
    // Homografia do retângulo de saída para o quadrilátero de origem.
    let targets = [(0.0, 0.0), (width as f64, 0.0), (width as f64, height as f64), (0.0, height as f64)];
    let mut m = [[0.0; 9]; 8];
    for (i, ((x, y), (u, v))) in targets.iter().zip(quad).enumerate() {
        let (x, y, u, v) = (*x, *y, f64::from(u), f64::from(v));
        m[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
        m[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }
    let h = solve(m)?;
    Some(RgbImage::from_fn(width, height, |x, y| {
        let (x, y) = (f64::from(x), f64::from(y));
        let d = h[6] * x + h[7] * y + 1.0;
        let u = ((h[0] * x + h[1] * y + h[2]) / d) as f32;
        let v = ((h[3] * x + h[4] * y + h[5]) / d) as f32;
        image::imageops::interpolate_bilinear(source, u, v).unwrap_or(Rgb([255, 255, 255]))
    }))
}

/// Preto e branco com limiar local, que tolera iluminação desigual.
fn black_white(gray: &GrayImage) -> GrayImage {
    let (w, h) = gray.dimensions();
    let (w1, h1) = (w as usize + 1, h as usize + 1);
    // Somas acumuladas para a média de qualquer janela.
    let mut sums = vec![0u64; w1 * h1];
    for y in 0..h as usize {
        let mut row = 0;
        for x in 0..w as usize {
            row += u64::from(gray.get_pixel(x as u32, y as u32).0[0]);
            sums[(y + 1) * w1 + x + 1] = sums[y * w1 + x + 1] + row;
        }
    }
    let radius = (w.max(h) / 60).max(8);
    GrayImage::from_fn(w, h, |x, y| {
        let (x0, y0) = (x.saturating_sub(radius) as usize, y.saturating_sub(radius) as usize);
        let (x1, y1) = ((x + radius + 1).min(w) as usize, (y + radius + 1).min(h) as usize);
        let sum = sums[y1 * w1 + x1] + sums[y0 * w1 + x0] - sums[y0 * w1 + x1] - sums[y1 * w1 + x0];
        let mean = sum as f32 / ((x1 - x0) * (y1 - y0)) as f32;
        Luma([if f32::from(gray.get_pixel(x, y).0[0]) < mean * 0.85 { 0 } else { 255 }])
    })
}

/// Estica o contraste, ignorando 1% de extremos.
fn levels(image: &mut RgbImage) {
    let mut histogram = [0u64; 256];
    for p in image.pixels() {
        histogram[(p.0.iter().map(|&c| u32::from(c)).sum::<u32>() / 3) as usize] += 1;
    }
    let cut = u64::from(image.width()) * u64::from(image.height()) / 100;
    let edge = |values: Vec<usize>| {
        let mut total = 0;
        values.into_iter().find(|&i| {
            total += histogram[i];
            total > cut
        })
    };
    let low = edge((0..256).collect()).unwrap_or(0) as f32;
    let high = edge((0..256).rev().collect()).unwrap_or(255) as f32;
    if high - low < 40.0 {
        return;
    }
    for p in image.pixels_mut() {
        for c in &mut p.0 {
            *c = ((f32::from(*c) - low) * 255.0 / (high - low)).clamp(0.0, 255.0) as u8;
        }
    }
}

pub fn treat(image: &DynamicImage, treatment: &Treatment) -> DynamicImage {
    let mut rgb = image.to_rgb8();
    if treatment.crop
        && let Some(straight) = corners(image).and_then(|q| rectify(&rgb, q))
    {
        rgb = straight;
    }
    levels(&mut rgb);
    match treatment.mode {
        ColorMode::Color => DynamicImage::ImageRgb8(rgb),
        ColorMode::Gray => DynamicImage::ImageLuma8(DynamicImage::ImageRgb8(rgb).to_luma8()),
        ColorMode::BlackWhite => DynamicImage::ImageLuma8(black_white(&DynamicImage::ImageRgb8(rgb).to_luma8())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorta_a_folha_inclinada() {
        // Quadrilátero claro sobre fundo escuro.
        let photo = RgbImage::from_fn(400, 500, |x, y| {
            let (x, y) = (x as i32, y as i32);
            let inside = y > 60 && y < 440 && x > 60 + (y - 60) / 10 && x < 300 + (y - 60) / 10;
            Rgb(if inside { [230, 230, 230] } else { [30, 30, 30] })
        });
        let out = treat(&DynamicImage::ImageRgb8(photo), &Treatment { crop: true, mode: ColorMode::BlackWhite });
        assert!((220..260).contains(&out.width()) && (360..400).contains(&out.height()), "{}x{}", out.width(), out.height());
    }
}
