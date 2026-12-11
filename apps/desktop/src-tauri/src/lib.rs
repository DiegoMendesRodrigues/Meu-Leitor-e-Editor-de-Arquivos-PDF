// SPDX-License-Identifier: GPL-3.0-or-later
//! Processo principal: liga a interface ao motor de PDF.

mod assinaturas;
mod erro;
mod ia;
mod versoes;
mod impressao;
mod recentes;
mod relatorios;
mod traducao;
mod nuvem;
mod validacao;
mod instalar_ocr;
mod ollama;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pdf_core::{
    AnnotationInfo, DocumentInfo, PageLink, PdfError, SearchResult, TextSpan,
};
use pdf_core::archive::Level;
use pdf_core::content::{PageObject, Signature};
use pdf_core::convert::Format;
use pdf_core::ocr::Word;
use pdf_core::scan::Treatment;
use pdf_core::edit::{Operation, Protection};
use pdf_core::forms::FieldInfo;
use pdf_core::compare::Comparison;
use pdf_core::security::Finding;
use pdf_core::sign::{SignRequest, SignatureReport, StoreCertificate};
use serde::Serialize;
use pdf_core::access::{Issue, Tag};
use pdf_core::sensitive::Sensitive;
use pdf_core::standards::{Problem, Standard};
use tauri::http::{Response, StatusCode, header};
use tauri::ipc::Channel;
use pdf_core::remote::RemoteEngine;
use tauri::{AppHandle, Emitter, Manager, State};

use assinaturas::{Modelo, Modelos};
use recentes::{Recente, Recentes};

struct Estado {
    motor: Result<Arc<RemoteEngine>, String>,
    recentes: Mutex<Recentes>,
    assinaturas: Option<Mutex<Modelos>>,
    arquivos_iniciais: Mutex<Vec<String>>,
    versoes: Arc<Mutex<versoes::Versoes>>,
    relatorios: Arc<Mutex<relatorios::Indice>>,
    traducao: Arc<Mutex<traducao::Banco>>,
    vinculos: Arc<Mutex<nuvem::Vinculos>>,
    /// Onde ficam os arquivos baixados da nuvem.
    pasta_nuvem: PathBuf,
}

impl Estado {
    fn motor(&self) -> Result<Arc<RemoteEngine>, PdfError> {
        self.motor.clone().map_err(PdfError::Library)
    }
}

/// Executa trabalho bloqueante do motor fora da thread da interface.
async fn em_segundo_plano<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, PdfError> + Send + 'static,
) -> Result<T, PdfError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| PdfError::Other(e.to_string()))?
}

/// Arquivos passados ao executável (pelo explorador de arquivos, por exemplo).
/// Opções começando com "-" e caminhos que não existem são ignorados (o
/// WebDriver dos testes acrescenta os seus); caminhos relativos partem de `pasta`.
fn arquivos_dos_argumentos(argumentos: impl IntoIterator<Item = String>, pasta: &std::path::Path) -> Vec<String> {
    let mut arquivos: Vec<String> = Vec::new();
    for a in argumentos {
        if a.starts_with('-') {
            continue;
        }
        let caminho = pasta.join(&a);
        if caminho.is_file() {
            let caminho = caminho.to_string_lossy().into_owned();
            if !arquivos.contains(&caminho) {
                arquivos.push(caminho);
            }
        }
    }
    arquivos
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EstadoInicial {
    erro_motor: Option<String>,
    arquivos_iniciais: Vec<String>,
    versao: String,
}

#[tauri::command]
fn estado_inicial(app: AppHandle, estado: State<'_, Estado>) -> EstadoInicial {
    EstadoInicial {
        erro_motor: estado.motor.as_ref().err().cloned(),
        arquivos_iniciais: std::mem::take(&mut *estado.arquivos_iniciais.lock().unwrap()),
        versao: app.package_info().version.to_string(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Aberto {
    documento: DocumentInfo,
    ultima_pagina: u32,
}

#[tauri::command]
async fn abrir_documento(
    estado: State<'_, Estado>,
    caminho: String,
    senha: Option<String>,
    pdf: Option<String>,
) -> Result<Aberto, PdfError> {
    let motor = estado.motor()?;
    let documento = em_segundo_plano(move || {
        let caminho = PathBuf::from(caminho);
        let dados = caminho
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("fdf") || e.eq_ignore_ascii_case("xfdf"));
        if dados {
            motor.open_data(caminho, pdf.map(PathBuf::from))
        } else {
            motor.open(caminho, senha)
        }
    })
    .await?;
    let ultima_pagina = estado.recentes.lock().unwrap().registrar(
        &documento.path,
        &documento.file_name,
        documento.pages.len() as u32,
    );
    Ok(Aberto { documento, ultima_pagina })
}

#[tauri::command]
async fn fechar_documento(estado: State<'_, Estado>, id: u32) -> Result<(), PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.close(id)).await
}

#[tauri::command]
async fn texto_pagina(estado: State<'_, Estado>, id: u32, pagina: u32) -> Result<Vec<TextSpan>, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.page_text(id, pagina)).await
}

#[tauri::command]
async fn links_pagina(estado: State<'_, Estado>, id: u32, pagina: u32) -> Result<Vec<PageLink>, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.page_links(id, pagina)).await
}

#[tauri::command]
async fn anotacoes(estado: State<'_, Estado>, id: u32) -> Result<Vec<AnnotationInfo>, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.annotations(id)).await
}

#[tauri::command]
async fn pesquisar(estado: State<'_, Estado>, id: u32, termo: String) -> Result<SearchResult, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.search(id, termo)).await
}

#[tauri::command]
async fn salvar_anexo(
    estado: State<'_, Estado>,
    id: u32,
    indice: u32,
    destino: String,
) -> Result<(), PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.save_attachment(id, indice, PathBuf::from(destino))).await
}

/// Imprime o documento. Devolve `false` se o usuário cancelar no diálogo do
/// sistema.
#[tauri::command]
async fn imprimir(
    janela: tauri::WebviewWindow,
    estado: State<'_, Estado>,
    id: u32,
    nome: String,
    trabalho: impressao::Trabalho,
) -> Result<bool, PdfError> {
    let motor = estado.motor()?;
    #[cfg(windows)]
    let dono = janela.hwnd().map_err(|e| PdfError::Other(e.to_string()))?.0 as isize;
    #[cfg(not(windows))]
    let dono = {
        let _ = janela;
        0
    };
    em_segundo_plano(move || impressao::imprimir(&motor, id, &nome, &trabalho, dono)).await
}

/// Impressoras instaladas (usado no Linux; no Windows o diálogo é o do sistema).
#[tauri::command]
async fn listar_impressoras() -> Result<Vec<String>, PdfError> {
    em_segundo_plano(|| Ok(impressao::impressoras())).await
}

#[tauri::command]
async fn editar(estado: State<'_, Estado>, id: u32, operacao: Operation) -> Result<DocumentInfo, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.edit(id, operacao)).await
}

#[tauri::command]
async fn historico(estado: State<'_, Estado>, id: u32, refazer: bool) -> Result<DocumentInfo, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.history(id, refazer)).await
}

/// Grava o documento. Com a criação automática de versões ligada, o conteúdo
/// que estava no disco entra no histórico antes (se ainda não estiver) e o
/// novo depois; falhas do histórico não impedem a gravação.
#[tauri::command]
async fn salvar(estado: State<'_, Estado>, id: u32, destino: Option<String>) -> Result<DocumentInfo, PdfError> {
    let motor = estado.motor()?;
    let versoes = estado.versoes.clone();
    em_segundo_plano(move || {
        let automatica = versoes.lock().map(|v| v.politica().automatica).unwrap_or(false);
        let caminho = destino.clone().map(PathBuf::from).unwrap_or_else(|| PathBuf::from(motor.info(id).map(|i| i.path).unwrap_or_default()));
        if automatica && caminho.is_file()
            && let Ok(mut v) = versoes.lock() {
                let _ = v.registrar(&caminho, versoes::Origem::Automatica, "");
            }
        let info = motor.save(id, destino.map(PathBuf::from))?;
        if automatica
            && let Ok(mut v) = versoes.lock() {
                let _ = v.registrar(std::path::Path::new(&info.path), versoes::Origem::Automatica, "");
            }
        Ok(info)
    })
    .await
}

async fn com_versoes<T: Send + 'static>(
    estado: &State<'_, Estado>,
    f: impl FnOnce(&mut versoes::Versoes) -> Result<T, erro::Erro> + Send + 'static,
) -> Result<T, erro::Erro> {
    let versoes = estado.versoes.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut v = versoes.lock().map_err(|e| erro::erro("versaoBanco", e))?;
        f(&mut v)
    })
    .await
    .map_err(|e| erro::erro("outro", e))?
}

