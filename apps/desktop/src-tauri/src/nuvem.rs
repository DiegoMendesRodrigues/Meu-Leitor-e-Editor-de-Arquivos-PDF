// SPDX-License-Identifier: GPL-3.0-or-later
//! Armazenamento em nuvem: OneDrive (Microsoft Graph), Google Drive e Dropbox.
//!
//! Camada comum: autorização OAuth 2.0 com PKCE pelo navegador do sistema e
//! retorno num endereço desta máquina (RFC 8252), com `state` conferido; o
//! token de renovação fica no cofre do sistema e o de acesso só na memória.
//! Os arquivos abertos da nuvem ficam ligados à versão remota baixada (eTag,
//! versão ou rev); ao enviar, a versão é conferida e, se a da nuvem mudou, o
//! envio para com um conflito: nada é sobrescrito sem o usuário escolher.
//!
//! Os identificadores dos aplicativos registrados em cada serviço vêm da
//! compilação (variáveis `MEU_LEITOR_*_CLIENT_ID`); sem eles o serviço aparece
//! como não configurado.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::erro::{Erro, erro};
use crate::versoes::{agora_ms, sha256};

/// Interrompe a transferência ou a espera pela autorização.
pub static CANCELAR: AtomicBool = AtomicBool::new(false);

/// Maior arquivo aceito, para não esgotar a memória.
const MAX_ARQUIVO: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Servico {
    Onedrive,
    Gdrive,
    Dropbox,
}

impl Servico {
    pub const TODOS: [Servico; 3] = [Servico::Onedrive, Servico::Gdrive, Servico::Dropbox];

    fn nome(self) -> &'static str {
        match self {
            Servico::Onedrive => "onedrive",
            Servico::Gdrive => "gdrive",
            Servico::Dropbox => "dropbox",
        }
    }

    fn de(nome: &str) -> Option<Servico> {
        Servico::TODOS.into_iter().find(|s| s.nome() == nome)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub nome: String,
    pub pasta: bool,
    pub tamanho: Option<u64>,
    pub modificado: Option<String>,
    /// eTag (OneDrive), versão (Google Drive) ou rev (Dropbox).
    pub versao: String,
    pub mime: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "tipo", rename_all = "camelCase")]
pub enum Envio {
    Enviado { item: Item },
    /// A versão da nuvem mudou desde o download: nada foi gravado.
    Conflito { remota: Item },
}

/// Operações comuns aos serviços. `progresso(feitos, total)` devolve `false`
/// para interromper.
pub trait Armazenamento {
    fn conta(&self) -> Result<String, Erro>;
    fn listar(&self, pasta: Option<&str>) -> Result<Vec<Item>, Erro>;
    fn info(&self, id: &str) -> Result<Item, Erro>;
    fn baixar(&self, id: &str, progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<(Item, Vec<u8>), Erro>;
    /// Cria um arquivo; se já existir um com o nome, falha com `nuvemExiste`.
    fn criar(&self, pasta: Option<&str>, nome: &str, dados: &[u8], progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<Item, Erro>;
    /// Substitui o conteúdo só se a versão na nuvem ainda for `versao`.
    fn atualizar(&self, id: &str, versao: &str, dados: &[u8], progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<Envio, Erro>;
}

/// Envia o documento: atualiza o arquivo ligado (conferindo a versão) ou cria um novo.
pub fn enviar_documento(
    arm: &dyn Armazenamento,
    ligado: Option<(&str, &str)>,
    pasta: Option<&str>,
    nome: &str,
    dados: &[u8],
    progresso: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<Envio, Erro> {
    match ligado {
        Some((id, versao)) => arm.atualizar(id, versao, dados, progresso),
        None => arm.criar(pasta, nome, dados, progresso).map(|item| Envio::Enviado { item }),
    }
}

/// Nome da cópia gravada quando há conflito: "Contrato (conflito 2026-12-09 14.05).pdf".
pub fn nome_copia(nome: &str, quando: &str) -> String {
    let (base, ext) = match nome.rfind('.') {
        Some(i) if i > 0 => (&nome[..i], &nome[i..]),
        _ => (nome, ""),
    };
    format!("{base} (conflito {quando}){ext}")
}

/// Nome seguro para um arquivo local: sem separadores nem caracteres proibidos,
/// sem nomes reservados do Windows (CON, NUL, COM1…) e sempre com extensão de
/// documento, para que um arquivo remoto chamado "x.exe" nunca vire executável.
pub fn nome_local(nome: &str) -> String {
    let mut limpo: String = nome
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect::<String>()
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .chars()
        .take(150)
        .collect();
    if limpo.is_empty() {
        return "documento.pdf".into();
    }
    let raiz = limpo.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let reservado = matches!(raiz.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (raiz.len() == 4
            && (raiz.starts_with("COM") || raiz.starts_with("LPT"))
            && raiz.as_bytes()[3].is_ascii_digit());
    if reservado {
        limpo.insert(0, '_');
    }
    let minusculo = limpo.to_lowercase();
    if ![".pdf", ".fdf", ".xfdf"].iter().any(|e| minusculo.ends_with(e)) {
        limpo.push_str(".pdf");
    }
    limpo
}

// ---------------------------------------------------------------- utilidades

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Base64 para URLs, sem preenchimento (RFC 4648 §5).
pub fn base64url(dados: &[u8]) -> String {
    let mut s = String::with_capacity(dados.len() * 4 / 3 + 2);
    for bloco in dados.chunks(3) {
        let n = (u32::from(bloco[0]) << 16) | (u32::from(*bloco.get(1).unwrap_or(&0)) << 8) | u32::from(*bloco.get(2).unwrap_or(&0));
        for i in 0..=bloco.len() {
            s.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    s
}

fn aleatorio(n: usize) -> Result<String, Erro> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).map_err(|e| erro("outro", e))?;
    Ok(base64url(&b))
}

/// Codifica um componente de URL (RFC 3986, caracteres não reservados ficam).
pub fn codificar(s: &str) -> String {
    let mut saida = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            saida.push(b as char);
        } else {
            saida.push_str(&format!("%{b:02X}"));
        }
    }
    saida
}

fn decodificar(s: &str) -> String {
    let b = s.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => v.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(x) => {
                        v.push(x);
                        i += 2;
                    }
                    Err(_) => v.push(b'%'),
                }
            }
            c => v.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&v).into_owned()
}

/// Parâmetros de uma consulta "a=1&b=2".
pub fn consulta(q: &str) -> HashMap<String, String> {
    q.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (decodificar(k), decodificar(v))
        })
        .collect()
}

