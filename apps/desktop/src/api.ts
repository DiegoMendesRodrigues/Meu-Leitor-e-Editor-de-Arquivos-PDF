// SPDX-License-Identifier: GPL-3.0-or-later
// Ponte com o processo principal (Rust). Os tipos espelham crates/pdf-core/src/types.rs.
import { invoke, type Channel } from "@tauri-apps/api/core";

export interface MensagemIA {
  papel: "user" | "assistant";
  texto: string;
}

export interface DadoSensivel {
  page: number;
  kind: string;
  text: string;
  rects: Rect[];
}

/** Conferência da cópia PDF/A (veraPDF) ou PDF/X (verificações próprias). */
export type Validacao =
  | { tipo: "verapdf"; aprovado: boolean; falhas: string[] }
  | { tipo: "proprio"; problemas: string[] }
  | { tipo: "semValidador" };

/** IA local: Ollama instalado, servidor aberto e modelo baixado. */
export interface SituacaoLocal {
  instalado: boolean;
  servidor: boolean;
  modelos: string[];
  modeloPronto: boolean;
}
export interface RecomendacaoLocal {
  memoriaGb: number;
  videoGb: number | null;
  modelo: string;
  tamanhoGb: number;
  fraco: boolean;
}
export interface ProgressoLocal {
  etapa: "instalador" | "instalando" | "modelo";
  feito: number;
  total: number;
}

export interface Problema {
  code: string;
  severity?: "erro" | "aviso";
  count: number;
}

export interface Marca {
  id: number;
  role: string;
  depth: number;
  alt: string | null;
  page: number | null;
  text: string;
  rect: Rect | null;
}

export type Padrao = "pdfa" | "pdfx1a" | "pdfx4";

/** `[x, y, largura, altura]` em pontos, página sem rotação, origem no topo. */
import type { Assinatura, Campo, Conteudo, Modelo, NovoCampo, ObjetoPagina } from "./edicao/tipos";
import type { Provedor } from "./ia/provedor";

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
  /** Muda a cada alteração. */
  revision: number;
  modified: boolean;
  canUndo: boolean;
  canRedo: boolean;
  protected: boolean;
  /** Aberto depois de reparado (o arquivo estava danificado). */
  repaired: boolean;
  signed: boolean;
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
  index: number;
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
  /** Arquivos passados ao executável, na ordem. */
  arquivosIniciais: string[];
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

export type OrigemPagina =
  | { from: "doc"; page: number; rotate: number }
  | { from: "file"; file: number; page: number; rotate: number }
  | { from: "blank"; width: number; height: number };

export type TipoAnotacao = "highlight" | "underline" | "strikeOut" | "note" | "ink" | "square" | "circle";

export interface NovaAnotacao {
  page: number;
  kind: TipoAnotacao;
  rects: Rect[];
  strokes: number[][];
  color: string;
  contents: string;
  author: string;
  date: string;
}

export type Operacao =
  | { type: "arrange"; pages: OrigemPagina[]; files: string[] }
  | { type: "rotate"; pages: number[]; degrees: number }
  | { type: "crop"; pages: number[]; top: number; right: number; bottom: number; left: number }
  | { type: "annotate"; annotation: NovaAnotacao }
  | { type: "deleteAnnotation"; page: number; index: number }
  | { type: "compress"; dpi: number; quality: number }
  | { type: "link"; page: number; rects: Rect[]; underline: boolean; url: string; target: number | null }
  | { type: "fill"; values: [string, string][] }
  | { type: "createField"; field: NovoCampo }
  | { type: "deleteField"; name: string }
  | { type: "content"; content: Conteudo }
  | { type: "redact"; areas: [number, Rect][]; black: boolean }
  | { type: "describe"; title: string; language: string }
  | { type: "autoTag" }
  | { type: "editTag"; id: number; role: string | null; alt: string | null; shift: number }
  | { type: "sanitize"; comments: boolean }
  | { type: "outline"; items: OutlineItem[] };

export interface Protecao {
  openPassword: string;
  ownerPassword: string;
  print: boolean;
  copy: boolean;
  modify: boolean;
  annotate: boolean;
}

export type Formato =
  | "png" | "jpg" | "tiff" | "txt" | "html" | "rtf" | "docx" | "docxFlow" | "docxWord" | "doc" | "xlsx" | "pptx";

export interface Palavra {
  text: string;
  /** Na página como é exibida. */
  rect: Rect;
  confidence: number;
  line: number;
}

export type NivelPdfa = "a1b" | "a2b" | "a3b" | "x1a" | "x4";

