// SPDX-License-Identifier: GPL-3.0-or-later
//! Tipos trocados com a interface. Coordenadas sempre em pontos PDF, no espaço
//! da página **sem rotação**, com origem no canto superior esquerdo
//! (`[x, y, largura, altura]`). A interface aplica a rotação da página.


pub type Rect = [f32; 4];

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSize {
    /// Largura sem rotação, em pontos.
    pub width: f32,
    /// Altura sem rotação, em pontos.
    pub height: f32,
    /// Rotação intrínseca da página: 0, 90, 180 ou 270 graus (sentido horário).
    pub rotation: u16,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineItem {
    pub title: String,
    /// Página de destino (base 0), se o marcador aponta para este documento.
    pub page: Option<u32>,
    pub children: Vec<OutlineItem>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentInfo {
    pub index: u32,
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentInfo {
    pub id: u32,
    pub path: String,
    pub file_name: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
    /// Datas no formato bruto do PDF (`D:AAAAMMDDHHmmSS...`); a interface formata.
    pub creation_date: Option<String>,
    pub modification_date: Option<String>,
    /// Conformidade PDF/A **declarada** pelo arquivo (ex.: "PDF/A-2b"). Não é validação.
    pub pdfa: Option<String>,
    pub file_size: u64,
    pub pages: Vec<PageSize>,
    pub outline: Vec<OutlineItem>,
    pub attachments: Vec<AttachmentInfo>,
    /// Preenchido quando o arquivo aberto é um FDF/XFDF: quantos itens dele
    /// não puderam ser aplicados.
    pub ignored_data: Option<u32>,
    /// Muda a cada alteração; a interface usa para recarregar imagens e textos.
    pub revision: u32,
    pub modified: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Protegido por senha ou restrições: precisa remover a proteção para editar.
    pub protected: bool,
    /// Aberto depois de reparado pelo qpdf (o arquivo estava danificado).
    #[serde(default)]
    pub repaired: bool,
    /// Há assinatura digital, que deixa de valer ao salvar alterações.
    pub signed: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextSpan {
    pub text: String,
    pub rect: Rect,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageLink {
    pub rect: Rect,
    /// Página de destino (base 0) para links internos.
    pub page: Option<u32>,
    /// Endereço para links externos.
    pub uri: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationInfo {
    pub page: u32,
    /// Posição na lista de anotações da página (usada para excluir).
    pub index: u32,
    /// Tipo da anotação (nome técnico; a interface traduz).
    pub kind: String,
    pub contents: Option<String>,
    pub author: Option<String>,
    pub modified: Option<String>,
    pub rect: Option<Rect>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub page: u32,
    pub rects: Vec<Rect>,
    /// Trecho ao redor da ocorrência, para a lista de resultados.
    pub before: String,
    pub matched: String,
    pub after: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub hits: Vec<SearchHit>,
    /// `true` se a busca parou no limite de ocorrências.
    pub truncated: bool,
}
