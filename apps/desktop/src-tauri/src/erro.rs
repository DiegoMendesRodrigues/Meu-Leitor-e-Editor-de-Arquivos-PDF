// SPDX-License-Identifier: GPL-3.0-or-later
//! Erro no mesmo formato dos erros do motor: `code` estável (vira a chave
//! `erro.<code>` dos textos da interface) e `detail` técnico.

use pdf_core::PdfError;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Erro {
    pub code: &'static str,
    pub detail: String,
}

pub fn erro(code: &'static str, detail: impl std::fmt::Display) -> Erro {
    Erro { code, detail: detail.to_string() }
}

impl From<PdfError> for Erro {
    fn from(e: PdfError) -> Self {
        Erro { code: e.code(), detail: e.to_string() }
    }
}

impl From<tauri::Error> for Erro {
    fn from(e: tauri::Error) -> Self {
        erro("outro", e)
    }
}