export const NOME_NIVEL: Record<NivelPdfa, string> = {
  a1b: "PDF/A-1b",
  a2b: "PDF/A-2b",
  a3b: "PDF/A-3b",
  x1a: "PDF/X-1a",
  x4: "PDF/X-4",
};

export interface Tratamento {
  crop: boolean;
  mode: "color" | "gray" | "blackWhite";
}

export interface Achado {
  code: string;
  count: number;
}

export interface CertificadoSistema {
  thumbprint: string;
  name: string;
  issuer: string;
  expires: string;
}

export interface PedidoAssinatura {
  signer: { kind: "pfx"; path: string; password: string } | { kind: "store"; thumbprint: string }
    | { kind: "token"; library: string; pin: string; id: string };
  reason: string;
  location: string;
  date: string;
  shownDate: string;
  place: [number, Rect] | null;
  timestampUrl: string | null;
  longTerm: boolean;
}

export interface RelatorioAssinatura {
  name: string;
  issuer: string;
  date: string | null;
  reason: string | null;
  intact: boolean;
  wholeFile: boolean;
  trusted: boolean | null;
  trustDetail: string;
  icpBrasil: boolean;
  expired: boolean;
  problem: string | null;
  timestamp: { date: string; authority: string; trusted: boolean | null } | null;
  longTerm: boolean;
}

export interface Diferenca {
  kind: "added" | "removed" | "changed" | "format" | "image" | "look";
  before: string;
  after: string;
  old: [number, Rect][];
  new: [number, Rect][];
}

export interface Comparacao {
  differences: Diferenca[];
  oldSizes: [number, number][];
  newSizes: [number, number][];
}

/** Erro vindo do Rust: `code` é estável, `detail` é técnico. */
export interface ErroPdf {
  code: string;
  detail: string;
}

export type OrigemVersao = "automatica" | "manual" | "restauracao" | "nuvem";

export interface Versao {
  id: string;
  documento: string;
  pai: string | null;
  sequencia: number;
  criadaEm: number;
  descricao: string;
  sha256: string;
  tamanho: number;
  origem: OrigemVersao;
  atual: boolean;
}

export interface PoliticaVersoes {
  automatica: boolean;
  maxVersoes: number;
}

