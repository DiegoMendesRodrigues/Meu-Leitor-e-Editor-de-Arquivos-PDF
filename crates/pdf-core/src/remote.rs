// SPDX-License-Identifier: GPL-3.0-or-later
//! Motor de PDF em processos isolados.
//!
//! Cada documento aberto ganha um processo de trabalho próprio, com o seu
//! PDFium. Se um arquivo malformado derrubar ou travar o motor, só aquele
//! documento é fechado: o aplicativo continua, e os outros documentos também.
//! Operações sem documento (criar, juntar) usam um processo geral, refeito
//! quando falha.
//!
//! O processo de trabalho é o próprio executável do aplicativo, iniciado com
//! um argumento combinado (veja [`serve`]). A conversa é pela entrada e pela
//! saída padrão, em quadros `[número u64][json u32+bytes][binário u32+bytes]`;
//! vários pedidos podem estar em andamento ao mesmo tempo, como na thread
//! única do PDFium dentro do processo.

use std::collections::HashMap;
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use image::RgbImage;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::access::{Issue, Tag};
use crate::archive::Level;
use crate::compare::Comparison;
use crate::content::PageObject;
use crate::convert::Format;
use crate::edit::{Operation, Protection};
use crate::forms::FieldInfo;
use crate::ocr::Word;
use crate::scan::Treatment;
use crate::security::Finding;
use crate::sensitive::Sensitive;
use crate::sign::{SignRequest, SignatureReport};
use crate::standards::{Problem, Standard};
use crate::types::*;
use crate::{DocId, PdfEngine, PdfError};

/// Prazo das operações que devem ser rápidas (abrir, desenhar uma página).
/// Passado o prazo, o motor é tido como travado e o documento é fechado.
const RAPIDO: Duration = Duration::from_secs(120);
/// Prazo das operações longas (OCR, exportação, assinatura, comparação).
const PESADO: Duration = Duration::from_secs(60 * 60);
/// Limite de um quadro, contra dados corrompidos.
const MAX_QUADRO: usize = 1 << 30;

/// Configuração enviada ao processo de trabalho ao iniciar.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Config {
    pdfium: Vec<PathBuf>,
    fontes: Vec<PathBuf>,
    programas: Vec<PathBuf>,
}

#[derive(Serialize, Deserialize)]
struct Resposta {
    ok: Option<Value>,
    erro: Option<(String, Option<String>)>,
}

type Saida = (Value, Vec<u8>);

fn escrever_quadro(w: &mut impl Write, numero: u64, json: &[u8], bin: &[u8]) -> io::Result<()> {
    w.write_all(&numero.to_le_bytes())?;
    w.write_all(&(json.len() as u32).to_le_bytes())?;
    w.write_all(json)?;
    w.write_all(&(bin.len() as u32).to_le_bytes())?;
    w.write_all(bin)?;
    w.flush()
}

fn ler_quadro(r: &mut impl Read) -> io::Result<(u64, Vec<u8>, Vec<u8>)> {
    let mut n = [0u8; 8];
    r.read_exact(&mut n)?;
    let mut ler_parte = || -> io::Result<Vec<u8>> {
        let mut tamanho = [0u8; 4];
        r.read_exact(&mut tamanho)?;
        let tamanho = u32::from_le_bytes(tamanho) as usize;
        if tamanho > MAX_QUADRO {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "quadro grande demais"));
        }
        let mut dados = vec![0u8; tamanho];
        r.read_exact(&mut dados)?;
        Ok(dados)
    };
    let json = ler_parte()?;
    let bin = ler_parte()?;
    Ok((u64::from_le_bytes(n), json, bin))
}

fn falha_interna(e: impl std::fmt::Display) -> PdfError {
    PdfError::Other(format!("motor de PDF: {e}"))
}