async fn com_indice<T: Send + 'static>(
    estado: &State<'_, Estado>,
    f: impl FnOnce(&mut relatorios::Indice) -> Result<T, erro::Erro> + Send + 'static,
) -> Result<T, erro::Erro> {
    let indice = estado.relatorios.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut i = indice.lock().map_err(|e| erro::erro("relatorioBanco", e))?;
        f(&mut i)
    })
    .await
    .map_err(|e| erro::erro("outro", e))?
}

#[tauri::command]
async fn rel_colecoes(estado: State<'_, Estado>) -> Result<Vec<relatorios::Colecao>, erro::Erro> {
    com_indice(&estado, |i| i.colecoes()).await
}

#[tauri::command]
async fn rel_criar(estado: State<'_, Estado>, nome: String) -> Result<String, erro::Erro> {
    com_indice(&estado, move |i| i.criar_colecao(&nome)).await
}

#[tauri::command]
async fn rel_excluir(estado: State<'_, Estado>, id: String) -> Result<(), erro::Erro> {
    com_indice(&estado, move |i| i.excluir_colecao(&id)).await
}

#[tauri::command]
async fn rel_adicionar(estado: State<'_, Estado>, colecao: String, caminhos: Vec<String>) -> Result<(), erro::Erro> {
    com_indice(&estado, move |i| i.adicionar(&colecao, &caminhos)).await
}

#[tauri::command]
async fn rel_remover(estado: State<'_, Estado>, colecao: String, caminho: String) -> Result<(), erro::Erro> {
    com_indice(&estado, move |i| i.remover(&colecao, &caminho)).await
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgressoIndice {
    atual: u32,
    total: u32,
    nome: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FalhaIndice {
    nome: String,
    erro: erro::Erro,
}

/// Extrai o texto de cada página; páginas sem texto passam pelo OCR, se houver.
fn extrair_paginas(motor: &RemoteEngine, caminho: &str) -> Result<Vec<relatorios::PaginaExtraida>, PdfError> {
    let doc = motor.open(PathBuf::from(caminho), None)?;
    let resultado = (|| {
        let textos = motor.document_text(doc.id)?;
        let vazias: Vec<u32> = textos.iter().enumerate().filter(|(_, t)| t.trim().is_empty()).map(|(i, _)| i as u32).collect();
        let mut ocr: std::collections::HashMap<u32, (String, f32)> = std::collections::HashMap::new();
        if !vazias.is_empty() && pdf_core::import::find_program(&["tesseract"], &["Tesseract-OCR"]).is_some() {
            for (pagina, palavras) in motor.recognize(doc.id, vazias).unwrap_or_default() {
                if palavras.is_empty() {
                    continue;
                }
                let confianca = palavras.iter().map(|p| p.confidence).sum::<f32>() / palavras.len() as f32;
                let texto = palavras.into_iter().map(|p| p.text).collect::<Vec<_>>().join(" ");
                ocr.insert(pagina, (texto, confianca));
            }
        }
        Ok(textos
            .into_iter()
            .enumerate()
            .map(|(i, texto)| match ocr.remove(&(i as u32)) {
                Some((texto, confianca)) => relatorios::PaginaExtraida { texto, ocr: true, confianca: Some(confianca) },
                None => relatorios::PaginaExtraida { texto, ocr: false, confianca: None },
            })
            .collect())
    })();
    let _ = motor.close(doc.id);
    resultado
}

/// Indexa os arquivos novos ou alterados da coleção.
#[tauri::command]
async fn rel_indexar(
    estado: State<'_, Estado>,
    colecao: String,
    canal: Channel<ProgressoIndice>,
) -> Result<Vec<FalhaIndice>, erro::Erro> {
    let motor = estado.motor()?;
    let indice = estado.relatorios.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ia::CANCELAR.store(false, std::sync::atomic::Ordering::Relaxed);
        let fontes = indice
            .lock()
            .map_err(|e| erro::erro("relatorioBanco", e))?
            .colecoes()?
            .into_iter()
            .find(|c| c.id == colecao)
            .map(|c| c.fontes)
            .unwrap_or_default();
        let total = fontes.len() as u32;
        let mut falhas = Vec::new();
        for (n, fonte) in fontes.into_iter().enumerate() {
            if ia::CANCELAR.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            let _ = canal.send(ProgressoIndice { atual: n as u32 + 1, total, nome: fonte.nome.clone() });
            let feito = (|| {
                let sha = indice.lock().map_err(|e| erro::erro("relatorioBanco", e))?.precisa_indexar(&colecao, &fonte.caminho)?;
                let Some(sha) = sha else { return Ok(()) };
                let paginas = extrair_paginas(&motor, &fonte.caminho)?;
                indice.lock().map_err(|e| erro::erro("relatorioBanco", e))?.indexar(&colecao, &fonte.caminho, &sha, &paginas)?;
                Ok::<(), erro::Erro>(())
            })();
            if let Err(erro) = feito {
                falhas.push(FalhaIndice { nome: fonte.nome, erro });
            }
        }
        Ok(falhas)
    })
    .await
    .map_err(|e| erro::erro("outro", e))?
}

#[tauri::command]
async fn rel_preparar(
    estado: State<'_, Estado>,
    colecao: String,
    modelo: relatorios::Modelo,
    instrucao: String,
) -> Result<relatorios::Preparo, erro::Erro> {
    com_indice(&estado, move |i| i.preparar(&colecao, modelo, &instrucao)).await
}

/// Gera o relatório com os trechos aprovados pelo usuário. O texto dos
/// trechos é relido do índice; a interface só escolhe quais.
#[tauri::command]
async fn rel_gerar(
    estado: State<'_, Estado>,
    colecao: String,
    modelo: relatorios::Modelo,
    instrucao: String,
    evidencias: Vec<relatorios::Evidencia>,
    provedor: ia::Provedor,
    idioma: String,
    canal: Channel<String>,
) -> Result<relatorios::Relatorio, erro::Erro> {
    let indice = estado.relatorios.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ia::CANCELAR.store(false, std::sync::atomic::Ordering::Relaxed);
        let evidencias = indice.lock().map_err(|e| erro::erro("relatorioBanco", e))?.conferir(&colecao, &evidencias)?;
        if evidencias.is_empty() {
            return Err(erro::erro("relatorioSemTrechos", ""));
        }
        let pedido = relatorios::pedido(modelo, &instrucao, &evidencias);
        if provedor != ia::Provedor::Local {
            let nome = format!("{provedor:?}").to_lowercase();
            indice.lock().map_err(|e| erro::erro("relatorioBanco", e))?.registrar_recibo(&nome, &colecao, &evidencias, &pedido)?;
        }
        let mut texto = String::new();
        ia::gerar(provedor, &relatorios::instrucoes(&idioma), pedido, &mut |t| {
            texto.push_str(t);
            let _ = canal.send(t.to_string());
        })?;
        Ok(relatorios::validar_citacoes(&texto, &evidencias))
    })
    .await
    .map_err(|e| erro::erro("outro", e))?
}

