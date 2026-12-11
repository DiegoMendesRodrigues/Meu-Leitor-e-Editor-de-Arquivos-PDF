// SPDX-License-Identifier: GPL-3.0-or-later
//! Criação de PDF a partir de imagens, documentos do Office e páginas web.
//! Office usa o LibreOffice ou, no Windows, o Microsoft Office instalado;
//! páginas web usam o Edge, Chrome ou Chromium em modo sem janela.

use std::fs::File;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, RgbImage};
use lopdf::{Document, Object, Stream, dictionary};

use crate::error::PdfError;
use crate::scan::{self, Treatment};

const CONVERSION_LIMIT: Duration = Duration::from_secs(180);

fn failed(e: impl std::fmt::Display) -> PdfError {
    PdfError::Convert(e.to_string())
}

/// Pastas dos programas que vêm com o aplicativo (Tesseract, Ghostscript).
static BUNDLED: std::sync::RwLock<Vec<PathBuf>> = std::sync::RwLock::new(Vec::new());

/// Define as pastas onde procurar primeiro os programas incluídos no aplicativo.
pub fn set_bundled_dirs(dirs: Vec<PathBuf>) {
    if let Ok(mut b) = BUNDLED.write() {
        *b = dirs.into_iter().map(sem_prefixo_longo).collect();
    }
}

/// Tira o `\\?\` que o Windows põe nos caminhos: o Tesseract não abre os dados
/// de idioma por um caminho assim. Caminhos de rede (`UNC`) ficam como estão.
fn sem_prefixo_longo(p: PathBuf) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(resto) if !resto.starts_with(r"UNC\") => PathBuf::from(resto),
        _ => p,
    }
}

/// Procura um programa nas pastas do aplicativo, no PATH e nos locais de instalação comuns.
pub fn find_program(names: &[&str], folders: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let extensions: &[&str] = if cfg!(windows) { &[".exe"] } else { &[""] };
    let mut dirs: Vec<PathBuf> = BUNDLED.read().map(|b| b.clone()).unwrap_or_default();
    dirs.extend(std::env::split_paths(&path));
    if cfg!(windows) {
        for root in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(root) = std::env::var_os(root) {
                dirs.extend(folders.iter().map(|f| Path::new(&root).join(f)));
            }
        }
    }
    dirs.iter()
        .flat_map(|d| names.iter().flat_map(move |n| extensions.iter().map(move |e| d.join(format!("{n}{e}")))))
        .find(|p| p.is_file())
}

/// Executa sem janela e com tempo máximo.
pub(crate) fn run(mut command: Command) -> Result<std::process::Output, PdfError> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(failed)?;
    // Esvazia as saídas em paralelo para o programa não travar com o cano cheio.
    let drain = |stream: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut data = Vec::new();
            if let Some(mut s) = stream {
                let _ = s.read_to_end(&mut data);
            }
            data
        })
    };
    let out = drain(child.stdout.take().map(|s| Box::new(s) as _));
    let err = drain(child.stderr.take().map(|s| Box::new(s) as _));
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(failed)? {
            break status;
        }
        if start.elapsed() > CONVERSION_LIMIT {
            let _ = child.kill();
            return Err(failed("o programa de conversão demorou demais"));
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    Ok(std::process::Output { status, stdout: out.join().unwrap_or_default(), stderr: err.join().unwrap_or_default() })
}

/// Pasta temporária própria, apagada ao sair de escopo.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new() -> Result<Self, PdfError> {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).map_err(failed)?;
        let dir = std::env::temp_dir().join(format!("meu-leitor-pdf-{:016x}", u64::from_le_bytes(random)));
        std::fs::create_dir(&dir).map_err(failed)?;
        Ok(Self(dir))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ---- Imagens --------------------------------------------------------------

/// Páginas de um arquivo de imagem (TIFF pode ter várias).
fn read_pages(path: &Path) -> Result<Vec<DynamicImage>, PdfError> {
    let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if extension == "tif" || extension == "tiff" {
        return read_tiff(path);
    }
    let mut reader = ImageReader::open(path)
        .map_err(|_| PdfError::FileNotFound)?
        .with_guessed_format()
        .map_err(|_| PdfError::InvalidImage)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| PdfError::InvalidImage)?;
    // Fotos de celular guardam a orientação à parte.
    let orientation = decoder.orientation().map_err(|_| PdfError::InvalidImage)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| PdfError::InvalidImage)?;
    image.apply_orientation(orientation);
    Ok(vec![image])
}