// Codificação dos resultados: JSON, DocumentInfo (com o número do documento
// trocado pelo do aplicativo) ou bytes crus (imagens e PDFs prontos).
mod json {
    use super::*;
    pub fn embalar<T: Serialize>(v: T) -> Result<Saida, PdfError> {
        Ok((serde_json::to_value(v).map_err(falha_interna)?, Vec::new()))
    }
    pub fn abrir<T: DeserializeOwned>((v, _): Saida, _id: DocId) -> Result<T, PdfError> {
        serde_json::from_value(v).map_err(falha_interna)
    }
}
mod info {
    use super::*;
    pub use super::json::embalar;
    pub fn abrir((v, _): Saida, id: DocId) -> Result<DocumentInfo, PdfError> {
        let mut info: DocumentInfo = serde_json::from_value(v).map_err(falha_interna)?;
        info.id = id;
        Ok(info)
    }
}
mod bytes {
    use super::*;
    pub fn embalar(v: Vec<u8>) -> Result<Saida, PdfError> {
        Ok((Value::Null, v))
    }
    pub fn abrir((_, b): Saida, _id: DocId) -> Result<Vec<u8>, PdfError> {
        Ok(b)
    }
}

/// Métodos que agem sobre um documento aberto: o pedido vai ao processo dele.
macro_rules! metodos_documento {
    ($( $tipo:ident $prazo:ident fn $nome:ident(id $(, $arg:ident : $t:ty)*) -> $ret:ty; )*) => {
        #[derive(Serialize, Deserialize)]
        #[allow(non_camel_case_types)]
        enum PedidoDoc {
            $( $nome { id: DocId $(, $arg: $t)* }, )*
        }

        fn despachar_doc(motor: &PdfEngine, pedido: PedidoDoc) -> Result<Saida, PdfError> {
            match pedido {
                $( PedidoDoc::$nome { id $(, $arg)* } => $tipo::embalar(motor.$nome(id $(, $arg)*)?), )*
            }
        }

        impl RemoteEngine {
            $(
                pub fn $nome(&self, id: DocId $(, $arg: $t)*) -> Result<$ret, PdfError> {
                    match &self.modo {
                        Modo::Local(m) => m.$nome(id $(, $arg)*),
                        Modo::Processos(p) => {
                            let saida = p.chamar_doc(id, $prazo, move |local| {
                                Pedido::Doc(PedidoDoc::$nome { id: local $(, $arg: $arg.clone())* })
                            })?;
                            $tipo::abrir(saida, id)
                        }
                    }
                }
            )*
        }
    };
}

metodos_documento! {
    info PESADO fn edit(id, operation: Operation) -> DocumentInfo;
    json PESADO fn security_check(id) -> Vec<Finding>;
    json PESADO fn accessibility_check(id) -> Vec<Issue>;
    json PESADO fn tags(id) -> Vec<Tag>;
    json PESADO fn standards_check(id, standard: Standard) -> Vec<Problem>;
    json PESADO fn document_text(id) -> Vec<String>;
    json PESADO fn sensitive_data(id) -> Vec<Sensitive>;
    json PESADO fn locate_texts(id, texts: Vec<(String, String)>) -> Vec<Sensitive>;
    json PESADO fn signatures(id) -> Vec<SignatureReport>;
    json PESADO fn sign(id, request: SignRequest, destination: PathBuf) -> ();
    info RAPIDO fn info(id) -> DocumentInfo;
    json RAPIDO fn page_objects(id, page: u32) -> Vec<PageObject>;
    json RAPIDO fn fields(id) -> Vec<FieldInfo>;
    json PESADO fn export_form(id, destination: PathBuf) -> ();
    info PESADO fn history(id, redo: bool) -> DocumentInfo;
    info PESADO fn set_protection(id, protection: Option<Protection>) -> DocumentInfo;
    info PESADO fn remove_protection(id, owner_password: String) -> DocumentInfo;
    info PESADO fn save(id, destination: Option<PathBuf>) -> DocumentInfo;
    json PESADO fn extract(id, pages: Vec<u32>, destination: PathBuf) -> ();
    json PESADO fn split(id, every: u32, folder: PathBuf) -> u32;
    bytes RAPIDO fn render_png(id, page: u32, width_px: u32) -> Vec<u8>;
    json RAPIDO fn page_text(id, page: u32) -> Vec<TextSpan>;
    json RAPIDO fn page_links(id, page: u32) -> Vec<PageLink>;
    json RAPIDO fn annotations(id) -> Vec<AnnotationInfo>;
    json PESADO fn search(id, query: String) -> SearchResult;
    json RAPIDO fn print_pages(id, ranges: String) -> Vec<u32>;
    bytes PESADO fn print_pdf(id, pages: Vec<u32>, per_sheet: u32, annotations: bool) -> Vec<u8>;
    json PESADO fn save_attachment(id, index: u32, dest: PathBuf) -> ();
    json PESADO fn recognize(id, pages: Vec<u32>) -> Vec<(u32, Vec<Word>)>;
    json PESADO fn to_pdfa(id, level: Level, destination: PathBuf) -> ();
    json PESADO fn write_copy(id, destination: PathBuf) -> ();
    json PESADO fn translate(id, blocks: Vec<crate::content::TranslatedBlock>, destination: PathBuf) -> Vec<u32>;
}

