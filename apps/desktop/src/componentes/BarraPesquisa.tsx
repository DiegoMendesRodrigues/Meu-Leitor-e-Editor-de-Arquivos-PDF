// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef, useState } from "react";
import { ChevronDown, ChevronUp, Search, X } from "lucide-react";
import { api, type SearchResult } from "../api";
import { t } from "../i18n";

interface Props {
  docId: number;
  resultado: SearchResult | null;
  ativo: number;
  aoResultado: (r: SearchResult | null) => void;
  aoAtivo: (i: number) => void;
  aoFechar: () => void;
  focoPedido: number;
}

const MAX_LISTA = 300;

export default function BarraPesquisa({ docId, resultado, ativo, aoResultado, aoAtivo, aoFechar, focoPedido }: Props) {
  const [termo, setTermo] = useState("");
  const [pesquisado, setPesquisado] = useState("");
  const [carregando, setCarregando] = useState(false);
  const campo = useRef<HTMLInputElement>(null);
  const seq = useRef(0);

  useEffect(() => {
    campo.current?.focus();
    campo.current?.select();
  }, [focoPedido]);

  const pesquisar = async (q: string) => {
    const id = ++seq.current;
    setPesquisado(q);
    if (q.trim().length === 0) {
      aoResultado(null);
      return;
    }
    setCarregando(true);
    try {
      const r = await api.pesquisar(docId, q);
      if (id === seq.current) {
        aoResultado(r);
        aoAtivo(0);
      }
    } finally {
      if (id === seq.current) setCarregando(false);
    }
  };

  // Pesquisa sozinha depois de uma pausa na digitação.
  useEffect(() => {
    if (termo === pesquisado) return;
    const h = setTimeout(() => void pesquisar(termo), termo.trim().length >= 3 ? 350 : 700);
    return () => clearTimeout(h);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [termo]);

  const total = resultado?.hits.length ?? 0;
  const mover = (passo: number) => {
    if (total > 0) aoAtivo((ativo + passo + total) % total);
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Enter") {
      e.preventDefault();
      if (termo !== pesquisado) void pesquisar(termo);
      else mover(e.shiftKey ? -1 : 1);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      aoFechar();
    }
  };

  let status = "";
  if (carregando) status = t("pesquisa.pesquisando");
  else if (resultado && total === 0) status = t("pesquisa.nenhum");
  else if (total > 0) status = t("pesquisa.resultados", { atual: ativo + 1, total });

  return (
    <div className="pesquisa" role="search">
      <div className="pesquisa-linha">
        <Search size={16} aria-hidden className="pesquisa-lupa" />
        <input
          ref={campo}
          value={termo}
          onChange={(e) => setTermo(e.target.value)}
          onKeyDown={onKeyDown}
          placeholder={t("pesquisa.placeholder")}
          aria-label={t("pesquisa.placeholder")}
          title={t("pesquisa.dica")}
        />
        <span className="pesquisa-status" aria-live="polite">
          {status}
        </span>
        <button className="icone" onClick={() => mover(-1)} disabled={total === 0} title={t("pesquisa.anterior")} aria-label={t("pesquisa.anterior")}>
          <ChevronUp size={16} />
        </button>
        <button className="icone" onClick={() => mover(1)} disabled={total === 0} title={t("pesquisa.proximo")} aria-label={t("pesquisa.proximo")}>
          <ChevronDown size={16} />
        </button>
        <button className="icone" onClick={aoFechar} title={t("pesquisa.fechar")} aria-label={t("pesquisa.fechar")}>
          <X size={16} />
        </button>
      </div>
      {total > 0 && (
        <ol className="pesquisa-lista">
          {resultado!.hits.slice(0, MAX_LISTA).map((h, i) => (
            <li key={i}>
              <button className={i === ativo ? "atual" : undefined} onClick={() => aoAtivo(i)}>
                <small>{t("painel.paginaN", { n: h.page + 1 })}</small>
                <span>
                  {h.before}
                  <mark>{h.matched}</mark>
                  {h.after}
                </span>
              </button>
            </li>
          ))}
          {resultado!.truncated && <li className="vazio">{t("pesquisa.limite", { total })}</li>}
        </ol>
      )}
    </div>
  );
}