/// Grava o relatório em Markdown, HTML (montado pela interface), Word ou PDF.
#[tauri::command]
async fn rel_exportar(estado: State<'_, Estado>, conteudo: String, formato: String, destino: String) -> Result<(), erro::Erro> {
    let motor = estado.motor()?;
    tauri::async_runtime::spawn_blocking(move || match formato.as_str() {
        "md" | "html" => versoes::gravar_atomico(std::path::Path::new(&destino), conteudo.as_bytes()).map_err(|e| erro::erro("relatorioArquivo", e)),
        "docx" => {
            let bytes = pdf_core::export::docx_markdown(&conteudo)?;
            versoes::gravar_atomico(std::path::Path::new(&destino), &bytes).map_err(|e| erro::erro("relatorioArquivo", e))
        }
        "pdf" => {
            let pasta = pdf_core::import::TempDir::new()?;
            let texto = pdf_core::import::write_temp(&pasta, "relatorio.txt", conteudo.as_bytes())?;
            motor.create_pdf(vec![texto], None, PathBuf::from(destino))?;
            Ok(())
        }
        _ => Err(erro::erro("outro", formato)),
    })
    .await
    .map_err(|e| erro::erro("outro", e))?
}

async fn com_traducao<T: Send + 'static>(
    estado: &State<'_, Estado>,
    f: impl FnOnce(&mut traducao::Banco) -> Result<T, erro::Erro> + Send + 'static,
) -> Result<T, erro::Erro> {
    let banco = estado.traducao.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut b = banco.lock().map_err(|e| erro::erro("traducaoBanco", e))?;
        f(&mut b)
    })
    .await
    .map_err(|e| erro::erro("outro", e))?
}

fn idioma_valido(codigo: &str) -> Result<(), erro::Erro> {
    traducao::nome_idioma(codigo).map(|_| ()).ok_or_else(|| erro::erro("outro", codigo))
}

/// Blocos de texto do documento aberto, com a área de cada um.
#[tauri::command]
async fn trad_segmentar(estado: State<'_, Estado>, id: pdf_core::DocId) -> Result<Vec<traducao::Segmento>, erro::Erro> {
    let motor = estado.motor()?;
    let segmentos = em_segundo_plano(move || {
        let paginas = motor.info(id)?.pages.len() as u32;
        let textos = (0..paginas).map(|p| motor.page_text(id, p)).collect::<Result<Vec<_>, _>>()?;
        Ok(traducao::segmentar(&textos))
    })
    .await?;
    Ok(segmentos)
}

#[tauri::command]
async fn trad_glossario(estado: State<'_, Estado>, origem: String, destino: String) -> Result<Vec<traducao::Termo>, erro::Erro> {
    com_traducao(&estado, move |b| b.glossario(&origem, &destino)).await
}

#[tauri::command]
async fn trad_salvar_termo(
    estado: State<'_, Estado>,
    origem: String,
    destino: String,
    termo: String,
    traducao: String,
) -> Result<(), erro::Erro> {
    idioma_valido(&origem)?;
    idioma_valido(&destino)?;
    com_traducao(&estado, move |b| b.salvar_termo(&origem, &destino, &termo, &traducao)).await
}

#[tauri::command]
async fn trad_excluir_termo(estado: State<'_, Estado>, id: i64) -> Result<(), erro::Erro> {
    com_traducao(&estado, move |b| b.excluir_termo(id)).await
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgressoTraducao {
    feitos: u32,
    total: u32,
    resultados: Vec<traducao::Traduzido>,
}

/// Traduz os textos: primeiro pela memória (já aprovados), depois pela IA em
/// lotes. Cada lote pronto chega pelo canal, para a revisão começar logo.
#[tauri::command]
async fn trad_traduzir(
    estado: State<'_, Estado>,
    provedor: ia::Provedor,
    origem: String,
    destino: String,
    pedidos: Vec<traducao::Pedido>,
    canal: Channel<ProgressoTraducao>,
) -> Result<(), erro::Erro> {
    idioma_valido(&origem)?;
    idioma_valido(&destino)?;
    if destino == "auto" || pedidos.len() > 100_000 {
        return Err(erro::erro("outro", ""));
    }
    let banco = estado.traducao.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ia::CANCELAR.store(false, std::sync::atomic::Ordering::Relaxed);
        let trava = || banco.lock().map_err(|e| erro::erro("traducaoBanco", e));
        let glossario = trava()?.glossario(&origem, &destino)?;
        let total = pedidos.len() as u32;
        let mut feitos = 0;
        let mut da_memoria = Vec::new();
        let mut restantes = Vec::new();
        for p in pedidos {
            match trava()?.da_memoria(&origem, &destino, &p.texto)? {
                Some(t) => da_memoria.push(traducao::Traduzido { id: p.id, traducao: t, origem: "memoria", alertas: vec![] }),
                None => restantes.push(p),
            }
        }
        feitos += da_memoria.len() as u32;
        let _ = canal.send(ProgressoTraducao { feitos, total, resultados: da_memoria });
        for lote in traducao::lotes(&restantes) {
            if ia::CANCELAR.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(erro::erro("cancelado", ""));
            }
            let termos: Vec<traducao::Termo> = glossario
                .iter()
                .filter(|g| lote.iter().any(|p| p.texto.to_lowercase().contains(&g.termo.to_lowercase())))
                .cloned()
                .collect();
            let entrada = serde_json::to_string(
                &lote.iter().map(|p| serde_json::json!({ "id": p.id, "texto": p.texto })).collect::<Vec<_>>(),
            )
            .map_err(|e| erro::erro("outro", e))?;
            let resposta = ia::completar(provedor, &traducao::instrucoes(&origem, &destino, &termos), entrada)?;
            let lidos = traducao::ler_resposta(&resposta, lote)?;
            let resultados: Vec<traducao::Traduzido> = lote
                .iter()
                .map(|p| {
                    let t = lidos.iter().find(|(id, _)| *id == p.id).map(|(_, t)| t.clone()).unwrap_or_default();
                    let alertas = traducao::conferir(&p.texto, &t, &termos);
                    traducao::Traduzido { id: p.id, traducao: t, origem: "ia", alertas }
                })
                .collect();
            feitos += lote.len() as u32;
            let _ = canal.send(ProgressoTraducao { feitos, total, resultados });
        }
        Ok(())
    })
    .await
    .map_err(|e| erro::erro("outro", e))?
}

/// Guarda na memória as traduções revisadas e aprovadas.
#[tauri::command]
async fn trad_aprovar(
    estado: State<'_, Estado>,
    origem: String,
    destino: String,
    pares: Vec<(String, String)>,
) -> Result<(), erro::Erro> {
    idioma_valido(&origem)?;
    idioma_valido(&destino)?;
    com_traducao(&estado, move |b| b.aprovar(&origem, &destino, &pares)).await
}

/// Grava o PDF traduzido como arquivo novo; nunca por cima do original.
#[tauri::command]
async fn trad_gerar(
    estado: State<'_, Estado>,
    id: pdf_core::DocId,
    blocos: Vec<pdf_core::content::TranslatedBlock>,
    destino: String,
) -> Result<Vec<u32>, erro::Erro> {
    let motor = estado.motor()?;
    let estouro = em_segundo_plano(move || {
        let original = motor.info(id)?.path;
        let mesmo = |a: &std::path::Path, b: &std::path::Path| {
            std::fs::canonicalize(a).ok().zip(std::fs::canonicalize(b).ok()).is_some_and(|(x, y)| x == y)
        };
        if mesmo(std::path::Path::new(&original), std::path::Path::new(&destino)) {
            return Err(PdfError::Save("o arquivo traduzido precisa de outro nome".into()));
        }
        motor.translate(id, blocos, PathBuf::from(destino))
    })
    .await?;
    Ok(estouro)
}