/// Todos os pedidos que o processo de trabalho entende.
#[derive(Serialize, Deserialize)]
enum Pedido {
    Doc(PedidoDoc),
    Open { path: PathBuf, password: Option<String> },
    OpenData { data_file: PathBuf, pdf: Option<PathBuf> },
    Close { id: DocId },
    Export { id: DocId, format: Format, pages: Vec<u32>, dpi: u32, destination: PathBuf, models: Vec<PathBuf> },
    RenderSheet { id: DocId, pages: Vec<u32>, per_sheet: u32, size: (u32, u32), annotations: bool },
    Compare { old: DocId, new: DocId },
    ComparisonReport { old: DocId, new: DocId, destination: PathBuf },
    CreateBlank { destination: PathBuf },
    CreatePdf { files: Vec<PathBuf>, treatment: Option<Treatment>, destination: PathBuf },
    Merge { files: Vec<PathBuf>, destination: PathBuf },
}

fn despachar(motor: &PdfEngine, pedido: Pedido) -> Result<Saida, PdfError> {
    match pedido {
        Pedido::Doc(p) => despachar_doc(motor, p),
        Pedido::Open { path, password } => json::embalar(motor.open(path, password)?),
        Pedido::OpenData { data_file, pdf } => json::embalar(motor.open_data(data_file, pdf)?),
        Pedido::Close { id } => json::embalar(motor.close(id)?),
        Pedido::Export { id, format, pages, dpi, destination, models } => {
            json::embalar(motor.export(id, format, pages, dpi, destination, &models)?)
        }
        Pedido::RenderSheet { id, pages, per_sheet, size, annotations } => {
            let imagem = motor.render_sheet(id, pages, per_sheet, size, annotations)?;
            Ok((serde_json::json!([imagem.width(), imagem.height()]), imagem.into_raw()))
        }
        Pedido::Compare { old, new } => json::embalar(motor.compare(old, new)?),
        Pedido::ComparisonReport { old, new, destination } => {
            json::embalar(motor.comparison_report(old, new, &destination)?)
        }
        Pedido::CreateBlank { destination } => json::embalar(motor.create_blank(destination)?),
        Pedido::CreatePdf { files, treatment, destination } => {
            json::embalar(motor.create_pdf(files, treatment, destination)?)
        }
        Pedido::Merge { files, destination } => json::embalar(crate::merge(&files, &destination)?),
    }
}

/// Ponto de entrada do processo de trabalho: atende os pedidos que chegam
/// pela entrada padrão até ela fechar. Chame no início do `main` quando o
/// aplicativo for iniciado com o argumento combinado com [`RemoteEngine::start`].
pub fn serve() {
    let mut entrada = BufReader::new(io::stdin().lock());
    let saida = Arc::new(Mutex::new(io::stdout()));
    let responder = |saida: &Mutex<io::Stdout>, numero: u64, r: Result<Saida, PdfError>| {
        let (resposta, bin) = match r {
            Ok((v, bin)) => (Resposta { ok: Some(v), erro: None }, bin),
            Err(e) => (Resposta { ok: None, erro: Some(e.to_parts()) }, Vec::new()),
        };
        let json = serde_json::to_vec(&resposta).unwrap_or_default();
        if let Ok(mut s) = saida.lock() {
            // Sem a saída, o aplicativo já foi embora: só resta terminar.
            if escrever_quadro(&mut *s, numero, &json, &bin).is_err() {
                std::process::exit(0);
            }
        }
    };

    // Primeiro quadro: a configuração.
    let Ok((numero, json, _)) = ler_quadro(&mut entrada) else { return };
    let motor = match serde_json::from_slice::<Config>(&json) {
        Ok(cfg) => {
            crate::import::set_bundled_dirs(cfg.programas);
            PdfEngine::start(cfg.pdfium, cfg.fontes)
        }
        Err(e) => Err(falha_interna(e)),
    };
    let motor = match motor {
        Ok(m) => {
            responder(&saida, numero, Ok((Value::Null, Vec::new())));
            Arc::new(m)
        }
        Err(e) => {
            responder(&saida, numero, Err(e));
            return;
        }
    };

    // Cada pedido numa thread: o motor ordena o que precisa do PDFium, e o
    // resto (como o processamento das edições) corre em paralelo.
    while let Ok((numero, json, _)) = ler_quadro(&mut entrada) {
        let motor = motor.clone();
        let saida = saida.clone();
        std::thread::spawn(move || {
            let r = serde_json::from_slice::<Pedido>(&json)
                .map_err(falha_interna)
                .and_then(|p| despachar(&motor, p));
            responder(&saida, numero, r);
        });
    }
}

