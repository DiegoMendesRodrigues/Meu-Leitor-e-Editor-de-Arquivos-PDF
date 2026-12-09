// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

use image::{DynamicImage, ImageEncoder, RgbImage, imageops};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use pdfium_render::prelude::*;

use crate::edit::{self, Operation, PageSource, Protection};
use crate::error::PdfError;
use crate::fdf;
use crate::fonts::Fonts;
use crate::pdfa;
use crate::print::{parse_ranges, place};
use crate::search::{CharBox, PageIndex, normalize_query};
use crate::content::{self, PageObject};
use crate::forms::{self, FieldInfo};
use crate::layout::PageData;
use crate::security::{Finding, Flattened};
use crate::sign::{self, SignRequest, SignatureReport};
use crate::types::*;

pub type DocId = u32;

/// Limites de segurança contra arquivos malformados ou maliciosos.
const MAX_OUTLINE_ITEMS: usize = 20_000;
const MAX_OUTLINE_DEPTH: usize = 64;
const MAX_RENDER_WIDTH: i32 = 10_000;
const MAX_SEARCH_HITS: usize = 5_000;
const MAX_UNDO: usize = 30;
const MAX_UNDO_BYTES: usize = 512 * 1024 * 1024;

type Job = Box<dyn FnOnce(&mut State) + Send>;

struct OpenDoc {
    doc: PdfDocument<'static>,
    /// Tamanhos sem rotação, usados para converter coordenadas.
    sizes: Vec<PageSize>,
    index: HashMap<u32, Arc<PageIndex>>,
    /// Canto inferior esquerdo da área visível de cada página.
    origins: Vec<(f32, f32)>,
    info: DocumentInfo,
    session: Session,
}

/// Estado de edição. Os bytes só existem depois da primeira alteração.
#[derive(Default)]
struct Session {
    current: Option<Arc<Vec<u8>>>,
    undo: Vec<Arc<Vec<u8>>>,
    redo: Vec<Arc<Vec<u8>>>,
    revision: u32,
    /// Revisão gravada em disco (identificada pelos bytes).
    saved: Option<Arc<Vec<u8>>>,
    /// Proteção a aplicar ao salvar.
    protection: Option<Protection>,
    /// A proteção original foi retirada ou há uma nova a gravar.
    protection_changed: bool,
    /// O arquivo original proíbe a impressão.
    print_forbidden: bool,
}

impl Session {
    fn modified(&self) -> bool {
        let content = match (&self.current, &self.saved) {
            (Some(c), Some(s)) => !Arc::ptr_eq(c, s),
            _ => false,
        };
        content || self.protection_changed
    }
}

struct State {
    pdfium: &'static Pdfium,
    /// Fontes para texto novo.
    fonts: Fonts,
    docs: HashMap<DocId, OpenDoc>,
}

impl State {
    fn insert(&mut self, id: DocId, doc: PdfDocument<'static>, info: DocumentInfo, session: Session) -> DocumentInfo {
        let origins = doc
            .pages()
            .iter()
            .map(|p| {
                p.boundaries()
                    .bounding()
                    .map(|b| (b.bounds.left().value, b.bounds.bottom().value))
                    .unwrap_or((0.0, 0.0))
            })
            .collect();
        let od = OpenDoc {
            doc,
            sizes: info.pages.clone(),
            index: HashMap::new(),
            origins,
            info: info.clone(),
            session,
        };
        self.docs.insert(id, od);
        info
    }

    /// Registra um documento recém-aberto. `repaired` traz o conteúdo
    /// reparado pelo qpdf, que vira uma alteração a salvar.
    #[allow(clippy::too_many_arguments)]
    fn insert_opened(
        &mut self,
        id: DocId,
        doc: PdfDocument<'static>,
        path: &Path,
        pdfa: Option<String>,
        file_size: u64,
        bytes: impl FnOnce() -> Option<Vec<u8>>,
        password: Option<&str>,
        repaired: Option<Arc<Vec<u8>>>,
    ) -> Result<DocumentInfo, PdfError> {
        let mut info = describe(id, path, &doc, pdfa, file_size)?;
        // Revisões que a biblioteca não reconhece (AES-256) vêm como erro.
        info.protected = !matches!(
            doc.permissions().security_handler_revision(),
            Ok(PdfSecurityHandlerRevision::Unprotected)
        );
        let print_allowed = !info.protected
            || bytes()
                .and_then(|bytes| permission_bits(self.pdfium, &bytes, password))
                .is_none_or(|bits| bits & PERMISSION_PRINT != 0);
        let mut session = Session { print_forbidden: !print_allowed, ..Session::default() };
        if let Some(reparado) = repaired {
            info.repaired = true;
            info.modified = true;
            session.current = Some(reparado);
            // Nada gravado ainda corresponde ao conteúdo reparado.
            session.saved = Some(Arc::new(Vec::new()));
        }
        Ok(self.insert(id, doc, info, session))
    }

    /// Troca o conteúdo exibido pelos bytes atuais da sessão.
    fn reload(&mut self, id: DocId, mut session: Session) -> Result<DocumentInfo, PdfError> {
        let bytes = session.current.clone().ok_or(PdfError::UnknownDocument)?;
        let old = self.docs.get(&id).ok_or(PdfError::UnknownDocument)?.info.clone();
        let doc = self
            .pdfium
            .load_pdf_from_byte_vec(bytes.to_vec(), None)
            .map_err(|e| PdfError::Open(format!("{e:?}")))?;
        let mut info = describe(id, Path::new(&old.path), &doc, old.pdfa, bytes.len() as u64)?;
        session.revision += 1;
        info.ignored_data = old.ignored_data;
        info.protected = old.protected;
        info.revision = session.revision;
        info.modified = session.modified();
        info.can_undo = !session.undo.is_empty();
        info.can_redo = !session.redo.is_empty();
        Ok(self.insert(id, doc, info, session))
    }
}

/// Dono exclusivo do PDFium. Cada chamada vira uma tarefa executada, em ordem,
/// na thread do motor; o resultado volta por canal.
pub struct PdfEngine {
    tx: mpsc::Sender<Job>,
    next_id: AtomicU32,
}