#[tauri::command]
async fn nuvem_contas() -> Result<Vec<nuvem::Conta>, erro::Erro> {
    tauri::async_runtime::spawn_blocking(nuvem::contas).await.map_err(|e| erro::erro("outro", e))
}

/// Abre o navegador do sistema para o usuário autorizar o acesso à conta.
#[tauri::command]
async fn nuvem_conectar(app: tauri::AppHandle, servico: nuvem::Servico) -> Result<String, erro::Erro> {
    use tauri_plugin_opener::OpenerExt;
    tauri::async_runtime::spawn_blocking(move || {
        nuvem::conectar(servico, &|url| app.opener().open_url(url, None::<&str>).map_err(|e| erro::erro("outro", e)))
    })
    .await
    .map_err(|e| erro::erro("outro", e))?
}

#[tauri::command]
async fn nuvem_desconectar(servico: nuvem::Servico) -> Result<(), erro::Erro> {
    tauri::async_runtime::spawn_blocking(move || nuvem::desconectar(servico)).await.map_err(|e| erro::erro("outro", e))?
}

#[tauri::command]
async fn nuvem_listar(servico: nuvem::Servico, pasta: Option<String>) -> Result<Vec<nuvem::Item>, erro::Erro> {
    tauri::async_runtime::spawn_blocking(move || nuvem::servico(servico).listar(pasta.as_deref()))
        .await
        .map_err(|e| erro::erro("outro", e))?
}

#[tauri::command]
fn nuvem_cancelar() {
    nuvem::CANCELAR.store(true, std::sync::atomic::Ordering::Relaxed);
}

#[derive(Clone, Serialize)]
struct ProgressoNuvem {
    feitos: u64,
    total: u64,
}

fn canal_progresso(canal: Channel<ProgressoNuvem>) -> impl FnMut(u64, u64) -> bool {
    let mut ultimo = std::time::Instant::now() - std::time::Duration::from_secs(1);
    move |feitos, total| {
        if ultimo.elapsed().as_millis() >= 100 || feitos >= total {
            ultimo = std::time::Instant::now();
            let _ = canal.send(ProgressoNuvem { feitos, total });
        }
        true
    }
}

fn sha_arquivo(caminho: &std::path::Path) -> Option<String> {
    std::fs::read(caminho).ok().map(|d| versoes::sha256(&d))
}

/// Baixa o arquivo para a pasta local da nuvem e devolve o caminho para abrir.
/// Se a cópia local tiver edições ainda não enviadas, nada é apagado: a versão
/// baixada ganha outro nome.
#[tauri::command]
async fn nuvem_abrir(
    estado: State<'_, Estado>,
    servico: nuvem::Servico,
    id: String,
    pasta: Option<String>,
    canal: Channel<ProgressoNuvem>,
) -> Result<String, erro::Erro> {
    let vinculos = estado.vinculos.clone();
    let base = estado.pasta_nuvem.clone();
    tauri::async_runtime::spawn_blocking(move || {
        nuvem::CANCELAR.store(false, std::sync::atomic::Ordering::Relaxed);
        let (item, dados) = nuvem::servico(servico).baixar(&id, &mut canal_progresso(canal))?;
        let pasta_local = nuvem::pasta_local(&base, servico, &item.id);
        std::fs::create_dir_all(&pasta_local).map_err(|e| erro::erro("nuvemArquivo", e))?;
        let nome = nuvem::nome_local(&item.nome);
        let mut destino = pasta_local.join(&nome);
        let travado = vinculos.lock().map_err(|e| erro::erro("nuvemBanco", e))?;
        if let Some(antigo) = travado.de(&destino.to_string_lossy())?
            && sha_arquivo(&destino).is_some_and(|h| h != antigo.hash) {
                let quando = data_para_nome();
                destino = pasta_local.join(nuvem::nome_copia(&nome, &format!("nuvem {quando}")));
            }
        versoes::gravar_atomico(&destino, &dados).map_err(|e| erro::erro("nuvemArquivo", e))?;
        travado.gravar(&nuvem::vinculo(&destino, servico, &item, pasta, &dados))?;
        Ok(destino.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| erro::erro("outro", e))?
}

/// Data e hora (UTC) para nomes de arquivo: "2026-12-09 14.05".
fn data_para_nome() -> String {
    let agora = agora_utc();
    format!("{:04}-{:02}-{:02} {:02}.{:02}", agora.0, agora.1, agora.2, agora.3, agora.4)
}

/// (ano, mês, dia, hora, minuto) em UTC; suficiente para distinguir cópias.
fn agora_utc() -> (i64, u32, u32, u32, u32) {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (dias, resto) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    // Algoritmo de dias civis (Howard Hinnant).
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let ano = yoe + era * 400 + i64::from(mes <= 2);
    (ano, mes, dia, (resto / 3600) as u32, ((resto % 3600) / 60) as u32)
}

#[tauri::command]
async fn nuvem_vinculo(estado: State<'_, Estado>, caminho: String) -> Result<Option<nuvem::Vinculo>, erro::Erro> {
    estado.vinculos.lock().map_err(|e| erro::erro("nuvemBanco", e))?.de(&caminho)
}

/// Desfaz a ligação do arquivo local com a nuvem (nada é apagado).
#[tauri::command]
async fn nuvem_desvincular(estado: State<'_, Estado>, caminho: String) -> Result<(), erro::Erro> {
    estado.vinculos.lock().map_err(|e| erro::erro("nuvemBanco", e))?.remover(&caminho)
}

/// Envia o arquivo salvo. Ligado à nuvem: atualiza conferindo a versão (um
/// conflito volta sem gravar nada). Sem vínculo: cria um arquivo na pasta.
#[tauri::command]
async fn nuvem_enviar(
    estado: State<'_, Estado>,
    caminho: String,
    servico: nuvem::Servico,
    pasta: Option<String>,
    como_copia: bool,
    canal: Channel<ProgressoNuvem>,
) -> Result<nuvem::Envio, erro::Erro> {
    let vinculos = estado.vinculos.clone();
    tauri::async_runtime::spawn_blocking(move || {
        nuvem::CANCELAR.store(false, std::sync::atomic::Ordering::Relaxed);
        let local = std::path::Path::new(&caminho);
        let dados = std::fs::read(local).map_err(|e| erro::erro("nuvemArquivo", e))?;
        let ligado = vinculos.lock().map_err(|e| erro::erro("nuvemBanco", e))?.de(&caminho)?.filter(|v| v.servico == servico);
        let nome_arquivo = local.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "documento.pdf".into());
        let arm = nuvem::servico(servico);
        let mut progresso = canal_progresso(canal);
        let (envio, pasta_final) = match (&ligado, como_copia) {
            // Resolução de conflito: cópia ao lado do arquivo da nuvem.
            (Some(v), true) => {
                let nome = nuvem::nome_copia(&v.nome, &data_para_nome());
                (nuvem::enviar_documento(arm.as_ref(), None, v.pasta.as_deref(), &nome, &dados, &mut progresso)?, v.pasta.clone())
            }
            (Some(v), false) => (nuvem::enviar_documento(arm.as_ref(), Some((&v.id, &v.versao)), None, &v.nome, &dados, &mut progresso)?, v.pasta.clone()),
            (None, _) => (nuvem::enviar_documento(arm.as_ref(), None, pasta.as_deref(), &nome_arquivo, &dados, &mut progresso)?, pasta),
        };
        if let nuvem::Envio::Enviado { item } = &envio {
            // A cópia de conflito passa a ser o arquivo ligado: o próximo envio vai para ela.
            vinculos.lock().map_err(|e| erro::erro("nuvemBanco", e))?.gravar(&nuvem::vinculo(local, servico, item, pasta_final, &dados))?;
        }
        Ok(envio)
    })
    .await
    .map_err(|e| erro::erro("outro", e))?
}

/// Baixa a versão atual da nuvem ao lado da local, para comparar ou abrir.
#[tauri::command]
async fn nuvem_baixar_remota(estado: State<'_, Estado>, caminho: String, canal: Channel<ProgressoNuvem>) -> Result<String, erro::Erro> {
    let vinculos = estado.vinculos.clone();
    let base = estado.pasta_nuvem.clone();
    tauri::async_runtime::spawn_blocking(move || {
        nuvem::CANCELAR.store(false, std::sync::atomic::Ordering::Relaxed);
        let v = vinculos.lock().map_err(|e| erro::erro("nuvemBanco", e))?.de(&caminho)?.ok_or_else(|| erro::erro("nuvemSemVinculo", ""))?;
        let (item, dados) = nuvem::servico(v.servico).baixar(&v.id, &mut canal_progresso(canal))?;
        let pasta = nuvem::pasta_local(&base, v.servico, &v.id).join("remota");
        std::fs::create_dir_all(&pasta).map_err(|e| erro::erro("nuvemArquivo", e))?;
        let destino = pasta.join(nuvem::nome_local(&nuvem::nome_copia(&item.nome, &format!("nuvem v{}", item.versao.chars().filter(char::is_ascii_alphanumeric).take(12).collect::<String>()))));
        versoes::gravar_atomico(&destino, &dados).map_err(|e| erro::erro("nuvemArquivo", e))?;
        Ok(destino.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| erro::erro("outro", e))?
}

#[tauri::command]
async fn versoes_listar(estado: State<'_, Estado>, caminho: String) -> Result<versoes::Historico, erro::Erro> {
    com_versoes(&estado, move |v| v.listar(std::path::Path::new(&caminho))).await
}

#[tauri::command]
async fn versoes_criar(estado: State<'_, Estado>, caminho: String, descricao: String) -> Result<Option<versoes::Versao>, erro::Erro> {
    com_versoes(&estado, move |v| v.registrar(std::path::Path::new(&caminho), versoes::Origem::Manual, &descricao)).await
}

#[tauri::command]
async fn versoes_restaurar(estado: State<'_, Estado>, id: String, caminho: String) -> Result<Option<versoes::Versao>, erro::Erro> {
    com_versoes(&estado, move |v| v.restaurar(&id, std::path::Path::new(&caminho))).await
}

#[tauri::command]
async fn versoes_excluir(estado: State<'_, Estado>, id: String) -> Result<(), erro::Erro> {
    com_versoes(&estado, move |v| v.excluir(&id)).await
}

#[tauri::command]
async fn versoes_exportar(estado: State<'_, Estado>, id: String, destino: String) -> Result<(), erro::Erro> {
    com_versoes(&estado, move |v| v.exportar(&id, std::path::Path::new(&destino))).await
}

#[tauri::command]
async fn versoes_copia(estado: State<'_, Estado>, id: String, nome: String) -> Result<String, erro::Erro> {
    com_versoes(&estado, move |v| v.copia_temporaria(&id, &nome).map(|p| p.to_string_lossy().into_owned())).await
}

#[tauri::command]
async fn versoes_politica(estado: State<'_, Estado>, politica: versoes::Politica) -> Result<(), erro::Erro> {
    com_versoes(&estado, move |v| v.definir_politica(&politica)).await
}

#[tauri::command]
async fn proteger(
    estado: State<'_, Estado>,
    id: u32,
    protecao: Option<Protection>,
) -> Result<DocumentInfo, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.set_protection(id, protecao)).await
}

#[tauri::command]
async fn remover_protecao(estado: State<'_, Estado>, id: u32, senha: String) -> Result<DocumentInfo, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.remove_protection(id, senha)).await
}

#[tauri::command]
async fn extrair(estado: State<'_, Estado>, id: u32, paginas: Vec<u32>, destino: String) -> Result<(), PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.extract(id, paginas, PathBuf::from(destino))).await
}

#[tauri::command]
async fn dividir(estado: State<'_, Estado>, id: u32, a_cada: u32, pasta: String) -> Result<u32, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.split(id, a_cada, PathBuf::from(pasta))).await
}

#[tauri::command]
async fn juntar(estado: State<'_, Estado>, arquivos: Vec<String>, destino: String) -> Result<(), PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || {
        let arquivos: Vec<PathBuf> = arquivos.into_iter().map(PathBuf::from).collect();
        motor.merge(&arquivos, &PathBuf::from(destino))
    })
    .await
}

