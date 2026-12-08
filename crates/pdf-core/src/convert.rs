// SPDX-License-Identifier: GPL-3.0-or-later
//! Operações de conversão sobre o motor: exportar, criar PDF, OCR e PDF/A.
//! O processamento pesado acontece fora da thread do PDFium.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::ImageFormat;
use image::codecs::jpeg::JpegEncoder;

use crate::engine::{DocId, PdfEngine};
use crate::error::PdfError;
use crate::import::{self, TempDir};
use crate::layout::{self, Detector};
use crate::ocr::{self, Word};
use crate::scan::Treatment;
use crate::{archive, export};

#[derive(Debug, Clone, Copy, serde::Deserialize, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    Png,
    Jpg,
    Tiff,
    Txt,
    Html,
    Rtf,
    Docx,
    /// Word com texto corrido, para reescrever; o layout é simplificado.
    DocxFlow,
    /// Conversão feita pelo próprio Microsoft Word.
    DocxWord,
    /// Formato antigo do Word.
    Doc,
    Xlsx,
    Pptx,
}

const IMAGE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "tif", "tiff", "bmp"];
const OFFICE_EXTENSIONS: [&str; 10] = ["doc", "docx", "rtf", "odt", "xls", "xlsx", "ods", "ppt", "pptx", "odp"];

fn extension(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), PdfError> {
    std::fs::write(path, bytes).map_err(|e| PdfError::Save(e.to_string()))
}

/// Um arquivo por página, numerado quando há mais de uma.
fn numbered(destination: &Path, page: u32, total: usize) -> PathBuf {
    if total == 1 {
        return destination.to_path_buf();
    }
    let stem = destination.file_stem().unwrap_or_default().to_string_lossy();
    destination.with_file_name(format!("{stem} - {:03}.{}", page + 1, extension(destination)))
}

/// PNG para desenhos de cores chapadas, JPEG para fotos: o que for menor.
fn compress(image: &image::RgbImage) -> Result<(Vec<u8>, &'static str), PdfError> {
    let failed = |e: image::ImageError| PdfError::Save(e.to_string());
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).map_err(failed)?;
    let mut jpeg = Vec::new();
    image.write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, 90)).map_err(failed)?;
    let png = png.into_inner();
    Ok(if png.len() <= jpeg.len() * 2 { (png, "png") } else { (jpeg, "jpeg") })
}

