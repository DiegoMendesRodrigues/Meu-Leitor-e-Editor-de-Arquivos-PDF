// SPDX-License-Identifier: GPL-3.0-or-later
// Conversões entre o espaço da página sem rotação (pontos, origem no topo) e a tela.
import type { PageSize, Rect } from "../api";

/** Pixels CSS por ponto PDF com zoom 100% (96 dpi / 72 pt por polegada). */
export const PX_POR_PT = 96 / 72;

/** Tamanho exibido (já girado), em pontos. */
export function tamanhoExibido(p: PageSize): [number, number] {
  return p.rotation === 90 || p.rotation === 270 ? [p.height, p.width] : [p.width, p.height];
}

/**
 * Transformação CSS que leva a camada sem rotação (largura × altura da página
 * original, em px) para a posição girada. Origem da transformação: canto superior esquerdo.
 */
export function transformacaoCamada(p: PageSize, escala: number): string {
  const w = p.width * escala;
  const h = p.height * escala;
  switch (p.rotation) {
    case 90:
      return `translate(${h}px, 0) rotate(90deg)`;
    case 180:
      return `translate(${w}px, ${h}px) rotate(180deg)`;
    case 270:
      return `translate(0, ${w}px) rotate(270deg)`;
    default:
      return "none";
  }
}

/** Distância (em pontos) do topo da página exibida até o topo do retângulo. */
export function topoExibido(r: Rect, p: PageSize): number {
  const [x, y, w, h] = r;
  switch (p.rotation) {
    case 90:
      return x;
    case 180:
      return p.height - (y + h);
    case 270:
      return p.width - (x + w);
    default:
      return y;
  }
}
