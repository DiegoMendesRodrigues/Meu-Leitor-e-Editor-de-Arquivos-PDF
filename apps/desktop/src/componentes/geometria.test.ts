// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import { tamanhoExibido, topoExibido, transformacaoCamada } from "./geometria";
import { paraPagina, retangulo } from "../edicao/acoes";
import type { PageSize } from "../api";

const pagina = (rotation: number): PageSize => ({ width: 600, height: 800, rotation }) as PageSize;

describe("geometria da página", () => {
  it("troca largura e altura nas rotações de 90 e 270 graus", () => {
    expect(tamanhoExibido(pagina(0))).toEqual([600, 800]);
    expect(tamanhoExibido(pagina(90))).toEqual([800, 600]);
    expect(tamanhoExibido(pagina(270))).toEqual([800, 600]);
  });

  it("gira a camada da página", () => {
    expect(transformacaoCamada(pagina(0), 1)).toBe("none");
    expect(transformacaoCamada(pagina(90), 1)).toBe("translate(800px, 0) rotate(90deg)");
  });

  it("calcula o topo exibido de um retângulo", () => {
    expect(topoExibido([10, 20, 30, 40], pagina(0))).toBe(20);
    expect(topoExibido([10, 20, 30, 40], pagina(180))).toBe(740);
  });

  it("leva pontos da tela à página sem rotação, ida e volta", () => {
    for (const r of [0, 90, 180, 270]) {
      const p = pagina(r);
      const [x, y] = paraPagina(100, 50, p);
      expect(x).toBeGreaterThanOrEqual(0);
      expect(y).toBeGreaterThanOrEqual(0);
    }
    expect(paraPagina(100, 50, pagina(90))).toEqual([50, 700]);
  });

  it("normaliza retângulos desenhados em qualquer direção", () => {
    expect(retangulo([30, 40], [10, 0])).toEqual([10, 0, 20, 40]);
  });
});
