// SPDX-License-Identifier: GPL-3.0-or-later
//! IA local: situação do Ollama, modelo recomendado para este computador,
//! instalação guiada (com a confirmação do usuário), abertura e download do
//! modelo. Só fala com endereços desta máquina e com o site oficial do Ollama.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};

use crate::erro::{Erro, erro};

pub static CANCELAR: AtomicBool = AtomicBool::new(false);

const INSTALADOR_WINDOWS: &str = "https://ollama.com/download/OllamaSetup.exe";
#[cfg(not(windows))]
const COMANDO_LINUX: &str = "curl -fsSL https://ollama.com/install.sh | sh";
const MAX_INSTALADOR: u64 = 3 * 1024 * 1024 * 1024;

/// Situação da IA local neste computador.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Situacao {
    /// O programa `ollama` foi encontrado.
    pub instalado: bool,
    /// O servidor configurado respondeu.
    pub servidor: bool,
    /// Modelos disponíveis no servidor.
    pub modelos: Vec<String>,
    /// O modelo configurado está entre eles.
    pub modelo_pronto: bool,
}

/// Modelo sugerido de acordo com a memória do computador.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Recomendacao {
    pub memoria_gb: f32,
    pub video_gb: Option<f32>,
    pub modelo: &'static str,
    /// Tamanho aproximado do download do modelo, em GB.
    pub tamanho_gb: f32,
    /// Menos de 4 GB de memória: a IA local fica lenta ou não roda.
    pub fraco: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progresso {
    /// "instalador", "instalando" ou "modelo".
    pub etapa: &'static str,
    pub feito: u64,
    pub total: u64,
}

fn agente(tempo: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_global(Some(tempo))
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build()
        .into()
}

/// "http://127.0.0.1:11434" a partir do endereço de chat configurado.
pub fn base(endereco: &str) -> String {
    let resto = endereco.strip_prefix("http://").unwrap_or(endereco);
    format!("http://{}", resto.split(['/', '?', '#']).next().unwrap_or(""))
}

/// Programa do Ollama, se instalado.
pub fn programa() -> Option<PathBuf> {
    pdf_core::import::find_program(&["ollama"], &["Programs\\Ollama", "Ollama"])
        .or_else(|| ["/usr/local/bin/ollama", "/usr/bin/ollama"].iter().map(PathBuf::from).find(|p| p.is_file()))
}

/// O nome do modelo combina com um nome listado ("llama3.1" = "llama3.1:latest").
fn mesmo_modelo(pedido: &str, listado: &str) -> bool {
    let normal = |s: &str| if s.contains(':') { s.to_string() } else { format!("{s}:latest") };
    normal(pedido.trim()) == normal(listado.trim())
}

/// Lista os modelos do servidor: API do Ollama ou, para outros servidores, `/v1/models`.
fn modelos(base: &str) -> Option<Vec<String>> {
    let a = agente(Duration::from_secs(5));
    if let Ok(mut r) = a.get(&format!("{base}/api/tags")).call() {
        if r.status() == 200 {
            let v: Value = serde_json::from_slice(&r.body_mut().with_config().limit(4 << 20).read_to_vec().ok()?).ok()?;
            return Some(
                v["models"].as_array().into_iter().flatten().filter_map(|m| m["name"].as_str().map(str::to_string)).collect(),
            );
        }
        let mut r = a.get(&format!("{base}/v1/models")).call().ok()?;
        let v: Value = serde_json::from_slice(&r.body_mut().with_config().limit(4 << 20).read_to_vec().ok()?).ok()?;
        return Some(v["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(str::to_string)).collect());
    }
    None
}

pub fn situacao(endereco: &str, modelo: &str) -> Situacao {
    let lista = if crate::ia::endereco_local_valido(endereco) { modelos(&base(endereco)) } else { None };
    Situacao {
        instalado: programa().is_some(),
        servidor: lista.is_some(),
        modelo_pronto: lista.as_ref().is_some_and(|l| l.iter().any(|m| mesmo_modelo(modelo, m))),
        modelos: lista.unwrap_or_default(),
    }
}

// ------------------------------------------------------------ recomendação

/// Windows PowerShell pelo caminho completo e sem o `PSModulePath` herdado
/// (aberto a partir do PowerShell 7, ele não carregaria os próprios módulos).
#[cfg(windows)]
fn powershell(script: &str) -> Command {
    let raiz = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let exe = PathBuf::from(raiz).join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe");
    let mut c = Command::new(if exe.is_file() { exe } else { PathBuf::from("powershell") });
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]).env_remove("PSModulePath");
    c
}

/// Como `saida`, mas devolve também o erro, para mostrar ao usuário.
#[cfg(windows)]
fn saida_ou_erro(mut c: Command) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let o = c.stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    let texto = String::from_utf8_lossy(&o.stdout).trim().to_string();
    if o.status.success() && !texto.is_empty() {
        Ok(texto)
    } else {
        let erro = String::from_utf8_lossy(&o.stderr);
        Err(format!("{} {}", o.status, erro.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim()))
    }
}