impl PdfEngine {
    /// Carrega o PDFium da primeira pasta de `library_dirs` que o contiver;
    /// se nenhuma tiver, tenta a biblioteca do sistema. `font_dirs` são as
    /// pastas das fontes que acompanham o aplicativo.
    pub fn start(library_dirs: Vec<PathBuf>, font_dirs: Vec<PathBuf>) -> Result<Self, PdfError> {
        let (tx, rx) = mpsc::channel::<Job>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), PdfError>>();
        thread::Builder::new()
            .name("pdfium".into())
            .spawn(move || {
                let pdfium = match bind(&library_dirs, font_dirs.clone()) {
                    Ok(p) => {
                        let _ = ready_tx.send(Ok(()));
                        p
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                let mut state = State { pdfium, fonts: Fonts::new(font_dirs), docs: HashMap::new() };
                while let Ok(job) = rx.recv() {
                    job(&mut state);
                }
            })
            .map_err(|e| PdfError::Library(e.to_string()))?;
        ready_rx
            .recv()
            .map_err(|_| PdfError::Library("a thread do PDFium terminou".into()))??;
        Ok(Self { tx, next_id: AtomicU32::new(1) })
    }

    /// Executa `f` na thread do motor e espera o resultado (bloqueante).
    fn call<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut State) -> Result<T, PdfError> + Send + 'static,
    ) -> Result<T, PdfError> {
        let (tx, rx) = mpsc::channel();
        self.tx
            .send(Box::new(move |st| {
                let _ = tx.send(f(st));
            }))
            .map_err(|_| PdfError::Other("motor de PDF indisponível".into()))?;
        rx.recv().map_err(|_| PdfError::Other("motor de PDF indisponível".into()))?
    }

    pub fn open(&self, path: PathBuf, password: Option<String>) -> Result<DocumentInfo, PdfError> {
        if !path.is_file() {
            return Err(PdfError::FileNotFound);
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let pdfa = pdfa::declared_pdfa(&path);
        let file_size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let tentativa = {
            let (path, password, pdfa) = (path.clone(), password.clone(), pdfa.clone());
            self.call(move |st| {
                let doc = st.pdfium.load_pdf_from_file(&path, password.as_deref()).map_err(|e| open_error(e, &password))?;
                let bytes = || std::fs::read(&path).ok();
                st.insert_opened(id, doc, &path, pdfa, file_size, bytes, password.as_deref(), None)
            })
        };
        // Arquivo danificado: o qpdf, se houver, tenta reparar. O documento
        // abre com o conteúdo reparado, como uma alteração ainda não salva.
        let Err(PdfError::Open(erro)) = tentativa else { return tentativa };
        let Some(reparado) = repair(&path, password.as_deref()) else { return Err(PdfError::Open(erro)) };
        let reparado = Arc::new(reparado);
        self.call(move |st| {
            let doc = st
                .pdfium
                .load_pdf_from_byte_vec(reparado.to_vec(), password.as_deref())
                .map_err(|e| open_error(e, &password))?;
            let bytes = || Some(reparado.to_vec());
            st.insert_opened(id, doc, &path, pdfa, file_size, bytes, password.as_deref(), Some(reparado.clone()))
        })
    }

    /// Abre um FDF/XFDF: carrega o PDF indicado (ou `pdf`, escolhido pelo
    /// usuário) e aplica os dados em memória.
    pub fn open_data(&self, data_file: PathBuf, pdf: Option<PathBuf>) -> Result<DocumentInfo, PdfError> {
        let data = fdf::read(&data_file)?;
        let pdf = pdf
            .or_else(|| fdf::referenced_pdf(&data_file, data.pdf.as_deref()?))
            .filter(|p| p.is_file())
            .ok_or(PdfError::ReferenceNotFound)?;
        let mut source = lopdf::Document::load(&pdf).map_err(|e| PdfError::Open(e.to_string()))?;
        if source.is_encrypted() || source.was_encrypted() {
            return Err(PdfError::ProtectedReference);
        }
        let ignored = fdf::apply(&mut source, &data)?;
        let mut bytes = Vec::new();
        source.save_to(&mut bytes).map_err(|e| PdfError::Open(e.to_string()))?;

        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let file_size = bytes.len() as u64;
        self.call(move |st| {
            let doc = st
                .pdfium
                .load_pdf_from_byte_vec(bytes, None)
                .map_err(|e| PdfError::Open(format!("{e:?}")))?;
            let mut info = describe(id, &data_file, &doc, None, file_size)?;
            info.ignored_data = Some(ignored);
            Ok(st.insert(id, doc, info, Session::default()))
        })
    }

    /// Bytes atuais do documento, lendo o arquivo na primeira alteração.
    fn snapshot(&self, id: DocId) -> Result<(Arc<Vec<u8>>, u32), PdfError> {
        self.call(move |st| {
            let od = st.docs.get_mut(&id).ok_or(PdfError::UnknownDocument)?;
            if od.info.protected {
                return Err(PdfError::ProtectedDocument);
            }
            if od.session.current.is_none() {
                let bytes = if od.info.ignored_data.is_some() {
                    // Dados FDF/XFDF aplicados só existem em memória.
                    od.doc.save_to_bytes()?
                } else {
                    std::fs::read(&od.info.path).map_err(|_| PdfError::FileNotFound)?
                };
                let bytes = Arc::new(bytes);
                od.session.current = Some(bytes.clone());
                od.session.saved = Some(bytes);
            }
            Ok((od.session.current.clone().ok_or(PdfError::UnknownDocument)?, od.session.revision))
        })
    }

    /// Grava uma cópia do conteúdo atual (com as alterações não salvas), sem
    /// mudar o documento aberto.
    /// Grava em `destination` uma cópia com os blocos traduzidos; o documento
    /// aberto não muda. Devolve as páginas em que algum bloco não coube.
    pub fn translate(
        &self,
        id: DocId,
        blocks: Vec<content::TranslatedBlock>,
        destination: PathBuf,
    ) -> Result<Vec<u32>, PdfError> {
        let (bytes, _) = self.snapshot(id)?;
        let (saida, overflow) = self.call(move |st| {
            let mut doc = st.pdfium.load_pdf_from_byte_vec(bytes.to_vec(), None)?;
            let overflow = content::translate(&mut doc, &mut st.fonts, &blocks)?;
            Ok((doc.save_to_bytes()?, overflow))
        })?;
        std::fs::write(destination, saida).map_err(|e| PdfError::Save(e.to_string()))?;
        Ok(overflow)
    }

    pub fn write_copy(&self, id: DocId, destination: PathBuf) -> Result<(), PdfError> {
        let (bytes, _) = self.snapshot(id)?;
        std::fs::write(destination, bytes.as_slice()).map_err(|e| PdfError::Save(e.to_string()))
    }

    /// Aplica uma alteração. O processamento acontece fora da thread do PDFium.
    pub fn edit(&self, id: DocId, operation: Operation) -> Result<DocumentInfo, PdfError> {
        let (bytes, revision) = self.snapshot(id)?;
        let new = match operation {
            Operation::Content { content } => {
                // Recusa o que o lopdf não conseguiria regravar depois.
                edit::load(&bytes)?;
                self.call(move |st| {
                    let mut doc = st.pdfium.load_pdf_from_byte_vec(bytes.to_vec(), None)?;
                    content::apply(st.pdfium, &mut doc, &mut st.fonts, &content)?;
                    Ok(doc.save_to_bytes()?)
                })?
            }
            Operation::Redact { areas, black } => {
                let mut source = edit::load(&bytes)?;
                let flat = self.flatten(id, areas, black)?;
                crate::security::replace_pages(&mut source, &flat)?;
                edit::save(&mut source)?
            }
            other => {
                let mut source = edit::load(&bytes)?;
                edit::apply(&mut source, &other)?;
                edit::save(&mut source)?
            }
        };
        let new = Arc::new(new);
        self.call(move |st| {
            let od = st.docs.get_mut(&id).ok_or(PdfError::UnknownDocument)?;
            if od.session.revision != revision {
                return Err(PdfError::Other("o documento mudou durante a operação".into()));
            }
            let mut session = std::mem::take(&mut od.session);
            if let Some(previous) = session.current.replace(new) {
                session.undo.push(previous);
            }
            session.redo.clear();
            let mut total: usize = session.undo.iter().map(|b| b.len()).sum();
            while session.undo.len() > MAX_UNDO || (total > MAX_UNDO_BYTES && session.undo.len() > 1) {
                total -= session.undo.remove(0).len();
            }
            st.reload(id, session)
        })
    }

    /// Redesenha as páginas com as áreas tarjadas já pintadas de preto.
    fn flatten(&self, id: DocId, areas: Vec<(u32, Rect)>, black_fill: bool) -> Result<Vec<Flattened>, PdfError> {
        if areas.is_empty() || areas.iter().any(|(_, r)| !r.iter().all(|v| v.is_finite()) || r[2] <= 0.0 || r[3] <= 0.0) {
            return Err(PdfError::Other("área de tarja inválida".into()));
        }
        self.call(move |st| {
            let od = st.docs.get_mut(&id).ok_or(PdfError::UnknownDocument)?;
            let mut pages: Vec<u32> = areas.iter().map(|a| a.0).collect();
            pages.sort_unstable();
            pages.dedup();
            pages
                .into_iter()
                .map(|page| {
                    let size = od.sizes.get(page as usize).ok_or(PdfError::PageOutOfRange)?.clone();
                    // Do espaço sem rotação para o da página como aparece.
                    let shown = |[x, y, w, h]: Rect| match size.rotation {
                        90 => [size.height - y - h, x, h, w],
                        180 => [size.width - x - w, size.height - y - h, w, h],
                        270 => [y, size.width - x - w, h, w],
                        _ => [x, y, w, h],
                    };
                    let (width, height) = if size.rotation % 180 == 0 {
                        (size.width, size.height)
                    } else {
                        (size.height, size.width)
                    };
                    let black: Vec<Rect> = areas.iter().filter(|a| a.0 == page).map(|a| a.1).collect();
                    let hidden = |r: &Rect| {
                        black.iter().any(|a| {
                            r[0] < a[0] + a[2] && r[0] + r[2] > a[0] && r[1] < a[1] + a[3] && r[1] + r[3] > a[1]
                        })
                    };

                    // Palavras inteiras fora das áreas continuam pesquisáveis.
                    let mut words = Vec::new();
                    {
                        let p = get_page(&od.doc, page)?;
                        let text = p.text()?;
                        let mut word = String::new();
                        let mut bounds: Option<Rect> = None;
                        let mut covered = false;
                        for c in text.chars().iter().map(Some).chain([None]) {
                            let ch = c.as_ref().and_then(|c| c.unicode_char()).filter(|c| !c.is_whitespace() && !c.is_control());
                            let rect = c.as_ref().and_then(|c| c.loose_bounds().ok()).map(|r| to_rect(&r, &size, od.origins[page as usize]));
                            match (ch, rect) {
                                (Some(ch), Some(r)) => {
                                    word.push(ch);
                                    covered |= hidden(&r);
                                    bounds = Some(bounds.map_or(r, |b| {
                                        let (x, y) = (b[0].min(r[0]), b[1].min(r[1]));
                                        [x, y, (b[0] + b[2]).max(r[0] + r[2]) - x, (b[1] + b[3]).max(r[1] + r[3]) - y]
                                    }));
                                }
                                _ => {
                                    if let Some(b) = bounds.take().filter(|_| !covered) {
                                        words.push((std::mem::take(&mut word), shown(b)));
                                    }
                                    word.clear();
                                    covered = false;
                                }
                            }
                        }
                    }

                    let scale = 200.0 / 72.0;
                    let config = PdfRenderConfig::new()
                        .set_target_width(((width * scale) as i32).clamp(16, MAX_RENDER_WIDTH))
                        .use_print_quality(true)
                        .render_form_data(true)
                        .render_annotations(true);
                    let mut image = get_page(&od.doc, page)?.render_with_config(&config)?.as_image()?.into_rgb8();
                    let scale = image.width() as f32 / width;
                    let boxes: Vec<[u32; 4]> = black
                        .iter()
                        .map(|area| {
                            let [x, y, w, h] = shown(*area);
                            [
                                ((x * scale).floor().max(0.0) as u32).min(image.width()),
                                ((y * scale).floor().max(0.0) as u32).min(image.height()),
                                (((x + w) * scale).ceil().max(0.0) as u32).min(image.width()),
                                (((y + h) * scale).ceil().max(0.0) as u32).min(image.height()),
                            ]
                        })
                        .collect();
                    // As cores são medidas antes de qualquer área ser pintada.
                    let colors: Vec<image::Rgb<u8>> = boxes
                        .iter()
                        .map(|b| if black_fill { image::Rgb([0, 0, 0]) } else { around(&image, *b) })
                        .collect();
                    for ([x0, y0, x1, y1], color) in boxes.into_iter().zip(colors) {
                        for py in y0..y1 {
                            for px in x0..x1 {
                                image.put_pixel(px, py, color);
                            }
                        }
                    }
                    let mut jpeg = Vec::new();
                    image
                        .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, 90))
                        .map_err(|e| PdfError::Other(e.to_string()))?;
                    Ok(Flattened { page, width, height, jpeg, pixels: image.dimensions(), words })
                })
                .collect()
        })
    }

    /// Itens que merecem atenção: scripts, anexos, links, metadados...
    pub fn security_check(&self, id: DocId) -> Result<Vec<Finding>, PdfError> {
        let (bytes, _) = self.snapshot(id)?;
        Ok(crate::security::check(&edit::load(&bytes)?))
    }

    pub fn accessibility_check(&self, id: DocId) -> Result<Vec<crate::access::Issue>, PdfError> {
        let (bytes, _) = self.snapshot(id)?;
        Ok(crate::access::check(&edit::load(&bytes)?))
    }

    pub fn tags(&self, id: DocId) -> Result<Vec<crate::access::Tag>, PdfError> {
        let (bytes, _) = self.snapshot(id)?;
        Ok(crate::access::tags(&edit::load(&bytes)?))
    }

    pub fn standards_check(
        &self,
        id: DocId,
        standard: crate::standards::Standard,
    ) -> Result<Vec<crate::standards::Problem>, PdfError> {
        let (bytes, _) = self.snapshot(id)?;
        Ok(crate::standards::check(&edit::load(&bytes)?, standard))
    }

    /// Texto corrido de cada página, na ordem do arquivo.
    pub fn document_text(&self, id: DocId) -> Result<Vec<String>, PdfError> {
        let pages = self.info(id)?.pages.len() as u32;
        (0..pages)
            .map(|p| Ok(self.page_text(id, p)?.into_iter().map(|s| s.text).collect::<Vec<_>>().join(" ")))
            .collect()
    }

    /// Dados confidenciais achados por padrões (CPF, CNPJ, cartão, e-mail...).
    pub fn sensitive_data(&self, id: DocId) -> Result<Vec<crate::sensitive::Sensitive>, PdfError> {
        let pages = self.info(id)?.pages.len() as u32;
        let mut found = Vec::new();
        for p in 0..pages {
            found.extend(crate::sensitive::scan(p, &self.page_text(id, p)?));
        }
        Ok(found)
    }

    /// Localiza no documento textos apontados de fora, como `(tipo, texto)`.
    pub fn locate_texts(
        &self,
        id: DocId,
        texts: Vec<(String, String)>,
    ) -> Result<Vec<crate::sensitive::Sensitive>, PdfError> {
        let pages = self.info(id)?.pages.len() as u32;
        let mut found = Vec::new();
        for p in 0..pages {
            let spans = self.page_text(id, p)?;
            for (kind, text) in &texts {
                found.extend(crate::sensitive::locate(p, &spans, kind, text));
            }
        }
        Ok(found)
    }

    /// Valida as assinaturas digitais do arquivo como está gravado.
    pub fn signatures(&self, id: DocId) -> Result<Vec<SignatureReport>, PdfError> {
        sign::validate(&self.current_bytes(id)?)
    }

    /// Grava em `destination` uma cópia assinada digitalmente.
    pub fn sign(&self, id: DocId, request: SignRequest, destination: PathBuf) -> Result<(), PdfError> {
        let signed = sign::sign(&self.current_bytes(id)?, &request)?;
        write_atomic(&destination, &signed)
    }

    pub fn info(&self, id: DocId) -> Result<DocumentInfo, PdfError> {
        self.call(move |st| Ok(st.docs.get(&id).ok_or(PdfError::UnknownDocument)?.info.clone()))
    }

    /// Bytes do documento como está agora (com as alterações não salvas).
    pub(crate) fn current_bytes(&self, id: DocId) -> Result<Arc<Vec<u8>>, PdfError> {
        Ok(self.snapshot(id)?.0)
    }

    /// Textos e imagens de uma página, como exibida, para exportação.
    pub(crate) fn page_data(&self, id: DocId, page: u32) -> Result<PageData, PdfError> {
        self.call(move |st| {
            let od = st.docs.get(&id).ok_or(PdfError::UnknownDocument)?;
            content::page_data(&od.doc, &get_page(&od.doc, page)?, &mut st.fonts)
        })
    }

    /// A página desenhada sem os textos indicados.
    pub(crate) fn page_background(
        &self,
        id: DocId,
        page: u32,
        texts: Vec<u32>,
        width_px: u32,
    ) -> Result<image::RgbImage, PdfError> {
        let bytes = self.current_bytes(id)?;
        self.call(move |st| {
            // Cópia à parte: o documento aberto não é alterado.
            let doc = st.pdfium.load_pdf_from_byte_vec(bytes.to_vec(), None)?;
            let mut p = get_page(&doc, page)?;
            content::remove_objects(&mut p, texts)?;
            let config = PdfRenderConfig::new()
                .set_target_width((width_px as i32).clamp(16, MAX_RENDER_WIDTH))
                .render_form_data(true)
                .render_annotations(true);
            Ok(p.render_with_config(&config)?.as_image()?.into_rgb8())
        })
    }

    /// Compõe páginas A4 com o texto de um arquivo.
    pub(crate) fn text_to_pdf(&self, text: String) -> Result<Vec<u8>, PdfError> {
        self.call(move |st| content::text_document(st.pdfium, &mut st.fonts, &text))
    }

    /// Textos e imagens de uma página, para edição.
    pub fn page_objects(&self, id: DocId, page: u32) -> Result<Vec<PageObject>, PdfError> {
        self.call(move |st| {
            let od = st.docs.get(&id).ok_or(PdfError::UnknownDocument)?;
            content::objects(&get_page(&od.doc, page)?)
        })
    }

    /// Campos de formulário. Documentos protegidos não são listados.
    pub fn fields(&self, id: DocId) -> Result<Vec<FieldInfo>, PdfError> {
        let (bytes, _) = self.snapshot(id)?;
        Ok(forms::list(&edit::load(&bytes)?))
    }

    /// Grava os dados do formulário em XFDF.
    pub fn export_form(&self, id: DocId, destination: PathBuf) -> Result<(), PdfError> {
        let (bytes, _) = self.snapshot(id)?;
        let path = self.call(move |st| Ok(st.docs.get(&id).ok_or(PdfError::UnknownDocument)?.info.path.clone()))?;
        let name = Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        write_atomic(&destination, forms::export_xfdf(&edit::load(&bytes)?, &name).as_bytes())
    }

    /// Desfaz (`redo = false`) ou refaz a última alteração.
    pub fn history(&self, id: DocId, redo: bool) -> Result<DocumentInfo, PdfError> {
        self.call(move |st| {
            let od = st.docs.get_mut(&id).ok_or(PdfError::UnknownDocument)?;
            let target = if redo { od.session.redo.pop() } else { od.session.undo.pop() };
            let Some(target) = target else {
                return Ok(od.info.clone());
            };
            let mut session = std::mem::take(&mut od.session);
            if let Some(current) = session.current.replace(target) {
                if redo { session.undo.push(current) } else { session.redo.push(current) }
            }
            st.reload(id, session)
        })
    }

    /// Define a proteção que será gravada ao salvar (`None` grava sem proteção).
    pub fn set_protection(&self, id: DocId, protection: Option<Protection>) -> Result<DocumentInfo, PdfError> {
        let (bytes, _) = self.snapshot(id)?;
        if let Some(p) = &protection {
            // Valida já, para não falhar só na hora de salvar.
            edit::protect(&bytes, p)?;
        }
        self.call(move |st| {
            let od = st.docs.get_mut(&id).ok_or(PdfError::UnknownDocument)?;
            od.session.protection = protection;
            od.session.protection_changed = true;
            od.info.modified = true;
            Ok(od.info.clone())
        })
    }

    /// Libera a edição de um documento protegido. Exige a senha do proprietário.
    pub fn remove_protection(&self, id: DocId, owner_password: String) -> Result<DocumentInfo, PdfError> {
        let path = self.call(move |st| {
            Ok(st.docs.get(&id).ok_or(PdfError::UnknownDocument)?.info.path.clone())
        })?;
        let original = std::fs::read(&path).map_err(|_| PdfError::FileNotFound)?;
        let check = original.clone();
        let password = owner_password.clone();
        self.call(move |st| match permission_bits(st.pdfium, &check, Some(&password)) {
            Some(bits) if bits & PERMISSION_ALL == PERMISSION_ALL => Ok(()),
            _ => Err(PdfError::NotOwner),
        })?;
        let mut plain = lopdf::Document::load_mem_with_options(
            &original,
            lopdf::LoadOptions::with_password(&owner_password),
        )
        .map_err(|e| PdfError::Open(e.to_string()))?;
        if plain.is_encrypted() {
            return Err(PdfError::NotOwner);
        }
        let plain = Arc::new(edit::save(&mut plain)?);
        self.call(move |st| {
            let od = st.docs.get_mut(&id).ok_or(PdfError::UnknownDocument)?;
            od.info.protected = false;
            let session = Session {
                current: Some(plain.clone()),
                saved: Some(plain),
                revision: od.session.revision,
                protection_changed: true,
                ..Session::default()
            };
            st.reload(id, session)
        })
    }

    /// Grava em `destination` (ou no próprio arquivo), de forma atômica.
    pub fn save(&self, id: DocId, destination: Option<PathBuf>) -> Result<DocumentInfo, PdfError> {
        let (bytes, _) = self.snapshot(id)?;
        let (path, protection, from_data) = self.call(move |st| {
            let od = st.docs.get(&id).ok_or(PdfError::UnknownDocument)?;
            Ok((PathBuf::from(&od.info.path), od.session.protection.clone(), od.info.ignored_data.is_some()))
        })?;
        // Um FDF/XFDF nunca é sobrescrito com o PDF.
        if destination.is_none() && from_data {
            return Err(PdfError::NeedsDestination);
        }
        let target = destination.unwrap_or(path);
        let output = match &protection {
            Some(p) => edit::protect(&bytes, p)?,
            None => bytes.to_vec(),
        };
        write_atomic(&target, &output)?;
        self.call(move |st| {
            let od = st.docs.get_mut(&id).ok_or(PdfError::UnknownDocument)?;
            od.session.saved = od.session.current.clone();
            od.session.protection_changed = false;
            od.info.path = target.to_string_lossy().into_owned();
            od.info.file_name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            od.info.ignored_data = None;
            od.info.file_size = output.len() as u64;
            od.info.modified = false;
            Ok(od.info.clone())
        })
    }

    /// Grava um novo PDF só com as páginas indicadas.
    pub fn extract(&self, id: DocId, pages: Vec<u32>, destination: PathBuf) -> Result<(), PdfError> {
        let (bytes, _) = self.snapshot(id)?;
        let mut source = edit::load(&bytes)?;
        let pages = pages.into_iter().map(|page| PageSource::Doc { page, rotate: 0 }).collect();
        edit::apply(&mut source, &Operation::Arrange { pages, files: Vec::new() })?;
        write_atomic(&destination, &edit::save(&mut source)?)
    }

    /// Divide em arquivos de `every` páginas dentro de `folder`. Não sobrescreve.
    pub fn split(&self, id: DocId, every: u32, folder: PathBuf) -> Result<u32, PdfError> {
        let (bytes, _) = self.snapshot(id)?;
        let (stem, total) = self.call(move |st| {
            let od = st.docs.get(&id).ok_or(PdfError::UnknownDocument)?;
            let stem = Path::new(&od.info.file_name).file_stem().map(|s| s.to_string_lossy().into_owned());
            Ok((stem.unwrap_or_else(|| "documento".into()), od.sizes.len() as u32))
        })?;
        let every = every.max(1);
        let parts = total.div_ceil(every);
        let names: Vec<PathBuf> = (0..parts).map(|i| folder.join(format!("{stem} - parte {}.pdf", i + 1))).collect();
        if names.iter().any(|n| n.exists()) {
            return Err(PdfError::AlreadyExists);
        }
        for (i, name) in names.iter().enumerate() {
            let first = i as u32 * every;
            let mut source = edit::load(&bytes)?;
            let pages = (first..total.min(first + every)).map(|page| PageSource::Doc { page, rotate: 0 }).collect();
            edit::apply(&mut source, &Operation::Arrange { pages, files: Vec::new() })?;
            write_atomic(name, &edit::save(&mut source)?)?;
        }
        Ok(parts)
    }

    pub fn close(&self, id: DocId) -> Result<(), PdfError> {
        self.call(move |st| {
            st.docs.remove(&id);
            Ok(())
        })
    }

    /// Renderiza a página com a largura pedida (em pixels) e devolve PNG.
    pub fn render_png(&self, id: DocId, page: u32, width_px: u32) -> Result<Vec<u8>, PdfError> {
        self.call(move |st| {
            let od = st.docs.get(&id).ok_or(PdfError::UnknownDocument)?;
            let p = get_page(&od.doc, page)?;
            let width = (width_px as i32).clamp(16, MAX_RENDER_WIDTH);
            let config = PdfRenderConfig::new()
                .set_target_width(width)
                .render_form_data(true)
                .render_annotations(true);
            let bitmap = p.render_with_config(&config)?;
            let img = bitmap.as_image()?.into_rgb8();
            let mut png = Vec::with_capacity(img.len() / 3);
            PngEncoder::new_with_quality(Cursor::new(&mut png), CompressionType::Fast, FilterType::Sub)
                .write_image(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgb8)
                .map_err(|e| PdfError::Other(e.to_string()))?;
            Ok(png)
        })
    }

    /// Trechos de texto com posição, para a camada de seleção.
    pub fn page_text(&self, id: DocId, page: u32) -> Result<Vec<TextSpan>, PdfError> {
        self.call(move |st| {
            let od = st.docs.get(&id).ok_or(PdfError::UnknownDocument)?;
            let size = od.sizes.get(page as usize).ok_or(PdfError::PageOutOfRange)?.clone();
            let origin = od.origins[page as usize];
            let p = get_page(&od.doc, page)?;
            let text = p.text()?;
            // Caractere a caractere: os retângulos do PDFium podem partir palavras
            // ao meio (e a leitura em voz alta as soletraria).
            let mut builder = Lines::default();
            for c in text.chars().iter() {
                match c.unicode_char() {
                    Some('\r' | '\n') => builder.flush(),
                    Some(ch) if ch.is_whitespace() => builder.space = true,
                    Some(ch) if !ch.is_control() => {
                        if let Ok(bounds) = c.loose_bounds() {
                            builder.push(ch, to_rect(&bounds, &size, origin));
                        }
                    }
                    _ => {}
                }
            }
            builder.flush();
            let spans = builder.spans;
            Ok(spans)
        })
    }

    pub fn page_links(&self, id: DocId, page: u32) -> Result<Vec<PageLink>, PdfError> {
        self.call(move |st| {
            let od = st.docs.get(&id).ok_or(PdfError::UnknownDocument)?;
            let size = od.sizes.get(page as usize).ok_or(PdfError::PageOutOfRange)?.clone();
            let p = get_page(&od.doc, page)?;
            let mut out = Vec::new();
            for link in p.links().iter() {
                let Ok(rect) = link.rect() else { continue };
                let mut target = PageLink { rect: to_rect(&rect, &size, od.origins[page as usize]), page: None, uri: None };
                if let Some(dest) = link.destination() {
                    target.page = dest.page_index().ok().map(|i| i as u32);
                } else if let Some(action) = link.action() {
                    match action {
                        PdfAction::LocalDestination(a) => {
                            target.page = a.destination().ok().and_then(|d| d.page_index().ok()).map(|i| i as u32);
                        }
                        PdfAction::Uri(a) => target.uri = a.uri().ok(),
                        _ => {}
                    }
                }
                if target.page.is_some() || target.uri.is_some() {
                    out.push(target);
                }
            }
            Ok(out)
        })
    }

    /// Comentários e marcações de todas as páginas (sem links e campos).
    pub fn annotations(&self, id: DocId) -> Result<Vec<AnnotationInfo>, PdfError> {
        self.call(move |st| {
            let od = st.docs.get(&id).ok_or(PdfError::UnknownDocument)?;
            let mut out = Vec::new();
            for (index, page) in od.doc.pages().iter().enumerate() {
                let size = &od.sizes[index];
                for (position, annot) in page.annotations().iter().enumerate() {
                    let kind = annot.annotation_type();
                    if matches!(
                        kind,
                        PdfPageAnnotationType::Link
                            | PdfPageAnnotationType::Widget
                            | PdfPageAnnotationType::Popup
                            | PdfPageAnnotationType::XfaWidget
                    ) {
                        continue;
                    }
                    out.push(AnnotationInfo {
                        page: index as u32,
                        index: position as u32,
                        kind: format!("{kind:?}"),
                        contents: annot.contents().filter(|c| !c.trim().is_empty()),
                        author: annot.creator().filter(|c| !c.trim().is_empty()),
                        modified: annot.modification_date(),
                        rect: annot.bounds().ok().map(|r| to_rect(&r, size, od.origins[index])),
                    });
                }
            }
            Ok(out)
        })
    }

    pub fn search(&self, id: DocId, query: String) -> Result<SearchResult, PdfError> {
        self.call(move |st| {
            let od = st.docs.get_mut(&id).ok_or(PdfError::UnknownDocument)?;
            let q = normalize_query(&query);
            let mut hits = Vec::new();
            let mut truncated = false;
            if q.is_empty() {
                return Ok(SearchResult { hits, truncated });
            }
            for page in 0..od.sizes.len() as u32 {
                let idx = page_index(od, page)?;
                let remaining = MAX_SEARCH_HITS - hits.len();
                let found = idx.find(&q, remaining);
                for (s, e) in found {
                    hits.push(SearchHit {
                        page,
                        rects: idx.rects(s, e),
                        before: idx.text(s.saturating_sub(40), s).trim_start().to_string(),
                        matched: idx.text(s, e),
                        after: idx.text(e, e + 40).trim_end().to_string(),
                    });
                }
                if hits.len() >= MAX_SEARCH_HITS {
                    truncated = true;
                    break;
                }
            }
            Ok(SearchResult { hits, truncated })
        })
    }

    /// Páginas a imprimir segundo o texto do intervalo; recusa documentos que
    /// proíbem a impressão.
    pub fn print_pages(&self, id: DocId, ranges: String) -> Result<Vec<u32>, PdfError> {
        self.call(move |st| {
            let od = st.docs.get(&id).ok_or(PdfError::UnknownDocument)?;
            if od.session.print_forbidden {
                return Err(PdfError::PrintForbidden);
            }
            parse_ranges(&ranges, od.sizes.len() as u32)
        })
    }

    /// Monta a imagem de uma folha de `width` x `height` pixels com até
    /// `per_sheet` páginas.
    pub fn render_sheet(
        &self,
        id: DocId,
        pages: Vec<u32>,
        per_sheet: u32,
        (width, height): (u32, u32),
        annotations: bool,
    ) -> Result<RgbImage, PdfError> {
        self.call(move |st| {
            let od = st.docs.get(&id).ok_or(PdfError::UnknownDocument)?;
            compose_sheet(od, &pages, per_sheet, (width, height), annotations)
        })
    }

    /// PDF só com imagens das folhas prontas, para enviar ao CUPS (Linux).
    pub fn print_pdf(
        &self,
        id: DocId,
        pages: Vec<u32>,
        per_sheet: u32,
        annotations: bool,
    ) -> Result<Vec<u8>, PdfError> {
        self.call(move |st| {
            let od = st.docs.get(&id).ok_or(PdfError::UnknownDocument)?;
            // Folha A4 a 200 dpi.
            let (points_w, points_h) = (PdfPoints::new(595.0), PdfPoints::new(842.0));
            let mut out = st.pdfium.create_new_pdf()?;
            for group in pages.chunks(per_sheet.max(1) as usize) {
                let sheet = compose_sheet(od, group, per_sheet, (1654, 2339), annotations)?;
                let image = PdfPageImageObject::new_with_size(
                    &out,
                    &DynamicImage::ImageRgb8(sheet),
                    points_w,
                    points_h,
                )?;
                let mut page = out
                    .pages_mut()
                    .create_page_at_end(PdfPagePaperSize::Custom(points_w, points_h))?;
                page.objects_mut().add_image_object(image)?;
            }
            Ok(out.save_to_bytes()?)
        })
    }

    pub fn save_attachment(&self, id: DocId, index: u32, dest: PathBuf) -> Result<(), PdfError> {
        self.call(move |st| {
            let od = st.docs.get(&id).ok_or(PdfError::UnknownDocument)?;
            let att = od.doc.attachments().get(index as PdfAttachmentIndex)?;
            let bytes = att.save_to_bytes()?;
            std::fs::write(&dest, bytes).map_err(|e| PdfError::Other(e.to_string()))
        })
    }
}

