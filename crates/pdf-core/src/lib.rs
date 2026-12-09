// SPDX-License-Identifier: GPL-3.0-or-later
//! Núcleo de leitura de PDF.
//!
//! Todo acesso ao PDFium acontece numa única thread dedicada ([`PdfEngine`]):
//! o PDFium não é seguro para uso concorrente e os documentos abertos nunca
//! saem dessa thread. A arquitetura prevê mover essa thread para um processo
//! isolado por documento; a interface pública já foi pensada para isso
//! (somente dados serializáveis entram e saem).

pub mod access;
pub mod archive;
pub mod sensitive;
pub mod standards;
pub mod compare;
pub mod security;
mod layers;
mod longterm;
pub mod sign;
mod token;
pub mod content;
pub mod convert;
pub mod export;
pub mod import;
pub mod layout;
pub mod ocr;
pub mod scan;
pub mod edit;
pub mod forms;
mod engine;
mod error;
mod fdf;
mod fonts;
mod pdfa;
pub mod print;
pub mod remote;
pub mod search;
mod types;

pub use engine::{DocId, PdfEngine, merge};
pub use error::PdfError;
pub use types::*;
