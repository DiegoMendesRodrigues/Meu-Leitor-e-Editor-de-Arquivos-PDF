// SPDX-License-Identifier: GPL-3.0-or-later
// Edição da árvore de marcadores. Cada item é achado pelo caminho de índices
// desde a raiz; as funções devolvem uma árvore nova, sem alterar a recebida.
import type { OutlineItem } from "../api";

export type Caminho = number[];

function mapear(itens: OutlineItem[], caminho: Caminho, f: (lista: OutlineItem[], i: number) => OutlineItem[]): OutlineItem[] {
  const [i, ...resto] = caminho;
  if (i === undefined || i < 0 || i >= itens.length) return itens;
  if (resto.length === 0) return f(itens, i);
  return itens.map((item, j) => (j === i ? { ...item, children: mapear(item.children, resto, f) } : item));
}

/** Acrescenta no nível de cima, antes do primeiro marcador de página maior. */
export function inserir(itens: OutlineItem[], novo: OutlineItem): { itens: OutlineItem[]; caminho: Caminho } {
  const pos = itens.findIndex((m) => m.page !== null && novo.page !== null && m.page > novo.page);
  const i = pos < 0 ? itens.length : pos;
  return { itens: [...itens.slice(0, i), novo, ...itens.slice(i)], caminho: [i] };
}

export function renomear(itens: OutlineItem[], caminho: Caminho, titulo: string): OutlineItem[] {
  return mapear(itens, caminho, (lista, i) => lista.map((m, j) => (j === i ? { ...m, title: titulo } : m)));
}

export function mudarPagina(itens: OutlineItem[], caminho: Caminho, pagina: number): OutlineItem[] {
  return mapear(itens, caminho, (lista, i) => lista.map((m, j) => (j === i ? { ...m, page: pagina } : m)));
}

/** Remove o marcador; os filhos sobem para o lugar dele. */
export function remover(itens: OutlineItem[], caminho: Caminho): OutlineItem[] {
  return mapear(itens, caminho, (lista, i) => [...lista.slice(0, i), ...lista[i]!.children, ...lista.slice(i + 1)]);
}

/** Troca de lugar com o vizinho de cima (-1) ou de baixo (+1). */
export function mover(itens: OutlineItem[], caminho: Caminho, direcao: -1 | 1): OutlineItem[] {
  return mapear(itens, caminho, (lista, i) => {
    const j = i + direcao;
    if (j < 0 || j >= lista.length) return lista;
    const nova = [...lista];
    [nova[i], nova[j]] = [nova[j]!, nova[i]!];
    return nova;
  });
}
