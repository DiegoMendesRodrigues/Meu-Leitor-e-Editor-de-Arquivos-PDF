// SPDX-License-Identifier: GPL-3.0-or-later
import { useRef, useState } from "react";
import type { PageSize, Rect } from "../api";
import { paraPagina, retangulo } from "./acoes";

/** Ferramentas que pedem um ponto ou uma área na página. */
export type FerramentaArea = "nota" | "desenho" | "retangulo" | "elipse" | "texto" | "imagem" | "link" | "assinar" | "campo" | "tarja";
/** Inclui os modos de edição de objetos e de preenchimento. */
export type Ferramenta = FerramentaArea | "objetos" | "formulario";

/** Tamanho usado quando o usuário só clica, sem arrastar (pontos, na tela). */
const PADRAO: Partial<Record<FerramentaArea, [number, number]>> = {
  texto: [220, 20],
  imagem: [200, 200],
  assinar: [170, 55],
  campo: [130, 20],
};

interface Props {
  ferramenta: FerramentaArea;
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
      const padrao = PADRAO[ferramenta];
      if (area[2] > 4 && area[3] > 4) aoConcluir([area], []);
      else if (padrao) {
        const [x, y] = feitos[0];
        const fim: [number, number] = [x + padrao[0] * escala, y + padrao[1] * escala];
        aoConcluir([retangulo(inicio, converter(fim))], []);
      }
    }
  };

  const [a, b] = [pontos[0], pontos[pontos.length - 1]];
  const traco = { fill: "none", stroke: cor, strokeWidth: 2 * escala };
  const area = ferramenta !== "desenho" && ferramenta !== "elipse" && ferramenta !== "nota";
  return (
    <svg className="camada-desenho" onPointerDown={iniciar} onPointerMove={mover} onPointerUp={terminar}>
      {ferramenta === "desenho" && pontos.length > 1 && (
        <polyline points={pontos.map((p) => p.join(",")).join(" ")} {...traco} />
      )}
      {area && a && (
        <rect
          x={Math.min(a[0], b[0])}
          y={Math.min(a[1], b[1])}
          width={Math.abs(a[0] - b[0])}
          height={Math.abs(a[1] - b[1])}
          {...traco}
          {...(ferramenta === "retangulo" ? {} : { strokeWidth: 1, strokeDasharray: "4 3", stroke: "#2563eb" })}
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