/// Cor predominante no contorno da área, para o apagamento sumir no fundo.
fn around(image: &RgbImage, [x0, y0, x1, y1]: [u32; 4]) -> image::Rgb<u8> {
    const RING: u32 = 4;
    let mut counts = HashMap::<[u8; 3], (u32, [u8; 3])>::new();
    for y in y0.saturating_sub(RING)..(y1 + RING).min(image.height()) {
        for x in x0.saturating_sub(RING)..(x1 + RING).min(image.width()) {
            if x >= x0 && x < x1 && y >= y0 && y < y1 {
                continue;
            }
            let color = image.get_pixel(x, y).0;
            counts.entry(color.map(|c| c >> 3)).or_insert((0, color)).0 += 1;
        }
    }
    let best = counts.into_values().max_by_key(|(n, color)| (*n, *color));
    image::Rgb(best.map_or([255, 255, 255], |b| b.1))
}

fn compose_sheet(
    od: &OpenDoc,
    pages: &[u32],
    per_sheet: u32,
    (width, height): (u32, u32),
    annotations: bool,
) -> Result<RgbImage, PdfError> {
    let limit = MAX_RENDER_WIDTH as u32;
    if !(100..=limit).contains(&width) || !(100..=limit).contains(&height) {
        return Err(PdfError::Other(format!("folha de tamanho inválido: {width}x{height}")));
    }
    let mut sheet = RgbImage::from_pixel(width, height, image::Rgb([255, 255, 255]));
    for (slot, &page) in pages.iter().take(per_sheet.max(1) as usize).enumerate() {
        let size = od.sizes.get(page as usize).ok_or(PdfError::PageOutOfRange)?;
        let turned = size.rotation == 90 || size.rotation == 270;
        let shown = if turned { (size.height, size.width) } else { (size.width, size.height) };
        let at = place((width, height), per_sheet, slot as u32, shown);
        let (w, h) = if at.rotate { (at.height, at.width) } else { (at.width, at.height) };
        let config = PdfRenderConfig::new()
            .set_target_size(w as i32, h as i32)
            .use_print_quality(true)
            .render_form_data(true)
            .render_annotations(annotations);
        let mut img = get_page(&od.doc, page)?.render_with_config(&config)?.as_image()?.into_rgb8();
        if at.rotate {
            img = imageops::rotate90(&img);
        }
        imageops::replace(&mut sheet, &img, at.x.into(), at.y.into());
    }
    Ok(sheet)
}

