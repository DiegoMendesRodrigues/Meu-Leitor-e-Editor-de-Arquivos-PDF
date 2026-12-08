// SPDX-License-Identifier: GPL-3.0-or-later
//! Fontes para PDFs que não trazem a própria fonte incorporada.
//!
//! Ordem de busca: (1) fonte pedida instalada no sistema; (2) fonte pedida entre
//! as que acompanham o aplicativo; (3) substituta de mesmas métricas; (4) fonte
//! genérica do mesmo estilo (sem serifa, com serifa ou monoespaçada).

use std::collections::HashMap;
use std::path::PathBuf;

use fontdb::{Database, Family, Query, Stretch, Style, Weight};
use pdfium_render::prelude::*;

/// Nome pedido (normalizado) e substitutas de métricas compatíveis ou próximas.
const SUBSTITUTES: [(&str, &[&str]); 9] = [
    ("arial", &["Liberation Sans"]),
    ("helvetica", &["Arial", "Liberation Sans"]),
    ("timesnewroman", &["Liberation Serif"]),
    ("times", &["Times New Roman", "Liberation Serif"]),
    ("couriernew", &["Liberation Mono"]),
    ("courier", &["Courier New", "Liberation Mono"]),
    ("calibri", &["Carlito"]),
    ("cambria", &["Caladea"]),
    ("verdana", &["DejaVu Sans"]),
];