/// JSON só com ASCII, como o cabeçalho Dropbox-API-Arg exige.
pub fn json_ascii(v: &Value) -> String {
    let mut s = String::new();
    for c in v.to_string().chars() {
        if c.is_ascii() {
            s.push(c);
        } else {
            let mut buf = [0u16; 2];
            for u in c.encode_utf16(&mut buf) {
                s.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    s
}

fn iguais(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

// ---------------------------------------------------------------- OAuth

struct ConfigOAuth {
    autorizar: &'static str,
    token: &'static str,
    escopo: &'static str,
    extras: &'static [(&'static str, &'static str)],
    /// Porta fixa (o Dropbox exige o endereço de retorno exato).
    porta: u16,
}

fn config_oauth(s: Servico) -> ConfigOAuth {
    match s {
        Servico::Onedrive => ConfigOAuth {
            autorizar: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
            token: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
            escopo: "offline_access Files.ReadWrite User.Read",
            extras: &[("prompt", "select_account")],
            porta: 0,
        },
        Servico::Gdrive => ConfigOAuth {
            autorizar: "https://accounts.google.com/o/oauth2/v2/auth",
            token: "https://oauth2.googleapis.com/token",
            escopo: "https://www.googleapis.com/auth/drive.file",
            extras: &[("access_type", "offline"), ("prompt", "consent")],
            porta: 0,
        },
        Servico::Dropbox => ConfigOAuth {
            autorizar: "https://www.dropbox.com/oauth2/authorize",
            token: "https://api.dropboxapi.com/oauth2/token",
            escopo: "account_info.read files.metadata.read files.content.read files.content.write",
            extras: &[("token_access_type", "offline")],
            porta: 53682,
        },
    }
}

/// Identificador do aplicativo no serviço (e o segredo do Google, que para
/// aplicativos instalados não é segredo). Definido na compilação; em
/// desenvolvimento, também pelo ambiente.
fn cliente(s: Servico) -> Option<(String, Option<String>)> {
    let (id, segredo) = match s {
        Servico::Onedrive => (option_env!("MEU_LEITOR_ONEDRIVE_CLIENT_ID"), None),
        Servico::Gdrive => (option_env!("MEU_LEITOR_GOOGLE_CLIENT_ID"), option_env!("MEU_LEITOR_GOOGLE_CLIENT_SECRET")),
        Servico::Dropbox => (option_env!("MEU_LEITOR_DROPBOX_CLIENT_ID"), None),
    };
    let var = |nome: &str| if cfg!(debug_assertions) { std::env::var(nome).ok() } else { None };
    let id = id.map(str::to_string).or_else(|| {
        var(match s {
            Servico::Onedrive => "MEU_LEITOR_ONEDRIVE_CLIENT_ID",
            Servico::Gdrive => "MEU_LEITOR_GOOGLE_CLIENT_ID",
            Servico::Dropbox => "MEU_LEITOR_DROPBOX_CLIENT_ID",
        })
    })?;
    let segredo = segredo.map(str::to_string).or_else(|| (s == Servico::Gdrive).then(|| var("MEU_LEITOR_GOOGLE_CLIENT_SECRET")).flatten());
    (!id.trim().is_empty()).then_some((id, segredo))
}

pub fn configurado(s: Servico) -> bool {
    cliente(s).is_some()
}

#[derive(Serialize, Deserialize, Default)]
struct Guardado {
    renovacao: String,
    conta: Option<String>,
}

fn cofre(s: Servico) -> Result<keyring::Entry, Erro> {
    keyring::Entry::new("MeuLeitorPDF", &format!("nuvem-{}", s.nome())).map_err(|e| erro("nuvemCofre", e))
}

fn guardado(s: Servico) -> Option<Guardado> {
    cofre(s).ok()?.get_password().ok().and_then(|t| serde_json::from_str(&t).ok())
}

fn guardar(s: Servico, g: &Guardado) -> Result<(), Erro> {
    let texto = serde_json::to_string(g).map_err(|e| erro("outro", e))?;
    cofre(s)?.set_password(&texto).map_err(|e| erro("nuvemCofre", e))
}

/// Tokens de acesso em memória, com o vencimento.
static ACESSOS: Mutex<Vec<(Servico, String, Instant)>> = Mutex::new(Vec::new());

fn agente() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(300)))
        .max_redirects(5)
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build()
        .into()
}

fn ler_json(r: &mut ureq::http::Response<ureq::Body>) -> Result<Value, Erro> {
    let bytes = r.body_mut().with_config().limit(16 * 1024 * 1024).read_to_vec().map_err(|e| erro("nuvemRede", e))?;
    serde_json::from_slice(&bytes).map_err(|e| erro("nuvemResposta", e))
}

fn ler_texto(r: &mut ureq::http::Response<ureq::Body>) -> String {
    r.body_mut().with_config().limit(1024 * 1024).read_to_string().unwrap_or_default()
}

fn trocar_token(s: Servico, formulario: Vec<(&str, String)>) -> Result<Value, Erro> {
    let cfg = config_oauth(s);
    let (id, segredo) = cliente(s).ok_or_else(|| erro("nuvemNaoConfigurado", s.nome()))?;
    let mut campos = formulario;
    campos.push(("client_id", id));
    if let Some(segredo) = segredo {
        campos.push(("client_secret", segredo));
    }
    let mut r = agente()
        .post(cfg.token)
        .send_form(campos.iter().map(|(k, v)| (*k, v.as_str())))
        .map_err(|e| erro("nuvemRede", e))?;
    let status = r.status().as_u16();
    if status != 200 {
        let texto = ler_texto(&mut r);
        let desconectado = status == 400 && texto.contains("invalid_grant");
        return Err(erro(if desconectado { "nuvemDesconectado" } else { "nuvemAutorizacao" }, texto.chars().take(300).collect::<String>()));
    }
    ler_json(&mut r)
}

fn registrar_acesso(s: Servico, v: &Value) -> Result<String, Erro> {
    let acesso = v["access_token"].as_str().ok_or_else(|| erro("nuvemAutorizacao", "sem access_token"))?.to_string();
    let vence = Instant::now() + Duration::from_secs(v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(60));
    let mut a = ACESSOS.lock().map_err(|e| erro("outro", e))?;
    a.retain(|(x, _, _)| *x != s);
    a.push((s, acesso.clone(), vence));
    Ok(acesso)
}

/// Token de acesso válido, renovando quando preciso.
fn acesso(s: Servico) -> Result<String, Erro> {
    static RENOVANDO: Mutex<()> = Mutex::new(());
    // Listagens em paralelo esperam aqui e usam o acesso renovado pela primeira.
    let _vez = RENOVANDO.lock().map_err(|e| erro("outro", e))?;
    if let Some((_, t, _)) = ACESSOS.lock().map_err(|e| erro("outro", e))?.iter().find(|(x, _, v)| *x == s && *v > Instant::now()) {
        return Ok(t.clone());
    }
    let mut g = guardado(s).ok_or_else(|| erro("nuvemDesconectado", s.nome()))?;
    let resposta = match trocar_token(s, vec![("grant_type", "refresh_token".into()), ("refresh_token", g.renovacao.clone())]) {
        Err(e) if e.code == "nuvemDesconectado" => {
            let _ = cofre(s).and_then(|c| c.delete_credential().map_err(|e| erro("nuvemCofre", e)));
            return Err(e);
        }
        r => r?,
    };
    // A Microsoft troca o token de renovação a cada uso.
    if let Some(novo) = resposta["refresh_token"].as_str()
        && novo != g.renovacao {
            g.renovacao = novo.to_string();
            guardar(s, &g)?;
        }
    registrar_acesso(s, &resposta)
}

const PAGINA_RETORNO: &str = "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>Meu Leitor e Editor de PDF</title></head>\
<body style=\"font-family:sans-serif;text-align:center;margin-top:15vh\"><h1>&#10003;</h1>\
<p>Pronto. Volte ao aplicativo; esta janela pode ser fechada.</p></body></html>";

/// Espera o navegador voltar com o código; recusa respostas com `state` diferente.
fn esperar_retorno(ouvinte: &TcpListener, estado: &str) -> Result<String, Erro> {
    ouvinte.set_nonblocking(true).map_err(|e| erro("outro", e))?;
    let prazo = Instant::now() + Duration::from_secs(300);
    loop {
        if CANCELAR.load(Ordering::Relaxed) {
            return Err(erro("cancelado", ""));
        }
        if Instant::now() > prazo {
            return Err(erro("nuvemTempo", ""));
        }
        let (mut conexao, _) = match ouvinte.accept() {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(150));
                continue;
            }
            Err(e) => return Err(erro("outro", e)),
        };
        let _ = conexao.set_nonblocking(false);
        let _ = conexao.set_read_timeout(Some(Duration::from_secs(10)));
        let mut buf = [0u8; 8192];
        let n = conexao.read(&mut buf).unwrap_or(0);
        let pedido = String::from_utf8_lossy(&buf[..n]);
        let alvo = pedido.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("");
        let Some(q) = alvo.strip_prefix("/?") else {
            let _ = conexao.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            continue;
        };
        let p = consulta(q);
        let resposta = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{PAGINA_RETORNO}",
            PAGINA_RETORNO.len()
        );
        let _ = conexao.write_all(resposta.as_bytes());
        if !p.get("state").is_some_and(|s| iguais(s, estado)) {
            // Outra página tentando se passar pelo retorno: ignora.
            continue;
        }
        if let Some(e) = p.get("error") {
            return Err(erro("nuvemNegado", e));
        }
        return p.get("code").cloned().ok_or_else(|| erro("nuvemAutorizacao", "sem código"));
    }
}