fn read_tiff(path: &Path) -> Result<Vec<DynamicImage>, PdfError> {
    use tiff::ColorType;
    use tiff::decoder::{Decoder, DecodingResult};
    let invalid = |_| PdfError::InvalidImage;
    let file = BufReader::new(File::open(path).map_err(|_| PdfError::FileNotFound)?);
    let mut decoder = Decoder::new(file).map_err(invalid)?;
    let mut pages = Vec::new();
    loop {
        let (w, h) = decoder.dimensions().map_err(invalid)?;
        let color = decoder.colortype().map_err(invalid)?;
        let DecodingResult::U8(data) = decoder.read_image().map_err(invalid)? else {
            return Err(PdfError::InvalidImage);
        };
        let image = match color {
            ColorType::RGB(8) => RgbImage::from_raw(w, h, data).map(DynamicImage::ImageRgb8),
            ColorType::RGBA(8) => image::RgbaImage::from_raw(w, h, data).map(DynamicImage::ImageRgba8),
            ColorType::Gray(8) => image::GrayImage::from_raw(w, h, data).map(DynamicImage::ImageLuma8),
            // Preto e branco de 1 bit, comum em digitalizações.
            ColorType::Gray(1) => {
                let row = (w as usize).div_ceil(8);
                let white_is_zero =
                    decoder.get_tag_u32(tiff::tags::Tag::PhotometricInterpretation).is_ok_and(|v| v == 0);
                Some(DynamicImage::ImageLuma8(image::GrayImage::from_fn(w, h, |x, y| {
                    let bit = data
                        .get(y as usize * row + x as usize / 8)
                        .is_some_and(|b| b & (0x80 >> (x % 8)) != 0);
                    image::Luma([if bit != white_is_zero { 255 } else { 0 }])
                })))
            }
            _ => None,
        };
        pages.push(image.ok_or(PdfError::InvalidImage)?);
        if !decoder.more_images() || pages.len() >= 500 {
            break;
        }
        decoder.next_image().map_err(invalid)?;
    }
    Ok(pages)
}

/// Tamanho da página: a imagem ajustada a uma folha A4.
fn page_size(width: u32, height: u32) -> (f32, f32) {
    let (long, short) = (842.0, 595.0);
    let (max_w, max_h) = if width > height { (long, short) } else { (short, long) };
    let scale = (max_w / width as f32).min(max_h / height as f32);
    (width as f32 * scale, height as f32 * scale)
}

/// Monta um PDF com uma imagem por página. JPEG sem tratamento entra sem
/// recompressão.
pub fn images_to_pdf(files: &[PathBuf], treatment: Option<Treatment>) -> Result<Vec<u8>, PdfError> {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    for file in files {
        let extension = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let original = if treatment.is_none() && matches!(extension.as_str(), "jpg" | "jpeg") {
            std::fs::read(file).ok().filter(|bytes| {
                // Só RGB ou cinza sem rotação indicada podem ir direto.
                ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Jpeg)
                    .into_decoder()
                    .is_ok_and(|mut d| {
                        matches!(d.color_type(), image::ColorType::Rgb8 | image::ColorType::L8)
                            && matches!(d.orientation(), Ok(image::metadata::Orientation::NoTransforms))
                    })
            })
        } else {
            None
        };
        for mut image in read_pages(file)? {
            if let Some(t) = &treatment {
                image = scan::treat(&image, t);
            }
            // Transparência vira branco.
            let gray = matches!(image.color(), image::ColorType::L8 | image::ColorType::L16);
            let image = flatten(image);
            let (w, h) = (image.width(), image.height());
            let data = match &original {
                Some(bytes) => bytes.clone(),
                None => {
                    let mut jpeg = Vec::new();
                    let target = if gray { DynamicImage::ImageLuma8(image.to_luma8()) } else { image };
                    target.write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, 88)).map_err(failed)?;
                    jpeg
                }
            };
            let space = if gray { "DeviceGray" } else { "DeviceRGB" };
            let xobject = doc.add_object(
                Stream::new(
                    dictionary! {
                        "Type" => "XObject", "Subtype" => "Image", "Width" => i64::from(w), "Height" => i64::from(h),
                        "ColorSpace" => space, "BitsPerComponent" => 8, "Filter" => "DCTDecode",
                    },
                    data,
                )
                .with_compression(false),
            );
            let (pw, ph) = page_size(w, h);
            let content = doc.add_object(Stream::new(dictionary! {}, format!("q {pw} 0 0 {ph} 0 0 cm /Im Do Q").into_bytes()));
            let page = doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages_id, "Contents" => content,
                "MediaBox" => vec![0.into(), 0.into(), Object::Real(pw.into()), Object::Real(ph.into())],
                "Resources" => dictionary! { "XObject" => dictionary! { "Im" => xobject } },
            });
            kids.push(page.into());
        }
    }
    if kids.is_empty() {
        return Err(PdfError::InvalidImage);
    }
    let count = kids.len() as i64;
    doc.objects.insert(pages_id, dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }.into());
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    crate::edit::save(&mut doc)
}