/// Minúsculas, sem espaços e sinais: "Times New Roman" = "timesnewroman".
fn key(name: &str) -> String {
    name.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// Família de um nome de fonte de PDF: "ABCDEF+TimesNewRomanPS-BoldMT" vira
/// "timesnewroman".
fn family_key(name: &str) -> String {
    let name = match name.split_once('+') {
        Some((tag, rest)) if tag.len() == 6 => rest,
        _ => name,
    };
    let mut family = key(name.split([',', '-']).next().unwrap_or(name));
    loop {
        let trimmed = ["bold", "italic", "oblique", "regular", "psmt", "mt", "ps"]
            .iter()
            .find_map(|s| family.strip_suffix(s))
            .filter(|rest| !rest.is_empty());
        match trimmed {
            Some(rest) => family = rest.to_string(),
            None => return family,
        }
    }
}

struct Source {
    db: Database,
    /// Família normalizada para o nome verdadeiro.
    families: HashMap<String, String>,
}

impl Source {
    fn new(db: Database) -> Self {
        let families = db
            .faces()
            .flat_map(|f| f.families.iter())
            .map(|(name, _)| (key(name), name.clone()))
            .collect();
        Self { db, families }
    }

    fn find(&self, family: &str, weight: u16, italic: bool) -> Option<(String, Vec<u8>)> {
        let name = self.families.get(family)?;
        let id = self.db.query(&Query {
            families: &[Family::Name(name)],
            weight: Weight(weight),
            stretch: Stretch::Normal,
            style: if italic { Style::Italic } else { Style::Normal },
        })?;
        // O PDFium recebe o arquivo inteiro: em coleções, só a primeira fonte serve.
        let data = self.db.with_face_data(id, |data, index| (index == 0).then(|| data.to_vec()))??;
        Some((name.clone(), data))
    }
}

struct Wanted {
    weight: u16,
    italic: bool,
    serif: bool,
    mono: bool,
}

pub struct Fonts {
    bundled_dirs: Vec<PathBuf>,
    /// Sistema e embutidas, nessa ordem; carregadas no primeiro uso.
    sources: Option<[Source; 2]>,
    next_id: u64,
    /// Fontes já lidas para medir texto.
    measured: std::collections::HashMap<(String, bool, bool), Option<Vec<u8>>>,
}

impl Fonts {
    pub fn new(bundled_dirs: Vec<PathBuf>) -> Self {
        Self { bundled_dirs, sources: None, next_id: 0, measured: Default::default() }
    }

    fn sources(&mut self) -> &[Source; 2] {
        let dirs = &self.bundled_dirs;
        self.sources.get_or_insert_with(|| {
            let mut system = Database::new();
            system.load_system_fonts();
            let mut bundled = Database::new();
            for dir in dirs {
                bundled.load_fonts_dir(dir);
            }
            [Source::new(system), Source::new(bundled)]
        })
    }

    /// Dados de uma fonte para escrever texto novo, com as mesmas regras de
    /// substituição usadas na leitura.
    /// Largura do texto na fonte, em múltiplos do corpo.
    pub fn width(&mut self, family: &str, bold: bool, italic: bool, text: &str) -> Option<f32> {
        let key = (family.to_string(), bold, italic);
        if !self.measured.contains_key(&key) {
            let data = self.find(family, bold, italic);
            self.measured.insert(key.clone(), data);
        }
        let face = ttf_parser::Face::parse(self.measured.get(&key)?.as_deref()?, 0).ok()?;
        let mut total = 0u32;
        for c in text.chars() {
            total += u32::from(face.glyph_hor_advance(face.glyph_index(c)?)?);
        }
        Some(total as f32 / f32::from(face.units_per_em()))
    }

    pub fn find(&mut self, family: &str, bold: bool, italic: bool) -> Option<Vec<u8>> {
        let style = Wanted { weight: if bold { 700 } else { 400 }, italic, serif: false, mono: false };
        self.resolve(family, &style).map(|(_, data)| data)
    }

    fn resolve(&mut self, face: &str, style: &Wanted) -> Option<(String, Vec<u8>)> {
        let wanted = family_key(face);
        let lower = wanted.as_str();
        let mono = style.mono || lower.contains("mono") || lower.contains("courier") || lower.contains("consol");
        let serif = style.serif
            || ((lower.contains("serif") && !lower.contains("sans"))
                || ["times", "roman", "georgia", "garamond", "book", "cambria"].iter().any(|s| lower.contains(s)));
        let generic: &[&str] = if mono {
            &["Liberation Mono", "Courier New", "DejaVu Sans Mono"]
        } else if serif {
            &["Liberation Serif", "Times New Roman", "DejaVu Serif"]
        } else {
            &["Liberation Sans", "Arial", "DejaVu Sans"]
        };
        let substitutes = SUBSTITUTES.iter().find(|(n, _)| *n == wanted).map_or(&[][..], |(_, s)| s);

        let candidates: Vec<String> = std::iter::once(wanted.clone())
            .chain(substitutes.iter().chain(generic).map(|n| key(n)))
            .collect();
        let sources = self.sources();
        candidates.iter().find_map(|family| {
            sources.iter().find_map(|s| s.find(family, style.weight, style.italic))
        })
    }
}

impl PdfiumCustomFontProvider for Fonts {
    fn provide(&mut self, request: PdfiumCustomFontProviderRequest) -> Option<PdfiumCustomFontProviderResponse> {
        // Símbolos e escritas asiáticas ficam com as fontes internas do PDFium
        // quando não há uma com o nome pedido.
        let latin = !matches!(
            request.character_set,
            PdfFontCharacterSet::Symbol
                | PdfFontCharacterSet::JapaneseShiftJis
                | PdfFontCharacterSet::KoreanHangul
                | PdfFontCharacterSet::ChineseGb2312
                | PdfFontCharacterSet::ChineseBig5
        );
        let name = key(&request.font_face);
        let weight = match request.weight {
            PdfFontWeight::Weight100 => 100,
            PdfFontWeight::Weight200 => 200,
            PdfFontWeight::Weight300 => 300,
            PdfFontWeight::Weight400Normal => 400,
            PdfFontWeight::Weight500 => 500,
            PdfFontWeight::Weight600 => 600,
            PdfFontWeight::Weight700Bold => 700,
            PdfFontWeight::Weight800 => 800,
            PdfFontWeight::Weight900 => 900,
            PdfFontWeight::Custom(w) => w.clamp(100, 900) as u16,
        };
        let style = Wanted {
            weight: if name.contains("bold") { weight.max(700) } else { weight },
            italic: request.is_italic || name.contains("italic") || name.contains("oblique"),
            serif: request.is_serif,
            mono: request.is_fixed_pitch,
        };
        let (font_face, data) = if latin {
            self.resolve(&request.font_face, &style)?
        } else {
            let wanted = family_key(&request.font_face);
            self.sources().iter().find_map(|s| s.find(&wanted, style.weight, style.italic))?
        };
        // Um identificador por pedido: o PDFium libera cada um separadamente.
        self.next_id += 1;
        Some(PdfiumCustomFontProviderResponse {
            id: self.next_id,
            font_face,
            character_set: request.character_set,
            data,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extrai_a_familia_do_nome() {
        assert_eq!(family_key("ABCDEF+TimesNewRomanPS-BoldItalicMT"), "timesnewroman");
        assert_eq!(family_key("Arial,Bold"), "arial");
        assert_eq!(family_key("ArialMT"), "arial");
        assert_eq!(family_key("Calibri Bold"), "calibri");
    }

    /// Exige as fontes baixadas por scripts/obter-fontes.
    #[test]
    fn traz_as_30_familias_e_usa_a_embutida() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/fontes");
        let mut fonts = Fonts::new(vec![dir]);
        let bundled = &fonts.sources()[1];
        assert_eq!(bundled.families.len(), 30, "{:?}", bundled.families.values());
        for family in bundled.families.keys() {
            assert!(bundled.find(family, 400, false).is_some(), "{family}");
        }
        let style = Wanted { weight: 700, italic: false, serif: false, mono: false };
        for name in ["Lora-Bold", "Calibri", "FonteQueNaoExiste"] {
            assert!(fonts.resolve(name, &style).is_some(), "{name}");
        }
    }
}
