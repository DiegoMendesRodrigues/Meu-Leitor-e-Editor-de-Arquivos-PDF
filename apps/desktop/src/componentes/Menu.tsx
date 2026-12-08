// SPDX-License-Identifier: GPL-3.0-or-later
// Botão que abre uma lista de opções.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { ChevronDown } from "lucide-react";

export interface ItemMenu {
  rotulo: string;
  icone: ReactNode;
  acao: () => void;
  desabilitado?: boolean;
}

interface Props {
  /** Texto do botão; vazio mostra só o ícone, sem a seta. */
  rotulo?: string;
  titulo: string;
  icone: ReactNode;
  itens: ItemMenu[];
  ligado?: boolean;
  children?: ReactNode;
}

export default function Menu({ rotulo, titulo, icone, itens, ligado, children }: Props) {
  const [posicao, setPosicao] = useState<{ x: number; y: number } | null>(null);
  const raiz = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!posicao) return;
    const fora = (e: PointerEvent) => !raiz.current?.contains(e.target as Node) && setPosicao(null);
    const tecla = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      setPosicao(null);
    };
    window.addEventListener("pointerdown", fora);
    window.addEventListener("keydown", tecla, true);
    return () => {
      window.removeEventListener("pointerdown", fora);
      window.removeEventListener("keydown", tecla, true);
    };
  }, [posicao]);

  return (
    <div className="menu" ref={raiz}>
      <button
        type="button"
        className={ligado ? "acao ligado" : "acao"}
        title={titulo}
        aria-label={titulo}
        aria-haspopup="menu"
        aria-expanded={!!posicao}
        onMouseDown={(e) => e.preventDefault()}
        onClick={(e) => {
          const c = e.currentTarget.getBoundingClientRect();
          setPosicao(posicao ? null : { x: Math.min(c.left, window.innerWidth - 260), y: c.bottom + 4 });
        }}
      >
        {icone}
        {rotulo && (
          <>
            {rotulo}
            <ChevronDown size={14} aria-hidden />
          </>
        )}
      </button>
      {posicao && (
        <div className="menu-lista" role="menu" style={{ left: posicao.x, top: posicao.y }}>
          {itens.map((i) => (
            <button
              key={i.rotulo}
              type="button"
              role="menuitem"
              disabled={i.desabilitado}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                setPosicao(null);
                i.acao();
              }}
            >
              {i.icone}
              {i.rotulo}
            </button>
          ))}
          {children}
        </div>
      )}
    </div>
  );
}
