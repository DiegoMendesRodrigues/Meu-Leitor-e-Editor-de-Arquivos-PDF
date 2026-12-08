// SPDX-License-Identifier: GPL-3.0-or-later
// Tipos da edição de conteúdo, formulários e assinaturas (espelham o Rust).
import type { Rect } from "../api";

export interface EstiloTexto {
  font: string;
  bold: boolean;
  italic: boolean;
  size: number;
  color: string;
}

export interface Trecho {
  text: string;
  color: string;
  bold: boolean;
  italic: boolean;
  underline: boolean;
}

export type Assinatura =
  | { kind: "draw"; strokes: number[][] }
  | { kind: "typed"; name: string }
  | { kind: "image"; path?: string | null; data?: number[] | null };

export interface Modelo {
  id: number;
  nome: string;
  assinatura: Assinatura;
}

export type Conteudo =
  | { type: "addText"; page: number; rect: Rect; runs: Trecho[]; font: string; size: number; rotate: number }
  | { type: "editText"; page: number; index: number; runs: Trecho[]; size?: number; font?: string; rotate: number }
  | { type: "transform"; page: number; index: number; dx?: number; dy?: number; rotate?: number }
  | { type: "addImage"; page: number; rect: Rect; path: string }
  | { type: "editImage"; page: number; index: number; rect?: Rect; path?: string; delete?: boolean }
  | {
      type: "stamps";
      pages: number[];
      stamps: { position: string; text: string }[];
      style: EstiloTexto;
      margin: number;
      firstNumber: number;
      date: string;
    }
  | { type: "watermark"; pages: number[]; text: string; style: EstiloTexto; opacity: number; angle: number; position: string }
  | { type: "moveImage"; page: number; index: number; to: number; rect: import("../api").Rect }
  | { type: "textLayer"; pages: [number, import("../api").Palavra[]][]; visible: boolean }
  | { type: "sign"; page: number; rect: Rect; signature: Assinatura; color: string };

export interface ObjetoPagina {
  index: number;
  kind: "text" | "image" | "block";
  rect: Rect;
  text: string;
  size: number;
  font: string;
  color: string;
  bold: boolean;
  italic: boolean;
  underline: boolean;
}

export type TipoCampo = "text" | "checkbox" | "radio" | "choice" | "signature";

export interface Campo {
  name: string;
  kind: TipoCampo;
  page: number;
  rect: Rect;
  value: string;
  onValue: string;
  options: string[];
  required: boolean;
  readOnly: boolean;
  multiline: boolean;
}

export interface NovoCampo {
  page: number;
  rect: Rect;
  kind: TipoCampo;
  name: string;
  required: boolean;
  multiline: boolean;
  value: string;
  options: string[];
  calculation: { op: string; fields: string[] } | null;
}

export const FONTES = [
  "Arial",
  "Times New Roman",
  "Courier New",
  "Calibri",
  "Cambria",
  "Roboto",
  "Open Sans",
  "Lato",
  "Montserrat",
  "Noto Sans",
  "Noto Serif",
  "Merriweather",
  "Dancing Script",
];
