// SPDX-License-Identifier: GPL-3.0-or-later
//! Confere a cópia PDF/A ou PDF/X recém-gravada.
//!
//! PDF/A: com o veraPDF, se estiver instalado (não vai no instalador).
//! PDF/X: não há validador livre; usam-se as verificações do próprio
//! aplicativo (`pdf_core::standards`).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

/// Resultado mostrado depois de gravar a cópia.
#[derive(Debug, Serialize, PartialEq)]
#[serde(tag = "tipo", rename_all = "camelCase")]
pub enum Validacao {
    /// O veraPDF validou: `falhas` vazio quando aprovado.
    #[serde(rename_all = "camelCase")]
    Verapdf { aprovado: bool, falhas: Vec<String> },
    /// Verificações do aplicativo (PDF/X): códigos dos problemas.
    #[serde(rename_all = "camelCase")]
    Proprio { problemas: Vec<String> },
    /// PDF/A sem o veraPDF instalado.
    SemValidador,
}

const TEMPO_MAXIMO: Duration = Duration::from_secs(180);
const MAX_FALHAS: usize = 12;

/// Programa do veraPDF: `VERAPDF`, PATH ou as pastas padrão do instalador.
pub fn localizar_verapdf() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("VERAPDF").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    let nomes: &[&str] = if cfg!(windows) { &["verapdf.bat", "verapdf.cmd"] } else { &["verapdf"] };
    let mut pastas: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect();
    // O instalador do veraPDF sugere ~/verapdf; no Windows também "Program Files".
    for var in ["USERPROFILE", "HOME"] {
        if let Some(casa) = std::env::var_os(var) {
            pastas.push(Path::new(&casa).join("verapdf"));
        }
    }
    for var in ["ProgramFiles", "LOCALAPPDATA"] {
        if let Some(raiz) = std::env::var_os(var) {
            pastas.push(Path::new(&raiz).join("verapdf"));
            pastas.push(Path::new(&raiz).join("veraPDF"));
        }
    }
    pastas.push(PathBuf::from("/opt/verapdf"));
    pastas.push(PathBuf::from("/usr/local/verapdf"));
    pastas.iter().flat_map(|d| nomes.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

/// Perfil do veraPDF para o nível; `None` para PDF/X.
pub fn perfil(nivel: pdf_core::archive::Level) -> Option<&'static str> {
    use pdf_core::archive::Level;
    match nivel {
        Level::A1b => Some("1b"),
        Level::A2b => Some("2b"),
        Level::A3b => Some("3b"),
        Level::X1a | Level::X4 => None,
    }
}

/// Roda o veraPDF e interpreta o relatório (formato MRR, XML).
pub fn verapdf(programa: &Path, arquivo: &Path, perfil: &str) -> Result<Validacao, String> {
    let mut comando = Command::new(programa);
    comando
        .args(["--flavour", perfil, "--format", "mrr", "--maxfailuresdisplayed", "1"])
        .arg(arquivo)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        comando.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut filho = comando.spawn().map_err(|e| e.to_string())?;
    let mut saida = filho.stdout.take().ok_or("sem saída")?;
    let leitor = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = saida.by_ref().take(16 * 1024 * 1024).read_to_end(&mut v);
        v
    });
    let prazo = Instant::now() + TEMPO_MAXIMO;
    loop {
        if filho.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        if Instant::now() > prazo {
            let _ = filho.kill();
            let _ = filho.wait();
            return Err("tempo esgotado".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let texto = String::from_utf8_lossy(&leitor.join().unwrap_or_default()).into_owned();
    ler_relatorio(&texto).ok_or_else(|| "relatório do veraPDF não reconhecido".into())
}

/// Lê `isCompliant` e as regras reprovadas de um relatório MRR.
fn ler_relatorio(xml: &str) -> Option<Validacao> {
    let inicio = xml.find("<validationReport")?;
    let cabecalho = &xml[inicio..inicio + xml[inicio..].find('>')?];
    let aprovado = atributo(cabecalho, "isCompliant")? == "true";
    let falhas = xml[inicio..]
        .split("<rule ")
        .skip(1)
        .map(|regra| (regra, &regra[..regra.find('>').unwrap_or(regra.len())]))
        .filter(|(_, abertura)| atributo(&format!(" {abertura}"), "status").as_deref() == Some("failed"))
        .take(MAX_FALHAS)
        .map(|(regra, abertura)| {
            let abertura = format!(" {abertura}");
            let clausula = atributo(&abertura, "clause").unwrap_or_default();
            let teste = atributo(&abertura, "testNumber").unwrap_or_default();
            let descricao = entre(regra, "<description>", "</description>").map(desescapar).unwrap_or_default();
            format!("{clausula}-{teste}: {}", descricao.trim())
        })
        .collect();
    Some(Validacao::Verapdf { aprovado, falhas })
}

fn atributo(tag: &str, nome: &str) -> Option<String> {
    let chave = format!(" {nome}=\"");
    let i = tag.find(&chave)? + chave.len();
    let f = tag[i..].find('"')?;
    Some(desescapar(&tag[i..i + f]))
}

fn entre<'a>(texto: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let i = texto.find(a)? + a.len();
    let f = texto[i..].find(b)?;
    Some(&texto[i..i + f])
}

fn desescapar(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_relatorio_aprovado_e_reprovado() {
        let ok = r#"<?xml version="1.0"?><report><jobs><job><validationReport jobEndStatus="normal" profileName="PDF/A-2B" statement="PDF file is compliant" isCompliant="true"><details passedRules="10" failedRules="0"/></validationReport></job></jobs></report>"#;
        assert_eq!(ler_relatorio(ok), Some(Validacao::Verapdf { aprovado: true, falhas: vec![] }));
        let ruim = r#"<validationReport profileName="PDF/A-1B" isCompliant="false"><details failedRules="2">
<rule specification="ISO 19005-1:2005" clause="6.3.5" testNumber="2" status="failed" failedChecks="1"><description>Fonts &amp; glyphs must be embedded</description><object>PDFont</object></rule>
<rule specification="ISO 19005-1:2005" clause="6.1.2" testNumber="1" status="passed" passedChecks="1"><description>ok</description></rule>
<rule specification="ISO 19005-1:2005" clause="6.7.2" testNumber="1" status="failed" failedChecks="1"><description>No XMP</description></rule>
</details></validationReport>"#;
        assert_eq!(
            ler_relatorio(ruim),
            Some(Validacao::Verapdf {
                aprovado: false,
                falhas: vec!["6.3.5-2: Fonts & glyphs must be embedded".into(), "6.7.2-1: No XMP".into()]
            })
        );
        assert_eq!(ler_relatorio("lixo"), None);
    }
}