fn flatten(image: DynamicImage) -> DynamicImage {
    if !image.color().has_alpha() {
        return image;
    }
    let rgba = image.to_rgba8();
    DynamicImage::ImageRgb8(RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y).0;
        let a = u32::from(p[3]);
        image::Rgb(std::array::from_fn(|i| ((u32::from(p[i]) * a + 255 * (255 - a)) / 255) as u8))
    }))
}

// ---- Office ---------------------------------------------------------------

const SOFFICE_DIRS: [&str; 1] = ["LibreOffice\\program"];

/// Roteiro de automação do Microsoft Office. Os caminhos chegam por variáveis
/// de ambiente, nunca no texto do roteiro; macros ficam desativadas.
#[cfg(windows)]
const OFFICE_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$in = $env:MLP_ENTRADA; $out = $env:MLP_SAIDA
switch ($env:MLP_TIPO) {
  'word' {
    $app = New-Object -ComObject Word.Application
    try {
      $app.AutomationSecurity = 3; $app.DisplayAlerts = 0
      $doc = $app.Documents.Open($in, $false, $true)
      $doc.ExportAsFixedFormat($out, 17); $doc.Close($false)
    } finally { $app.Quit() }
  }
  'excel' {
    $app = New-Object -ComObject Excel.Application
    try {
      $app.AutomationSecurity = 3; $app.DisplayAlerts = $false
      $book = $app.Workbooks.Open($in, 0, $true)
      $book.ExportAsFixedFormat(0, $out); $book.Close($false)
    } finally { $app.Quit() }
  }
  'powerpoint' {
    $app = New-Object -ComObject PowerPoint.Application
    # O PowerPoint tem uma só instância: pode ser a que o usuário está usando.
    $anterior = $app.AutomationSecurity
    try {
      $app.AutomationSecurity = 3
      $show = $app.Presentations.Open($in, -1, 0, 0)
      $show.SaveAs($out, 32); $show.Close()
    } finally {
      $app.AutomationSecurity = $anterior
      if ($app.Presentations.Count -eq 0) { $app.Quit() }
    }
  }
}
"#;

pub fn office_to_pdf(file: &Path, output: &Path) -> Result<(), PdfError> {
    if !file.is_file() {
        return Err(PdfError::FileNotFound);
    }
    let work = TempDir::new()?;
    if let Some(soffice) = find_program(&["soffice", "libreoffice"], &SOFFICE_DIRS) {
        let mut command = Command::new(soffice);
        command.args(["--headless", "--norestore", "--convert-to", "pdf", "--outdir"]).arg(&work.0).arg(file);
        run(command)?;
        let produced = work.0.join(file.file_stem().unwrap_or_default()).with_extension("pdf");
        let produced = if produced.is_file() {
            produced
        } else {
            work.0.join(format!("{}.pdf", file.file_stem().unwrap_or_default().to_string_lossy()))
        };
        std::fs::copy(produced, output).map_err(|_| failed("o LibreOffice não gerou o PDF"))?;
        return Ok(());
    }
    #[cfg(windows)]
    {
        let extension = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let kind = match extension.as_str() {
            "doc" | "docx" | "rtf" | "odt" => "word",
            "xls" | "xlsx" | "csv" | "ods" => "excel",
            "ppt" | "pptx" | "odp" => "powerpoint",
            _ => return Err(PdfError::ConverterMissing),
        };
        let produced = work.0.join("saida.pdf");
        let mut command = Command::new("powershell.exe");
        command
            .args(["-NoProfile", "-NonInteractive", "-Command", OFFICE_SCRIPT])
            .env("MLP_TIPO", kind)
            .env("MLP_ENTRADA", std::path::absolute(file).map_err(failed)?)
            .env("MLP_SAIDA", &produced);
        let result = run(command)?;
        if !result.status.success() || !produced.is_file() {
            return Err(PdfError::ConverterMissing);
        }
        std::fs::copy(produced, output).map_err(failed)?;
        Ok(())
    }
    #[cfg(not(windows))]
    Err(PdfError::ConverterMissing)
}