/// Número de páginas e tamanhos de um arquivo a inserir.
#[tauri::command]
async fn paginas_do_arquivo(estado: State<'_, Estado>, caminho: String) -> Result<u32, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || {
        let doc = motor.open(PathBuf::from(caminho), None)?;
        motor.close(doc.id)?;
        if doc.protected {
            return Err(PdfError::ProtectedDocument);
        }
        Ok(doc.pages.len() as u32)
    })
    .await
}

#[tauri::command]
async fn objetos_pagina(estado: State<'_, Estado>, id: u32, pagina: u32) -> Result<Vec<PageObject>, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.page_objects(id, pagina)).await
}

#[tauri::command]
async fn campos(estado: State<'_, Estado>, id: u32) -> Result<Vec<FieldInfo>, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.fields(id)).await
}

#[tauri::command]
async fn exportar_dados(estado: State<'_, Estado>, id: u32, destino: String) -> Result<(), PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.export_form(id, PathBuf::from(destino))).await
}

#[tauri::command]
async fn exportar(
    app: AppHandle,
    estado: State<'_, Estado>,
    id: u32,
    formato: Format,
    paginas: String,
    dpi: u32,
    destino: String,
) -> Result<u32, PdfError> {
    let motor = estado.motor()?;
    let pastas = pastas_modelos(&app);
    em_segundo_plano(move || {
        let paginas = motor.print_pages(id, paginas)?;
        motor.export(id, formato, paginas, dpi, PathBuf::from(destino), &pastas)
    })
    .await
}

#[tauri::command]
async fn reconhecer(estado: State<'_, Estado>, id: u32, paginas: Vec<u32>) -> Result<Vec<(u32, Vec<Word>)>, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.recognize(id, paginas)).await
}

#[tauri::command]
async fn salvar_pdfa(estado: State<'_, Estado>, id: u32, nivel: Level, destino: String) -> Result<(), PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.to_pdfa(id, nivel, PathBuf::from(destino))).await
}

/// Confere a cópia PDF/A (veraPDF, se instalado) ou PDF/X (verificações próprias).
#[tauri::command]
async fn validar_padrao(estado: State<'_, Estado>, nivel: Level, caminho: String) -> Result<validacao::Validacao, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || {
        let arquivo = PathBuf::from(&caminho);
        if let Some(perfil) = validacao::perfil(nivel) {
            return Ok(match validacao::localizar_verapdf() {
                Some(programa) => validacao::verapdf(&programa, &arquivo, perfil).unwrap_or(validacao::Validacao::SemValidador),
                None => validacao::Validacao::SemValidador,
            });
        }
        let padrao = if nivel == Level::X1a { Standard::Pdfx1a } else { Standard::Pdfx4 };
        let doc = motor.open(arquivo, None)?;
        let problemas = motor.standards_check(doc.id, padrao);
        let _ = motor.close(doc.id);
        Ok(validacao::Validacao::Proprio { problemas: problemas?.into_iter().map(|p| p.code.into_owned()).collect() })
    })
    .await
}