/// Um processo de trabalho e os pedidos à espera de resposta.
struct Trabalhador {
    entrada: Mutex<ChildStdin>,
    pendentes: Arc<Mutex<HashMap<u64, mpsc::Sender<(Vec<u8>, Vec<u8>)>>>>,
    proximo: AtomicU64,
    processo: Mutex<Child>,
    morto: Arc<AtomicBool>,
}

impl Trabalhador {
    /// Inicia o processo e espera o PDFium carregar. `ao_terminar` é chamado
    /// quando o processo termina (por falha ou porque foi encerrado).
    fn iniciar(lancador: &Lancador, ao_terminar: impl FnOnce() + Send + 'static) -> Result<Arc<Self>, PdfError> {
        let mut comando = Command::new(&lancador.programa);
        comando.args(&lancador.argumentos).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            comando.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut processo = comando.spawn().map_err(|e| PdfError::Library(format!("processo do motor: {e}")))?;
        let entrada = processo.stdin.take().ok_or_else(|| falha_interna("sem entrada"))?;
        let mut saida = BufReader::new(processo.stdout.take().ok_or_else(|| falha_interna("sem saída"))?);
        let pendentes: Arc<Mutex<HashMap<u64, mpsc::Sender<(Vec<u8>, Vec<u8>)>>>> = Arc::default();
        let morto = Arc::new(AtomicBool::new(false));
        {
            let pendentes = pendentes.clone();
            let morto = morto.clone();
            std::thread::Builder::new()
                .name("motor-pdf-leitor".into())
                .spawn(move || {
                    while let Ok((numero, json, bin)) = ler_quadro(&mut saida) {
                        if let Some(tx) = pendentes.lock().ok().and_then(|mut p| p.remove(&numero)) {
                            let _ = tx.send((json, bin));
                        }
                    }
                    // Fim da saída: o processo terminou. Quem espera recebe erro.
                    morto.store(true, Ordering::SeqCst);
                    if let Ok(mut p) = pendentes.lock() {
                        p.clear();
                    }
                    ao_terminar();
                })
                .map_err(falha_interna)?;
        }
        let t = Arc::new(Self {
            entrada: Mutex::new(entrada),
            pendentes,
            proximo: AtomicU64::new(1),
            processo: Mutex::new(processo),
            morto,
        });
        let config = serde_json::to_vec(&lancador.config).map_err(falha_interna)?;
        match t.enviar(&config, RAPIDO) {
            Ok(_) => Ok(t),
            Err(PdfError::EngineCrashed) => Err(PdfError::Library("o processo do motor de PDF não iniciou".into())),
            Err(e) => Err(e),
        }
    }

