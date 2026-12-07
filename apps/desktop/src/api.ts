// SPDX-License-Identifier: GPL-3.0-or-later
// Ponte com o processo principal (Rust). Os tipos espelham crates/pdf-core/src/types.rs.
import { invoke } from "@tauri-apps/api/core";

/** `[x, y, largura, altura]` em pontos, página sem rotação, origem no topo. */
export type Rect = [number, number, number, number];

export interface PageSize {
  width: number;
  height: number;
  rotation: 0 | 90 | 180 | 270;
}

export interface OutlineItem {
  title: string;
  page: number | null;
  children: OutlineItem[];
}

export interface AttachmentInfo {
  index: number;
  name: string;
  size: number;
}

export interface DocumentInfo {
  id: number;
  path: string;
  fileName: string;
  title: string | null;
  author: string | null;
  subject: string | null;
  creator: string | null;
  producer: string | null;
  creationDate: string | null;
  modificationDate: string | null;
  pdfa: string | null;
  fileSize: number;
  pages: PageSize[];
  outline: OutlineItem[];
  attachments: AttachmentInfo[];
  /** Só em FDF/XFDF: itens que não puderam ser aplicados. */
  ignoredData: number | null;
}

export interface TextSpan {
  text: string;
  rect: Rect;
}

export interface PageLink {
  rect: Rect;
  page: number | null;
  uri: string | null;
}

export interface AnnotationInfo {
  page: number;
  kind: string;
  contents: string | null;
  author: string | null;
  modified: string | null;
  rect: Rect | null;
}

export interface SearchHit {
  page: number;
  rects: Rect[];
  before: string;
  matched: string;
  after: string;
}

export interface SearchResult {
  hits: SearchHit[];
  truncated: boolean;
}

export interface Recente {
  caminho: string;
  nome: string;
  paginas: number;
  ultimaPagina: number;
  abertoEm: number;
  existe: boolean;
}

export interface EstadoInicial {
  erroMotor: string | null;
  arquivoInicial: string | null;
  versao: string;
}

export interface TrabalhoImpressao {
  /** Ex.: "1-3, 5". Vazio imprime tudo. */
  paginas: string;
  porFolha: number;
  anotacoes: boolean;
  /** Os três campos abaixo só valem no Linux. */
  impressora: string | null;
  copias: number;
  frenteVerso: boolean;
}

/** Erro vindo do Rust: `code` é estável, `detail` é técnico. */
export interface ErroPdf {
  code: string;
  detail: string;
}

export function ehErroPdf(e: unknown): e is ErroPdf {
  return typeof e === "object" && e !== null && "code" in e;
}

export const api = {
  estadoInicial: () => invoke<EstadoInicial>("estado_inicial"),
  abrir: (caminho: string, senha?: string, pdf?: string) =>
    invoke<{ documento: DocumentInfo; ultimaPagina: number }>("abrir_documento", { caminho, senha, pdf }),
  fechar: (id: number) => invoke<void>("fechar_documento", { id }),
  textoPagina: (id: number, pagina: number) => invoke<TextSpan[]>("texto_pagina", { id, pagina }),
  linksPagina: (id: number, pagina: number) => invoke<PageLink[]>("links_pagina", { id, pagina }),
  anotacoes: (id: number) => invoke<AnnotationInfo[]>("anotacoes", { id }),
  pesquisar: (id: number, termo: string) => invoke<SearchResult>("pesquisar", { id, termo }),
  salvarAnexo: (id: number, indice: number, destino: string) =>
    invoke<void>("salvar_anexo", { id, indice, destino }),
  imprimir: (id: number, nome: string, trabalho: TrabalhoImpressao) =>
    invoke<boolean>("imprimir", { id, nome, trabalho }),
  listarImpressoras: () => invoke<string[]>("listar_impressoras"),
  listarRecentes: () => invoke<Recente[]>("listar_recentes"),
  removerRecente: (caminho: string) => invoke<void>("remover_recente", { caminho }),
  guardarPagina: (caminho: string, pagina: number) => invoke<void>("guardar_pagina", { caminho, pagina }),
};

const BASE_IMAGEM = navigator.userAgent.includes("Windows")
  ? "http://pdfpage.localhost"
  : "pdfpage://localhost";

/** Endereço da imagem da página, renderizada com `larguraPx` pixels de largura. */
export function urlPagina(doc: number, pagina: number, larguraPx: number): string {
  return `${BASE_IMAGEM}/${doc}/${pagina}/${Math.max(16, Math.round(larguraPx))}`;
}