#[tauri::command]
async fn criar_pdf(
    estado: State<'_, Estado>,
    arquivos: Vec<String>,
    tratamento: Option<Treatment>,
    destino: String,
) -> Result<(), PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || {
        let destino = PathBuf::from(destino);
        if arquivos.is_empty() {
            return motor.create_blank(destino);
        }
        motor.create_pdf(arquivos.into_iter().map(PathBuf::from).collect(), tratamento, destino)
    })
    .await
}

#[tauri::command]
async fn pdf_da_web(url: String, destino: String) -> Result<(), PdfError> {
    em_segundo_plano(move || pdf_core::import::web_to_pdf(&url, &PathBuf::from(destino))).await
}

#[tauri::command]
async fn verificar_seguranca(estado: State<'_, Estado>, id: u32) -> Result<Vec<Finding>, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.security_check(id)).await
}

#[tauri::command]
async fn certificados() -> Result<Vec<StoreCertificate>, PdfError> {
    em_segundo_plano(pdf_core::sign::store_certificates).await
}

#[tauri::command]
async fn certificados_token(biblioteca: String) -> Result<Vec<StoreCertificate>, PdfError> {
    em_segundo_plano(move || pdf_core::sign::token_certificates(std::path::Path::new(&biblioteca))).await
}

#[tauri::command]
async fn assinar(estado: State<'_, Estado>, id: u32, pedido: SignRequest, destino: String) -> Result<(), PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.sign(id, pedido, PathBuf::from(destino))).await
}

#[tauri::command]
async fn validar_assinaturas(estado: State<'_, Estado>, id: u32) -> Result<Vec<SignatureReport>, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.signatures(id)).await
}

#[tauri::command]
fn ia_tem_chave(provedor: ia::Provedor) -> bool {
    ia::tem_chave(provedor)
}

#[tauri::command]
fn ia_salvar_chave(provedor: ia::Provedor, chave: String) -> Result<(), ia::Erro> {
    ia::salvar_chave(provedor, &chave)
}

#[tauri::command]
fn ia_configurar_local(config: ia::ConfigLocal) -> Result<(), ia::Erro> {
    ia::configurar_local(config)
}

async fn ollama_em_segundo_plano<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, ia::Erro> + Send + 'static,
) -> Result<T, ia::Erro> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| ia::erro("iaErro", e))?
}

/// Instalado? Aberto? O modelo configurado já foi baixado?
#[tauri::command]
async fn ia_local_situacao(endereco: String, modelo: String) -> Result<ollama::Situacao, ia::Erro> {
    ollama_em_segundo_plano(move || Ok(ollama::situacao(&endereco, &modelo))).await
}

/// Modelo adequado à memória deste computador.
#[tauri::command]
async fn ia_local_recomendar() -> Result<ollama::Recomendacao, ia::Erro> {
    ollama_em_segundo_plano(|| Ok(ollama::recomendar())).await
}

/// Instalado como pacote MSIX (Microsoft Store): a Store cuida das atualizações.
#[tauri::command]
fn pacote_da_loja() -> bool {
    tem_identidade_de_pacote() || std::env::current_exe().is_ok_and(|e| na_pasta_de_pacotes(&e))
}

/// Vale também para o pacote registrado de uma pasta, em teste.
#[cfg(windows)]
fn tem_identidade_de_pacote() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentPackageFullName(tamanho: *mut u32, nome: *mut u16) -> i32;
    }
    const APPMODEL_ERROR_NO_PACKAGE: i32 = 15700;
    let mut tamanho = 0;
    // SAFETY: com tamanho zero e nome nulo, a função só informa o tamanho necessário.
    unsafe { GetCurrentPackageFullName(&mut tamanho, std::ptr::null_mut()) != APPMODEL_ERROR_NO_PACKAGE }
}

#[cfg(not(windows))]
fn tem_identidade_de_pacote() -> bool {
    false
}

fn na_pasta_de_pacotes(executavel: &std::path::Path) -> bool {
    cfg!(windows) && executavel.components().any(|c| c.as_os_str().eq_ignore_ascii_case("WindowsApps"))
}

#[tauri::command]
fn ocr_instalar() -> Result<(), erro::Erro> {
    instalar_ocr::instalar()
}

#[tauri::command]
async fn ia_local_instalar(canal: Channel<ollama::Progresso>) -> Result<(), ia::Erro> {
    ollama_em_segundo_plano(move || ollama::instalar(&mut |p| drop(canal.send(p)))).await
}

#[tauri::command]
async fn ia_local_abrir() -> Result<(), ia::Erro> {
    ollama_em_segundo_plano(ollama::abrir).await
}

#[tauri::command]
async fn ia_local_baixar(endereco: String, modelo: String, canal: Channel<ollama::Progresso>) -> Result<(), ia::Erro> {
    ollama_em_segundo_plano(move || ollama::baixar_modelo(&endereco, &modelo, &mut |p| drop(canal.send(p)))).await
}

#[tauri::command]
fn ia_local_cancelar() {
    ollama::CANCELAR.store(true, std::sync::atomic::Ordering::Relaxed);
}

#[tauri::command]
fn ia_cancelar() {
    ia::CANCELAR.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Texto de cada página: serve à IA (para estimar o envio) e à leitura em voz alta.
#[tauri::command]
async fn texto_documento(estado: State<'_, Estado>, id: u32) -> Result<Vec<String>, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.document_text(id)).await
}

#[tauri::command]
async fn ia_perguntar(
    estado: State<'_, Estado>,
    provedor: ia::Provedor,
    idioma: String,
    id: u32,
    mensagens: Vec<ia::Mensagem>,
    canal: Channel<String>,
) -> Result<(), ia::Erro> {
    let motor = estado.motor()?;
    tauri::async_runtime::spawn_blocking(move || {
        let paginas = motor.document_text(id)?;
        ia::perguntar(provedor, &idioma, paginas, mensagens, &mut |t| {
            let _ = canal.send(t.to_string());
        })
    })
    .await
    .map_err(|e| ia::Erro { code: "iaErro", detail: e.to_string() })?
}

#[tauri::command]
async fn ia_sensiveis(
    estado: State<'_, Estado>,
    provedor: ia::Provedor,
    id: u32,
) -> Result<Vec<Sensitive>, ia::Erro> {
    let motor = estado.motor()?;
    tauri::async_runtime::spawn_blocking(move || {
        let achados = ia::nomes_e_enderecos(provedor, &motor.document_text(id)?)?;
        Ok(motor.locate_texts(id, achados)?)
    })
    .await
    .map_err(|e| ia::Erro { code: "iaErro", detail: e.to_string() })?
}

#[tauri::command]
async fn dados_sensiveis(estado: State<'_, Estado>, id: u32) -> Result<Vec<Sensitive>, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.sensitive_data(id)).await
}

#[tauri::command]
async fn acessibilidade(estado: State<'_, Estado>, id: u32) -> Result<Vec<Issue>, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.accessibility_check(id)).await
}

#[tauri::command]
async fn marcacao(estado: State<'_, Estado>, id: u32) -> Result<Vec<Tag>, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.tags(id)).await
}

#[tauri::command]
async fn padroes(estado: State<'_, Estado>, id: u32, padrao: Standard) -> Result<Vec<Problem>, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.standards_check(id, padrao)).await
}

/// Programa Piper e voz em português (scripts/obter-voz), se presentes.
fn voz_neural(app: &AppHandle) -> Option<(PathBuf, PathBuf)> {
    let instalada = app.path().resource_dir().ok().map(|r| r.join("voz"));
    let programa = if cfg!(windows) { "piper.exe" } else { "piper" };
    instalada
        .into_iter()
        .chain([PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("voz")])
        .map(|pasta| (pasta.join(programa), pasta.join("pt_BR-faber-medium.onnx")))
        .find(|(programa, voz)| programa.is_file() && voz.is_file())
}

#[tauri::command]
fn tem_voz_neural(app: AppHandle) -> bool {
    voz_neural(&app).is_some()
}

/// Sintetiza a frase com o Piper e devolve o áudio WAV. O texto vai pela
/// entrada padrão; nada sai do computador.
#[tauri::command]
async fn sintetizar(app: AppHandle, texto: String, velocidade: f32) -> Result<tauri::ipc::Response, PdfError> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let (programa, voz) = voz_neural(&app).ok_or_else(|| PdfError::Other("voz não instalada".into()))?;
    let audio = em_segundo_plano(move || {
        let falha = |e: std::io::Error| PdfError::Other(format!("voz: {e}"));
        // Em arquivo: no Windows o Piper corrompe o áudio enviado à saída padrão.
        static VEZ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let vez = VEZ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let arquivo = std::env::temp_dir().join(format!("mlp-voz-{}-{vez}.wav", std::process::id()));
        let mut comando = Command::new(programa);
        comando
            .arg("--model")
            .arg(voz)
            .arg("--output_file")
            .arg(&arquivo)
            .args(["--quiet", "--length_scale"])
            .arg((1.0 / velocidade.clamp(0.5, 3.0)).to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            comando.creation_flags(0x0800_0000); // sem janela
        }
        let mut processo = comando.spawn().map_err(falha)?;
        // Uma linha só: cada linha viraria um áudio separado.
        let linha = texto.replace(['\r', '\n'], " ");
        if let Some(mut entrada) = processo.stdin.take() {
            entrada.write_all(linha.as_bytes()).map_err(falha)?;
        }
        let situacao = processo.wait().map_err(falha)?;
        let audio = std::fs::read(&arquivo);
        let _ = std::fs::remove_file(&arquivo);
        match audio {
            Ok(audio) if situacao.success() && audio.starts_with(b"RIFF") => Ok(audio),
            _ => Err(PdfError::Other("voz: o Piper não gerou áudio".into())),
        }
    })
    .await?;
    Ok(tauri::ipc::Response::new(audio))
}