/// Grava num arquivo temporário na mesma pasta e depois substitui o destino.
fn write_atomic(target: &Path, bytes: &[u8]) -> Result<(), PdfError> {
    let mut temporary = target.as_os_str().to_owned();
    temporary.push(".tmp-meuleitor");
    let temporary = PathBuf::from(temporary);
    let result = std::fs::write(&temporary, bytes).and_then(|()| std::fs::rename(&temporary, target));
    result.map_err(|e| {
        let _ = std::fs::remove_file(&temporary);
        PdfError::Save(e.to_string())
    })
}

/// Junta caracteres em trechos de uma linha.
#[derive(Default)]
struct Lines {
    spans: Vec<TextSpan>,
    text: String,
    /// Área do trecho em formação e do último caractere.
    area: Option<(Rect, Rect)>,
    space: bool,
}

impl Lines {
    fn push(&mut self, c: char, r: Rect) {
        if let Some((a, last)) = self.area {
            let height = last[3].max(r[3]);
            let gap = (r[0] - last[0] - last[2]).max(last[0] - r[0] - r[2]);
            let drop = (r[1] + r[3] / 2.0 - last[1] - last[3] / 2.0).abs();
            // Salto grande é outra linha ou outra coluna.
            if gap > height * 1.5 || drop > height * 0.9 {
                self.flush();
            } else {
                if self.space {
                    self.text.push(' ');
                }
                let x = a[0].min(r[0]);
                let y = a[1].min(r[1]);
                let w = (a[0] + a[2]).max(r[0] + r[2]) - x;
                let h = (a[1] + a[3]).max(r[1] + r[3]) - y;
                self.area = Some(([x, y, w, h], r));
            }
        }
        self.area.get_or_insert((r, r));
        self.text.push(c);
        self.space = false;
    }

