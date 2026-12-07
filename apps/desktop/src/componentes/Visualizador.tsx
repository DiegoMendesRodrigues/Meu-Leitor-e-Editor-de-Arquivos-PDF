// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ask } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  BookOpen,
  ChevronLeft,
  ChevronRight,
  Columns2,
  FileText,
  FolderOpen,
  Home,
  Info,
  Maximize,
  Minimize,
  PanelLeft,
  Printer,
  Rows3,
  Search,
  Square,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { api, type DocumentInfo, type PageLink, type Rect, type SearchResult } from "../api";
import { t } from "../i18n";
import BarraPesquisa from "./BarraPesquisa";
import DialogoImpressao from "./DialogoImpressao";
import Pagina, { limparCacheDocumento } from "./Pagina";
import PainelLateral, { type Aba } from "./PainelLateral";
import Propriedades from "./Propriedades";
import { PX_POR_PT, tamanhoExibido, topoExibido } from "./geometria";

type ModoZoom = "largura" | "pagina" | "livre";
type Layout = "continuo" | "unica" | "dupla";

const PASSOS_ZOOM = [0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4, 5, 6, 8];
const ZOOM_MIN = 0.1;
const ZOOM_MAX = 8;
const MARGEM = 24;
const ESPACO = 16;

interface Props {
  doc: DocumentInfo;
  paginaInicial: number;
  aoAbrir: () => void;
  aoFechar: () => void;
}

function digitando(e: KeyboardEvent): boolean {
  const el = e.target as HTMLElement | null;
  return !!el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable);
}

