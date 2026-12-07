// SPDX-License-Identifier: GPL-3.0-or-later
// Todos os textos da interface ficam em pt-BR.json. A interface é só em pt-BR.
import textos from "./pt-BR.json";

export type Chave = keyof typeof textos;

export function t(chave: Chave, params?: Record<string, string | number>): string {
  let s: string = textos[chave] ?? chave;
  if (params) {
    for (const [k, v] of Object.entries(params)) {
      s = s.replaceAll(`{${k}}`, String(v));
    }
  }
  return s;
}

export function temChave(chave: string): chave is Chave {
  return chave in textos;
}

export const FUSO = "America/Sao_Paulo";

const fmtData = new Intl.DateTimeFormat("pt-BR", {
  timeZone: FUSO,
  dateStyle: "short",
  timeStyle: "short",
});

const fmtNumero = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 1 });

/** Data e hora no fuso de São Paulo, ex.: "07/12/2026, 15:30". */
export function formatarData(d: Date | number): string {
  return fmtData.format(d);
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