    fn flush(&mut self) {
        if let Some((rect, _)) = self.area.take() {
            self.spans.push(TextSpan { text: std::mem::take(&mut self.text), rect });
        }
        self.text.clear();
        self.space = false;
    }
}

fn open_error(e: PdfiumError, password: &Option<String>) -> PdfError {
    match e {
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
            if password.is_some() { PdfError::WrongPassword } else { PdfError::PasswordRequired }
        }
        other => PdfError::Open(format!("{other:?}")),
    }
}

/// Repara um PDF danificado com o qpdf (programa separado), se instalado.
/// O qpdf termina com 0 quando o arquivo estava bom e com 3 quando reparou
/// com avisos; outros códigos são falha.
fn repair(path: &Path, password: Option<&str>) -> Option<Vec<u8>> {
    let qpdf = crate::import::find_program(&["qpdf"], &[])?;
    let work = crate::import::TempDir::new().ok()?;
    let output = work.0.join("reparado.pdf");
    let mut command = std::process::Command::new(qpdf);
    if let Some(p) = password {
        command.arg(format!("--password={p}"));
    }
    command.arg(path).arg(&output);
    let result = crate::import::run(command).ok()?;
    if !matches!(result.status.code(), Some(0 | 3)) {
        return None;
    }
    std::fs::read(&output).ok().filter(|b| b.starts_with(b"%PDF"))
}

