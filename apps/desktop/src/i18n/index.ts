// SPDX-License-Identifier: GPL-3.0-or-later
// Textos da interface em seis idiomas. pt-BR.json é a referência: as chaves
// dos outros arquivos são as mesmas (o teste confere). Ao abrir, vale o idioma
// escolhido pelo usuário ou, sem escolha, o do sistema; fora dos seis, inglês.
import ptBR from "./pt-BR.json";
import ptPT from "./pt-PT.json";
import en from "./en.json";
import es from "./es.json";
import fr from "./fr.json";
import de from "./de.json";

export type Chave = keyof typeof ptBR;
export type Idioma = "pt-BR" | "pt-PT" | "en" | "es" | "fr" | "de";

export const IDIOMAS: { id: Idioma; nome: string }[] = [
  { id: "pt-BR", nome: "Português (Brasil)" },
  { id: "pt-PT", nome: "Português (Portugal)" },
  { id: "en", nome: "English" },
  { id: "es", nome: "Español" },
  { id: "fr", nome: "Français" },
  { id: "de", nome: "Deutsch" },
];

const TEXTOS: Record<Idioma, Partial<Record<Chave, string>>> = { "pt-BR": ptBR, "pt-PT": ptPT, en, es, fr, de };
const PREFERENCIA = "idioma";

/** Escolhe entre os idiomas do aplicativo a partir das preferências do sistema. */
export function idiomaDoSistema(preferidos: readonly string[]): Idioma {
  for (const p of preferidos) {
    const tag = p.replace("_", "-").toLowerCase();
    if (tag === "pt-br" || tag === "pt") return "pt-BR";
    if (tag.startsWith("pt-")) return "pt-PT";
    const base = tag.split("-")[0];
    if (base === "en" || base === "es" || base === "fr" || base === "de") return base;
  }
  return "en";
}

function inicial(): Idioma {
  const salvo = globalThis.localStorage?.getItem(PREFERENCIA);
  if (salvo && salvo in TEXTOS) return salvo as Idioma;
  const nav = globalThis.navigator;
  return idiomaDoSistema(nav?.languages?.length ? nav.languages : [nav?.language ?? "en"]);
}

let atual: Idioma = inicial();
const ouvintes = new Set<() => void>();

export function idioma(): Idioma {
  return atual;
}

/** Troca o idioma, guarda a escolha e avisa quem acompanha. */
export function mudarIdioma(novo: Idioma) {
  if (!(novo in TEXTOS)) return;
  atual = novo;
  globalThis.localStorage?.setItem(PREFERENCIA, novo);
  if (typeof document !== "undefined") document.documentElement.lang = novo;
  atualizarFormatos();
  ouvintes.forEach((f) => f());
}

export function aoMudarIdioma(f: () => void): () => void {
  ouvintes.add(f);
  return () => ouvintes.delete(f);
}

export function t(chave: Chave, params?: Record<string, string | number>): string {
  let s: string = TEXTOS[atual][chave] ?? ptBR[chave] ?? chave;
  if (params) {
    for (const [k, v] of Object.entries(params)) {
      s = s.replaceAll(`{${k}}`, String(v));
    }
  }
  return s;
}

export function temChave(chave: string): chave is Chave {
  return chave in ptBR;
}

/** Fuso de São Paulo para o português do Brasil; nos outros, o do sistema. */
export const FUSO = "America/Sao_Paulo";
const fuso = () => (atual === "pt-BR" ? FUSO : undefined);

let fmtData: Intl.DateTimeFormat;
let fmtDia: Intl.DateTimeFormat;
let fmtNumero: Intl.NumberFormat;
function atualizarFormatos() {
  fmtData = new Intl.DateTimeFormat(atual, { timeZone: fuso(), dateStyle: "short", timeStyle: "short" });
  fmtDia = new Intl.DateTimeFormat(atual, { timeZone: fuso() });
  fmtNumero = new Intl.NumberFormat(atual, { maximumFractionDigits: 1 });
}
atualizarFormatos();
if (typeof document !== "undefined") document.documentElement.lang = atual;

/** Data e hora, ex.: "07/12/2026, 15:30" em português do Brasil. */
export function formatarData(d: Date | number): string {
  return fmtData.format(d);
}

/** Só a data, ex.: "07/12/2026". */
export function formatarDia(d: Date | number): string {
  return fmtDia.format(d);
}

export function formatarNumero(n: number): string {
  return fmtNumero.format(n);
}

/** Converte data PDF (`D:AAAAMMDDHHmmSS+hh'mm'`) para Date. */
export function dataPdf(s: string | null | undefined): Date | null {
  if (!s) return null;
  const m = /^(?:D:)?(\d{4})(\d{2})?(\d{2})?(\d{2})?(\d{2})?(\d{2})?([Zz+-])?(\d{2})?'?(\d{2})?/.exec(s.trim());
  if (!m) return null;
  const [, a, mes = "01", d = "01", h = "00", min = "00", seg = "00", sinal, oh = "00", om = "00"] = m;
  let iso = `${a}-${mes}-${d}T${h}:${min}:${seg}`;
  if (sinal === "Z" || sinal === "z") iso += "Z";
  else if (sinal === "+" || sinal === "-") iso += `${sinal}${oh}:${om}`;
  const data = new Date(iso);
  return Number.isNaN(data.getTime()) ? null : data;
}

export function formatarTamanho(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${fmtNumero.format(bytes / 1024)} KB`;
  if (bytes < 1024 ** 3) return `${fmtNumero.format(bytes / 1024 ** 2)} MB`;
  return `${fmtNumero.format(bytes / 1024 ** 3)} GB`;
}
