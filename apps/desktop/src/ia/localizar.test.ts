// SPDX-License-Identifier: GPL-3.0-or-later
import { beforeEach, describe, expect, it, vi } from "vitest";

const pesquisar = vi.fn();
vi.mock("../api", () => ({ api: { pesquisar: (...a: unknown[]) => pesquisar(...a) } }));

const { candidatos, localizarCitacao } = await import("./localizar");

describe("candidatos de busca de uma citação", () => {
  it("tenta primeiro o trecho copiado pela IA", () => {
    expect(candidatos("trinta dias", "")[0]).toEqual(["trinta dias"]);
  });

  it("extrai o valor depois dos dois-pontos e os dados marcantes", () => {
    const lista = candidatos("", "**CNPJ:** 71.832.679/0001-23");
    expect(lista[0]).toEqual(["71.832.679/0001-23"]);
    expect(lista.flat()).toContain("71.832.679/0001-23");
  });

  it("descarta textos curtos demais", () => {
    expect(candidatos("ab", "")).toEqual([]);
  });
});

describe("localizarCitacao", () => {
  beforeEach(() => pesquisar.mockReset());

  it("devolve a primeira página citada onde o trecho aparece", async () => {
    pesquisar.mockResolvedValue({
      hits: [
        { page: 0, rects: [[1, 1, 1, 1]] },
        { page: 4, rects: [[2, 2, 2, 2]] },
      ],
    });
    expect(await localizarCitacao(1, [4], "prazo", "")).toEqual({ page: 4, rects: [[2, 2, 2, 2]] });
  });

  it("devolve null quando nada é achado nas páginas citadas", async () => {
    pesquisar.mockResolvedValue({ hits: [{ page: 9, rects: [[1, 1, 1, 1]] }] });
    expect(await localizarCitacao(1, [0, 1], "prazo", "")).toBeNull();
  });
});
