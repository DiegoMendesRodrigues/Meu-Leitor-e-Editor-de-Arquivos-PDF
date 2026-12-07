// SPDX-License-Identifier: GPL-3.0-or-later
//! Lê a conformidade PDF/A **declarada** nos metadados XMP do arquivo.
//!
//! O PDF/A exige que o fluxo de metadados XMP não seja comprimido, então basta
//! procurar `pdfaid:part` e `pdfaid:conformance` nos bytes do arquivo. Isto não
//! valida o arquivo: apenas informa o que ele declara (a validação usa veraPDF).

use std::io::Read;
use std::path::Path;

const MAX_BYTES: u64 = 256 * 1024 * 1024;

pub fn declared_pdfa(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES).read_to_end(&mut bytes).ok()?;
    let part = value_after(&bytes, b"pdfaid:part")?;
    let part = part.chars().find(|c| c.is_ascii_digit())?;
    let conformance = value_after(&bytes, b"pdfaid:conformance")
        .and_then(|v| v.chars().find(|c| c.is_ascii_alphabetic()))
        .map(|c| c.to_ascii_lowercase().to_string())
        .unwrap_or_default();
    Some(format!("PDF/A-{part}{conformance}"))
}

/// Devolve o valor depois de `key`, aceitando as duas formas do XMP:
/// atributo (`pdfaid:part="2"`) e elemento (`<pdfaid:part>2</pdfaid:part>`).
fn value_after(haystack: &[u8], key: &[u8]) -> Option<String> {
    let pos = haystack.windows(key.len()).position(|w| w == key)?;
    let rest = &haystack[pos + key.len()..];
    let start = rest.iter().position(|b| !matches!(b, b'=' | b'"' | b'\'' | b'>' | b' '))?;
    let rest = &rest[start..];
    let end = rest
        .iter()
        .position(|b| matches!(b, b'"' | b'\'' | b'<'))
        .unwrap_or(rest.len())
        .min(8);
    Some(String::from_utf8_lossy(&rest[..end]).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::value_after;

    #[test]
    fn le_atributo_e_elemento() {
        assert_eq!(value_after(br#"<x pdfaid:part="2" />"#, b"pdfaid:part").as_deref(), Some("2"));
        assert_eq!(
            value_after(b"<pdfaid:conformance>B</pdfaid:conformance>", b"pdfaid:conformance").as_deref(),
            Some("B")
        );
    }
}
