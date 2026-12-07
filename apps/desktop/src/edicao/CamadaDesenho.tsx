// SPDX-License-Identifier: GPL-3.0-or-later
import { useRef, useState } from "react";
import type { PageSize, Rect } from "../api";
import { paraPagina, retangulo } from "./acoes";

export type Ferramenta = "nota" | "desenho" | "retangulo" | "elipse";

interface Props {
  ferramenta: Ferramenta;
  tamanho: PageSize;
  escala: number;
  cor: string;
  aoConcluir: (rects: Rect[], strokes: number[][]) => void;
}

/** Camada sobre a página que captura o desenho com mouse, caneta ou toque. */
export default function CamadaDesenho({ ferramenta, tamanho, escala, cor, aoConcluir }: Props) {
  const [pontos, setPontos] = useState<[number, number][]>([]);
  const ativos = useRef<[number, number][]>([]);

  const posicao = (e: React.PointerEvent): [number, number] => {
    const c = e.currentTarget.getBoundingClientRect();
    return [e.clientX - c.left, e.clientY - c.top];
  };
  const converter = ([x, y]: [number, number]) => paraPagina(x / escala, y / escala, tamanho);

  const iniciar = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    ativos.current = [posicao(e)];
    setPontos(ativos.current);
  };
  const mover = (e: React.PointerEvent) => {
    if (ativos.current.length === 0) return;
    const p = posicao(e);
    ativos.current = ferramenta === "desenho" ? [...ativos.current, p] : [ativos.current[0], p];
    setPontos(ativos.current);
  };
  const terminar = () => {
    const feitos = ativos.current;
    ativos.current = [];
    setPontos([]);
    if (feitos.length === 0) return;
    const inicio = converter(feitos[0]);
    if (ferramenta === "nota") {
      aoConcluir([[inicio[0], inicio[1], 20, 20]], []);
    } else if (ferramenta === "desenho") {
      if (feitos.length > 1) aoConcluir([], [feitos.flatMap(converter)]);
    } else {
      const area = retangulo(inicio, converter(feitos[feitos.length - 1]));
      if (area[2] > 4 && area[3] > 4) aoConcluir([area], []);
    }
  };

  const [a, b] = [pontos[0], pontos[pontos.length - 1]];
  const traco = { fill: "none", stroke: cor, strokeWidth: 2 * escala };
  return (
    <svg className="camada-desenho" onPointerDown={iniciar} onPointerMove={mover} onPointerUp={terminar}>
      {ferramenta === "desenho" && pontos.length > 1 && (
        <polyline points={pontos.map((p) => p.join(",")).join(" ")} {...traco} />
      )}
      {ferramenta === "retangulo" && a && (
        <rect
          x={Math.min(a[0], b[0])}
          y={Math.min(a[1], b[1])}
          width={Math.abs(a[0] - b[0])}
          height={Math.abs(a[1] - b[1])}
          {...traco}
        />
      )}
      {ferramenta === "elipse" && a && (
        <ellipse
          cx={(a[0] + b[0]) / 2}
          cy={(a[1] + b[1]) / 2}
          rx={Math.abs(a[0] - b[0]) / 2}
          ry={Math.abs(a[1] - b[1]) / 2}
          {...traco}
        />
      )}
    </svg>
  );
}