/// Junta vários PDFs num arquivo novo.
pub fn merge(files: &[PathBuf], destination: &Path) -> Result<(), PdfError> {
    let (first, rest) = files.split_first().ok_or(PdfError::FileNotFound)?;
    let count = |path: &PathBuf| -> Result<u32, PdfError> {
        let bytes = std::fs::read(path).map_err(|_| PdfError::FileNotFound)?;
        Ok(edit::load(&bytes)?.get_pages().len() as u32)
    };
    let mut pages: Vec<PageSource> = (0..count(first)?).map(|page| PageSource::Doc { page, rotate: 0 }).collect();
    for (file, path) in rest.iter().enumerate() {
        pages.extend((0..count(path)?).map(|page| PageSource::File { file, page, rotate: 0 }));
    }
    let bytes = std::fs::read(first).map_err(|_| PdfError::FileNotFound)?;
    let mut doc = edit::load(&bytes)?;
    edit::apply(&mut doc, &Operation::Arrange { pages, files: rest.to_vec() })?;
    write_atomic(destination, &edit::save(&mut doc)?)
}

/// Bits de permissão do PDF (tabela 22 da especificação); `None` se a senha não
/// abrir o arquivo. Com a senha do proprietário todos vêm ligados. A consulta é
/// direta porque a biblioteca de alto nível não reconhece o AES-256.
#[allow(clippy::unnecessary_cast)]
fn permission_bits(pdfium: &Pdfium, bytes: &[u8], password: Option<&str>) -> Option<u32> {
    let bindings = pdfium.bindings();
    // SAFETY: `bytes` vive até o documento ser fechado, logo abaixo.
    unsafe {
        let handle = bindings.FPDF_LoadMemDocument64(bytes, password);
        if handle.is_null() {
            return None;
        }
        let bits = bindings.FPDF_GetDocPermissions(handle);
        bindings.FPDF_CloseDocument(handle);
        // `c_ulong` tem 32 bits no Windows e 64 no Linux; as permissões cabem em 32.
        Some(bits as u32)
    }
}