/// Autoriza o aplicativo na conta do usuário. `abrir` mostra o endereço no navegador.
pub fn conectar(s: Servico, abrir: &dyn Fn(&str) -> Result<(), Erro>) -> Result<String, Erro> {
    CANCELAR.store(false, Ordering::Relaxed);
    let cfg = config_oauth(s);
    let (id, _) = cliente(s).ok_or_else(|| erro("nuvemNaoConfigurado", s.nome()))?;
    let verificador = aleatorio(48)?;
    let desafio = base64url(&sha2_256(verificador.as_bytes()));
    let estado = aleatorio(24)?;
    let ouvinte = TcpListener::bind(("127.0.0.1", cfg.porta)).map_err(|e| erro("nuvemPorta", e))?;
    let porta = ouvinte.local_addr().map_err(|e| erro("outro", e))?.port();
    let retorno = format!("http://127.0.0.1:{porta}/");
    let mut url = format!(
        "{}?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&code_challenge={}&code_challenge_method=S256",
        cfg.autorizar,
        codificar(&id),
        codificar(&retorno),
        codificar(cfg.escopo),
        estado,
        desafio
    );
    for (k, v) in cfg.extras {
        url.push_str(&format!("&{k}={}", codificar(v)));
    }
    abrir(&url)?;
    let codigo = esperar_retorno(&ouvinte, &estado)?;
    let tokens = trocar_token(
        s,
        vec![
            ("grant_type", "authorization_code".into()),
            ("code", codigo),
            ("redirect_uri", retorno),
            ("code_verifier", verificador),
        ],
    )?;
    let renovacao = tokens["refresh_token"].as_str().ok_or_else(|| erro("nuvemAutorizacao", "sem refresh_token"))?;
    registrar_acesso(s, &tokens)?;
    guardar(s, &Guardado { renovacao: renovacao.to_string(), conta: None })?;
    let conta = servico(s).conta().unwrap_or_default();
    guardar(s, &Guardado { renovacao: renovacao.to_string(), conta: Some(conta.clone()) })?;
    Ok(conta)
}

fn sha2_256(dados: &[u8]) -> Vec<u8> {
    use sha2::Digest;
    sha2::Sha256::digest(dados).to_vec()
}