    fn enviar(&self, json: &[u8], prazo: Duration) -> Result<Saida, PdfError> {
        if self.morto.load(Ordering::SeqCst) {
            return Err(PdfError::EngineCrashed);
        }
        let numero = self.proximo.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self.pendentes.lock().map_err(falha_interna)?.insert(numero, tx);
        let escrito = self
            .entrada
            .lock()
            .map_err(falha_interna)
            .and_then(|mut e| escrever_quadro(&mut *e, numero, json, &[]).map_err(falha_interna));
        if escrito.is_err() {
            self.encerrar();
            return Err(PdfError::EngineCrashed);
        }
        let (json, bin) = match rx.recv_timeout(prazo) {
            Ok(r) => r,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Travado: encerra o processo, o que fecha o documento.
                self.encerrar();
                return Err(PdfError::EngineCrashed);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(PdfError::EngineCrashed),
        };
        let resposta: Resposta = serde_json::from_slice(&json).map_err(falha_interna)?;
        match (resposta.ok, resposta.erro) {
            (_, Some((codigo, conteudo))) => Err(PdfError::from_parts(&codigo, conteudo)),
            (Some(v), None) => Ok((v, bin)),
            (None, None) => Ok((Value::Null, bin)),
        }
    }

    fn chamar(&self, pedido: &Pedido, prazo: Duration) -> Result<Saida, PdfError> {
        let json = serde_json::to_vec(pedido).map_err(falha_interna)?;
        self.enviar(&json, prazo)
    }

    fn encerrar(&self) {
        self.morto.store(true, Ordering::SeqCst);
        if let Ok(mut p) = self.processo.lock() {
            let _ = p.kill();
            let _ = p.wait();
        }
    }
}

impl Drop for Trabalhador {
    fn drop(&mut self) {
        self.encerrar();
    }
}

/// Como iniciar um processo de trabalho.
struct Lancador {
    programa: PathBuf,
    argumentos: Vec<String>,
    config: Config,
}

struct Aberto {
    trabalhador: Arc<Trabalhador>,
    /// Número do documento dentro do processo dele.
    local: DocId,
}

type AoPerder = Arc<dyn Fn(DocId) + Send + Sync>;

struct Processos {
    lancador: Lancador,
    docs: Mutex<HashMap<DocId, Aberto>>,
    geral: Mutex<Option<Arc<Trabalhador>>>,
    proximo: AtomicU32,
    ao_perder: Mutex<Option<AoPerder>>,
}

impl Processos {
    fn aberto(&self, id: DocId) -> Result<(Arc<Trabalhador>, DocId), PdfError> {
        let docs = self.docs.lock().map_err(falha_interna)?;
        let a = docs.get(&id).ok_or(PdfError::UnknownDocument)?;
        Ok((a.trabalhador.clone(), a.local))
    }

    fn chamar_doc(
        &self,
        id: DocId,
        prazo: Duration,
        pedido: impl FnOnce(DocId) -> Pedido,
    ) -> Result<Saida, PdfError> {
        let (t, local) = self.aberto(id)?;
        t.chamar(&pedido(local), prazo)
    }

    /// Processo para operações sem documento; refeito se tiver falhado.
    fn geral(&self) -> Result<Arc<Trabalhador>, PdfError> {
        let mut geral = self.geral.lock().map_err(falha_interna)?;
        if let Some(t) = geral.as_ref().filter(|t| !t.morto.load(Ordering::SeqCst)) {
            return Ok(t.clone());
        }
        let t = Trabalhador::iniciar(&self.lancador, || {})?;
        *geral = Some(t.clone());
        Ok(t)
    }
}

enum Modo {
    /// Tudo no próprio processo (testes, ou se não for possível criar processos).
    Local(PdfEngine),
    Processos(Arc<Processos>),
}

/// O motor de PDF visto pelo aplicativo. Tem os mesmos métodos de
/// [`PdfEngine`]; cada documento, porém, fica no seu próprio processo.
pub struct RemoteEngine {
    modo: Modo,
}

/// Argumento que faz o executável virar processo de trabalho.
pub const WORKER_ARG: &str = "--motor-pdf";

impl RemoteEngine {
    /// Motor no próprio processo, sem isolamento.
    pub fn local(motor: PdfEngine) -> Self {
        Self { modo: Modo::Local(motor) }
    }