#[tauri::command]
async fn comparar(estado: State<'_, Estado>, original: u32, novo: u32) -> Result<Comparison, PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.compare(original, novo)).await
}

#[tauri::command]
async fn relatorio_comparacao(estado: State<'_, Estado>, original: u32, novo: u32, destino: String) -> Result<(), PdfError> {
    let motor = estado.motor()?;
    em_segundo_plano(move || motor.comparison_report(original, novo, &PathBuf::from(destino))).await
}

fn modelos<'a>(estado: &'a State<'_, Estado>) -> Result<std::sync::MutexGuard<'a, Modelos>, PdfError> {
    estado.assinaturas.as_ref().and_then(|m| m.lock().ok()).ok_or(PdfError::Vault)
}

#[tauri::command]
fn listar_assinaturas(estado: State<'_, Estado>) -> Result<Vec<Modelo>, PdfError> {
    modelos(&estado)?.listar()
}

#[tauri::command]
fn salvar_assinatura(estado: State<'_, Estado>, nome: String, assinatura: Signature) -> Result<(), PdfError> {
    modelos(&estado)?.salvar(&nome, assinatura)
}

#[tauri::command]
fn remover_assinatura(estado: State<'_, Estado>, id: i64) -> Result<(), PdfError> {
    modelos(&estado)?.remover(id)
}

#[tauri::command]
fn listar_recentes(estado: State<'_, Estado>) -> Vec<Recente> {
    estado.recentes.lock().unwrap().listar()
}

#[tauri::command]
fn remover_recente(estado: State<'_, Estado>, caminho: String) {
    estado.recentes.lock().unwrap().remover(&caminho);
}

#[tauri::command]
fn guardar_pagina(estado: State<'_, Estado>, caminho: String, pagina: u32) {
    estado.recentes.lock().unwrap().guardar_pagina(&caminho, pagina);
}

/// Pastas onde procurar a biblioteca PDFium, em ordem de preferência.
fn pastas_pdfium(app: &AppHandle) -> Vec<PathBuf> {
    let mut pastas = Vec::new();
    if let Ok(r) = app.path().resource_dir() {
        pastas.push(r.join("pdfium"));
    }
    if let Some(exe) = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)) {
        pastas.push(exe.join("pdfium"));
        pastas.push(exe);
    }
    // Durante o desenvolvimento: a pasta baixada por scripts/obter-pdfium.
    pastas.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("pdfium"));
    pastas
}

/// Pastas das fontes que acompanham o aplicativo (instalado ou em desenvolvimento).
fn pastas_fontes(app: &AppHandle) -> Vec<PathBuf> {
    let instaladas = app.path().resource_dir().ok().map(|r| r.join("fontes"));
    let desenvolvimento = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fontes");
    // A primeira que existir: carregar as duas duplicaria as fontes.
    instaladas.into_iter().chain([desenvolvimento]).find(|p| p.is_dir()).into_iter().collect()
}

/// Pastas do modelo de layout e do ONNX Runtime (scripts/obter-modelos).
fn pastas_modelos(app: &AppHandle) -> Vec<PathBuf> {
    let instalados = app.path().resource_dir().ok().map(|r| r.join("modelos"));
    instalados.into_iter().chain([PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("modelos")]).collect()
}

/// Pastas do Tesseract, do Ghostscript e do qpdf que vêm com o aplicativo
/// (scripts/obter-tesseract, obter-ghostscript e obter-qpdf). No Linux vêm do sistema.
fn pastas_programas(app: &AppHandle) -> Vec<PathBuf> {
    let base: Vec<PathBuf> = app
        .path()
        .resource_dir()
        .ok()
        .into_iter()
        .chain([PathBuf::from(env!("CARGO_MANIFEST_DIR"))])
        .collect();
    ["tesseract", "ghostscript", "qpdf"]
        .iter()
        .flat_map(|nome| base.iter().map(move |b| b.join(nome)))
        .filter(|p| p.is_dir())
        .collect()
}

