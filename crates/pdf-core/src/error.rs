// SPDX-License-Identifier: GPL-3.0-or-later
use serde::Serialize;

/// Erros devolvidos à interface. `code` é estável e usado pela interface para
/// escolher a mensagem em pt-BR; `detail` é técnico e vai só para o registro.
#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("não foi possível carregar a biblioteca PDFium: {0}")]
    Library(String),
    #[error("o documento exige senha")]
    PasswordRequired,
    #[error("senha incorreta")]
    WrongPassword,
    #[error("arquivo não encontrado")]
    FileNotFound,
    #[error("não foi possível abrir o documento: {0}")]
    Open(String),
    #[error("documento não está aberto")]
    UnknownDocument,
    #[error("página inexistente")]
    PageOutOfRange,
    #[error("o PDF indicado pelo arquivo de dados não foi encontrado")]
    ReferenceNotFound,
    #[error("dados de formulário não podem ser aplicados a um PDF protegido")]
    ProtectedReference,
    #[error("intervalo de páginas inválido")]
    InvalidRange,
    #[error("o documento não permite impressão")]
    PrintForbidden,
    #[error("{0}")]
    Other(String),
}

impl PdfError {
    pub fn code(&self) -> &'static str {
        match self {
            PdfError::Library(_) => "biblioteca",
            PdfError::PasswordRequired => "senha_necessaria",
            PdfError::WrongPassword => "senha_incorreta",
            PdfError::FileNotFound => "arquivo_nao_encontrado",
            PdfError::Open(_) => "abrir",
            PdfError::UnknownDocument => "documento_desconhecido",
            PdfError::PageOutOfRange => "pagina_inexistente",
            PdfError::ReferenceNotFound => "pdf_de_referencia",
            PdfError::ProtectedReference => "dados_protegido",
            PdfError::InvalidRange => "intervalo",
            PdfError::PrintForbidden => "impressao_proibida",
            PdfError::Other(_) => "outro",
        }
    }
}

impl Serialize for PdfError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("PdfError", 2)?;
        st.serialize_field("code", self.code())?;
        st.serialize_field("detail", &self.to_string())?;
        st.end()
    }
}

impl From<pdfium_render::prelude::PdfiumError> for PdfError {
    fn from(e: pdfium_render::prelude::PdfiumError) -> Self {
        PdfError::Other(format!("{e:?}"))
    }
}