    /// Motor em processos isolados. `program` é o executável que, iniciado
    /// com `args`, chama [`serve`]. Confere o PDFium iniciando o processo
    /// geral; se não for possível criar processos, usa o motor local.
    pub fn start(
        program: PathBuf,
        args: Vec<String>,
        library_dirs: Vec<PathBuf>,
        font_dirs: Vec<PathBuf>,
        program_dirs: Vec<PathBuf>,
    ) -> Result<Self, PdfError> {
        let config = Config { pdfium: library_dirs.clone(), fontes: font_dirs.clone(), programas: program_dirs };
        let processos = Arc::new(Processos {
            lancador: Lancador { programa: program, argumentos: args, config },
            docs: Mutex::default(),
            geral: Mutex::default(),
            proximo: AtomicU32::new(1),
            ao_perder: Mutex::default(),
        });
        match processos.geral() {
            Ok(_) => Ok(Self { modo: Modo::Processos(processos) }),
            // O PDFium não carregou: o mesmo aconteceria no próprio processo.
            Err(PdfError::Library(e)) if !e.starts_with("processo do motor") => Err(PdfError::Library(e)),
            Err(_) => Ok(Self::local(PdfEngine::start(library_dirs, font_dirs)?)),
        }
    }

    /// Se os documentos estão em processos isolados.
    pub fn isolated(&self) -> bool {
        matches!(self.modo, Modo::Processos(_))
    }

    /// Avisa quando um documento é fechado por falha ou travamento do motor.
    pub fn on_lost(&self, f: impl Fn(DocId) + Send + Sync + 'static) {
        if let Modo::Processos(p) = &self.modo
            && let Ok(mut a) = p.ao_perder.lock()
        {
            *a = Some(Arc::new(f));
        }
    }

    /// Encerra à força o processo de um documento, como numa falha do
    /// PDFium. Só para testes.
    #[doc(hidden)]
    pub fn simulate_crash(&self, id: DocId) {
        if let Modo::Processos(p) = &self.modo
            && let Ok((t, _)) = p.aberto(id)
            && let Ok(mut processo) = t.processo.lock()
        {
            let _ = processo.kill();
        }
    }

    fn abrir_com(&self, p: &Arc<Processos>, pedido: Pedido) -> Result<DocumentInfo, PdfError> {
        let id = p.proximo.fetch_add(1, Ordering::Relaxed);
        let processos = Arc::downgrade(p);
        let t = Trabalhador::iniciar(&p.lancador, move || {
            // O processo terminou: se o documento ainda estava aberto, foi falha.
            let Some(p) = processos.upgrade() else { return };
            let perdido = p.docs.lock().ok().and_then(|mut d| d.remove(&id)).is_some();
            if perdido && let Some(f) = p.ao_perder.lock().ok().and_then(|a| a.clone()) {
                f(id);
            }
        })?;
        let mut info: DocumentInfo = json::abrir(t.chamar(&pedido, RAPIDO)?, id)?;
        let local = info.id;
        info.id = id;
        p.docs.lock().map_err(falha_interna)?.insert(id, Aberto { trabalhador: t, local });
        Ok(info)
    }

    pub fn open(&self, path: PathBuf, password: Option<String>) -> Result<DocumentInfo, PdfError> {
        match &self.modo {
            Modo::Local(m) => m.open(path, password),
            Modo::Processos(p) => {
                if !path.is_file() {
                    return Err(PdfError::FileNotFound);
                }
                self.abrir_com(p, Pedido::Open { path, password })
            }
        }
    }

    pub fn open_data(&self, data_file: PathBuf, pdf: Option<PathBuf>) -> Result<DocumentInfo, PdfError> {
        match &self.modo {
            Modo::Local(m) => m.open_data(data_file, pdf),
            Modo::Processos(p) => self.abrir_com(p, Pedido::OpenData { data_file, pdf }),
        }
    }

    pub fn close(&self, id: DocId) -> Result<(), PdfError> {
        match &self.modo {
            Modo::Local(m) => m.close(id),
            Modo::Processos(p) => {
                // Retira antes de encerrar: o fim do processo não é falha.
                let aberto = p.docs.lock().map_err(falha_interna)?.remove(&id).ok_or(PdfError::UnknownDocument)?;
                aberto.trabalhador.encerrar();
                Ok(())
            }
        }
    }