/// Esquece a conta nesta máquina e, quando o serviço permite, revoga o acesso.
pub fn desconectar(s: Servico) -> Result<(), Erro> {
    if let Some(g) = guardado(s) {
        let a = agente();
        let _ = match s {
            Servico::Gdrive => a.post("https://oauth2.googleapis.com/revoke").send_form([("token", g.renovacao.as_str())]).map(|_| ()),
            Servico::Dropbox => match acesso(s) {
                Ok(t) => a.post("https://api.dropboxapi.com/2/auth/token/revoke").header("authorization", format!("Bearer {t}")).send_empty().map(|_| ()),
                Err(_) => Ok(()),
            },
            Servico::Onedrive => Ok(()),
        };
    }
    if let Ok(mut a) = ACESSOS.lock() {
        a.retain(|(x, _, _)| *x != s);
    }
    match cofre(s)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(erro("nuvemCofre", e)),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conta {
    pub servico: Servico,
    pub configurado: bool,
    pub conectado: bool,
    pub conta: Option<String>,
}

pub fn contas() -> Vec<Conta> {
    Servico::TODOS
        .into_iter()
        .map(|s| {
            let g = guardado(s);
            Conta { servico: s, configurado: configurado(s), conectado: g.is_some(), conta: g.and_then(|g| g.conta) }
        })
        .collect()
}

pub fn servico(s: Servico) -> Box<dyn Armazenamento> {
    match s {
        Servico::Onedrive => Box::new(OneDrive),
        Servico::Gdrive => Box::new(GoogleDrive),
        Servico::Dropbox => Box::new(Dropbox),
    }
}

// ---------------------------------------------------------------- HTTP comum

fn erro_http(status: u16, texto: &str) -> Erro {
    let code = match status {
        401 | 403 => "nuvemPermissao",
        404 => "nuvemInexistente",
        413 | 507 => "nuvemEspaco",
        429 | 500..=599 => "nuvemIndisponivel",
        _ => "nuvemResposta",
    };
    erro(code, format!("{status}: {}", texto.chars().take(300).collect::<String>()))
}

fn checar(mut r: ureq::http::Response<ureq::Body>) -> Result<ureq::http::Response<ureq::Body>, Erro> {
    let status = r.status().as_u16();
    if (200..300).contains(&status) {
        Ok(r)
    } else {
        let texto = ler_texto(&mut r);
        Err(erro_http(status, &texto))
    }
}

fn rede(e: ureq::Error) -> Erro {
    erro("nuvemRede", e)
}

/// Lê o corpo inteiro, avisando o progresso.
fn baixar_corpo(
    r: &mut ureq::http::Response<ureq::Body>,
    total: u64,
    progresso: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<Vec<u8>, Erro> {
    if total > MAX_ARQUIVO {
        return Err(erro("nuvemGrande", total));
    }
    let mut leitor = r.body_mut().with_config().limit(MAX_ARQUIVO).reader();
    let mut dados = Vec::with_capacity(total as usize);
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = leitor.read(&mut buf).map_err(|e| erro("nuvemRede", e))?;
        if n == 0 {
            break;
        }
        dados.extend_from_slice(&buf[..n]);
        if !progresso(dados.len() as u64, total.max(dados.len() as u64)) || CANCELAR.load(Ordering::Relaxed) {
            return Err(erro("cancelado", ""));
        }
    }
    Ok(dados)
}

fn parar(progresso: &mut dyn FnMut(u64, u64) -> bool, feitos: u64, total: u64) -> Result<(), Erro> {
    if !progresso(feitos, total) || CANCELAR.load(Ordering::Relaxed) {
        return Err(erro("cancelado", ""));
    }
    Ok(())
}

// ---------------------------------------------------------------- OneDrive

struct OneDrive;

const GRAPH: &str = "https://graph.microsoft.com/v1.0";
const CAMPOS_GRAPH: &str = "id,name,size,lastModifiedDateTime,eTag,folder,file";
/// Pedaço do envio em sessão: múltiplo de 320 KiB, como o Graph exige.
const PEDACO_GRAPH: usize = 320 * 1024 * 32;

fn item_graph(v: &Value) -> Item {
    Item {
        id: v["id"].as_str().unwrap_or_default().into(),
        nome: v["name"].as_str().unwrap_or_default().into(),
        pasta: v.get("folder").is_some_and(|f| !f.is_null()),
        tamanho: v["size"].as_u64(),
        modificado: v["lastModifiedDateTime"].as_str().map(str::to_string),
        versao: v["eTag"].as_str().unwrap_or_default().into(),
        mime: v["file"]["mimeType"].as_str().map(str::to_string),
    }
}

impl OneDrive {
    fn get(&self, url: &str) -> Result<Value, Erro> {
        let r = agente().get(url).header("authorization", format!("Bearer {}", acesso(Servico::Onedrive)?)).call().map_err(rede)?;
        ler_json(&mut checar(r)?)
    }

    /// Envia por sessão (arquivos grandes). `cabecalho` leva o If-Match na atualização.
    fn sessao(&self, url: &str, if_match: Option<&str>, comportamento: &str, dados: &[u8], progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<Result<Value, ()>, Erro> {
        let mut p = agente().post(url).header("authorization", format!("Bearer {}", acesso(Servico::Onedrive)?));
        if let Some(e) = if_match {
            p = p.header("if-match", e);
        }
        let r = p.header("content-type", "application/json").send(json!({ "item": { "@microsoft.graph.conflictBehavior": comportamento } }).to_string()).map_err(rede)?;
        match r.status().as_u16() {
            412 => return Ok(Err(())),
            409 => return Err(erro("nuvemExiste", "")),
            _ => {}
        }
        let sessao = ler_json(&mut checar(r)?)?;
        let destino = sessao["uploadUrl"].as_str().ok_or_else(|| erro("nuvemResposta", "sem uploadUrl"))?.to_string();
        let total = dados.len();
        let mut inicio = 0;
        loop {
            let fim = (inicio + PEDACO_GRAPH).min(total);
            // A URL da sessão já é autorizada: não leva o token.
            let mut r = agente()
                .put(&destino)
                .header("content-range", format!("bytes {inicio}-{}/{total}", fim.max(1) - 1))
                .send(&dados[inicio..fim])
                .map_err(rede)?;
            match r.status().as_u16() {
                202 => {}
                200 | 201 => return Ok(Ok(ler_json(&mut r)?)),
                409 => return Err(erro("nuvemExiste", "")),
                412 => return Ok(Err(())),
                s => return Err(erro_http(s, &ler_texto(&mut r))),
            }
            inicio = fim;
            if let Err(e) = parar(progresso, inicio as u64, total as u64) {
                let _ = agente().delete(&destino).call();
                return Err(e);
            }
        }
    }
}

impl Armazenamento for OneDrive {
    fn conta(&self) -> Result<String, Erro> {
        let v = self.get(&format!("{GRAPH}/me?$select=displayName,mail,userPrincipalName"))?;
        Ok(v["mail"].as_str().or(v["userPrincipalName"].as_str()).or(v["displayName"].as_str()).unwrap_or_default().into())
    }

    fn listar(&self, pasta: Option<&str>) -> Result<Vec<Item>, Erro> {
        let base = match pasta {
            Some(id) => format!("{GRAPH}/me/drive/items/{}/children", codificar(id)),
            None => format!("{GRAPH}/me/drive/root/children"),
        };
        let mut url = Some(format!("{base}?$top=200&$select={CAMPOS_GRAPH}"));
        let mut itens = Vec::new();
        for _ in 0..50 {
            let Some(u) = url.take() else { break };
            let v = self.get(&u)?;
            itens.extend(v["value"].as_array().into_iter().flatten().map(item_graph));
            url = v["@odata.nextLink"].as_str().filter(|n| n.starts_with(GRAPH)).map(str::to_string);
        }
        Ok(itens)
    }

    fn info(&self, id: &str) -> Result<Item, Erro> {
        Ok(item_graph(&self.get(&format!("{GRAPH}/me/drive/items/{}?$select={CAMPOS_GRAPH}", codificar(id)))?))
    }

    fn baixar(&self, id: &str, progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<(Item, Vec<u8>), Erro> {
        let item = self.info(id)?;
        let r = agente()
            .get(&format!("{GRAPH}/me/drive/items/{}/content", codificar(id)))
            .header("authorization", format!("Bearer {}", acesso(Servico::Onedrive)?))
            .call()
            .map_err(rede)?;
        let dados = baixar_corpo(&mut checar(r)?, item.tamanho.unwrap_or(0), progresso)?;
        Ok((item, dados))
    }

    fn criar(&self, pasta: Option<&str>, nome: &str, dados: &[u8], progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<Item, Erro> {
        let pai = match pasta {
            Some(id) => format!("{GRAPH}/me/drive/items/{}:/{}:", codificar(id), codificar(nome)),
            None => format!("{GRAPH}/me/drive/root:/{}:", codificar(nome)),
        };
        if dados.len() <= 4 * 1024 * 1024 {
            let r = agente()
                .put(&format!("{pai}/content?@microsoft.graph.conflictBehavior=fail"))
                .header("authorization", format!("Bearer {}", acesso(Servico::Onedrive)?))
                .header("content-type", "application/octet-stream")
                .send(dados)
                .map_err(rede)?;
            if r.status().as_u16() == 409 {
                return Err(erro("nuvemExiste", nome));
            }
            let item = item_graph(&ler_json(&mut checar(r)?)?);
            parar(progresso, dados.len() as u64, dados.len() as u64)?;
            return Ok(item);
        }
        match self.sessao(&format!("{pai}/createUploadSession"), None, "fail", dados, progresso)? {
            Ok(v) => Ok(item_graph(&v)),
            Err(()) => Err(erro("nuvemExiste", nome)),
        }
    }

    fn atualizar(&self, id: &str, versao: &str, dados: &[u8], progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<Envio, Erro> {
        let alvo = format!("{GRAPH}/me/drive/items/{}", codificar(id));
        let resultado = if dados.len() <= 4 * 1024 * 1024 {
            let r = agente()
                .put(&format!("{alvo}/content"))
                .header("authorization", format!("Bearer {}", acesso(Servico::Onedrive)?))
                .header("if-match", versao)
                .header("content-type", "application/octet-stream")
                .send(dados)
                .map_err(rede)?;
            if r.status().as_u16() == 412 {
                Err(())
            } else {
                let v = ler_json(&mut checar(r)?)?;
                parar(progresso, dados.len() as u64, dados.len() as u64)?;
                Ok(v)
            }
        } else {
            self.sessao(&format!("{alvo}/createUploadSession"), Some(versao), "replace", dados, progresso)?
        };
        match resultado {
            Ok(v) => Ok(Envio::Enviado { item: item_graph(&v) }),
            Err(()) => Ok(Envio::Conflito { remota: self.info(id)? }),
        }
    }
}

// ---------------------------------------------------------------- Google Drive

struct GoogleDrive;

const DRIVE: &str = "https://www.googleapis.com/drive/v3";
const DRIVE_ENVIO: &str = "https://www.googleapis.com/upload/drive/v3";
const CAMPOS_DRIVE: &str = "id,name,mimeType,size,modifiedTime,version";
const PASTA_DRIVE: &str = "application/vnd.google-apps.folder";
/// Pedaço do envio retomável: múltiplo de 256 KiB.
const PEDACO_DRIVE: usize = 256 * 1024 * 32;

fn item_drive(v: &Value) -> Item {
    let mime = v["mimeType"].as_str().map(str::to_string);
    Item {
        id: v["id"].as_str().unwrap_or_default().into(),
        nome: v["name"].as_str().unwrap_or_default().into(),
        pasta: mime.as_deref() == Some(PASTA_DRIVE),
        tamanho: v["size"].as_str().and_then(|s| s.parse().ok()),
        modificado: v["modifiedTime"].as_str().map(str::to_string),
        versao: v["version"].as_str().map(str::to_string).or_else(|| v["version"].as_u64().map(|n| n.to_string())).unwrap_or_default(),
        mime,
    }
}

/// Documentos do Google (Docs, Planilhas...) não têm arquivo: são exportados em PDF.
fn exportavel(item: &Item) -> bool {
    item.mime.as_deref().is_some_and(|m| m.starts_with("application/vnd.google-apps.") && m != PASTA_DRIVE)
}

fn aspas_drive(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "\\'")
}

impl GoogleDrive {
    fn autorizacao(&self) -> Result<String, Erro> {
        Ok(format!("Bearer {}", acesso(Servico::Gdrive)?))
    }

    fn get(&self, url: &str) -> Result<Value, Erro> {
        let r = agente().get(url).header("authorization", self.autorizacao()?).call().map_err(rede)?;
        ler_json(&mut checar(r)?)
    }

    fn enviar_retomavel(&self, inicio: ureq::RequestBuilder<ureq::typestate::WithBody>, metadados: Value, dados: &[u8], progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<Value, Erro> {
        let r = inicio
            .header("authorization", self.autorizacao()?)
            .header("x-upload-content-type", "application/pdf")
            .header("x-upload-content-length", dados.len().to_string())
            .header("content-type", "application/json").send(metadados.to_string())
            .map_err(rede)?;
        let r = checar(r)?;
        let sessao = r.headers().get("location").and_then(|l| l.to_str().ok()).ok_or_else(|| erro("nuvemResposta", "sem location"))?.to_string();
        let total = dados.len();
        let mut feito = 0;
        loop {
            let fim = (feito + PEDACO_DRIVE).min(total);
            let faixa = if total == 0 { "bytes */0".to_string() } else { format!("bytes {feito}-{}/{total}", fim - 1) };
            let mut r = agente().put(&sessao).header("content-range", faixa).send(&dados[feito..fim]).map_err(rede)?;
            match r.status().as_u16() {
                308 => {}
                200 | 201 => return ler_json(&mut r),
                s => return Err(erro_http(s, &ler_texto(&mut r))),
            }
            feito = fim;
            if let Err(e) = parar(progresso, feito as u64, total as u64) {
                let _ = agente().delete(&sessao).call();
                return Err(e);
            }
        }
    }
}

impl Armazenamento for GoogleDrive {
    fn conta(&self) -> Result<String, Erro> {
        let v = self.get(&format!("{DRIVE}/about?fields=user(emailAddress,displayName)"))?;
        Ok(v["user"]["emailAddress"].as_str().or(v["user"]["displayName"].as_str()).unwrap_or_default().into())
    }

    fn listar(&self, pasta: Option<&str>) -> Result<Vec<Item>, Erro> {
        let q = format!("'{}' in parents and trashed = false", aspas_drive(pasta.unwrap_or("root")));
        let mut itens = Vec::new();
        let mut pagina: Option<String> = None;
        for _ in 0..50 {
            let mut url = format!(
                "{DRIVE}/files?q={}&fields={}&pageSize=200&orderBy=folder,name",
                codificar(&q),
                codificar(&format!("nextPageToken,files({CAMPOS_DRIVE})"))
            );
            if let Some(p) = &pagina {
                url.push_str(&format!("&pageToken={}", codificar(p)));
            }
            let v = self.get(&url)?;
            itens.extend(v["files"].as_array().into_iter().flatten().map(item_drive));
            pagina = v["nextPageToken"].as_str().map(str::to_string);
            if pagina.is_none() {
                break;
            }
        }
        Ok(itens)
    }

    fn info(&self, id: &str) -> Result<Item, Erro> {
        Ok(item_drive(&self.get(&format!("{DRIVE}/files/{}?fields={CAMPOS_DRIVE}", codificar(id)))?))
    }

    fn baixar(&self, id: &str, progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<(Item, Vec<u8>), Erro> {
        let mut item = self.info(id)?;
        let url = if exportavel(&item) {
            item.nome.push_str(".pdf");
            format!("{DRIVE}/files/{}/export?mimeType=application/pdf", codificar(id))
        } else {
            format!("{DRIVE}/files/{}?alt=media", codificar(id))
        };
        let r = agente().get(&url).header("authorization", self.autorizacao()?).call().map_err(rede)?;
        let dados = baixar_corpo(&mut checar(r)?, item.tamanho.unwrap_or(0), progresso)?;
        Ok((item, dados))
    }

    fn criar(&self, pasta: Option<&str>, nome: &str, dados: &[u8], progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<Item, Erro> {
        // O Drive aceita nomes repetidos; para não confundir, recusa como os outros.
        let pai = pasta.unwrap_or("root");
        let q = format!("'{}' in parents and name = '{}' and trashed = false", aspas_drive(pai), aspas_drive(nome));
        let existentes = self.get(&format!("{DRIVE}/files?q={}&fields=files(id)", codificar(&q)))?;
        if existentes["files"].as_array().is_some_and(|a| !a.is_empty()) {
            return Err(erro("nuvemExiste", nome));
        }
        let inicio = agente().post(&format!("{DRIVE_ENVIO}/files?uploadType=resumable&fields={CAMPOS_DRIVE}"));
        let v = self.enviar_retomavel(inicio, json!({ "name": nome, "parents": [pai] }), dados, progresso)?;
        Ok(item_drive(&v))
    }

    fn atualizar(&self, id: &str, versao: &str, dados: &[u8], progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<Envio, Erro> {
        // O Drive não tem If-Match no envio: confere a versão logo antes.
        let atual = self.info(id)?;
        if atual.versao != versao || exportavel(&atual) {
            return Ok(Envio::Conflito { remota: atual });
        }
        let inicio = agente().patch(&format!("{DRIVE_ENVIO}/files/{}?uploadType=resumable&fields={CAMPOS_DRIVE}", codificar(id)));
        let v = self.enviar_retomavel(inicio, json!({}), dados, progresso)?;
        Ok(Envio::Enviado { item: item_drive(&v) })
    }
}

// ---------------------------------------------------------------- Dropbox

struct Dropbox;

const DROPBOX_API: &str = "https://api.dropboxapi.com/2";
const DROPBOX_CONTEUDO: &str = "https://content.dropboxapi.com/2";
const PEDACO_DROPBOX: usize = 8 * 1024 * 1024;

/// Pastas são identificadas pelo caminho (o envio exige caminho); arquivos, pelo id.
fn item_dropbox(v: &Value) -> Item {
    let pasta = v[".tag"].as_str() == Some("folder");
    Item {
        id: if pasta { v["path_lower"].as_str() } else { v["id"].as_str() }.unwrap_or_default().into(),
        nome: v["name"].as_str().unwrap_or_default().into(),
        pasta,
        tamanho: v["size"].as_u64(),
        modificado: v["server_modified"].as_str().map(str::to_string),
        versao: v["rev"].as_str().unwrap_or_default().into(),
        mime: None,
    }
}

impl Dropbox {
    fn autorizacao(&self) -> Result<String, Erro> {
        Ok(format!("Bearer {}", acesso(Servico::Dropbox)?))
    }

    /// Chamada RPC; devolve o status e o JSON (erros 409 vêm com o motivo).
    fn rpc(&self, rota: &str, corpo: Value) -> Result<(u16, Value), Erro> {
        let mut r = agente().post(&format!("{DROPBOX_API}{rota}")).header("authorization", self.autorizacao()?).header("content-type", "application/json").send(corpo.to_string()).map_err(rede)?;
        let status = r.status().as_u16();
        if status == 200 || status == 409 {
            return Ok((status, ler_json(&mut r)?));
        }
        Err(erro_http(status, &ler_texto(&mut r)))
    }

    fn conteudo(&self, rota: &str, arg: Value, dados: &[u8]) -> Result<(u16, Value), Erro> {
        let mut r = agente()
            .post(&format!("{DROPBOX_CONTEUDO}{rota}"))
            .header("authorization", self.autorizacao()?)
            .header("dropbox-api-arg", json_ascii(&arg))
            .header("content-type", "application/octet-stream")
            .send(dados)
            .map_err(rede)?;
        let status = r.status().as_u16();
        if status == 200 || status == 409 {
            return Ok((status, ler_json(&mut r)?));
        }
        Err(erro_http(status, &ler_texto(&mut r)))
    }

    /// Grava com o modo dado ("add" ou "update"); conflito vira `Err(())`.
    fn gravar(&self, caminho: &str, modo: Value, dados: &[u8], progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<Result<Value, ()>, Erro> {
        let commit = json!({ "path": caminho, "mode": modo, "autorename": false, "mute": false });
        let (status, v) = if dados.len() <= PEDACO_DROPBOX {
            let r = self.conteudo("/files/upload", commit, dados)?;
            parar(progresso, dados.len() as u64, dados.len() as u64)?;
            r
        } else {
            let (_, inicio) = self.conteudo("/files/upload_session/start", json!({ "close": false }), &dados[..PEDACO_DROPBOX])?;
            let sessao = inicio["session_id"].as_str().ok_or_else(|| erro("nuvemResposta", "sem session_id"))?.to_string();
            let mut feito = PEDACO_DROPBOX;
            parar(progresso, feito as u64, dados.len() as u64)?;
            while dados.len() - feito > PEDACO_DROPBOX {
                let fim = feito + PEDACO_DROPBOX;
                let (s, v) = self.conteudo("/files/upload_session/append_v2", json!({ "cursor": { "session_id": sessao, "offset": feito }, "close": false }), &dados[feito..fim])?;
                if s != 200 {
                    return Err(erro("nuvemResposta", v["error_summary"].as_str().unwrap_or_default()));
                }
                feito = fim;
                parar(progresso, feito as u64, dados.len() as u64)?;
            }
            let r = self.conteudo("/files/upload_session/finish", json!({ "cursor": { "session_id": sessao, "offset": feito }, "commit": commit }), &dados[feito..])?;
            parar(progresso, dados.len() as u64, dados.len() as u64)?;
            r
        };
        if status == 409 {
            let motivo = v["error_summary"].as_str().unwrap_or_default();
            if motivo.contains("conflict") {
                return Ok(Err(()));
            }
            return Err(erro(if motivo.contains("insufficient_space") { "nuvemEspaco" } else { "nuvemResposta" }, motivo));
        }
        Ok(Ok(v))
    }
}

impl Armazenamento for Dropbox {
    fn conta(&self) -> Result<String, Erro> {
        let mut r = agente()
            .post(&format!("{DROPBOX_API}/users/get_current_account"))
            .header("authorization", self.autorizacao()?)
            .send_empty()
            .map_err(rede)?;
        let v = ler_json(&mut r)?;
        Ok(v["email"].as_str().unwrap_or_default().into())
    }

    fn listar(&self, pasta: Option<&str>) -> Result<Vec<Item>, Erro> {
        let (status, mut v) = self.rpc("/files/list_folder", json!({ "path": pasta.unwrap_or(""), "limit": 500 }))?;
        if status == 409 {
            return Err(erro("nuvemInexistente", v["error_summary"].as_str().unwrap_or_default()));
        }
        let mut itens = Vec::new();
        for _ in 0..50 {
            itens.extend(v["entries"].as_array().into_iter().flatten().filter(|e| e[".tag"] != "deleted").map(item_dropbox));
            if v["has_more"].as_bool() != Some(true) {
                break;
            }
            let cursor = v["cursor"].as_str().unwrap_or_default().to_string();
            v = self.rpc("/files/list_folder/continue", json!({ "cursor": cursor }))?.1;
        }
        Ok(itens)
    }

    fn info(&self, id: &str) -> Result<Item, Erro> {
        let (status, v) = self.rpc("/files/get_metadata", json!({ "path": id }))?;
        if status == 409 {
            return Err(erro("nuvemInexistente", v["error_summary"].as_str().unwrap_or_default()));
        }
        Ok(item_dropbox(&v))
    }

    fn baixar(&self, id: &str, progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<(Item, Vec<u8>), Erro> {
        let item = self.info(id)?;
        let r = agente()
            .post(&format!("{DROPBOX_CONTEUDO}/files/download"))
            .header("authorization", self.autorizacao()?)
            .header("dropbox-api-arg", json_ascii(&json!({ "path": id })))
            .send_empty()
            .map_err(rede)?;
        let mut r = checar(r)?;
        // Versão exata do que foi baixado.
        let baixado = r
            .headers()
            .get("dropbox-api-result")
            .and_then(|h| h.to_str().ok())
            .and_then(|h| serde_json::from_str::<Value>(h).ok())
            .map(|v| item_dropbox(&json!({ ".tag": "file", "id": v["id"], "name": v["name"], "size": v["size"], "server_modified": v["server_modified"], "rev": v["rev"] })));
        let dados = baixar_corpo(&mut r, item.tamanho.unwrap_or(0), progresso)?;
        Ok((baixado.filter(|b| !b.versao.is_empty()).unwrap_or(item), dados))
    }

    fn criar(&self, pasta: Option<&str>, nome: &str, dados: &[u8], progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<Item, Erro> {
        let caminho = format!("{}/{nome}", pasta.unwrap_or("").trim_end_matches('/'));
        match self.gravar(&caminho, json!({ ".tag": "add" }), dados, progresso)? {
            Ok(v) => Ok(item_dropbox(&json!({ ".tag": "file", "id": v["id"], "name": v["name"], "size": v["size"], "server_modified": v["server_modified"], "rev": v["rev"] }))),
            Err(()) => Err(erro("nuvemExiste", nome)),
        }
    }

    fn atualizar(&self, id: &str, versao: &str, dados: &[u8], progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<Envio, Erro> {
        let (_, meta) = self.rpc("/files/get_metadata", json!({ "path": id }))?;
        let caminho = meta["path_lower"].as_str().ok_or_else(|| erro("nuvemInexistente", id))?.to_string();
        match self.gravar(&caminho, json!({ ".tag": "update", "update": versao }), dados, progresso)? {
            Ok(v) => Ok(Envio::Enviado {
                item: item_dropbox(&json!({ ".tag": "file", "id": v["id"], "name": v["name"], "size": v["size"], "server_modified": v["server_modified"], "rev": v["rev"] })),
            }),
            Err(()) => Ok(Envio::Conflito { remota: self.info(id)? }),
        }
    }
}

// ---------------------------------------------------------------- vínculos

/// Arquivo local ligado a um arquivo na nuvem.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Vinculo {
    pub caminho: String,
    pub servico: Servico,
    pub id: String,
    pub nome: String,
    pub pasta: Option<String>,
    pub versao: String,
    /// Hash do conteúdo baixado ou enviado: diferente do arquivo local = edições não enviadas.
    pub hash: String,
    pub sincronizado_em: i64,
}

pub struct Vinculos {
    db: Connection,
}

impl Vinculos {
    pub fn abrir(arquivo: &Path) -> rusqlite::Result<Self> {
        Self::criar_tabelas(Connection::open(arquivo)?)
    }

    pub fn em_memoria() -> Self {
        Self::criar_tabelas(Connection::open_in_memory().expect("SQLite em memória")).expect("tabelas")
    }

    fn criar_tabelas(db: Connection) -> rusqlite::Result<Self> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS vinculos (
               caminho TEXT PRIMARY KEY, servico TEXT NOT NULL, id TEXT NOT NULL, nome TEXT NOT NULL,
               pasta TEXT, versao TEXT NOT NULL, hash TEXT NOT NULL, sincronizado_em INTEGER NOT NULL);",
        )?;
        Ok(Vinculos { db })
    }

    pub fn de(&self, caminho: &str) -> Result<Option<Vinculo>, Erro> {
        self.db
            .query_row(
                "SELECT caminho, servico, id, nome, pasta, versao, hash, sincronizado_em FROM vinculos WHERE caminho = ?1",
                [caminho],
                |r| {
                    let servico: String = r.get(1)?;
                    Ok((servico, Vinculo {
                        caminho: r.get(0)?,
                        servico: Servico::Onedrive,
                        id: r.get(2)?,
                        nome: r.get(3)?,
                        pasta: r.get(4)?,
                        versao: r.get(5)?,
                        hash: r.get(6)?,
                        sincronizado_em: r.get(7)?,
                    }))
                },
            )
            .optional()
            .map_err(|e| erro("nuvemBanco", e))
            .map(|o| o.and_then(|(s, mut v)| Servico::de(&s).map(|s| { v.servico = s; v })))
    }

    pub fn gravar(&self, v: &Vinculo) -> Result<(), Erro> {
        self.db
            .execute(
                "INSERT INTO vinculos (caminho, servico, id, nome, pasta, versao, hash, sincronizado_em)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (caminho) DO UPDATE SET servico = excluded.servico, id = excluded.id, nome = excluded.nome,
                   pasta = excluded.pasta, versao = excluded.versao, hash = excluded.hash, sincronizado_em = excluded.sincronizado_em",
                params![v.caminho, v.servico.nome(), v.id, v.nome, v.pasta, v.versao, v.hash, v.sincronizado_em],
            )
            .map_err(|e| erro("nuvemBanco", e))?;
        Ok(())
    }

    pub fn remover(&self, caminho: &str) -> Result<(), Erro> {
        self.db.execute("DELETE FROM vinculos WHERE caminho = ?1", [caminho]).map_err(|e| erro("nuvemBanco", e))?;
        Ok(())
    }
}

/// Pasta local de um arquivo baixado: `base/<serviço>/<hash do id>/`.
pub fn pasta_local(base: &Path, s: Servico, id: &str) -> PathBuf {
    base.join(s.nome()).join(&sha256(id.as_bytes())[..16])
}

/// Novo vínculo a partir do que foi baixado ou enviado.
pub fn vinculo(caminho: &Path, s: Servico, item: &Item, pasta: Option<String>, dados: &[u8]) -> Vinculo {
    Vinculo {
        caminho: caminho.to_string_lossy().into_owned(),
        servico: s,
        id: item.id.clone(),
        nome: item.nome.clone(),
        pasta,
        versao: item.versao.clone(),
        hash: sha256(dados),
        sincronizado_em: agora_ms(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::cell::RefCell;

    /// Serviço de mentira, para o contrato comum (sem rede).
    #[derive(Default)]
    struct Falso {
        arquivos: RefCell<Vec<(Item, Option<String>, Vec<u8>)>>,
    }

    impl Falso {
        fn com(&self, id: &str, nome: &str, pasta: Option<&str>, dados: &[u8]) {
            let item = Item { id: id.into(), nome: nome.into(), pasta: false, tamanho: Some(dados.len() as u64), modificado: None, versao: "1".into(), mime: None };
            self.arquivos.borrow_mut().push((item, pasta.map(str::to_string), dados.to_vec()));
        }
    }

    impl Armazenamento for Falso {
        fn conta(&self) -> Result<String, Erro> {
            Ok("teste@exemplo.com".into())
        }
        fn listar(&self, pasta: Option<&str>) -> Result<Vec<Item>, Erro> {
            Ok(self.arquivos.borrow().iter().filter(|(_, p, _)| p.as_deref() == pasta).map(|(i, _, _)| i.clone()).collect())
        }
        fn info(&self, id: &str) -> Result<Item, Erro> {
            self.arquivos.borrow().iter().find(|(i, _, _)| i.id == id).map(|(i, _, _)| i.clone()).ok_or_else(|| erro("nuvemInexistente", id))
        }
        fn baixar(&self, id: &str, progresso: &mut dyn FnMut(u64, u64) -> bool) -> Result<(Item, Vec<u8>), Erro> {
            let a = self.arquivos.borrow();
            let (i, _, d) = a.iter().find(|(i, _, _)| i.id == id).ok_or_else(|| erro("nuvemInexistente", id))?;
            parar(progresso, d.len() as u64, d.len() as u64)?;
            Ok((i.clone(), d.clone()))
        }
        fn criar(&self, pasta: Option<&str>, nome: &str, dados: &[u8], _: &mut dyn FnMut(u64, u64) -> bool) -> Result<Item, Erro> {
            if self.listar(pasta)?.iter().any(|i| i.nome == nome) {
                return Err(erro("nuvemExiste", nome));
            }
            let id = format!("f{}", self.arquivos.borrow().len() + 1);
            self.com(&id, nome, pasta, dados);
            self.info(&id)
        }
        fn atualizar(&self, id: &str, versao: &str, dados: &[u8], _: &mut dyn FnMut(u64, u64) -> bool) -> Result<Envio, Erro> {
            let mut a = self.arquivos.borrow_mut();
            let (i, _, d) = a.iter_mut().find(|(i, _, _)| i.id == id).ok_or_else(|| erro("nuvemInexistente", id))?;
            if i.versao != versao {
                return Ok(Envio::Conflito { remota: i.clone() });
            }
            *d = dados.to_vec();
            i.versao = (i.versao.parse::<u32>().unwrap_or(0) + 1).to_string();
            Ok(Envio::Enviado { item: i.clone() })
        }
    }

    fn sem_progresso() -> impl FnMut(u64, u64) -> bool {
        |_, _| true
    }

    #[test]
    fn envio_nunca_sobrescreve_versao_mais_nova() {
        let f = Falso::default();
        f.com("a", "contrato.pdf", None, b"v1");
        let (item, _) = f.baixar("a", &mut sem_progresso()).unwrap();
        // Outra pessoa altera na nuvem.
        f.atualizar("a", "1", b"v2 de outra pessoa", &mut sem_progresso()).unwrap();
        let r = enviar_documento(&f, Some(("a", &item.versao)), None, "contrato.pdf", b"minha v2", &mut sem_progresso()).unwrap();
        let Envio::Conflito { remota } = r else { panic!("devia haver conflito") };
        assert_eq!(remota.versao, "2");
        assert_eq!(f.baixar("a", &mut sem_progresso()).unwrap().1, b"v2 de outra pessoa", "nada sobrescrito");
        // Resolução: salvar como cópia ao lado.
        let copia = enviar_documento(&f, None, None, &nome_copia("contrato.pdf", "2026-12-09 14.05"), b"minha v2", &mut sem_progresso()).unwrap();
        assert!(matches!(copia, Envio::Enviado { ref item } if item.nome == "contrato (conflito 2026-12-09 14.05).pdf"));
        // Com a versão certa, atualiza.
        let r = enviar_documento(&f, Some(("a", "2")), None, "contrato.pdf", b"v3", &mut sem_progresso()).unwrap();
        assert!(matches!(r, Envio::Enviado { ref item } if item.versao == "3"));
    }

    #[test]
    fn criar_nao_substitui_arquivo_com_mesmo_nome() {
        let f = Falso::default();
        f.com("a", "x.pdf", Some("p"), b"1");
        assert_eq!(f.criar(Some("p"), "x.pdf", b"2", &mut sem_progresso()).unwrap_err().code, "nuvemExiste");
        assert!(f.criar(None, "x.pdf", b"2", &mut sem_progresso()).is_ok(), "outra pasta");
    }

    #[test]
    fn cancelar_interrompe() {
        let f = Falso::default();
        f.com("a", "x.pdf", None, b"123");
        assert_eq!(f.baixar("a", &mut |_, _| false).unwrap_err().code, "cancelado");
    }

    #[test]
    fn utilidades() {
        assert_eq!(base64url(b"\xfb\xff"), "-_8");
        assert_eq!(base64url(b"abc"), "YWJj");
        assert_eq!(base64url(&sha2_256(b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(codificar("a b/ç"), "a%20b%2F%C3%A7");
        let q = consulta("code=a%2Fb&state=x+y&e");
        assert_eq!((q["code"].as_str(), q["state"].as_str(), q["e"].as_str()), ("a/b", "x y", ""));
        assert_eq!(json_ascii(&json!({ "path": "/Relatório 😀" })), "{\"path\":\"/Relat\\u00f3rio \\ud83d\\ude00\"}");
        assert_eq!(nome_copia("a.b.pdf", "X"), "a.b (conflito X).pdf");
        assert_eq!(nome_copia("sem", "X"), "sem (conflito X)");
        assert_eq!(nome_local("../a:b?.pdf"), "_a_b_.pdf");
        assert_eq!(nome_local(".."), "documento.pdf");
        assert_eq!(nome_local("relatorio.exe"), "relatorio.exe.pdf");
        assert_eq!(nome_local("dados.XFDF"), "dados.XFDF");
        assert_eq!(nome_local("con.pdf"), "_con.pdf");
        assert_eq!(nome_local("COM1"), "_COM1.pdf");
        assert_eq!(nome_local("Comunicado.pdf"), "Comunicado.pdf");
        assert!(iguais("abc", "abc") && !iguais("abc", "abd") && !iguais("a", "ab"));
        assert_eq!(aspas_drive("o'k\\"), "o\\'k\\\\");
    }

    #[test]
    fn retorno_confere_o_state() {
        let ouvinte = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        let cliente = std::thread::spawn(move || {
            let pedir = |alvo: &str| {
                let mut c = std::net::TcpStream::connect(("127.0.0.1", porta)).unwrap();
                c.write_all(format!("GET {alvo} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).unwrap();
                let mut s = String::new();
                let _ = c.read_to_string(&mut s);
                s
            };
            assert!(pedir("/favicon.ico").starts_with("HTTP/1.1 404"));
            pedir("/?code=falso&state=outro");
            pedir("/?code=certo&state=esperado");
        });
        assert_eq!(esperar_retorno(&ouvinte, "esperado").unwrap(), "certo");
        cliente.join().unwrap();
    }

    #[test]
    fn vinculos_guardam_a_versao() {
        let v = Vinculos::em_memoria();
        let item = Item { id: "id:1".into(), nome: "a.pdf".into(), pasta: false, tamanho: None, modificado: None, versao: "r1".into(), mime: None };
        let l = vinculo(Path::new("C:/x/a.pdf"), Servico::Dropbox, &item, Some("/docs".into()), b"abc");
        v.gravar(&l).unwrap();
        assert_eq!(v.de("C:/x/a.pdf").unwrap(), Some(l));
        v.remover("C:/x/a.pdf").unwrap();
        assert!(v.de("C:/x/a.pdf").unwrap().is_none());
        assert_ne!(pasta_local(Path::new("b"), Servico::Gdrive, "x"), pasta_local(Path::new("b"), Servico::Gdrive, "y"));
    }
}
