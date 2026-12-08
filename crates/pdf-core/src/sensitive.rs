// SPDX-License-Identifier: GPL-3.0-or-later
//! Detecção local (sem IA) de dados confidenciais por padrões brasileiros.

use regex::Regex;

use crate::types::{Rect, TextSpan};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Sensitive {
    pub page: u32,
    /// cpf, cnpj, cartao, email, telefone, cep, rg, banco ou o tipo sugerido pela IA.
    pub kind: String,
    pub text: String,
    pub rects: Vec<Rect>,
}

/// Uma linha visual da página, com a origem de cada caractere.
struct Line {
    text: String,
    /// Para cada caractere: (trecho, posição no trecho). `None` nos espaços inseridos.
    origin: Vec<Option<(usize, usize)>>,
}

fn lines(spans: &[TextSpan]) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut last: Option<Rect> = None;
    for (index, span) in spans.iter().enumerate() {
        let [x, y, _, h] = span.rect;
        let same = last.is_some_and(|[lx, ly, _, lh]| (y + h / 2.0 - ly - lh / 2.0).abs() < lh.min(h) * 0.6 && x >= lx);
        if !same {
            out.push(Line { text: String::new(), origin: Vec::new() });
        } else if let Some(line) = out.last_mut() {
            let gap = last.map_or(0.0, |[lx, _, lw, _]| x - lx - lw);
            if gap > h * 0.15 && !line.text.ends_with(' ') {
                line.text.push(' ');
                line.origin.push(None);
            }
        }
        let line = out.last_mut().expect("há uma linha");
        for (i, c) in span.text.chars().enumerate() {
            line.text.push(c);
            line.origin.push(Some((index, i)));
        }
        last = Some(span.rect);
    }
    out
}

/// Retângulos que cobrem os caracteres `start..end` da linha.
fn rects(line: &Line, spans: &[TextSpan], start: usize, end: usize) -> Vec<Rect> {
    let mut parts: Vec<(usize, usize, usize)> = Vec::new();
    for &(span, i) in line.origin[start..end].iter().flatten() {
        match parts.last_mut() {
            Some(p) if p.0 == span => p.2 = i + 1,
            _ => parts.push((span, i, i + 1)),
        }
    }
    parts
        .into_iter()
        .map(|(span, from, to)| {
            // Largura por caractere aproximada, com folga para não sobrar ponta.
            let [x, y, w, h] = spans[span].rect;
            let unit = w / spans[span].text.chars().count().max(1) as f32;
            let left = (x + unit * from as f32 - unit * 0.4).max(x);
            let right = (x + unit * to as f32 + unit * 0.4).min(x + w);
            [left, y, right - left, h]
        })
        .collect()
}

fn digits(s: &str) -> Vec<u32> {
    s.chars().filter_map(|c| c.to_digit(10)).collect()
}

fn check_digit(d: &[u32], weights: impl Iterator<Item = u32>) -> u32 {
    let rest = d.iter().zip(weights).map(|(a, b)| a * b).sum::<u32>() % 11;
    if rest < 2 { 0 } else { 11 - rest }
}

pub fn valid_cpf(s: &str) -> bool {
    let d = digits(s);
    d.len() == 11
        && d.iter().any(|&x| x != d[0])
        && check_digit(&d[..9], (2..=10).rev()) == d[9]
        && check_digit(&d[..10], (2..=11).rev()) == d[10]
}

pub fn valid_cnpj(s: &str) -> bool {
    let d = digits(s);
    const W: [u32; 13] = [6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];
    d.len() == 14
        && d.iter().any(|&x| x != d[0])
        && check_digit(&d[..12], W[1..].iter().copied()) == d[12]
        && check_digit(&d[..13], W.iter().copied()) == d[13]
}

/// Algoritmo de Luhn, usado nos números de cartão.
pub fn valid_card(s: &str) -> bool {
    let d = digits(s);
    (13..=19).contains(&d.len())
        && d.iter().any(|&x| x != d[0])
        && d.iter().rev().enumerate().map(|(i, &x)| if i % 2 == 1 { (x * 2) % 10 + x / 5 } else { x }).sum::<u32>() % 10 == 0
}

type Rule = (&'static str, &'static str, fn(&str) -> bool);

