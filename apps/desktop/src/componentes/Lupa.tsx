// SPDX-License-Identifier: GPL-3.0-or-later
// Lupa (janela flutuante com a região ampliada) e Ampliar (lente redonda que segue
// o cursor). As duas mostram a página renderizada em resolução maior, nítida.
import { useCallback, useEffect, useRef, useState, type CSSProperties, type RefObject } from "react";
import { Minus, Plus, X } from "lucide-react";
import { urlPagina } from "../api";
import { t } from "../i18n";

export type ModoLupa = "janela" | "lente";

export const NIVEIS_LUPA = [150, 200, 300, 400, 600, 800];
export const NIVEL_MIN = 100;
export const NIVEL_MAX = 800;
/** Acima disso a imagem pedida ao motor fica pesada demais. */
const LARGURA_MAX_PX = 6000;
const JANELA = { largura: 460, altura: 260 };
const LENTE = 380;

interface Alvo {
  /** Posição do cursor na tela. */
  x: number;
  y: number;
  indice: number;
  /** Posição do cursor na página, de 0 a 1. */
  fx: number;
  fy: number;
  /** Tamanho da página na tela, em px CSS. */
  largura: number;
  altura: number;
  /** Imagem já exibida da página, usada enquanto a ampliada carrega. */
  baixa: string;
}

interface Props {
  modo: ModoLupa;
  doc: number;
  revisao: number;
  area: RefObject<HTMLDivElement | null>;
  paginas: RefObject<(HTMLDivElement | null)[]>;
  /** Ampliação em %. */
  nivel: number;
  aoNivel: (nivel: number) => void;
  aoFechar: () => void;
}

const limitar = (n: number) => Math.max(NIVEL_MIN, Math.min(NIVEL_MAX, Math.round(n)));