    pub fn export(
        &self,
        id: DocId,
        format: Format,
        pages: Vec<u32>,
        dpi: u32,
        destination: PathBuf,
        models: &[PathBuf],
    ) -> Result<u32, PdfError> {
        match &self.modo {
            Modo::Local(m) => m.export(id, format, pages, dpi, destination, models),
            Modo::Processos(p) => {
                let models = models.to_vec();
                let saida = p.chamar_doc(id, PESADO, |id| Pedido::Export { id, format, pages, dpi, destination, models })?;
                json::abrir(saida, id)
            }
        }
    }

    pub fn render_sheet(
        &self,
        id: DocId,
        pages: Vec<u32>,
        per_sheet: u32,
        size: (u32, u32),
        annotations: bool,
    ) -> Result<RgbImage, PdfError> {
        match &self.modo {
            Modo::Local(m) => m.render_sheet(id, pages, per_sheet, size, annotations),
            Modo::Processos(p) => {
                let (v, bin) =
                    p.chamar_doc(id, PESADO, |id| Pedido::RenderSheet { id, pages, per_sheet, size, annotations })?;
                let (w, h): (u32, u32) = serde_json::from_value(v).map_err(falha_interna)?;
                RgbImage::from_raw(w, h, bin).ok_or_else(|| falha_interna("folha inválida"))
            }
        }
    }

    /// Leva uma cópia do documento `new` ao processo de `old`, para os dois
    /// ficarem lado a lado, e executa `f` com os números locais.
    fn com_os_dois<T>(
        &self,
        p: &Processos,
        old: DocId,
        new: DocId,
        f: impl FnOnce(&Trabalhador, DocId, DocId) -> Result<T, PdfError>,
    ) -> Result<T, PdfError> {
        let pasta = crate::import::TempDir::new()?;
        let copia = pasta.0.join("comparar.pdf");
        self.write_copy(new, copia.clone())?;
        let (t, local_old) = p.aberto(old)?;
        let info: DocumentInfo = json::abrir(t.chamar(&Pedido::Open { path: copia, password: None }, RAPIDO)?, 0)?;
        let r = f(&t, local_old, info.id);
        let _ = t.chamar(&Pedido::Close { id: info.id }, RAPIDO);
        r
    }

    pub fn compare(&self, old: DocId, new: DocId) -> Result<Comparison, PdfError> {
        match &self.modo {
            Modo::Local(m) => m.compare(old, new),
            Modo::Processos(p) => self.com_os_dois(p, old, new, |t, old, new| {
                json::abrir(t.chamar(&Pedido::Compare { old, new }, PESADO)?, 0)
            }),
        }
    }

    pub fn comparison_report(&self, old: DocId, new: DocId, destination: &Path) -> Result<(), PdfError> {
        match &self.modo {
            Modo::Local(m) => m.comparison_report(old, new, destination),
            Modo::Processos(p) => self.com_os_dois(p, old, new, |t, old, new| {
                let pedido = Pedido::ComparisonReport { old, new, destination: destination.to_path_buf() };
                json::abrir(t.chamar(&pedido, PESADO)?, 0)
            }),
        }
    }

    fn sem_documento<T: DeserializeOwned>(&self, p: &Processos, pedido: Pedido) -> Result<T, PdfError> {
        json::abrir(p.geral()?.chamar(&pedido, PESADO)?, 0)
    }

    pub fn create_blank(&self, destination: PathBuf) -> Result<(), PdfError> {
        match &self.modo {
            Modo::Local(m) => m.create_blank(destination),
            Modo::Processos(p) => self.sem_documento(p, Pedido::CreateBlank { destination }),
        }
    }

    pub fn create_pdf(
        &self,
        files: Vec<PathBuf>,
        treatment: Option<Treatment>,
        destination: PathBuf,
    ) -> Result<(), PdfError> {
        match &self.modo {
            Modo::Local(m) => m.create_pdf(files, treatment, destination),
            Modo::Processos(p) => self.sem_documento(p, Pedido::CreatePdf { files, treatment, destination }),
        }
    }

    /// Junta vários PDFs num arquivo novo (no processo geral).
    pub fn merge(&self, files: &[PathBuf], destination: &Path) -> Result<(), PdfError> {
        match &self.modo {
            Modo::Local(_) => crate::merge(files, destination),
            Modo::Processos(p) => self.sem_documento(
                p,
                Pedido::Merge { files: files.to_vec(), destination: destination.to_path_buf() },
            ),
        }
    }
}
