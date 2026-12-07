// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef, type ReactNode } from "react";
import { X } from "lucide-react";
import { t } from "../i18n";

interface Props {
  titulo: string;
  children: ReactNode;
  aoFechar: () => void;
  rodape?: ReactNode;
  largo?: boolean;
}

/** Janela modal acessível: foco preso, Esc fecha, clique fora fecha. */
export default function Aviso({ titulo, children, aoFechar, rodape, largo }: Props) {
  const ref = useRef<HTMLDivElement>(null);
  const fecharRef = useRef(aoFechar);
  fecharRef.current = aoFechar;

  useEffect(() => {
    const aoFechar = () => fecharRef.current();
    const anterior = document.activeElement as HTMLElement | null;
    const foco = ref.current?.querySelector<HTMLElement>("input, button.primario, button");
    foco?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        aoFechar();
      }
      if (e.key === "Tab" && ref.current) {
        const focaveis = ref.current.querySelectorAll<HTMLElement>("button, input, select, a[href], [tabindex='0']");
        if (focaveis.length === 0) return;
        const primeiro = focaveis[0];
        const ultimo = focaveis[focaveis.length - 1];
        if (e.shiftKey && document.activeElement === primeiro) {
          e.preventDefault();
          ultimo.focus();
        } else if (!e.shiftKey && document.activeElement === ultimo) {
          e.preventDefault();
          primeiro.focus();
        }
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      anterior?.focus();
    };
  }, []);

  return (
    <div className="modal-fundo" onMouseDown={(e) => e.target === e.currentTarget && aoFechar()}>
      <div
        ref={ref}
        className={largo ? "modal largo" : "modal"}
        role="dialog"
        aria-modal="true"
        aria-labelledby="modal-titulo"
      >
        <header className="modal-cabecalho">
          <h2 id="modal-titulo">{titulo}</h2>
          <button className="icone" onClick={aoFechar} aria-label={t("prop.fechar")} title={t("prop.fechar")}>
            <X size={18} />
          </button>
        </header>
        <div className="modal-corpo">{children}</div>
        {rodape && <footer className="modal-rodape">{rodape}</footer>}
      </div>
    </div>
  );
}