/// Imagem de página: `pdfpage://localhost/<documento>/<pagina>/<largura>`.
fn renderizar_pagina(app: &AppHandle, caminho: &str) -> Response<Vec<u8>> {
    let erro = |status: StatusCode| Response::builder().status(status).body(Vec::new()).unwrap();
    let partes: Vec<u32> = caminho.trim_matches('/').split('/').filter_map(|p| p.parse().ok()).collect();
    let [id, pagina, largura] = partes[..] else {
        return erro(StatusCode::BAD_REQUEST);
    };
    let Ok(motor) = app.state::<Estado>().motor() else {
        return erro(StatusCode::SERVICE_UNAVAILABLE);
    };
    match motor.render_png(id, pagina, largura) {
        Ok(png) => Response::builder()
            .header(header::CONTENT_TYPE, "image/png")
            .header(header::CACHE_CONTROL, "max-age=600")
            .body(png)
            .unwrap(),
        Err(PdfError::UnknownDocument | PdfError::PageOutOfRange) => erro(StatusCode::NOT_FOUND),
        Err(_) => erro(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Processo de trabalho do motor de PDF (veja pdf_core::remote).
    if std::env::args().nth(1).as_deref() == Some(pdf_core::remote::WORKER_ARG) {
        pdf_core::remote::serve();
        return;
    }
    tauri::Builder::default()
        // Uma instância só: abrir outro arquivo com o aplicativo aberto (pelo
        // explorador de arquivos) leva o arquivo à janela que já existe.
        .plugin(tauri_plugin_single_instance::init(|app, argumentos, pasta| {
            let arquivos = arquivos_dos_argumentos(argumentos.into_iter().skip(1), std::path::Path::new(&pasta));
            if let Some(janela) = app.get_webview_window("main") {
                let _ = janela.unminimize();
                let _ = janela.set_focus();
            }
            if !arquivos.is_empty() {
                let _ = app.emit("abrir-arquivos", arquivos);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .register_asynchronous_uri_scheme_protocol("pdfpage", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let caminho = request.uri().path().to_string();
            std::thread::spawn(move || responder.respond(renderizar_pagina(&app, &caminho)));
        })
        .setup(|app| {
            let handle = app.handle();
            pdf_core::import::set_bundled_dirs(pastas_programas(handle));
            // Cada documento abre num processo próprio (o mesmo executável com
            // --motor-pdf): um PDF que derrube o PDFium não fecha o aplicativo.
            let executavel = std::env::current_exe().unwrap_or_default();
            let motor = RemoteEngine::start(
                executavel,
                vec![pdf_core::remote::WORKER_ARG.into()],
                pastas_pdfium(handle),
                pastas_fontes(handle),
                pastas_programas(handle),
            )
            .map(Arc::new)
            .map_err(|e| e.to_string());
            if let Ok(m) = &motor {
                let app = handle.clone();
                m.on_lost(move |id| {
                    let _ = app.emit("documento-perdido", id);
                });
            }
            // MEU_LEITOR_PDF_TESTE: testes e capturas do manual não tocam no
            // histórico real de arquivos recentes.
            let teste = std::env::var_os("MEU_LEITOR_PDF_TESTE").is_some();
            let recentes = app
                .path()
                .app_data_dir()
                .ok()
                .filter(|_| !teste)
                .and_then(|dir| {
                    std::fs::create_dir_all(&dir).ok()?;
                    Recentes::abrir(&dir.join("recentes.sqlite")).ok()
                })
                .unwrap_or_else(Recentes::em_memoria);
            // Arquivos da linha de comando ou, nos testes de ponta a ponta,
            // MEU_LEITOR_PDF_ARQUIVO.
            let pasta = std::env::current_dir().unwrap_or_default();
            let arquivos_iniciais =
                arquivos_dos_argumentos(std::env::args().skip(1).chain(std::env::var("MEU_LEITOR_PDF_ARQUIVO")), &pasta);
            let assinaturas = app
                .path()
                .app_data_dir()
                .ok()
                .and_then(|dir| Modelos::abrir(&dir.join("assinaturas.sqlite")).ok())
                .map(Mutex::new);
            let pasta_dados = app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("meu-leitor-pdf"));
            let historico = if teste {
                versoes::Versoes::em_memoria(std::env::temp_dir().join(format!("meu-leitor-pdf-teste-{}", std::process::id())))
            } else {
                versoes::Versoes::abrir(pasta_dados.join("versoes"))
                    .unwrap_or_else(|_| versoes::Versoes::em_memoria(std::env::temp_dir().join("meu-leitor-pdf-versoes")))
            };
            let indice = if teste {
                relatorios::Indice::em_memoria()
            } else {
                std::fs::create_dir_all(&pasta_dados).ok();
                relatorios::Indice::abrir(&relatorios::arquivo_indice(&pasta_dados)).unwrap_or_else(|_| relatorios::Indice::em_memoria())
            };
            let banco_traducao = if teste {
                traducao::Banco::em_memoria()
            } else {
                traducao::Banco::abrir(&pasta_dados.join("traducao.sqlite")).unwrap_or_else(|_| traducao::Banco::em_memoria())
            };
            let vinculos = if teste {
                nuvem::Vinculos::em_memoria()
            } else {
                nuvem::Vinculos::abrir(&pasta_dados.join("nuvem.sqlite")).unwrap_or_else(|_| nuvem::Vinculos::em_memoria())
            };
            app.manage(Estado {
                vinculos: Arc::new(Mutex::new(vinculos)),
                pasta_nuvem: pasta_dados.join("nuvem"),
                traducao: Arc::new(Mutex::new(banco_traducao)),
                versoes: Arc::new(Mutex::new(historico)),
                relatorios: Arc::new(Mutex::new(indice)),
                motor,
                assinaturas,
                recentes: Mutex::new(recentes),
                arquivos_iniciais: Mutex::new(arquivos_iniciais),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            estado_inicial,
            abrir_documento,
            fechar_documento,
            texto_pagina,
            links_pagina,
            anotacoes,
            pesquisar,
            salvar_anexo,
            editar,
            historico,
            salvar,
            proteger,
            remover_protecao,
            extrair,
            dividir,
            juntar,
            paginas_do_arquivo,
            imprimir,
            listar_impressoras,
            objetos_pagina,
            campos,
            exportar_dados,
            exportar,
            reconhecer,
            salvar_pdfa,
            validar_padrao,
            criar_pdf,
            pdf_da_web,
            verificar_seguranca,
            ia_tem_chave,
            ia_salvar_chave,
            ia_cancelar,
            ia_configurar_local,
            ia_local_situacao,
            ia_local_recomendar,
            ia_local_instalar,
            ocr_instalar,
            pacote_da_loja,
            ia_local_abrir,
            ia_local_baixar,
            ia_local_cancelar,
            ia_perguntar,
            ia_sensiveis,
            texto_documento,
            dados_sensiveis,
            acessibilidade,
            marcacao,
            padroes,
            certificados,
            certificados_token,
            tem_voz_neural,
            sintetizar,
            assinar,
            validar_assinaturas,
            comparar,
            relatorio_comparacao,
            listar_assinaturas,
            salvar_assinatura,
            remover_assinatura,
            listar_recentes,
            remover_recente,
            guardar_pagina,
            versoes_listar,
            rel_colecoes,
            trad_segmentar,
            nuvem_contas,
            nuvem_conectar,
            nuvem_desconectar,
            nuvem_listar,
            nuvem_cancelar,
            nuvem_abrir,
            nuvem_vinculo,
            nuvem_desvincular,
            nuvem_enviar,
            nuvem_baixar_remota,
            trad_glossario,
            trad_salvar_termo,
            trad_excluir_termo,
            trad_traduzir,
            trad_aprovar,
            trad_gerar,
            rel_criar,
            rel_excluir,
            rel_adicionar,
            rel_remover,
            rel_indexar,
            rel_preparar,
            rel_gerar,
            rel_exportar,
            versoes_criar,
            versoes_restaurar,
            versoes_excluir,
            versoes_exportar,
            versoes_copia,
            versoes_politica,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o aplicativo");
}

#[cfg(test)]
mod testes_argumentos {
    use super::arquivos_dos_argumentos;

    #[test]
    fn pega_so_arquivos_existentes() {
        let pasta = std::env::temp_dir().join(format!("mlp-args-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join("a.pdf"), b"%PDF").unwrap();
        std::fs::write(pasta.join("b.pdf"), b"%PDF").unwrap();
        let args = ["--flag", "a.pdf", "nao-existe.pdf", "data:,", "b.pdf", "a.pdf"].map(String::from);
        let lista = arquivos_dos_argumentos(args, &pasta);
        assert_eq!(lista.len(), 2);
        assert!(lista[0].ends_with("a.pdf") && lista[1].ends_with("b.pdf"));
        let _ = std::fs::remove_dir_all(&pasta);
    }
}

#[cfg(all(test, windows))]
mod testes_loja {
    #[test]
    fn reconhece_a_pasta_dos_pacotes_da_loja() {
        let loja = std::path::Path::new(r"C:\Program Files\WindowsApps\App_1.0.1.0_x64__abc\meu-leitor-pdf.exe");
        let comum = std::path::Path::new(r"C:\Program Files\Meu Leitor\meu-leitor-pdf.exe");
        assert!(super::na_pasta_de_pacotes(loja));
        assert!(!super::na_pasta_de_pacotes(comum));
    }
}