export default function Visualizador({ doc, paginaInicial, aoAbrir, aoFechar }: Props) {
  const total = doc.pages.length;
  const [zoom, setZoom] = useState(1);
  const [modoZoom, setModoZoom] = useState<ModoZoom>("largura");
  const [layout, setLayout] = useState<Layout>("continuo");
  const [atual, setAtual] = useState(Math.min(paginaInicial, total - 1));
  const [aba, setAba] = useState<Aba | null>(doc.outline.length > 0 ? "marcadores" : "miniaturas");
  const [pesquisaAberta, setPesquisaAberta] = useState(false);
  const [focoPesquisa, setFocoPesquisa] = useState(0);
  const [resultado, setResultado] = useState<SearchResult | null>(null);
  const [ativo, setAtivo] = useState(0);
  const [leitura, setLeitura] = useState(false);
  const [telaCheia, setTelaCheia] = useState(false);
  const [propriedades, setPropriedades] = useState(false);
  const [impressao, setImpressao] = useState(false);
  const [campoPagina, setCampoPagina] = useState(String(atual + 1));

  const area = useRef<HTMLDivElement>(null);
  const paginas = useRef<(HTMLDivElement | null)[]>([]);
  const posicaoRelativa = useRef<number | null>(null);
  const atualRef = useRef(atual);
  atualRef.current = atual;

  const escala = zoom * PX_POR_PT;

  const registrar = useCallback((i: number, el: HTMLDivElement | null) => {
    paginas.current[i] = el;
  }, []);

  useEffect(() => () => limparCacheDocumento(doc.id), [doc.id]);

  // ---- Zoom -------------------------------------------------------------
  const calcularAjuste = useCallback(
    (modo: ModoZoom): number | null => {
      const el = area.current;
      if (!el || modo === "livre") return null;
      const larguraUtil = el.clientWidth - 2 * MARGEM;
      const alturaUtil = el.clientHeight - 2 * MARGEM;
      const largura = (i: number) => (i < total ? tamanhoExibido(doc.pages[i])[0] : 0);
      let referencia: number;
      if (modo === "largura") {
        referencia = 0;
        for (let i = 0; i < total; i++) {
          const w = layout === "dupla" ? largura(i - (i % 2)) + largura(i - (i % 2) + 1) + ESPACO : largura(i);
          referencia = Math.max(referencia, w);
        }
        return larguraUtil / (referencia * PX_POR_PT);
      }
      const p = atualRef.current;
      const [w, h] = tamanhoExibido(doc.pages[p]);
      const base = p - (p % 2);
      const wTotal = layout === "dupla" ? largura(base) + largura(base + 1) + ESPACO : w;
      return Math.min(larguraUtil / (wTotal * PX_POR_PT), alturaUtil / (h * PX_POR_PT));
    },
    [doc.pages, layout, total],
  );

  const guardarPosicao = () => {
    const el = area.current;
    if (el && el.scrollHeight > 0) posicaoRelativa.current = el.scrollTop / el.scrollHeight;
  };

  const definirZoom = useCallback((valor: number, modo: ModoZoom = "livre") => {
    guardarPosicao();
    setModoZoom(modo);
    setZoom(Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, valor)));
  }, []);

  const aplicarModo = useCallback(
    (modo: ModoZoom) => {
      const z = calcularAjuste(modo);
      if (z) definirZoom(z, modo);
      else setModoZoom(modo);
    },
    [calcularAjuste, definirZoom],
  );

  const passoZoom = useCallback(
    (direcao: 1 | -1) => {
      const proximo =
        direcao > 0
          ? (PASSOS_ZOOM.find((z) => z > zoom + 0.001) ?? ZOOM_MAX)
          : ([...PASSOS_ZOOM].reverse().find((z) => z < zoom - 0.001) ?? ZOOM_MIN);
      definirZoom(proximo);
    },
    [zoom, definirZoom],
  );

  // Recalcula o ajuste quando a janela muda de tamanho ou o layout muda.
  useEffect(() => {
    const el = area.current;
    if (!el) return;
    const recalcular = () => {
      const z = calcularAjuste(modoZoom);
      if (z && Math.abs(z - zoom) > 0.002) definirZoom(z, modoZoom);
    };
    recalcular();
    const obs = new ResizeObserver(recalcular);
    obs.observe(el);
    return () => obs.disconnect();
  }, [calcularAjuste, modoZoom, zoom, definirZoom]);

  // Mantém o mesmo ponto do documento à vista depois de mudar o zoom.
  useLayoutEffect(() => {
    const el = area.current;
    if (el && posicaoRelativa.current !== null) {
      el.scrollTop = posicaoRelativa.current * el.scrollHeight;
      posicaoRelativa.current = null;
    }
  }, [escala]);

  // Ctrl + roda do mouse.
  useEffect(() => {
    const el = area.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      setZoom((z) => {
        guardarPosicao();
        return Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z * Math.exp(-e.deltaY * 0.0015)));
      });
      setModoZoom("livre");
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);

  // ---- Navegação --------------------------------------------------------
  const irPara = useCallback(
    (pagina: number, deslocamentoPt = 0) => {
      const p = Math.max(0, Math.min(total - 1, pagina));
      setAtual(p);
      if (layout === "unica") {
        requestAnimationFrame(() => {
          if (area.current) area.current.scrollTop = Math.max(0, deslocamentoPt * escala - 80);
        });
        return;
      }
      const el = paginas.current[p];
      if (el && area.current) {
        const extra = deslocamentoPt > 0 ? deslocamentoPt * escala - area.current.clientHeight / 3 : -MARGEM / 2;
        area.current.scrollTop = el.offsetTop + Math.max(extra, -MARGEM / 2);
      }
    },
    [layout, total, escala],
  );

  // Abre na última página lida.
  useLayoutEffect(() => {
    if (paginaInicial > 0) requestAnimationFrame(() => irPara(paginaInicial));
    area.current?.focus();
    // Só na abertura do documento.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Página atual = a que ocupa o terço superior da área visível.
  const aoRolar = useCallback(() => {
    if (layout === "unica") return;
    const el = area.current;
    if (!el) return;
    const alvo = el.scrollTop + el.clientHeight / 3;
    let ini = 0;
    let fim = total - 1;
    while (ini < fim) {
      const meio = (ini + fim + 1) >> 1;
      const p = paginas.current[meio];
      if (p && p.offsetTop <= alvo) ini = meio;
      else fim = meio - 1;
    }
    if (ini !== atualRef.current) setAtual(ini);
  }, [layout, total]);

  useEffect(() => setCampoPagina(String(atual + 1)), [atual]);

  // Guarda a página para reabrir no mesmo ponto.
  useEffect(() => {
    const h = setTimeout(() => void api.guardarPagina(doc.path, atual), 800);
    return () => clearTimeout(h);
  }, [atual, doc.path]);

  // Ao trocar de layout, volta para a página em que estava.
  useEffect(() => {
    requestAnimationFrame(() => irPara(atualRef.current));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [layout]);

  // ---- Pesquisa ---------------------------------------------------------
  const destaques = useMemo(() => {
    const mapa = new Map<number, Rect[]>();
    for (const h of resultado?.hits ?? []) {
      const lista = mapa.get(h.page) ?? [];
      lista.push(...h.rects);
      mapa.set(h.page, lista);
    }
    return mapa;
  }, [resultado]);

  const hitAtivo = resultado?.hits[ativo];

  useEffect(() => {
    if (!hitAtivo) return;
    const r = hitAtivo.rects[0];
    irPara(hitAtivo.page, r ? topoExibido(r, doc.pages[hitAtivo.page]) : 0);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [hitAtivo]);

  const abrirPesquisa = () => {
    setPesquisaAberta(true);
    setFocoPesquisa((n) => n + 1);
  };

  const fecharPesquisa = () => {
    setPesquisaAberta(false);
    setResultado(null);
    area.current?.focus();
  };

  // ---- Tela cheia e modo de leitura ------------------------------------
  const alternarTelaCheia = useCallback(async () => {
    const janela = getCurrentWindow();
    const novo = !(await janela.isFullscreen());
    await janela.setFullscreen(novo);
    setTelaCheia(novo);
  }, []);

  // ---- Links ------------------------------------------------------------
  const aoLink = useCallback(
    async (link: PageLink) => {
      if (link.page !== null) {
        irPara(link.page);
        return;
      }
      if (!link.uri) return;
      const ok = await ask(t("link.pergunta", { url: link.uri }), {
        title: t("link.perguntaTitulo"),
        kind: "warning",
        okLabel: t("link.abrir"),
        cancelLabel: t("link.cancelar"),
      });
      if (ok) await openUrl(link.uri);
    },
    [irPara],
  );

  // ---- Teclado ----------------------------------------------------------
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const ctrl = e.ctrlKey || e.metaKey;
      if (ctrl && e.key.toLowerCase() === "f") {
        e.preventDefault();
        abrirPesquisa();
      } else if (ctrl && e.key.toLowerCase() === "p") {
        // Evita a impressão da própria janela pelo WebView.
        e.preventDefault();
        setImpressao(true);
      } else if (impressao) {
        return;
      } else if (e.key === "F3" && resultado && resultado.hits.length > 0) {
        e.preventDefault();
        const n = resultado.hits.length;
        setAtivo((a) => (a + (e.shiftKey ? -1 : 1) + n) % n);
      } else if (e.key === "F11") {
        e.preventDefault();
        void alternarTelaCheia();
      } else if (e.key === "Escape" && !digitando(e)) {
        if (leitura) setLeitura(false);
        else if (telaCheia) void alternarTelaCheia();
      } else if (ctrl && (e.key === "=" || e.key === "+")) {
        e.preventDefault();
        passoZoom(1);
      } else if (ctrl && e.key === "-") {
        e.preventDefault();
        passoZoom(-1);
      } else if (ctrl && e.key === "0") {
        e.preventDefault();
        aplicarModo("largura");
      } else if (ctrl && e.key.toLowerCase() === "w") {
        e.preventDefault();
        aoFechar();
      } else if (!digitando(e) && !ctrl) {
        const passo = layout === "dupla" ? 2 : 1;
        if (e.key === "ArrowRight" || (layout === "unica" && (e.key === "PageDown" || e.key === " "))) {
          e.preventDefault();
          irPara(atualRef.current + passo);
        } else if (e.key === "ArrowLeft" || (layout === "unica" && e.key === "PageUp")) {
          e.preventDefault();
          irPara(atualRef.current - passo);
        } else if (e.key === "Home") {
          e.preventDefault();
          irPara(0);
        } else if (e.key === "End") {
          e.preventDefault();
          irPara(total - 1);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [resultado, leitura, telaCheia, alternarTelaCheia, passoZoom, aplicarModo, aoFechar, irPara, layout, total, impressao]);

  // ---- Páginas exibidas --------------------------------------------------
  const linhas: number[][] = useMemo(() => {
    if (layout === "unica") return [[atual]];
    if (layout === "dupla") {
      const r: number[][] = [];
      for (let i = 0; i < total; i += 2) r.push(i + 1 < total ? [i, i + 1] : [i]);
      return r;
    }
    return Array.from({ length: total }, (_, i) => [i]);
  }, [layout, total, atual]);

  const valorZoom = modoZoom === "livre" ? String(Math.round(zoom * 100)) : modoZoom;
  const opcoesZoom = PASSOS_ZOOM.map((z) => Math.round(z * 100));
  if (modoZoom === "livre" && !opcoesZoom.includes(Math.round(zoom * 100))) {
    opcoesZoom.push(Math.round(zoom * 100));
    opcoesZoom.sort((a, b) => a - b);
  }

  const enviarCampoPagina = (e: React.FormEvent) => {
    e.preventDefault();
    const n = parseInt(campoPagina, 10);
    if (Number.isFinite(n)) irPara(n - 1);
    else setCampoPagina(String(atual + 1));
  };

  return (
    <div className={leitura ? "visualizador leitura" : "visualizador"}>
      {!leitura && (
        <header className="barra" role="toolbar" aria-label={t("app.nome")}>
          <div className="barra-grupo">
            <button className="icone" onClick={aoFechar} title={t("barra.inicio")} aria-label={t("barra.inicio")}>
              <Home size={18} />
            </button>
            <button
              className={aba ? "icone ligado" : "icone"}
              onClick={() => setAba(aba ? null : "miniaturas")}
              title={t("barra.painel")}
              aria-label={t("barra.painel")}
              aria-pressed={!!aba}
            >
              <PanelLeft size={18} />
            </button>
            <span className="barra-nome" title={doc.path}>
              <FileText size={16} aria-hidden />
              {doc.title || doc.fileName}
              {doc.pdfa && <span className="selo">{doc.pdfa}</span>}
            </span>
          </div>

          <div className="barra-grupo centro">
            <button
              className="icone"
              onClick={() => irPara(atual - (layout === "dupla" ? 2 : 1))}
              disabled={atual === 0}
              title={t("barra.anterior")}
              aria-label={t("barra.anterior")}
            >
              <ChevronLeft size={18} />
            </button>
            <form onSubmit={enviarCampoPagina} className="campo-pagina">
              <input
                value={campoPagina}
                onChange={(e) => setCampoPagina(e.target.value.replace(/\D/g, ""))}
                onBlur={() => setCampoPagina(String(atual + 1))}
                inputMode="numeric"
                aria-label={t("barra.pagina")}
              />
              <span>{t("barra.de", { total })}</span>
            </form>
            <button
              className="icone"
              onClick={() => irPara(atual + (layout === "dupla" ? 2 : 1))}
              disabled={atual >= total - 1}
              title={t("barra.proxima")}
              aria-label={t("barra.proxima")}
            >
              <ChevronRight size={18} />
            </button>

            <span className="separador" />

            <button className="icone" onClick={() => passoZoom(-1)} title={t("barra.reduzir")} aria-label={t("barra.reduzir")}>
              <ZoomOut size={18} />
            </button>
            <select
              value={valorZoom}
              aria-label={t("barra.zoom")}
              onChange={(e) => {
                const v = e.target.value;
                if (v === "largura" || v === "pagina") aplicarModo(v);
                else definirZoom(Number(v) / 100);
              }}
            >
              <option value="largura">{t("barra.ajustarLargura")}</option>
              <option value="pagina">{t("barra.ajustarPagina")}</option>
              {opcoesZoom.map((z) => (
                <option key={z} value={String(z)}>
                  {z}%
                </option>
              ))}
            </select>
            <button className="icone" onClick={() => passoZoom(1)} title={t("barra.ampliar")} aria-label={t("barra.ampliar")}>
              <ZoomIn size={18} />
            </button>

            <span className="separador" />

            {(
              [
                ["continuo", Rows3, "barra.continuo"],
                ["unica", Square, "barra.unica"],
                ["dupla", Columns2, "barra.dupla"],
              ] as const
            ).map(([id, Icone, rotulo]) => (
              <button
                key={id}
                className={layout === id ? "icone ligado" : "icone"}
                onClick={() => setLayout(id)}
                title={t(rotulo)}
                aria-label={t(rotulo)}
                aria-pressed={layout === id}
              >
                <Icone size={18} />
              </button>
            ))}
          </div>

          <div className="barra-grupo direita">
            <button
              className={pesquisaAberta ? "icone ligado" : "icone"}
              onClick={() => (pesquisaAberta ? fecharPesquisa() : abrirPesquisa())}
              title={t("barra.pesquisar")}
              aria-label={t("barra.pesquisar")}
            >
              <Search size={18} />
            </button>
            <button className="icone" onClick={() => setImpressao(true)} title={t("barra.imprimir")} aria-label={t("barra.imprimir")}>
              <Printer size={18} />
            </button>
            <button className="icone" onClick={() => setLeitura(true)} title={t("barra.leitura")} aria-label={t("barra.leitura")}>
              <BookOpen size={18} />
            </button>
            <button
              className="icone"
              onClick={() => void alternarTelaCheia()}
              title={t("barra.telaCheia")}
              aria-label={t("barra.telaCheia")}
            >
              {telaCheia ? <Minimize size={18} /> : <Maximize size={18} />}
            </button>
            <button
              className="icone"
              onClick={() => setPropriedades(true)}
              title={t("barra.propriedades")}
              aria-label={t("barra.propriedades")}
            >
              <Info size={18} />
            </button>
            <button className="icone" onClick={aoAbrir} title={t("barra.abrir")} aria-label={t("barra.abrir")}>
              <FolderOpen size={18} />
            </button>
          </div>
        </header>
      )}

      <div className="corpo">
        {aba && !leitura && <PainelLateral doc={doc} aba={aba} atual={atual} aoMudarAba={setAba} irPara={irPara} />}

        <div className="area-wrap">
          {pesquisaAberta && !leitura && (
            <BarraPesquisa
              docId={doc.id}
              resultado={resultado}
              ativo={ativo}
              aoResultado={setResultado}
              aoAtivo={setAtivo}
              aoFechar={fecharPesquisa}
              focoPedido={focoPesquisa}
            />
          )}
          <div
            ref={area}
            className={`area layout-${layout}`}
            onScroll={aoRolar}
            tabIndex={0}
            aria-label={doc.title || doc.fileName}
          >
            {linhas.map((linha) => (
              <div className="linha" key={linha.join("-")}>
                {linha.map((i) => (
                  <Pagina
                    key={i}
                    doc={doc.id}
                    indice={i}
                    tamanho={doc.pages[i]}
                    escala={escala}
                    raiz={area}
                    destaques={destaques.get(i)}
                    ativo={hitAtivo?.page === i ? hitAtivo.rects : undefined}
                    registrar={registrar}
                    aoLink={aoLink}
                  />
                ))}
              </div>
            ))}
          </div>

          {leitura && (
            <div className="leitura-controles">
              <span>
                {atual + 1} / {total}
              </span>
              <button className="icone" onClick={() => setLeitura(false)} title={t("barra.sairLeitura")} aria-label={t("barra.sairLeitura")}>
                <X size={18} />
              </button>
            </div>
          )}
        </div>
      </div>

      {impressao && <DialogoImpressao doc={doc} atual={atual} aoFechar={() => setImpressao(false)} />}
      {propriedades && <Propriedades doc={doc} aoFechar={() => setPropriedades(false)} />}
    </div>
  );
}