export interface Historico {
  versoes: Versao[];
  politica: PoliticaVersoes;
  limiteExcedido: boolean;
  bytes: number;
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
  editar: (id: number, operacao: Operacao) => invoke<DocumentInfo>("editar", { id, operacao }),
  historico: (id: number, refazer: boolean) => invoke<DocumentInfo>("historico", { id, refazer }),
  salvar: (id: number, destino: string | null) => invoke<DocumentInfo>("salvar", { id, destino }),
  proteger: (id: number, protecao: Protecao | null) => invoke<DocumentInfo>("proteger", { id, protecao }),
  removerProtecao: (id: number, senha: string) => invoke<DocumentInfo>("remover_protecao", { id, senha }),
  extrair: (id: number, paginas: number[], destino: string) => invoke<void>("extrair", { id, paginas, destino }),
  dividir: (id: number, aCada: number, pasta: string) => invoke<number>("dividir", { id, aCada, pasta }),
  juntar: (arquivos: string[], destino: string) => invoke<void>("juntar", { arquivos, destino }),
  paginasDoArquivo: (caminho: string) => invoke<number>("paginas_do_arquivo", { caminho }),
  objetosPagina: (id: number, pagina: number) => invoke<ObjetoPagina[]>("objetos_pagina", { id, pagina }),
  campos: (id: number) => invoke<Campo[]>("campos", { id }),
  exportarDados: (id: number, destino: string) => invoke<void>("exportar_dados", { id, destino }),
  exportar: (id: number, formato: Formato, paginas: string, dpi: number, destino: string) =>
    invoke<number>("exportar", { id, formato, paginas, dpi, destino }),
  reconhecer: (id: number, paginas: number[]) => invoke<[number, Palavra[]][]>("reconhecer", { id, paginas }),
  salvarPdfa: (id: number, nivel: NivelPdfa, destino: string) => invoke<void>("salvar_pdfa", { id, nivel, destino }),
  validarPadrao: (nivel: NivelPdfa, caminho: string) => invoke<Validacao>("validar_padrao", { nivel, caminho }),
  criarPdf: (arquivos: string[], tratamento: Tratamento | null, destino: string) =>
    invoke<void>("criar_pdf", { arquivos, tratamento, destino }),
  pdfDaWeb: (url: string, destino: string) => invoke<void>("pdf_da_web", { url, destino }),
  iaTemChave: (provedor: Provedor) => invoke<boolean>("ia_tem_chave", { provedor }),
  iaLocalSituacao: (endereco: string, modelo: string) => invoke<SituacaoLocal>("ia_local_situacao", { endereco, modelo }),
  iaLocalRecomendar: () => invoke<RecomendacaoLocal>("ia_local_recomendar"),
  iaLocalInstalar: (canal: Channel<ProgressoLocal>) => invoke<void>("ia_local_instalar", { canal }),
  iaLocalAbrir: () => invoke<void>("ia_local_abrir"),
  iaLocalBaixar: (endereco: string, modelo: string, canal: Channel<ProgressoLocal>) =>
    invoke<void>("ia_local_baixar", { endereco, modelo, canal }),
  iaLocalCancelar: () => invoke<void>("ia_local_cancelar"),
  iaSalvarChave: (provedor: Provedor, chave: string) => invoke<void>("ia_salvar_chave", { provedor, chave }),
  iaCancelar: () => invoke<void>("ia_cancelar"),
  iaPerguntar: (provedor: Provedor, idioma: string, id: number, mensagens: MensagemIA[], canal: Channel<string>) =>
    invoke<void>("ia_perguntar", { provedor, idioma, id, mensagens, canal }),
  iaSensiveis: (provedor: Provedor, id: number) => invoke<DadoSensivel[]>("ia_sensiveis", { provedor, id }),
  textoDocumento: (id: number) => invoke<string[]>("texto_documento", { id }),
  dadosSensiveis: (id: number) => invoke<DadoSensivel[]>("dados_sensiveis", { id }),
  acessibilidade: (id: number) => invoke<Problema[]>("acessibilidade", { id }),
  marcacao: (id: number) => invoke<Marca[]>("marcacao", { id }),
  padroes: (id: number, padrao: Padrao) => invoke<Problema[]>("padroes", { id, padrao }),
  verificarSeguranca: (id: number) => invoke<Achado[]>("verificar_seguranca", { id }),
  certificados: () => invoke<CertificadoSistema[]>("certificados"),
  certificadosToken: (biblioteca: string) => invoke<CertificadoSistema[]>("certificados_token", { biblioteca }),
  temVozNeural: () => invoke<boolean>("tem_voz_neural"),
  sintetizar: (texto: string, velocidade: number) => invoke<ArrayBuffer>("sintetizar", { texto, velocidade }),
  assinar: (id: number, pedido: PedidoAssinatura, destino: string) => invoke<void>("assinar", { id, pedido, destino }),
  validarAssinaturas: (id: number) => invoke<RelatorioAssinatura[]>("validar_assinaturas", { id }),
  comparar: (original: number, novo: number) => invoke<Comparacao>("comparar", { original, novo }),
  relatorioComparacao: (original: number, novo: number, destino: string) =>
    invoke<void>("relatorio_comparacao", { original, novo, destino }),
  listarAssinaturas: () => invoke<Modelo[]>("listar_assinaturas"),
  salvarAssinatura: (nome: string, assinatura: Assinatura) => invoke<void>("salvar_assinatura", { nome, assinatura }),
  removerAssinatura: (id: number) => invoke<void>("remover_assinatura", { id }),
  listarRecentes: () => invoke<Recente[]>("listar_recentes"),
  removerRecente: (caminho: string) => invoke<void>("remover_recente", { caminho }),
  guardarPagina: (caminho: string, pagina: number) => invoke<void>("guardar_pagina", { caminho, pagina }),
  versoesListar: (caminho: string) => invoke<Historico>("versoes_listar", { caminho }),
  versoesCriar: (caminho: string, descricao: string) => invoke<Versao | null>("versoes_criar", { caminho, descricao }),
  versoesRestaurar: (id: string, caminho: string) => invoke<Versao | null>("versoes_restaurar", { id, caminho }),
  versoesExcluir: (id: string) => invoke<void>("versoes_excluir", { id }),
  versoesExportar: (id: string, destino: string) => invoke<void>("versoes_exportar", { id, destino }),
  versoesCopia: (id: string, nome: string) => invoke<string>("versoes_copia", { id, nome }),
  versoesPolitica: (politica: PoliticaVersoes) => invoke<void>("versoes_politica", { politica }),
};

const BASE_IMAGEM = navigator.userAgent.includes("Windows")
  ? "http://pdfpage.localhost"
  : "pdfpage://localhost";

/** Endereço da imagem da página, renderizada com `larguraPx` pixels de largura. */
export function urlPagina(doc: number, pagina: number, larguraPx: number, revisao: number): string {
  return `${BASE_IMAGEM}/${doc}/${pagina}/${Math.max(16, Math.round(larguraPx))}?r=${revisao}`;
}