export default function Lupa({ modo, doc, revisao, area, paginas, nivel, aoNivel, aoFechar }: Props) {
  const [alvo, setAlvo] = useState<Alvo | null>(null);
  const [bloqueado, setBloqueado] = useState(false);
  const [pos, setPos] = useState<{ x: number; y: number } | null>(null);
  const ultimo = useRef<{ x: number; y: number } | null>(null);
  const bloqueadoRef = useRef(bloqueado);
  bloqueadoRef.current = bloqueado;

  const localizar = useCallback(
    (x: number, y: number) => {
      ultimo.current = { x, y };
      if (bloqueadoRef.current) return;
      const caixaArea = area.current?.getBoundingClientRect();
      const dentro = caixaArea && x >= caixaArea.left && x <= caixaArea.right && y >= caixaArea.top && y <= caixaArea.bottom;
      if (!dentro) {
        if (modo === "lente") setAlvo(null);
        return;
      }
      const lista = paginas.current ?? [];
      for (let i = 0; i < lista.length; i++) {
        const el = lista[i];
        if (!el) continue;
        const r = el.getBoundingClientRect();
        if (x < r.left || x > r.right || y < r.top || y > r.bottom) continue;
        const baixa = el.querySelector("img")?.getAttribute("src") ?? "";
        setAlvo({ x, y, indice: i, fx: (x - r.left) / r.width, fy: (y - r.top) / r.height, largura: r.width, altura: r.height, baixa });
        return;
      }
      // Entre páginas: a lente some; a janela mantém a última região.
      if (modo === "lente") setAlvo(null);
    },
    [area, paginas, modo],
  );

  // Segue o cursor e a rolagem (o conteúdo muda sob o cursor parado).
  useEffect(() => {
    const el = area.current;
    if (!el) return;
    const mover = (e: PointerEvent) => localizar(e.clientX, e.clientY);
    const sair = () => modo === "lente" && setAlvo(null);
    const rolar = () => ultimo.current && localizar(ultimo.current.x, ultimo.current.y);
    el.addEventListener("pointermove", mover);
    el.addEventListener("pointerleave", sair);
    el.addEventListener("scroll", rolar, { passive: true });
    return () => {
      el.removeEventListener("pointermove", mover);
      el.removeEventListener("pointerleave", sair);
      el.removeEventListener("scroll", rolar);
    };
  }, [area, localizar, modo]);

  // Lupa: o botão esquerdo do mouse liga e desliga o "Bloquear".
  useEffect(() => {
    if (modo !== "janela") return;
    const el = area.current;
    if (!el) return;
    const clicar = (e: PointerEvent) => {
      if (e.button !== 0) return;
      e.preventDefault();
      const novo = !bloqueadoRef.current;
      bloqueadoRef.current = novo;
      setBloqueado(novo);
      // Ao desbloquear, volta a seguir o cursor na hora.
      if (!novo) localizar(e.clientX, e.clientY);
    };
    el.addEventListener("pointerdown", clicar);
    return () => el.removeEventListener("pointerdown", clicar);
  }, [area, modo, localizar]);

  // Ctrl+roda sobre a lente muda a ampliação em vez do zoom do documento.
  useEffect(() => {
    if (modo !== "lente") return;
    const el = area.current;
    if (!el) return;
    const roda = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      aoNivel(limitar(nivel + (e.deltaY < 0 ? 50 : -50)));
    };
    el.addEventListener("wheel", roda, { passive: false, capture: true });
    return () => el.removeEventListener("wheel", roda, { capture: true });
  }, [area, modo, nivel, aoNivel]);

  // Janela começa no canto superior direito da área do documento.
  useEffect(() => {
    if (modo !== "janela" || pos) return;
    const r = area.current?.getBoundingClientRect();
    if (r) setPos({ x: Math.max(r.left + 12, r.right - JANELA.largura - 28), y: r.top + 12 });
  }, [modo, pos, area]);

  const fator = nivel / 100;

  /** Fundo com a página ampliada, centrado no ponto do cursor. */
  const fundo = (a: Alvo, largura: number, altura: number): CSSProperties => {
    const W = a.largura * fator;
    const H = a.altura * fator;
    const dpr = window.devicePixelRatio || 1;
    const px = Math.ceil(Math.min(LARGURA_MAX_PX, W * dpr) / 64) * 64;
    const alta = urlPagina(doc, a.indice, px, revisao);
    return {
      backgroundImage: a.baixa ? `url("${alta}"), url("${a.baixa}")` : `url("${alta}")`,
      backgroundSize: `${W}px ${H}px`,
      backgroundPosition: `${largura / 2 - a.fx * W}px ${altura / 2 - a.fy * H}px`,
      backgroundRepeat: "no-repeat",
    };
  };

  if (modo === "lente") {
    if (!alvo) return null;
    return (
      <div
        className="lente"
        style={{ left: alvo.x - LENTE / 2, top: alvo.y - LENTE / 2, width: LENTE, height: LENTE }}
        aria-hidden
      >
        <div className="lente-vidro" style={fundo(alvo, LENTE, LENTE)} />
      </div>
    );
  }

  const arrastar = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button") || !pos) return;
    const inicio = { x: e.clientX - pos.x, y: e.clientY - pos.y };
    const el = e.currentTarget;
    el.setPointerCapture(e.pointerId);
    const mover = (ev: PointerEvent) =>
      setPos({
        x: Math.max(0, Math.min(window.innerWidth - 120, ev.clientX - inicio.x)),
        y: Math.max(0, Math.min(window.innerHeight - 40, ev.clientY - inicio.y)),
      });
    const soltar = () => {
      el.removeEventListener("pointermove", mover);
      el.removeEventListener("pointerup", soltar);
    };
    el.addEventListener("pointermove", mover);
    el.addEventListener("pointerup", soltar);
  };

  const opcoes = NIVEIS_LUPA.includes(nivel) ? NIVEIS_LUPA : [...NIVEIS_LUPA, nivel].sort((a, b) => a - b);

  return (
    <>
      {/* Região que está sendo ampliada. */}
      {alvo && (
        <div
          className={bloqueado ? "lupa-regiao bloqueada" : "lupa-regiao"}
          style={{
            left: alvo.x - JANELA.largura / fator / 2,
            top: alvo.y - JANELA.altura / fator / 2,
            width: JANELA.largura / fator,
            height: JANELA.altura / fator,
          }}
          aria-hidden
        />
      )}
      <div
        className="lupa-janela"
        role="dialog"
        aria-label={t("lupa.titulo")}
        style={pos ? { left: pos.x, top: pos.y } : { visibility: "hidden" }}
      >
        <div className="lupa-cabecalho" onPointerDown={arrastar}>
          <span>{t("lupa.titulo")}</span>
          <button className="icone" onClick={aoFechar} title={t("prop.fechar")} aria-label={t("prop.fechar")}>
            <X size={16} />
          </button>
        </div>
        <div className="lupa-vista" style={{ width: JANELA.largura, height: JANELA.altura }}>
          {alvo ? (
            <div className="lupa-imagem" style={fundo(alvo, JANELA.largura, JANELA.altura)} />
          ) : (
            <p className="lupa-dica">{t("lupa.dica")}</p>
          )}
        </div>
        <div className="lupa-controles">
          <select
            value={String(nivel)}
            onChange={(e) => aoNivel(Number(e.target.value))}
            aria-label={t("lupa.nivel")}
          >
            {opcoes.map((n) => (
              <option key={n} value={n}>
                {n}%
              </option>
            ))}
          </select>
          <button className="icone" onClick={() => aoNivel(limitar(nivel - 50))} title={t("barra.reduzir")} aria-label={t("barra.reduzir")}>
            <Minus size={15} />
          </button>
          <input
            type="range"
            min={NIVEL_MIN}
            max={NIVEL_MAX}
            step={25}
            value={nivel}
            onChange={(e) => aoNivel(Number(e.target.value))}
            aria-label={t("lupa.nivel")}
          />
          <button className="icone" onClick={() => aoNivel(limitar(nivel + 50))} title={t("barra.ampliar")} aria-label={t("barra.ampliar")}>
            <Plus size={15} />
          </button>
          <label className="lupa-bloquear" title={t("lupa.bloquearDica")}>
            <input type="checkbox" checked={bloqueado} onChange={(e) => setBloqueado(e.target.checked)} />
            {t("lupa.bloquear")}
          </label>
        </div>
      </div>
    </>
  );
}