fn saida(mut c: Command) -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let o = c.stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

fn memoria_gb() -> f32 {
    let bytes: Option<f64> = if cfg!(windows) {
        #[cfg(windows)]
        let c = powershell("(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory");
        #[cfg(not(windows))]
        let c = Command::new("true");
        saida(c).and_then(|s| s.trim().parse().ok())
    } else {
        std::fs::read_to_string("/proc/meminfo").ok().and_then(|m| {
            m.lines()
                .find(|l| l.starts_with("MemTotal:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())
                .map(|kb| kb * 1024.0)
        })
    };
    bytes.map_or(0.0, |b| (b / 1_073_741_824.0) as f32)
}

/// Memória da maior placa NVIDIA, se houver (outras placas: não informado).
fn video_gb() -> Option<f32> {
    let mut c = Command::new("nvidia-smi");
    c.args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"]);
    saida(c)?.lines().filter_map(|l| l.trim().parse::<f32>().ok()).fold(None, |m: Option<f32>, v| Some(m.map_or(v, |m| m.max(v)))).map(|mib| mib / 1024.0)
}

pub fn escolher(memoria_gb: f32, video_gb: Option<f32>) -> Recomendacao {
    let (modelo, tamanho_gb) = if memoria_gb >= 15.0 || video_gb.is_some_and(|v| v >= 7.5) {
        ("llama3.1:8b", 4.9)
    } else if memoria_gb >= 7.5 {
        ("llama3.2:3b", 2.0)
    } else {
        ("llama3.2:1b", 1.3)
    };
    Recomendacao { memoria_gb, video_gb, modelo, tamanho_gb, fraco: memoria_gb > 0.0 && memoria_gb < 4.0 }
}

pub fn recomendar() -> Recomendacao {
    escolher(memoria_gb(), video_gb())
}

// ------------------------------------------------------------ instalação

/// Windows: baixa o instalador oficial, confere a assinatura digital e instala
/// na conta do usuário, sem pedir administrador.
#[cfg(windows)]
pub fn instalar(progresso: &mut dyn FnMut(Progresso)) -> Result<(), Erro> {
    CANCELAR.store(false, Ordering::Relaxed);
    let pasta = pdf_core::import::TempDir::new().map_err(|e| erro("ollamaInstalar", e))?;
    let arquivo = pasta.0.join("OllamaSetup.exe");
    let mut r = agente(Duration::from_secs(3600)).get(INSTALADOR_WINDOWS).call().map_err(|e| erro("ollamaRede", e))?;
    if r.status() != 200 {
        return Err(erro("ollamaRede", r.status()));
    }
    let total = r.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(0);
    let mut leitor = r.body_mut().with_config().limit(MAX_INSTALADOR).reader();
    let mut destino = std::fs::File::create(&arquivo).map_err(|e| erro("ollamaInstalar", e))?;
    let mut buf = vec![0u8; 256 * 1024];
    let (mut feito, mut ultimo) = (0u64, Instant::now());
    loop {
        if CANCELAR.load(Ordering::Relaxed) {
            return Err(erro("cancelado", ""));
        }
        let n = leitor.read(&mut buf).map_err(|e| erro("ollamaRede", e))?;
        if n == 0 {
            break;
        }
        destino.write_all(&buf[..n]).map_err(|e| erro("ollamaInstalar", e))?;
        feito += n as u64;
        if ultimo.elapsed() > Duration::from_millis(250) {
            progresso(Progresso { etapa: "instalador", feito, total });
            ultimo = Instant::now();
        }
    }
    drop(destino);
    conferir_assinatura(&arquivo)?;
    progresso(Progresso { etapa: "instalando", feito: 0, total: 0 });
    let mut c = Command::new(&arquivo);
    // O instalador do Ollama já instala por usuário (sem administrador).
    c.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]);
    let status = c.status().map_err(|e| erro("ollamaInstalar", e))?;
    if !status.success() {
        return Err(erro("ollamaInstalar", status));
    }
    abrir()
}

/// Só aceita o instalador com assinatura Authenticode válida da Ollama.
#[cfg(windows)]
fn conferir_assinatura(arquivo: &std::path::Path) -> Result<(), Erro> {
    // Com -Command, argumentos extras não chegam em $args: o caminho vai por variável de ambiente.
    let mut c = powershell(
        "$s = Get-AuthenticodeSignature -LiteralPath $env:MEU_LEITOR_ARQUIVO; \"$($s.Status)|$($s.SignerCertificate.Subject)\"",
    );
    c.env("MEU_LEITOR_ARQUIVO", arquivo);
    let texto = saida_ou_erro(c).map_err(|e| erro("ollamaAssinatura", e))?;
    let (status, assunto) = texto.trim().split_once('|').unwrap_or(("", ""));
    if status == "Valid" && assunto.to_lowercase().contains("ollama") {
        Ok(())
    } else {
        Err(erro("ollamaAssinatura", texto.trim()))
    }
}

