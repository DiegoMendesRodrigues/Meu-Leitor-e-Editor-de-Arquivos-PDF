// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

use image::{DynamicImage, ImageEncoder, RgbImage, imageops};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use pdfium_render::prelude::*;

use crate::error::PdfError;
use crate::fdf;
use crate::fonts::Fonts;
use crate::pdfa;
use crate::print::{parse_ranges, place};
use crate::search::{CharBox, PageIndex, normalize_query};
use crate::types::*;

pub type DocId = u32;

/// Limites de segurança contra arquivos malformados ou maliciosos.
const MAX_OUTLINE_ITEMS: usize = 20_000;
const MAX_OUTLINE_DEPTH: usize = 64;
const MAX_RENDER_WIDTH: i32 = 10_000;
const MAX_SEARCH_HITS: usize = 5_000;

type Job = Box<dyn FnOnce(&mut State) + Send>;

struct OpenDoc {
    doc: PdfDocument<'static>,
    /// Tamanhos sem rotação, usados para converter coordenadas.
    sizes: Vec<PageSize>,
    index: HashMap<u32, Arc<PageIndex>>,
}

struct State {
    pdfium: &'static Pdfium,
    docs: HashMap<DocId, OpenDoc>,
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
                let pdfium = match bind(&library_dirs, font_dirs) {
                    Ok(p) => {
                        let _ = ready_tx.send(Ok(()));
                        p
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                let mut state = State { pdfium, docs: HashMap::new() };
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
        self.call(move |st| {
            let doc = st.pdfium.load_pdf_from_file(&path, password.as_deref()).map_err(|e| {
                match e {
                    PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                        if password.is_some() { PdfError::WrongPassword } else { PdfError::PasswordRequired }
                    }
                    other => PdfError::Open(format!("{other:?}")),
                }
            })?;
            let info = describe(id, &path, &doc, pdfa, file_size)?;
            st.docs.insert(id, OpenDoc { doc, sizes: info.pages.clone(), index: HashMap::new() });
            Ok(info)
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
            st.docs.insert(id, OpenDoc { doc, sizes: info.pages.clone(), index: HashMap::new() });
            Ok(info)
        })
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
            let p = get_page(&od.doc, page)?;
            let text = p.text()?;
            let mut spans = Vec::new();
            for seg in text.segments().iter() {
                let t = seg.text();
                if t.trim().is_empty() {
                    continue;
                }
                spans.push(TextSpan { text: t, rect: to_rect(&seg.bounds(), &size) });
            }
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
                let mut target = PageLink { rect: to_rect(&rect, &size), page: None, uri: None };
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
                for annot in page.annotations().iter() {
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
                        kind: format!("{kind:?}"),
                        contents: annot.contents().filter(|c| !c.trim().is_empty()),
                        author: annot.creator().filter(|c| !c.trim().is_empty()),
                        modified: annot.modification_date(),
                        rect: annot.bounds().ok().map(|r| to_rect(&r, size)),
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
            let permissions = od.doc.permissions();
            if !permissions.can_print_high_quality().unwrap_or(true)
                && !permissions.can_print_only_low_quality().unwrap_or(false)
            {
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
    let p = get_page(&od.doc, page)?;
    let text = p.text()?;
    let chars = text
        .chars()
        .iter()
        .filter_map(|c| {
            let ch = c.unicode_char()?;
            let rect = c.loose_bounds().ok().map(|r| to_rect(&r, &size));
            Some(CharBox { ch, rect })
        })
        .collect();
    let idx = Arc::new(PageIndex::new(chars));
    od.index.insert(page, idx.clone());
    Ok(idx)
}

/// Converte um retângulo do PDFium (origem embaixo) para `[x, y, l, a]` com
/// origem no topo, no espaço sem rotação.
fn to_rect(r: &PdfRect, size: &PageSize) -> Rect {
    let left = r.left().value;
    let top = r.top().value;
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
