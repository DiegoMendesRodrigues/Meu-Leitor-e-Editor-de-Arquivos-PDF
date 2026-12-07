// SPDX-License-Identifier: GPL-3.0-or-later
//! Busca que ignora acentos, maiúsculas e diferenças de espaçamento
//! ("ação" encontra "ACAO" e "a ção" não; "fim   de" encontra "fim de").

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::types::Rect;

/// Um caractere da página com sua caixa (espaço sem rotação, origem no topo).
#[derive(Debug, Clone)]
pub struct CharBox {
    pub ch: char,
    pub rect: Option<Rect>,
}

/// Texto de uma página já normalizado para busca, com o mapa de volta para
/// os caracteres originais.
#[derive(Debug, Default)]
pub struct PageIndex {
    pub chars: Vec<CharBox>,
    norm: Vec<char>,
    /// Para cada caractere de `norm`, o índice em `chars`.
    origin: Vec<usize>,
}

pub fn normalize_query(q: &str) -> Vec<char> {
    let mut out = Vec::new();
    for c in q.chars() {
        push_normalized(c, &mut out);
    }
    while out.last() == Some(&' ') {
        out.pop();
    }
    if out.first() == Some(&' ') {
        out.remove(0);
    }
    out
}

fn push_normalized(c: char, out: &mut Vec<char>) {
    if c.is_whitespace() || c == '\u{2}' {
        if out.last() != Some(&' ') {
            out.push(' ');
        }
        return;
    }
    for d in c.to_string().nfkd() {
        if is_combining_mark(d) {
            continue;
        }
        out.extend(d.to_lowercase());
    }
}

impl PageIndex {
    pub fn new(chars: Vec<CharBox>) -> Self {
        let mut norm = Vec::with_capacity(chars.len());
        let mut origin = Vec::with_capacity(chars.len());
        for (i, cb) in chars.iter().enumerate() {
            let before = norm.len();
            push_normalized(cb.ch, &mut norm);
            origin.extend(std::iter::repeat_n(i, norm.len() - before));
        }
        Self { chars, norm, origin }
    }

    /// Ocorrências como intervalos `[início, fim)` em `chars`.
    pub fn find(&self, query: &[char], limit: usize) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        if query.is_empty() || query.len() > self.norm.len() {
            return found;
        }
        let mut i = 0;
        while i + query.len() <= self.norm.len() && found.len() < limit {
            if self.norm[i..i + query.len()] == *query {
                let start = self.origin[i];
                let end = self.origin[i + query.len() - 1] + 1;
                found.push((start, end));
                i += query.len();
            } else {
                i += 1;
            }
        }
        found
    }

    /// Retângulos que cobrem os caracteres `[start, end)`, um por linha.
    pub fn rects(&self, start: usize, end: usize) -> Vec<Rect> {
        let mut out: Vec<Rect> = Vec::new();
        for cb in &self.chars[start..end] {
            let Some(r) = cb.rect else { continue };
            if r[2] <= 0.0 && r[3] <= 0.0 {
                continue;
            }
            match out.last_mut() {
                Some(last) if same_line(last, &r) => {
                    let x0 = last[0].min(r[0]);
                    let y0 = last[1].min(r[1]);
                    let x1 = (last[0] + last[2]).max(r[0] + r[2]);
                    let y1 = (last[1] + last[3]).max(r[1] + r[3]);
                    *last = [x0, y0, x1 - x0, y1 - y0];
                }
                _ => out.push(r),
            }
        }
        out
    }

    /// Texto original de `[start, end)`, com quebras de linha viradas espaço.
    pub fn text(&self, start: usize, end: usize) -> String {
        let mut s = String::new();
        for cb in &self.chars[start.min(self.chars.len())..end.min(self.chars.len())] {
            if cb.ch.is_whitespace() || cb.ch.is_control() {
                if !s.ends_with(' ') {
                    s.push(' ');
                }
            } else {
                s.push(cb.ch);
            }
        }
        s
    }
}

fn same_line(a: &Rect, b: &Rect) -> bool {
    let a_mid = a[1] + a[3] / 2.0;
    let b_mid = b[1] + b[3] / 2.0;
    (a_mid - b_mid).abs() < a[3].max(b[3]) * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(s: &str) -> PageIndex {
        PageIndex::new(
            s.chars()
                .enumerate()
                .map(|(i, ch)| CharBox { ch, rect: Some([i as f32 * 5.0, 0.0, 5.0, 10.0]) })
                .collect(),
        )
    }

    #[test]
    fn ignora_acentos_e_maiusculas() {
        let idx = index("A INFORMAÇÃO está aqui");
        assert_eq!(idx.find(&normalize_query("informacao"), 10), vec![(2, 12)]);
        assert_eq!(idx.find(&normalize_query("ESTÁ"), 10), vec![(13, 17)]);
    }

    #[test]
    fn junta_espacos_e_quebras() {
        let idx = index("fim\r\nde   linha");
        assert_eq!(idx.find(&normalize_query("fim de linha"), 10).len(), 1);
    }

    #[test]
    fn une_retangulos_da_mesma_linha() {
        let idx = index("abcdef");
        assert_eq!(idx.rects(1, 4), vec![[5.0, 0.0, 15.0, 10.0]]);
    }
}