/// Roteiro do Word para abrir `entrada` e salvar como Word (também abre PDF).
#[cfg(windows)]
const WORD_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$app = New-Object -ComObject Word.Application
try {
  $app.AutomationSecurity = 3; $app.DisplayAlerts = 0
  $doc = $app.Documents.Open($env:MLP_ENTRADA, $false, $true)
  $doc.SaveAs2($env:MLP_SAIDA, [int]$env:MLP_TIPO); $doc.Close($false)
} finally { $app.Quit() }
"#;

/// Salva um documento em `.doc` ou `.docx` com o Word ou, para `.doc`, com o
/// LibreOffice.
pub fn to_word(input: &Path, output: &Path, old_format: bool) -> Result<(), PdfError> {
    let work = TempDir::new()?;
    if old_format
        && let Some(soffice) = find_program(&["soffice", "libreoffice"], &SOFFICE_DIRS)
    {
        let mut command = Command::new(soffice);
        command.args(["--headless", "--norestore", "--convert-to", "doc", "--outdir"]).arg(&work.0).arg(input);
        run(command)?;
        let name = format!("{}.doc", input.file_stem().unwrap_or_default().to_string_lossy());
        std::fs::copy(work.0.join(name), output).map_err(|_| failed("o LibreOffice não gerou o arquivo"))?;
        return Ok(());
    }
    #[cfg(windows)]
    {
        let produced = work.0.join(if old_format { "saida.doc" } else { "saida.docx" });
        let mut command = Command::new("powershell.exe");
        command
            .args(["-NoProfile", "-NonInteractive", "-Command", WORD_SCRIPT])
            .env("MLP_TIPO", if old_format { "0" } else { "16" })
            .env("MLP_ENTRADA", std::path::absolute(input).map_err(failed)?)
            .env("MLP_SAIDA", &produced);
        let result = run(command)?;
        if !result.status.success() || !produced.is_file() {
            return Err(PdfError::ConverterMissing);
        }
        std::fs::copy(produced, output).map_err(failed)?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = output;
        Err(PdfError::ConverterMissing)
    }
}

// ---- Páginas web ----------------------------------------------------------

pub fn web_to_pdf(url: &str, output: &Path) -> Result<(), PdfError> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) || url.contains(char::is_whitespace) {
        return Err(PdfError::InvalidLink);
    }
    let browser = find_program(
        &["msedge", "chrome", "chromium", "chromium-browser", "google-chrome"],
        &["Microsoft\\Edge\\Application", "Google\\Chrome\\Application"],
    )
    .ok_or(PdfError::ConverterMissing)?;
    let work = TempDir::new()?;
    let produced = work.0.join("pagina.pdf");
    let mut command = Command::new(browser);
    command
        .args(["--headless=new", "--disable-gpu", "--no-first-run", "--no-pdf-header-footer"])
        // Perfil descartável: não usa cookies nem sessões do usuário.
        .arg(format!("--user-data-dir={}", work.0.join("perfil").display()))
        .arg(format!("--print-to-pdf={}", produced.display()))
        .arg(url);
    run(command)?;
    std::fs::copy(produced, output).map_err(|_| failed("a página não pôde ser convertida"))?;
    Ok(())
}

/// Grava os bytes num arquivo temporário e o devolve.
pub fn write_temp(dir: &TempDir, name: &str, bytes: &[u8]) -> Result<PathBuf, PdfError> {
    let path = dir.0.join(name);
    File::create(&path).and_then(|mut f| f.write_all(bytes)).map_err(failed)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programa_incluido_tem_preferencia() {
        let pasta = TempDir::new().unwrap();
        let nome = if cfg!(windows) { "programa-de-teste-mlp.exe" } else { "programa-de-teste-mlp" };
        std::fs::write(pasta.0.join(nome), b"").unwrap();
        assert_eq!(find_program(&["programa-de-teste-mlp"], &[]), None);
        set_bundled_dirs(vec![pasta.0.clone()]);
        assert_eq!(find_program(&["programa-de-teste-mlp"], &[]), Some(pasta.0.join(nome)));
        set_bundled_dirs(Vec::new());
    }
}

#[cfg(test)]
mod testes_caminho {
    use super::*;

    #[test]
    fn tira_o_prefixo_longo_do_windows() {
        let limpo = |s: &str| sem_prefixo_longo(PathBuf::from(s)).to_string_lossy().into_owned();
        assert_eq!(limpo(r"\\?\C:\app\tesseract"), r"C:\app\tesseract");
        assert_eq!(limpo(r"\\?\UNC\servidor\pasta"), r"\\?\UNC\servidor\pasta");
        assert_eq!(limpo("/usr/bin"), "/usr/bin");
    }
}