/// Linux: o instalador oficial precisa de `sudo`; abre um terminal com o
/// comando para o usuário confirmar com a própria senha.
#[cfg(not(windows))]
pub fn instalar(_progresso: &mut dyn FnMut(Progresso)) -> Result<(), Erro> {
    let script = format!("{COMANDO_LINUX}; echo; read -p 'Enter…' _");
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
    Err(erro("ollamaTerminal", COMANDO_LINUX))
}

/// Abre o Ollama (o aplicativo da bandeja no Windows; `ollama serve` nos demais).
pub fn abrir() -> Result<(), Erro> {
    if servidor_no_ar(Duration::ZERO) {
        return Ok(());
    }
    // O aplicativo da bandeja nem sempre liga o servidor (por exemplo, logo
    // após instalar); se ele não responder em alguns segundos, `ollama serve`.
    #[cfg(windows)]
    if let Some(app) = std::env::var_os("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("Programs").join("Ollama").join("ollama app.exe"))
        .filter(|p| p.is_file())
        && Command::new(app).spawn().is_ok()
        && servidor_no_ar(Duration::from_secs(8))
    {
        return Ok(());
    }
    let programa = programa().ok_or_else(|| erro("ollamaAbrir", "ollama"))?;
    let mut c = Command::new(programa);
    c.arg("serve").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000 | 0x0000_0008); // sem janela, desanexado
    }
    c.spawn().map_err(|e| erro("ollamaAbrir", e))?;
    if servidor_no_ar(Duration::from_secs(30)) { Ok(()) } else { Err(erro("ollamaAbrir", "tempo esgotado")) }
}

/// Espera até `tempo` o servidor padrão responder.
fn servidor_no_ar(tempo: Duration) -> bool {
    let prazo = Instant::now() + tempo;
    loop {
        if modelos("http://127.0.0.1:11434").is_some() {
            return true;
        }
        if Instant::now() >= prazo {
            return false;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Baixa o modelo pelo próprio Ollama (`/api/pull`), com progresso.
pub fn baixar_modelo(endereco: &str, modelo: &str, progresso: &mut dyn FnMut(Progresso)) -> Result<(), Erro> {
    CANCELAR.store(false, Ordering::Relaxed);
    if !crate::ia::endereco_local_valido(endereco) {
        return Err(erro("iaLocalEndereco", endereco));
    }
    if modelo.trim().is_empty() || modelo.len() > 200 || modelo.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(erro("iaLocalEndereco", modelo));
    }
    let mut r = agente(Duration::from_secs(6 * 3600))
        .post(&format!("{}/api/pull", base(endereco)))
        .header("content-type", "application/json")
        .send(json!({ "model": modelo, "stream": true }).to_string())
        .map_err(|e| erro("iaLocalRede", e))?;
    if r.status() != 200 {
        let texto = r.body_mut().read_to_string().unwrap_or_default();
        return Err(erro("ollamaModelo", texto));
    }
    let leitor = BufReader::new(r.into_body().into_reader());
    let mut ultimo = Instant::now();
    for linha in leitor.lines() {
        if CANCELAR.load(Ordering::Relaxed) {
            return Err(erro("cancelado", ""));
        }
        let linha = linha.map_err(|e| erro("iaLocalRede", e))?;
        let Ok(v) = serde_json::from_str::<Value>(&linha) else { continue };
        if let Some(e) = v["error"].as_str() {
            return Err(erro("ollamaModelo", e));
        }
        if v["status"] == "success" {
            return Ok(());
        }
        if let (Some(feito), Some(total)) = (v["completed"].as_u64(), v["total"].as_u64())
            && ultimo.elapsed() > Duration::from_millis(250)
        {
            progresso(Progresso { etapa: "modelo", feito, total });
            ultimo = Instant::now();
        }
    }
    Err(erro("ollamaModelo", "download interrompido"))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn escolhe_modelo_pela_memoria() {
        assert_eq!(escolher(3.5, None).modelo, "llama3.2:1b");
        assert!(escolher(3.5, None).fraco);
        assert_eq!(escolher(7.8, None).modelo, "llama3.2:3b");
        assert_eq!(escolher(15.9, None).modelo, "llama3.1:8b");
        assert_eq!(escolher(8.0, Some(8.0)).modelo, "llama3.1:8b");
        assert!(!escolher(0.0, None).fraco, "memória desconhecida não é dada como fraca");
    }

    #[test]
    fn nomes_de_modelo_e_endereco_base() {
        assert!(mesmo_modelo("llama3.1", "llama3.1:latest"));
        assert!(mesmo_modelo("llama3.2:3b", "llama3.2:3b"));
        assert!(!mesmo_modelo("llama3.2:3b", "llama3.2:1b"));
        assert_eq!(base("http://127.0.0.1:11434/v1/chat/completions"), "http://127.0.0.1:11434");
        assert_eq!(base("http://[::1]:8080/v1"), "http://[::1]:8080");
    }
}

