// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import type { OutlineItem } from "../api";
import { inserir, mover, mudarPagina, remover, renomear } from "./marcadores";

const m = (title: string, page: number, children: OutlineItem[] = []): OutlineItem => ({ title, page, children });
const arvore = [m("A", 0, [m("A1", 1), m("A2", 2)]), m("B", 5)];

describe("marcadores", () => {
  it("insere na ordem das páginas", () => {
    const { itens, caminho } = inserir(arvore, m("Novo", 3));
    expect(itens.map((i) => i.title)).toEqual(["A", "Novo", "B"]);
    expect(caminho).toEqual([1]);
    expect(inserir(arvore, m("Fim", 9)).caminho).toEqual([2]);
  });

  it("renomeia e muda a página sem alterar a original", () => {
    const nova = mudarPagina(renomear(arvore, [0, 1], "Segunda"), [0, 1], 4);
    expect(nova[0]!.children[1]).toEqual(m("Segunda", 4));
    expect(arvore[0]!.children[1]!.title).toBe("A2");
  });

  it("remove e sobe os filhos", () => {
    expect(remover(arvore, [0]).map((i) => i.title)).toEqual(["A1", "A2", "B"]);
    expect(remover(arvore, [7])).toBe(arvore);
  });

  it("move dentro do mesmo nível", () => {
    expect(mover(arvore, [1], -1).map((i) => i.title)).toEqual(["B", "A"]);
    expect(mover(arvore, [0], -1)).toEqual(arvore);
    expect(mover(arvore, [0, 0], 1)[0]!.children.map((i) => i.title)).toEqual(["A2", "A1"]);
  });
});
