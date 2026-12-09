// SPDX-License-Identifier: GPL-3.0-or-later
// Acha no documento o trecho a que um apontamento da IA se refere, para destacá-lo.
import { api, type Rect } from "../api";

const limpar = (s: string) =>
  s
    .replace(/[*_`#>]/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .replace(/^[-•–:;,.\s]+|[-–:;,.\s]+$/g, "");

/** Textos a tentar, do mais preciso ao mais genérico. */
export function candidatos(trecho: string, contexto: string): string[][] {
  const lista: string[][] = [];
  const add = (...partes: string[]) => {
    const p = partes.map(limpar).filter((s) => s.length >= 3);
    if (p.length) lista.push(p);
  };
  if (trecho) add(trecho);
  const ctx = limpar(contexto);
  if (ctx) {
    // Valor depois do último ":" ("CNPJ: 71.832.679/0001-23").
    const valor = ctx.includes(":") ? ctx.slice(ctx.lastIndexOf(":") + 1) : ctx;
    add(valor);
    const partes = valor.split(/[;,]| e | ou /);
    if (partes.length > 1) add(...partes);
    // E-mails, números, datas e documentos são fáceis de reencontrar.
    const marcantes = ctx.match(/[\w.+-]+@[\w.-]+\.\w+|\d[\d./-]{3,}\d/g);
    if (marcantes) add(...marcantes);
    add(ctx);
    const palavras = ctx.split(" ");
    for (const n of [5, 4, 3]) if (palavras.length > n) add(palavras.slice(-n).join(" "));
  }
  return lista;
}

/**
 * Página e áreas do trecho citado, procurado só nas páginas citadas (base 0).
 * Devolve null quando nada é encontrado; quem chama então só leva à página.
 */
export async function localizarCitacao(
  docId: number,
  paginas: number[],
  trecho: string,
  contexto: string,
): Promise<{ page: number; rects: Rect[] } | null> {
  const cache = new Map<string, Map<number, Rect[]>>();
  const buscar = async (termo: string) => {
    const chave = termo.toLowerCase();
    let porPagina = cache.get(chave);
    if (!porPagina) {
      porPagina = new Map();
      try {
        const r = await api.pesquisar(docId, termo);
        for (const h of r.hits) {
          if (!paginas.includes(h.page)) continue;
          porPagina.set(h.page, [...(porPagina.get(h.page) ?? []), ...h.rects]);
        }
      } catch {
        // Termo inválido para a busca: segue para o próximo.
      }
      cache.set(chave, porPagina);
    }
    return porPagina;
  };
  for (const partes of candidatos(trecho, contexto)) {
    const achados = new Map<number, Rect[]>();
    for (const termo of partes)
      for (const [p, r] of await buscar(termo)) achados.set(p, [...(achados.get(p) ?? []), ...r]);
    // A primeira página citada que tiver o trecho.
    for (const p of paginas) {
      const rects = achados.get(p);
      if (rects?.length) return { page: p, rects };
    }
  }
  return null;
}