/// A ordem importa: o primeiro padrão que ocupa um trecho fica com ele.
const RULES: [Rule; 8] = [
    ("email", r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}", |_| true),
    ("cnpj", r"\b\d{2}\.?\d{3}\.?\d{3}/?\d{4}-?\d{2}\b", valid_cnpj),
    ("cartao", r"\b(?:\d[ -]?){12,18}\d\b", valid_card),
    ("cpf", r"\b\d{3}\.?\d{3}\.?\d{3}-?\d{2}\b", valid_cpf),
    ("rg", r"(?i)\bRG\b[^0-9]{0,12}(\d{1,2}\.?\d{3}\.?\d{3}-?[0-9Xx]?)", |_| true),
    ("banco", r"(?i)\b(?:ag[êe]ncia|ag\.|conta(?: corrente)?|c/c)\s*(?:n[ºo.]*)?\s*:?\s*(\d{3,12}(?:-[0-9Xx])?)", |_| true),
    ("telefone", r"(?:\+55\s?)?(?:\(\d{2}\)\s?|\b\d{2}\s)(?:9\s?)?\d{4}[- ]?\d{4}\b", |_| true),
    ("cep", r"\b\d{2}\.?\d{3}-\d{3}\b", |_| true),
];

pub fn scan(page: u32, spans: &[TextSpan]) -> Vec<Sensitive> {
    let rules: Vec<(&str, Regex, fn(&str) -> bool)> =
        RULES.iter().map(|(k, p, v)| (*k, Regex::new(p).expect("padrão válido"), *v)).collect();
    let mut found = Vec::new();
    for line in lines(spans) {
        let mut taken: Vec<(usize, usize)> = Vec::new();
        for (kind, regex, valid) in &rules {
            for caps in regex.captures_iter(&line.text) {
                // Com grupo, só o dado é marcado, não o rótulo.
                let m = caps.get(1).or_else(|| caps.get(0)).expect("há correspondência");
                if !valid(m.as_str()) {
                    continue;
                }
                let start = line.text[..m.start()].chars().count();
                let end = start + m.as_str().chars().count();
                if taken.iter().any(|&(a, b)| start < b && a < end) {
                    continue;
                }
                taken.push((start, end));
                found.push(Sensitive { page, kind: (*kind).into(), text: m.as_str().into(), rects: rects(&line, spans, start, end) });
            }
        }
    }
    found
}

/// Onde um texto aparece na página (para marcar o que a IA apontou).
pub fn locate(page: u32, spans: &[TextSpan], kind: &str, needle: &str) -> Vec<Sensitive> {
    let needle = needle.trim();
    if needle.chars().count() < 3 {
        return Vec::new();
    }
    let mut found = Vec::new();
    for line in lines(spans) {
        for (at, m) in line.text.match_indices(needle) {
            let start = line.text[..at].chars().count();
            let end = start + m.chars().count();
            found.push(Sensitive { page, kind: kind.into(), text: m.into(), rects: rects(&line, spans, start, end) });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(text: &str) -> TextSpan {
        TextSpan { text: text.into(), rect: [10.0, 10.0, 300.0, 10.0] }
    }

    #[test]
    fn digitos_verificadores() {
        assert!(valid_cpf("529.982.247-25"));
        assert!(!valid_cpf("529.982.247-24"));
        assert!(!valid_cpf("111.111.111-11"));
        assert!(valid_cnpj("11.222.333/0001-81"));
        assert!(!valid_cnpj("11.222.333/0001-80"));
        assert!(valid_card("4111 1111 1111 1111"));
        assert!(!valid_card("4111 1111 1111 1112"));
    }

    #[test]
    fn encontra_na_linha() {
        let found = scan(0, &[span("CPF 529.982.247-25, e-mail ana@exemplo.com.br, CEP 01310-100")]);
        let kinds: Vec<&str> = found.iter().map(|f| f.kind.as_str()).collect();
        assert_eq!(kinds, ["email", "cpf", "cep"]);
        assert!(found.iter().all(|f| f.rects[0][2] > 0.0 && f.rects[0][2] < 300.0));
        assert!(scan(0, &[span("pedido 12345678900 de 2026")]).is_empty());
        assert_eq!(locate(2, &[span("Contratante: Ana Souza")], "nome", "Ana Souza").len(), 1);
    }
}
