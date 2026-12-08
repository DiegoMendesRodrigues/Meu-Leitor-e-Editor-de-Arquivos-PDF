// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import { frases, frasesDaSelecao } from "./LeituraVoz";
import type { Rect } from "../api";

const trecho = (text: string, n: number) => ({ text, rect: [n, n, 1, 1] as Rect }) as never;

describe("frases para a leitura em voz alta", () => {
  it("junta os trechos e separa nas pontuações", () => {
    const lista = frases([trecho("Olá,", 1), trecho("mundo.", 2), trecho("Tudo bem?", 3)]);
    expect(lista.map((f) => f.texto)).toEqual(["Olá, mundo.", "Tudo bem?"]);
    expect(lista[0].rects).toEqual([
      [1, 1, 1, 1],
      [2, 2, 1, 1],
    ]);
  });

  it("une a palavra cortada por hífen no fim da linha", () => {
    expect(frases([trecho("docu-", 1), trecho("mento.", 2)])[0].texto).toBe("documento.");
  });

  it("divide a seleção em frases que destacam a área marcada", () => {
    const rects: Rect[] = [[0, 0, 5, 5]];
    const lista = frasesDaSelecao({ texto: "Primeira frase. Segunda\nlinha-\nquebrada!", page: 0, rects });
    expect(lista.map((f) => f.texto)).toEqual(["Primeira frase.", "Segunda linhaquebrada!"]);
    expect(lista.every((f) => f.rects === rects)).toBe(true);
  });
});
