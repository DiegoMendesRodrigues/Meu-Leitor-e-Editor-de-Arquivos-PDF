// SPDX-License-Identifier: GPL-3.0-or-later
//! Impressão: GDI com o diálogo do sistema no Windows; CUPS (`lp`) no Linux.

use pdf_core::remote::RemoteEngine;
use pdf_core::{PdfError, print::PER_SHEET};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(windows, allow(dead_code))]
pub struct Trabalho {
    pub paginas: String,
    pub por_folha: u32,
    pub anotacoes: bool,
    /// Os três campos abaixo só valem no Linux.
    pub impressora: Option<String>,
    pub copias: u32,
    pub frente_verso: bool,
}

/// `dono` é a janela principal (HWND) no Windows. Devolve `false` se o usuário
/// cancelar no diálogo do sistema.
pub fn imprimir(
    motor: &RemoteEngine,
    id: u32,
    nome: &str,
    trabalho: &Trabalho,
    dono: isize,
) -> Result<bool, PdfError> {
    if !PER_SHEET.contains(&trabalho.por_folha) {
        return Err(PdfError::Other("páginas por folha inválidas".into()));
    }
    let paginas = motor.print_pages(id, trabalho.paginas.clone())?;
    #[cfg(windows)]
    {
        let Some(dc) = windows::escolher_impressora(dono)? else {
            return Ok(false);
        };
        windows::imprimir_no_dc(motor, id, nome, trabalho, &paginas, &dc, None)?;
    }
    #[cfg(not(windows))]
    {
        let _ = dono;
        cups(motor, id, nome, trabalho, paginas)?;
    }
    Ok(true)
}

pub fn impressoras() -> Vec<String> {
    if cfg!(windows) {
        return Vec::new();
    }
    std::process::Command::new("lpstat")
        .arg("-e")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(str::to_string).collect())
        .unwrap_or_default()
}

#[cfg(not(windows))]
fn cups(
    motor: &RemoteEngine,
    id: u32,
    nome: &str,
    trabalho: &Trabalho,
    paginas: Vec<u32>,
) -> Result<(), PdfError> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let pdf = motor.print_pdf(id, paginas, trabalho.por_folha, trabalho.anotacoes)?;
    let mut comando = Command::new("lp");
    if let Some(impressora) = trabalho.impressora.as_deref().filter(|i| !i.is_empty()) {
        comando.args(["-d", impressora]);
    }
    let lados = if trabalho.frente_verso { "two-sided-long-edge" } else { "one-sided" };
    comando
        .args(["-n", &trabalho.copias.clamp(1, 999).to_string()])
        .args(["-t", nome])
        .args(["-o", &format!("sides={lados}")])
        .args(["-o", "media=A4", "-o", "fit-to-page"]);
    // O PDF vai pela entrada padrão: nada é gravado em disco.
    let falha = |e: std::io::Error| PdfError::Other(format!("lp: {e}"));
    let mut processo = comando
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(falha)?;
    processo.stdin.take().expect("stdin").write_all(&pdf).map_err(falha)?;
    let saida = processo.wait_with_output().map_err(falha)?;
    if !saida.status.success() {
        return Err(PdfError::Other(String::from_utf8_lossy(&saida.stderr).trim().to_string()));
    }
    Ok(())
}

#[cfg(windows)]
mod windows {
    use std::ptr::{null, null_mut};

    use pdf_core::PdfError;
    use pdf_core::remote::RemoteEngine;
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
    use windows_sys::Win32::UI::Controls::Dialogs::*;

    use super::Trabalho;

    /// Resolução máxima das imagens enviadas à impressora.
    const DPI_MAXIMO: i32 = 300;

    /// Contexto de impressão, liberado automaticamente.
    pub struct Dc(HDC);

    impl Drop for Dc {
        fn drop(&mut self) {
            unsafe { DeleteDC(self.0) };
        }
    }

