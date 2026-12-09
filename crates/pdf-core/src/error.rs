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
    #[error("não foi possível gravar o arquivo: {0}")]
    Save(String),
    #[error("escolha onde salvar o PDF")]
    NeedsDestination,
    #[error("já existem arquivos com esses nomes na pasta escolhida")]
    AlreadyExists,
    #[error("o documento está protegido; remova a proteção para alterá-lo")]
    ProtectedDocument,
    #[error("senha do proprietário incorreta")]
    NotOwner,
    #[error("informe uma senha do proprietário diferente da senha de abertura")]
    OwnerPasswordRequired,
    #[error("as margens deixam a página pequena demais")]
    CropTooLarge,
    #[error("o PDF indicado pelo arquivo de dados não foi encontrado")]
    ReferenceNotFound,
    #[error("dados de formulário não podem ser aplicados a um PDF protegido")]
    ProtectedReference,
    #[error("intervalo de páginas inválido")]
    InvalidRange,
    #[error("o documento não permite impressão")]
    PrintForbidden,
    #[error("não foi possível ler a imagem")]
    InvalidImage,
    #[error("endereço de link inválido")]
    InvalidLink,
    #[error("nome de campo vazio, com ponto ou já usado")]
    FieldName,
    #[error("o cofre do sistema não está disponível")]
    Vault,
    #[error("não foi possível converter: {0}")]
    Convert(String),
    #[error("nenhum programa disponível para converter este arquivo")]
    ConverterMissing,
    #[error("o Tesseract não está instalado")]
    OcrMissing,
    #[error("não é possível gerar PDF/A: {0}")]
    ArchiveFonts(String),
    #[error("o nível PDF/A-1b não permite transparência")]
    ArchiveTransparency,
    #[error("não foi possível assinar ou validar: {0}")]
    Signature(String),
    #[error("não foi possível abrir o certificado: confira o arquivo e a senha")]
    CertificatePassword,
    #[error("o documento causou uma falha no motor de PDF e foi fechado")]
    EngineCrashed,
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
            PdfError::Save(_) => "salvar",
            PdfError::NeedsDestination => "falta_destino",
            PdfError::AlreadyExists => "ja_existe",
            PdfError::ProtectedDocument => "protegido",
            PdfError::NotOwner => "senha_proprietario",
            PdfError::OwnerPasswordRequired => "falta_senha_proprietario",
            PdfError::CropTooLarge => "corte_grande",
            PdfError::ReferenceNotFound => "pdf_de_referencia",
            PdfError::ProtectedReference => "dados_protegido",
            PdfError::InvalidRange => "intervalo",
            PdfError::PrintForbidden => "impressao_proibida",
            PdfError::InvalidImage => "imagem_invalida",
            PdfError::InvalidLink => "link_invalido",
            PdfError::FieldName => "nome_campo",
            PdfError::Vault => "cofre",
            PdfError::Convert(_) => "converter",
            PdfError::ConverterMissing => "sem_conversor",
            PdfError::OcrMissing => "sem_ocr",
            PdfError::ArchiveFonts(_) => "pdfa_fontes",
            PdfError::ArchiveTransparency => "pdfa_transparencia",
            PdfError::Signature(_) => "assinatura",
            PdfError::CertificatePassword => "certificado_senha",
            PdfError::EngineCrashed => "motor_falhou",
            PdfError::Other(_) => "outro",
        }
    }

    /// Código e conteúdo, para levar o erro de um processo a outro.
    pub fn to_parts(&self) -> (String, Option<String>) {
        let conteudo = match self {
            PdfError::Library(s)
            | PdfError::Open(s)
            | PdfError::Save(s)
            | PdfError::Convert(s)
            | PdfError::ArchiveFonts(s)
            | PdfError::Signature(s)
            | PdfError::Other(s) => Some(s.clone()),
            _ => None,
        };
        (self.code().to_string(), conteudo)
    }

    /// Refaz o erro a partir de [`PdfError::to_parts`].
    pub fn from_parts(code: &str, conteudo: Option<String>) -> Self {
        let s = conteudo.unwrap_or_default();
        match code {
            "biblioteca" => PdfError::Library(s),
            "senha_necessaria" => PdfError::PasswordRequired,
            "senha_incorreta" => PdfError::WrongPassword,
            "arquivo_nao_encontrado" => PdfError::FileNotFound,
            "abrir" => PdfError::Open(s),
            "documento_desconhecido" => PdfError::UnknownDocument,
            "pagina_inexistente" => PdfError::PageOutOfRange,
            "salvar" => PdfError::Save(s),
            "falta_destino" => PdfError::NeedsDestination,
            "ja_existe" => PdfError::AlreadyExists,
            "protegido" => PdfError::ProtectedDocument,
            "senha_proprietario" => PdfError::NotOwner,
            "falta_senha_proprietario" => PdfError::OwnerPasswordRequired,
            "corte_grande" => PdfError::CropTooLarge,
            "pdf_de_referencia" => PdfError::ReferenceNotFound,
            "dados_protegido" => PdfError::ProtectedReference,
            "intervalo" => PdfError::InvalidRange,
            "impressao_proibida" => PdfError::PrintForbidden,
            "imagem_invalida" => PdfError::InvalidImage,
            "link_invalido" => PdfError::InvalidLink,
            "nome_campo" => PdfError::FieldName,
            "cofre" => PdfError::Vault,
            "converter" => PdfError::Convert(s),
            "sem_conversor" => PdfError::ConverterMissing,
            "sem_ocr" => PdfError::OcrMissing,
            "pdfa_fontes" => PdfError::ArchiveFonts(s),
            "pdfa_transparencia" => PdfError::ArchiveTransparency,
            "assinatura" => PdfError::Signature(s),
            "certificado_senha" => PdfError::CertificatePassword,
            "motor_falhou" => PdfError::EngineCrashed,
            _ => PdfError::Other(s),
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