const PERMISSION_PRINT: u32 = 1 << 2;
/// Imprimir, modificar, copiar e anotar.
const PERMISSION_ALL: u32 = 0b111100;

fn bind(dirs: &[PathBuf], font_dirs: Vec<PathBuf>) -> Result<&'static Pdfium, PdfError> {
    let ready = |bindings| {
        let mut pdfium = Pdfium::new(bindings);
        pdfium.set_custom_font_provider(Box::new(Fonts::new(font_dirs)));
        &*Box::leak(Box::new(pdfium))
    };
    let mut last_err = String::new();
    for dir in dirs {
        let lib = Pdfium::pdfium_platform_library_name_at_path(dir);
        if !lib.is_file() {
            continue;
        }
        match Pdfium::bind_to_library(&lib) {
            Ok(b) => return Ok(ready(b)),
            Err(e) => last_err = format!("{}: {e:?}", lib.display()),
        }
    }
    match Pdfium::bind_to_system_library() {
        Ok(b) => Ok(ready(b)),
        Err(e) if last_err.is_empty() => Err(PdfError::Library(format!("{e:?}"))),
        Err(_) => Err(PdfError::Library(last_err)),
    }
}

fn get_page<'a>(doc: &'a PdfDocument<'static>, page: u32) -> Result<PdfPage<'a>, PdfError> {
    if page >= doc.pages().len() as u32 {
        return Err(PdfError::PageOutOfRange);
    }
    Ok(doc.pages().get(page as PdfPageIndex)?)
}