    fn largo(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    pub fn escolher_impressora(dono: isize) -> Result<Option<Dc>, PdfError> {
        let mut dialogo: PRINTDLGW = unsafe { std::mem::zeroed() };
        dialogo.lStructSize = size_of::<PRINTDLGW>() as u32;
        dialogo.hwndOwner = dono as _;
        // O intervalo de páginas é escolhido na nossa própria tela.
        dialogo.Flags = PD_RETURNDC | PD_NOPAGENUMS | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE;
        let confirmado = unsafe { PrintDlgW(&mut dialogo) } != 0;
        unsafe {
            if !dialogo.hDevMode.is_null() {
                GlobalFree(dialogo.hDevMode);
            }
            if !dialogo.hDevNames.is_null() {
                GlobalFree(dialogo.hDevNames);
            }
        }
        if confirmado {
            return Ok(Some(Dc(dialogo.hDC)));
        }
        match unsafe { CommDlgExtendedError() } {
            0 => Ok(None),
            codigo => Err(PdfError::Other(format!("diálogo de impressão: erro {codigo:#x}"))),
        }
    }

    /// `saida` grava a impressão num arquivo (usado nos testes).
    pub fn imprimir_no_dc(
        motor: &RemoteEngine,
        id: u32,
        nome: &str,
        trabalho: &Trabalho,
        paginas: &[u32],
        dc: &Dc,
        saida: Option<&str>,
    ) -> Result<(), PdfError> {
        let falha = |etapa: &str| PdfError::Other(format!("impressora: falha em {etapa}"));
        let cap = |indice: u32| unsafe { GetDeviceCaps(dc.0, indice as i32) };
        let (largura, altura, dpi) = (cap(HORZRES), cap(VERTRES), cap(LOGPIXELSX));
        let reducao = (DPI_MAXIMO as f32 / dpi.max(1) as f32).min(1.0);
        let folha = ((largura as f32 * reducao) as u32, (altura as f32 * reducao) as u32);

        let nome = largo(nome);
        let arquivo = saida.map(largo);
        let info = DOCINFOW {
            cbSize: size_of::<DOCINFOW>() as i32,
            lpszDocName: nome.as_ptr(),
            lpszOutput: arquivo.as_ref().map_or(null(), |a| a.as_ptr()),
            lpszDatatype: null_mut(),
            fwType: 0,
        };
        if unsafe { StartDocW(dc.0, &info) } <= 0 {
            return Err(falha("iniciar o documento"));
        }

        let resultado = paginas.chunks(trabalho.por_folha as usize).try_for_each(|grupo| {
            let imagem =
                motor.render_sheet(id, grupo.to_vec(), trabalho.por_folha, folha, trabalho.anotacoes)?;
            // GDI espera BGR, com cada linha alinhada em 4 bytes.
            let (w, h) = imagem.dimensions();
            let linha = (w as usize * 3).next_multiple_of(4);
            let mut bgr = vec![0u8; linha * h as usize];
            for (origem, destino) in imagem.as_raw().chunks(w as usize * 3).zip(bgr.chunks_mut(linha)) {
                for (o, d) in origem.chunks(3).zip(destino.chunks_mut(3)) {
                    d.copy_from_slice(&[o[2], o[1], o[0]]);
                }
            }
            let mut bitmap: BITMAPINFO = unsafe { std::mem::zeroed() };
            bitmap.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bitmap.bmiHeader.biWidth = w as i32;
            bitmap.bmiHeader.biHeight = -(h as i32); // de cima para baixo
            bitmap.bmiHeader.biPlanes = 1;
            bitmap.bmiHeader.biBitCount = 24;
            bitmap.bmiHeader.biCompression = BI_RGB;

            unsafe {
                if StartPage(dc.0) <= 0 {
                    return Err(falha("iniciar a folha"));
                }
                SetStretchBltMode(dc.0, HALFTONE);
                SetBrushOrgEx(dc.0, 0, 0, null_mut());
                let linhas = StretchDIBits(
                    dc.0,
                    0,
                    0,
                    largura,
                    altura,
                    0,
                    0,
                    w as i32,
                    h as i32,
                    bgr.as_ptr().cast(),
                    &bitmap,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
                if linhas == 0 || linhas == GDI_ERROR {
                    return Err(falha("desenhar a folha"));
                }
                if EndPage(dc.0) <= 0 {
                    return Err(falha("encerrar a folha"));
                }
            }
            Ok(())
        });

        match resultado {
            Ok(()) if unsafe { EndDoc(dc.0) } > 0 => Ok(()),
            Ok(()) => Err(falha("encerrar o documento")),
            Err(e) => {
                unsafe { AbortDoc(dc.0) };
                Err(e)
            }
        }
    }

    #[cfg(test)]
    mod testes {
        use std::path::PathBuf;

        use super::*;

        /// Imprime de verdade na impressora virtual do Windows, gravando em arquivo.
        /// `cargo test -p meu-leitor-pdf -- --ignored`
        #[test]
        #[ignore = "exige a impressora 'Microsoft Print to PDF'"]
        fn imprime_na_impressora_virtual() {
            let raiz = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            let motor = RemoteEngine::local(pdf_core::PdfEngine::start(vec![raiz.join("pdfium")], Vec::new()).unwrap());
            let doc = motor
                .open(raiz.join("../../../crates/pdf-core/tests/dados/duas-paginas.pdf"), None)
                .unwrap();
            let driver = largo("Microsoft Print to PDF");
            let dc = unsafe { CreateDCW(null(), driver.as_ptr(), null(), null()) };
            assert!(!dc.is_null(), "impressora virtual indisponível");
            let saida = std::env::temp_dir().join("meu-leitor-teste-impressao.pdf");
            let _ = std::fs::remove_file(&saida);
            let trabalho = Trabalho {
                paginas: String::new(),
                por_folha: 1,
                anotacoes: true,
                impressora: None,
                copias: 1,
                frente_verso: false,
            };
            imprimir_no_dc(&motor, doc.id, "teste", &trabalho, &[0, 1], &Dc(dc), saida.to_str()).unwrap();
            // O spooler grava o arquivo de forma assíncrona.
            let impresso = (0..100).find_map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(200));
                motor.open(saida.clone(), None).ok()
            });
            assert_eq!(impresso.expect("arquivo não gerado").pages.len(), 2);
        }
    }
}