impl PdfEngine {
    /// Exporta as páginas pedidas. `models` são as pastas do modelo de layout.
    /// Devolve quantos arquivos foram criados.
    pub fn export(
        &self,
        id: DocId,
        format: Format,
        pages: Vec<u32>,
        dpi: u32,
        destination: PathBuf,
        models: &[PathBuf],
    ) -> Result<u32, PdfError> {
        let info = self.info(id)?;
        if info.protected {
            return Err(PdfError::ProtectedDocument);
        }
        let pages: Vec<u32> = if pages.is_empty() { (0..info.pages.len() as u32).collect() } else { pages };
        let scale = dpi.clamp(36, 600) as f32 / 72.0;
        let width = |page: u32| {
            let size = info.pages.get(page as usize).ok_or(PdfError::PageOutOfRange)?;
            let shown = if size.rotation % 180 == 0 { size.width } else { size.height };
            Ok::<u32, PdfError>((shown * scale) as u32)
        };
        match format {
            Format::Png | Format::Jpg => {
                let targets: Vec<PathBuf> = pages.iter().map(|&p| numbered(&destination, p, pages.len())).collect();
                // A caixa "salvar como" só confirmou o primeiro nome.
                if pages.len() > 1 && targets.iter().any(|t| t.exists()) {
                    return Err(PdfError::AlreadyExists);
                }
                for (&page, target) in pages.iter().zip(&targets) {
                    let png = self.render_png(id, page, width(page)?)?;
                    if format == Format::Png {
                        write(target, &png)?;
                    } else {
                        let image = image::load_from_memory(&png).map_err(|_| PdfError::InvalidImage)?;
                        let mut jpeg = Vec::new();
                        image
                            .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, 90))
                            .map_err(|e| PdfError::Save(e.to_string()))?;
                        write(target, &jpeg)?;
                    }
                }
                return Ok(pages.len() as u32);
            }
            Format::Tiff => {
                use tiff::encoder::{TiffEncoder, colortype};
                let save = |e: tiff::TiffError| PdfError::Save(e.to_string());
                let mut out = Cursor::new(Vec::new());
                let mut encoder = TiffEncoder::new(&mut out).map_err(save)?;
                for &page in &pages {
                    let png = self.render_png(id, page, width(page)?)?;
                    let image = image::load_from_memory(&png).map_err(|_| PdfError::InvalidImage)?.into_rgb8();
                    encoder
                        .write_image::<colortype::RGB8>(image.width(), image.height(), image.as_raw())
                        .map_err(save)?;
                }
                write(&destination, out.get_ref())?;
                return Ok(1);
            }
            _ => {}
        }

        if format == Format::DocxWord {
            let work = TempDir::new()?;
            let source = work.0.join("origem.pdf");
            self.extract(id, pages, source.clone())?;
            import::to_word(&source, &destination, false)?;
            return Ok(1);
        }
        let detector = matches!(format, Format::DocxFlow | Format::Html | Format::Rtf | Format::Txt)
            .then(|| Detector::load(models))
            .flatten();
        let mut data = Vec::with_capacity(pages.len());
        for &page in &pages {
            let mut content = self.page_data(id, page)?;
            if detector.is_some() {
                let png = self.render_png(id, page, 1000)?;
                content.render = image::load_from_memory_with_format(&png, ImageFormat::Png).ok().map(|i| i.into_rgb8());
            }
            if matches!(format, Format::Docx | Format::Doc | Format::Pptx) {
                let texts = content.spans.iter().filter(|s| s.baseline.is_some()).map(|s| s.index).collect();
                let image = self.page_background(id, page, texts, (content.width * 150.0 / 72.0) as u32)?;
                content.background = Some(compress(&image)?);
            }
            data.push(content);
        }
        let bytes = match format {
            Format::Xlsx => export::xlsx(&data)?,
            Format::Pptx => export::pptx(&data)?,
            Format::Docx | Format::Doc => export::docx_faithful(&data)?,
            _ => {
                let layout = layout::analyze(&data, detector)?;
                match format {
                    Format::Txt => export::text(&layout).into_bytes(),
                    Format::Html => export::html(&layout, &data, &info.file_name).into_bytes(),
                    Format::Rtf => export::rtf(&layout).into_bytes(),
                    _ => export::docx(&layout, &data)?,
                }
            }
        };
        if format == Format::Doc {
            let work = TempDir::new()?;
            let source = import::write_temp(&work, "origem.docx", &bytes)?;
            import::to_word(&source, &destination, true)?;
        } else {
            write(&destination, &bytes)?;
        }
        Ok(1)
    }

    /// Reconhece o texto das páginas pedidas.
    pub fn recognize(&self, id: DocId, pages: Vec<u32>) -> Result<Vec<(u32, Vec<Word>)>, PdfError> {
        let info = self.info(id)?;
        let work = TempDir::new()?;
        let mut out = Vec::with_capacity(pages.len());
        for page in pages {
            let size = info.pages.get(page as usize).ok_or(PdfError::PageOutOfRange)?;
            let shown = if size.rotation % 180 == 0 { size.width } else { size.height };
            // 300 dpi, a resolução recomendada para o Tesseract.
            let width = (shown * 300.0 / 72.0).min(5000.0);
            let png = self.render_png(id, page, width as u32)?;
            let path = import::write_temp(&work, "pagina.png", &png)?;
            out.push((page, ocr::recognize(&path, shown / width.floor())?));
        }
        Ok(out)
    }

    /// Grava uma cópia em PDF/A.
    pub fn to_pdfa(&self, id: DocId, level: archive::Level, destination: PathBuf) -> Result<(), PdfError> {
        if self.info(id)?.protected {
            return Err(PdfError::ProtectedDocument);
        }
        let bytes = self.current_bytes(id)?;
        write(&destination, &archive::convert(&bytes, level)?)
    }

    /// Cria um PDF de uma página A4 vazia.
    pub fn create_blank(&self, destination: PathBuf) -> Result<(), PdfError> {
        write(&destination, &self.text_to_pdf(String::new())?)
    }

    /// Cria um PDF a partir de imagens, documentos do Office, textos e PDFs,
    /// na ordem dada.
    pub fn create_pdf(
        &self,
        files: Vec<PathBuf>,
        treatment: Option<Treatment>,
        destination: PathBuf,
    ) -> Result<(), PdfError> {
        if files.is_empty() {
            return Err(PdfError::FileNotFound);
        }
        let work = TempDir::new()?;
        let mut parts = Vec::with_capacity(files.len());
        for (n, file) in files.iter().enumerate() {
            let extension = extension(file);
            let part = work.0.join(format!("parte{n}.pdf"));
            if extension == "pdf" {
                parts.push(file.clone());
                continue;
            } else if IMAGE_EXTENSIONS.contains(&extension.as_str()) {
                write(&part, &import::images_to_pdf(std::slice::from_ref(file), treatment.clone())?)?;
            } else if extension == "txt" {
                let bytes = std::fs::read(file).map_err(|_| PdfError::FileNotFound)?;
                if bytes.len() > 2_000_000 {
                    return Err(PdfError::Convert("arquivo de texto grande demais".into()));
                }
                // UTF-8 ou, no restante, Latin-1.
                let text = String::from_utf8(bytes)
                    .unwrap_or_else(|e| e.into_bytes().iter().map(|&b| b as char).collect());
                write(&part, &self.text_to_pdf(text)?)?;
            } else if OFFICE_EXTENSIONS.contains(&extension.as_str()) {
                import::office_to_pdf(file, &part)?;
            } else {
                return Err(PdfError::ConverterMissing);
            }
            parts.push(part);
        }
        if parts.len() == 1 {
            std::fs::copy(&parts[0], &destination).map_err(|e| PdfError::Save(e.to_string()))?;
            Ok(())
        } else {
            crate::merge(&parts, &destination)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numera_os_arquivos_de_imagem() {
        assert_eq!(numbered(Path::new("a/doc.png"), 0, 1), Path::new("a/doc.png"));
        assert_eq!(numbered(Path::new("a/doc.png"), 1, 3), Path::new("a/doc - 002.png"));
    }
}