fn page_index(od: &mut OpenDoc, page: u32) -> Result<Arc<PageIndex>, PdfError> {
    if let Some(i) = od.index.get(&page) {
        return Ok(i.clone());
    }
    let size = od.sizes[page as usize].clone();
    let origin = od.origins[page as usize];
    let p = get_page(&od.doc, page)?;
    let text = p.text()?;
    let chars = text
        .chars()
        .iter()
        .filter_map(|c| {
            let ch = c.unicode_char()?;
            let rect = c.loose_bounds().ok().map(|r| to_rect(&r, &size, origin));
            Some(CharBox { ch, rect })
        })
        .collect();
    let idx = Arc::new(PageIndex::new(chars));
    od.index.insert(page, idx.clone());
    Ok(idx)
}

/// Converte um retângulo do PDFium (origem embaixo) para `[x, y, l, a]` com
/// origem no topo, no espaço sem rotação.
fn to_rect(r: &PdfRect, size: &PageSize, origin: (f32, f32)) -> Rect {
    let left = r.left().value - origin.0;
    let top = r.top().value - origin.1;
    [left, size.height - top, r.width().value.abs(), r.height().value.abs()]
}

fn rotation_degrees(r: PdfPageRenderRotation) -> u16 {
    match r {
        PdfPageRenderRotation::None => 0,
        PdfPageRenderRotation::Degrees90 => 90,
        PdfPageRenderRotation::Degrees180 => 180,
        PdfPageRenderRotation::Degrees270 => 270,
    }
}

fn describe(
    id: DocId,
    path: &Path,
    doc: &PdfDocument<'static>,
    pdfa: Option<String>,
    file_size: u64,
) -> Result<DocumentInfo, PdfError> {
    let pages = doc.pages();
    let mut sizes = Vec::with_capacity(pages.len() as usize);
    for i in 0..pages.len() {
        // O PDFium devolve o tamanho já girado; guardamos o tamanho sem rotação.
        let rect = pages.page_size(i)?;
        let page = pages.get(i)?;
        let rotation = page.rotation().map(rotation_degrees).unwrap_or(0);
        let (w, h) = (rect.width().value.abs(), rect.height().value.abs());
        let (width, height) = if rotation == 90 || rotation == 270 { (h, w) } else { (w, h) };
        sizes.push(PageSize { width, height, rotation });
    }

    let meta = doc.metadata();
    let tag = |t: PdfDocumentMetadataTagType| {
        meta.get(t).map(|v| v.value().trim().to_string()).filter(|v| !v.is_empty())
    };

    let mut count = 0usize;
    let outline = doc
        .bookmarks()
        .root()
        .map(|root| outline_level(Some(root), 0, &mut count))
        .unwrap_or_default();

    let attachments = doc
        .attachments()
        .iter()
        .enumerate()
        .map(|(i, a)| AttachmentInfo { index: i as u32, name: a.name(), size: a.len() as u64 })
        .collect();

    Ok(DocumentInfo {
        id,
        path: path.to_string_lossy().into_owned(),
        file_name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        title: tag(PdfDocumentMetadataTagType::Title),
        author: tag(PdfDocumentMetadataTagType::Author),
        subject: tag(PdfDocumentMetadataTagType::Subject),
        creator: tag(PdfDocumentMetadataTagType::Creator),
        producer: tag(PdfDocumentMetadataTagType::Producer),
        creation_date: tag(PdfDocumentMetadataTagType::CreationDate),
        modification_date: tag(PdfDocumentMetadataTagType::ModificationDate),
        pdfa,
        file_size,
        pages: sizes,
        outline,
        attachments,
        ignored_data: None,
        revision: 0,
        modified: false,
        can_undo: false,
        can_redo: false,
        protected: false,
        repaired: false,
        signed: !doc.signatures().is_empty(),
    })
}

fn outline_level(first: Option<PdfBookmark<'_>>, depth: usize, count: &mut usize) -> Vec<OutlineItem> {
    let mut items = Vec::new();
    let mut node = first;
    while let Some(b) = node {
        if *count >= MAX_OUTLINE_ITEMS {
            break;
        }
        *count += 1;
        let page = b
            .destination()
            .and_then(|d| d.page_index().ok())
            .or_else(|| match b.action() {
                Some(PdfAction::LocalDestination(a)) => a.destination().ok().and_then(|d| d.page_index().ok()),
                _ => None,
            })
            .map(|i| i as u32);
        let children = if depth < MAX_OUTLINE_DEPTH {
            outline_level(b.first_child(), depth + 1, count)
        } else {
            Vec::new()
        };
        items.push(OutlineItem { title: b.title().unwrap_or_default(), page, children });
        node = b.next_sibling();
    }
    items
}
