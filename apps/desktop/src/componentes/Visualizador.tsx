// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ask, message, open, save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Archive,
  BookOpen,
  ChevronLeft,
  ChevronRight,
  Columns2,
  Download,
  FileOutput,
  FolderOpen,
  Hand,
  Info,
  Maximize,
  Minimize,
  MousePointer2,
  Printer,
  Redo2,
  Rows3,
  ScanEye,
  ScanSearch,
  Save,
  SaveAll,
  Search,
  Square,
  Undo2,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import {
  api,
  type DocumentInfo,
  type NovaAnotacao,
  type Operacao,
  type PageLink,
  type Rect,
  type SearchResult,
  type TipoAnotacao,
} from "../api";
import { formatarTamanho, t } from "../i18n";
import BarraPesquisa from "./BarraPesquisa";
import DialogoImpressao from "./DialogoImpressao";
import Pagina, { limparCacheDocumento } from "./Pagina";
import PainelLateral, { LARGURA_PAINEL_PADRAO, limitarLargura, type Aba } from "./PainelLateral";
import Propriedades from "./Propriedades";
import BarraEdicao, { type Acao, type Dialogo } from "../edicao/BarraEdicao";
import PainelFerramentas from "./PainelFerramentas";
import ResultadosIA, { type VistaIA } from "../ia/ResultadosIA";
import LeituraVoz, { type Selecao } from "./LeituraVoz";
import Lupa, { type ModoLupa } from "./Lupa";
import { DialogoAcessibilidade, DialogoPadroes } from "../edicao/Acessibilidade";
import CamadaDesenho, { type Ferramenta } from "../edicao/CamadaDesenho";
import { DialogoCompactar, DialogoCorte, DialogoNota, DialogoProteger } from "../edicao/Dialogos";
import Organizar from "../edicao/Organizar";
import { DialogoExportar, DialogoOcr, DialogoPdfa } from "../edicao/DialogosConversao";
import { CamadaFormulario, CamadaObjetos } from "../edicao/Camadas";
import {
  BarraTarja,
  CamadaTarjas,
  DialogoCertificado,
  DialogoComparar,
  DialogoHigienizar,
  DialogoValidar,
  type Area,
} from "../edicao/Seguranca";
import {
  DialogoAssinatura,
  DialogoCabecalho,
  DialogoCampo,
  DialogoLink,
  DialogoMarca,
  DialogoTextoExistente,
  DialogoTextoNovo,
} from "../edicao/DialogosConteudo";
import type { Assinatura, Campo, Conteudo, ObjetoPagina } from "../edicao/tipos";
import {
  FILTRO_IMAGEM,
  dataAtualPdf,
  mostrarErro,
  paraPagina,
  retangulo,
  salvarDocumento,
  selecaoPorPagina,
} from "../edicao/acoes";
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
  aoDocumento: (doc: DocumentInfo) => void;
  aoAbrirCaminho: (caminho: string) => void;
  /** Só o documento visível reage ao teclado. */
  ativa: boolean;
  /** Ferramenta pedida fora do documento; `n` muda a cada pedido. */
  pedido: { acao: Acao; n: number } | null;
  aoCriar: () => void;
}

function digitando(e: KeyboardEvent): boolean {
  const el = e.target as HTMLElement | null;
  return !!el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable);
}

export default function Visualizador({ doc, paginaInicial, aoAbrir, aoFechar, aoDocumento, aoAbrirCaminho, ativa, pedido, aoCriar }: Props) {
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
  const [ferramenta, setFerramenta] = useState<Ferramenta | null>(null);
  const [cor, setCor] = useState("#ffd500");
  const [dialogo, setDialogo] = useState<Dialogo | null>(null);
  const [nota, setNota] = useState<{ pagina: number; rects: Rect[] } | null>(null);
  /** Área escolhida que aguarda os dados em um diálogo. */
  const [areaEscolhida, setArea] = useState<{ tipo: "texto" | "link" | "campo"; pagina: number; rect: Rect; selecao?: Rect[] } | null>(null);
  const [textoAlvo, setTextoAlvo] = useState<{ pagina: number; objeto: ObjetoPagina } | null>(null);
  const [assinatura, setAssinatura] = useState<Assinatura | null>(null);
  const [objetoEscolhido, setObjetoEscolhido] = useState<{ pagina: number; indice: number } | null>(null);
  const [campos, setCampos] = useState<Campo[]>([]);
  const [tarjas, setTarjas] = useState<Area[]>([]);
  // Alterar as páginas muda as posições: as marcações deixam de valer.
  useEffect(() => setTarjas([]), [doc.revision]);
  const [valores, setValores] = useState<Record<string, string>>({});
  const [campoPagina, setCampoPagina] = useState(String(atual + 1));
  /** Mão: arrastar rola o documento em vez de selecionar texto. */
  const [mao, setMao] = useState(false);
  /** Lupa (janela) ou Ampliar (lente); exclusivas com seleção e mão. */
  const [lupa, setLupa] = useState<ModoLupa | null>(null);
  const [nivelLupa, setNivelLupa] = useState(() => Number(localStorage.getItem("nivel-lupa")) || 200);
  useEffect(() => localStorage.setItem("nivel-lupa", String(nivelLupa)), [nivelLupa]);
  /** Vista da aba "IA"; `null` enquanto a IA não foi usada neste documento. */
  const [vistaIA, setVistaIA] = useState<VistaIA | null>(null);
  const [larguraPainel, setLarguraPainel] = useState(() =>
    limitarLargura(Number(localStorage.getItem("largura-painel")) || LARGURA_PAINEL_PADRAO),
  );
  useEffect(() => localStorage.setItem("largura-painel", String(larguraPainel)), [larguraPainel]);
  /** Verdadeiro enquanto o usuário arrasta a borda do painel lateral. */
  const arrastandoPainel = useRef(false);
  const abrirIA = useCallback((vista: VistaIA) => {
    setVistaIA(vista);
    setAba("ia");
  }, []);
  // "Dados confidenciais" pode ser pedido por qualquer menu: abre na aba "IA".
  useEffect(() => {
    if (dialogo !== "sensiveis") return;
    setDialogo(null);
    abrirIA("sensiveis");
  }, [dialogo, abrirIA]);
  /** Página onde a leitura em voz alta começou; `null` desligada. */
  const [voz, setVoz] = useState<{ n: number; pagina: number; selecao: Selecao | null } | null>(null);
  const [fala, setFala] = useState<{ page: number; rects: Rect[] } | null>(null);
  const puxando = useRef<{ x: number; y: number; esquerda: number; topo: number } | null>(null);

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
      // Zoom livre: ao alargar o painel lateral, reduz o zoom só se a página deixar de caber.
      if (modoZoom === "livre" && arrastandoPainel.current) {
        const cabe = calcularAjuste("largura");
        if (cabe && zoom > cabe + 0.002) definirZoom(cabe, "livre");
      }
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

  // Trecho apontado pela IA (dado confidencial ou citação do assistente).
  const [realceIA, setRealceIA] = useState<{ page: number; rects: Rect[] } | null>(null);
  const destacar = useCallback(
    (page: number, rects: Rect[]) => {
      setRealceIA(rects.length ? { page, rects } : null);
      const r = rects[0];
      irPara(page, r ? topoExibido(r, doc.pages[page]) : 0);
    },
    [irPara, doc.pages],
  );

  useEffect(() => {
    if (!hitAtivo) return;
    setRealceIA(null);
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

  // ---- Edição -----------------------------------------------------------
  const ocupado = useRef(false);
  /** Executa uma alteração por vez e atualiza o documento na tela. */
  const alterar = useCallback(
    async (acao: () => Promise<DocumentInfo | null>) => {
      if (ocupado.current) return null;
      ocupado.current = true;
      try {
        const novo = await acao();
        if (novo) {
          guardarPosicao();
          setResultado(null);
          setAtual((a) => Math.min(a, novo.pages.length - 1));
          aoDocumento(novo);
        }
        return novo;
      } catch (e) {
        await mostrarErro(e);
        return null;
      } finally {
        ocupado.current = false;
      }
    },
    [aoDocumento],
  );
  const editar = (op: Operacao) => alterar(() => api.editar(doc.id, op));

  // As páginas são recriadas a cada revisão: volta ao mesmo ponto da rolagem.
  useLayoutEffect(() => {
    const el = area.current;
    if (el && posicaoRelativa.current !== null) {
      el.scrollTop = posicaoRelativa.current * el.scrollHeight;
      posicaoRelativa.current = null;
    }
  }, [doc.revision]);

  const anotar = (page: number, kind: TipoAnotacao, rects: Rect[], strokes: number[][], contents = "") => {
    const annotation: NovaAnotacao = { page, kind, rects, strokes, color: cor, contents, author: "", date: dataAtualPdf() };
    return editar({ type: "annotate", annotation });
  };

  const marcarSelecao = async (kind: TipoAnotacao) => {
    const selecao = selecaoPorPagina(paginas.current, doc.pages, escala);
    if (selecao.size === 0) {
      await message(t("barra.selecione"), { title: t("app.nome") });
      return;
    }
    window.getSelection()?.removeAllRanges();
    for (const [pagina, rects] of selecao) await anotar(pagina, kind, rects, []);
  };

  const desenhado = (pagina: number, rects: Rect[], strokes: number[][]) => {
    if (ferramenta === "tarja") setTarjas((a) => [...a, [pagina, rects[0]]]);
    else if (ferramenta === "nota") setNota({ pagina, rects });
    else if (ferramenta === "texto" || ferramenta === "link" || ferramenta === "campo") {
      setArea({ tipo: ferramenta, pagina, rect: rects[0] });
      setFerramenta(null);
    } else if (ferramenta === "imagem") {
      setFerramenta(null);
      void open({ multiple: false, directory: false, filters: FILTRO_IMAGEM }).then((path) => {
        if (typeof path === "string") aplicarConteudo({ type: "addImage", page: pagina, rect: rects[0], path });
      });
    } else if (ferramenta === "assinar") {
      setFerramenta(null);
      if (assinatura) {
        aplicarConteudo({ type: "sign", page: pagina, rect: rects[0], signature: assinatura, color: "#10206b" });
        // Já deixa a assinatura pronta para arrastar e redimensionar.
        setFerramenta("objetos");
      }
    } else if (ferramenta && ferramenta !== "objetos" && ferramenta !== "formulario") {
      const tipo = ferramenta === "desenho" ? "ink" : ferramenta === "retangulo" ? "square" : "circle";
      void anotar(pagina, tipo, rects, strokes);
    }
  };

  const aplicarDialogo = (op: Operacao) => {
    setDialogo(null);
    const antes = doc.fileSize;
    void editar(op).then((novo) => {
      if (novo && op.type === "compress") {
        const valores = { antes: formatarTamanho(antes), depois: formatarTamanho(novo.fileSize) };
        void message(t("compactar.resultado", valores), { title: t("compactar.titulo") });
      }
    });
  };

  // ---- Formulários ------------------------------------------------------
  const preenchendo = ferramenta === "formulario";
  const pendentes = Object.entries(valores);

  useEffect(() => {
    if (!preenchendo) return;
    let vivo = true;
    api
      .campos(doc.id)
      .then(async (c) => {
        if (!vivo) return;
        setCampos(c);
        if (c.length === 0) await message(t("form.semCampos"), { title: t("app.nome") });
      })
      .catch(mostrarErro);
    return () => {
      vivo = false;
    };
  }, [preenchendo, doc.id, doc.revision]);

  const digitar = (nome: string, valor: string) => {
    setValores((v) => ({ ...v, [nome]: valor }));
    // Marca como alterado para o aplicativo pedir confirmação ao fechar.
    if (!doc.modified) aoDocumento({ ...doc, modified: true });
  };

  /** Grava no documento o que foi digitado. */
  const aplicarValores = async (): Promise<DocumentInfo> => {
    if (pendentes.length === 0) return doc;
    const novo = await api.editar(doc.id, { type: "fill", values: pendentes });
    setValores({});
    return novo;
  };

  // Sair do preenchimento grava o que foi digitado.
  const escolherFerramenta = (f: Ferramenta | null) => {
    if (preenchendo && f !== "formulario") void alterar(aplicarValores);
    setObjetoEscolhido(null);
    // Com texto selecionado, o link vai sobre ele em vez de pedir uma área.
    if (f === "link") {
      const [primeira] = selecaoPorPagina(paginas.current, doc.pages, escala);
      if (primeira) {
        const [pagina, rects] = primeira;
        window.getSelection()?.removeAllRanges();
        setFerramenta(null);
        setArea({ tipo: "link", pagina, rect: rects[0], selecao: rects });
        return;
      }
    }
    setFerramenta(f);
  };

  const exportarDados = async () => {
    const destino = await save({
      defaultPath: doc.path.replace(/\.[^.\\/]+$/, ".xfdf"),
      filters: [{ name: "XFDF", extensions: ["xfdf"] }],
    });
    if (!destino) return;
    await alterar(async () => {
      const novo = await aplicarValores();
      await api.exportarDados(doc.id, destino);
      return novo;
    });
  };

  const aoSalvar = (comoNovo: boolean) =>
    void alterar(async () => {
      const pronto = await aplicarValores();
      if (preenchendo) {
        const faltam = (await api.campos(doc.id)).filter((c) => c.required && (!c.value || c.value === "Off"));
        const nomes = [...new Set(faltam.map((c) => c.name))].join(", ");
        if (nomes && !(await ask(t("form.faltam", { campos: nomes }), { title: t("barra.salvar"), kind: "warning" }))) {
          return pronto;
        }
      }
      return (await salvarDocumento(pronto, comoNovo)) ?? pronto;
    });

  // ---- Conteúdo ---------------------------------------------------------
  const aplicarConteudo = (content: Conteudo) => {
    setArea(null);
    setTextoAlvo(null);
    setDialogo(null);
    void editar({ type: "content", content });
  };
  /** Imagem arrastada até outra página. */
  const levarImagem = (origem: number, indice: number, [px, py]: [number, number], caixa: DOMRect) => {
    const destino = paginas.current.findIndex((el) => {
      const c = el?.isConnected ? el.getBoundingClientRect() : null;
      return !!c && px >= c.left && px <= c.right && py >= c.top && py <= c.bottom;
    });
    if (destino < 0 || destino === origem) return false;
    const c = paginas.current[destino]!.getBoundingClientRect();
    // Mantém a imagem inteira dentro da página de destino.
    const largura = Math.min(caixa.width, c.width);
    const altura = Math.min(caixa.height, c.height);
    const x = Math.min(Math.max(caixa.x - c.left, 0), c.width - largura);
    const y = Math.min(Math.max(caixa.y - c.top, 0), c.height - altura);
    const ponto = (u: number, v: number) => paraPagina(u / escala, v / escala, doc.pages[destino]);
    const rect = retangulo(ponto(x, y), ponto(x + largura, y + altura));
    aplicarConteudo({ type: "moveImage", page: origem, index: indice, to: destino, rect });
    return true;
  };

  const aplicarTarjas = async (black: boolean) => {
    const ok = await ask(t("tarja.confirmar"), { title: t("tarja.titulo"), kind: "warning" });
    if (!ok) return;
    if (await editar({ type: "redact", areas: tarjas, black })) {
      setFerramenta(null);
      await message(t("tarja.pronto"), { title: t("tarja.titulo") });
    }
  };

  const aoHistorico = (refazer: boolean) => {
    setObjetoEscolhido(null);
    void alterar(() => api.historico(doc.id, refazer));
  };

  useEffect(() => {
    if (!pedido) return;
    if (pedido.acao === "ia") return abrirIA("assistente");
    if (doc.protected && pedido.acao !== "proteger") return;
    if (pedido.acao === "objetos") escolherFerramenta("objetos");
    else setDialogo(pedido.acao);
    // Só quando chega um pedido novo.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pedido?.n]);

  const excluirPagina = async () => {
    const ok = await ask(t("painel.confirmarExclusao", { n: atual + 1 }), { title: t("painel.excluirPagina"), kind: "warning" });
    if (!ok) return;
    const pages = doc.pages.map((_, page) => ({ from: "doc" as const, page, rotate: 0 })).filter((p) => p.page !== atual);
    await editar({ type: "arrange", pages, files: [] });
  };

  const usarMao = !ferramenta && !lupa && mao;
  const puxar = {
    onPointerDown: (e: React.PointerEvent) => {
      if (!usarMao || e.button !== 0) return;
      const el = area.current!;
      e.preventDefault();
      el.setPointerCapture(e.pointerId);
      puxando.current = { x: e.clientX, y: e.clientY, esquerda: el.scrollLeft, topo: el.scrollTop };
    },
    onPointerMove: (e: React.PointerEvent) => {
      const p = puxando.current;
      if (!p) return;
      area.current!.scrollLeft = p.esquerda - (e.clientX - p.x);
      area.current!.scrollTop = p.topo - (e.clientY - p.y);
    },
    onPointerUp: () => (puxando.current = null),
  };

  // Com texto selecionado, lê só ele; senão, a partir da página atual.
  const lerEmVozAlta = () => {
    const texto = window.getSelection()?.toString().trim() ?? "";
    const [primeira] = texto ? selecaoPorPagina(paginas.current, doc.pages, escala) : [];
    const selecao = primeira ? { texto, page: primeira[0], rects: primeira[1] } : null;
    setVoz((v) => ({ n: (v?.n ?? 0) + 1, pagina: selecao?.page ?? atual, selecao }));
  };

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
    if (!ativa) return;
    const onKey = (e: KeyboardEvent) => {
      const ctrl = e.ctrlKey || e.metaKey;
      if (ctrl && e.key.toLowerCase() === "f") {
        e.preventDefault();
        abrirPesquisa();
      } else if (ctrl && e.key.toLowerCase() === "p") {
        // Evita a impressão da própria janela pelo WebView.
        e.preventDefault();
        setImpressao(true);
      } else if (impressao || dialogo || nota || areaEscolhida || textoAlvo) {
        return;
      } else if (ctrl && e.key.toLowerCase() === "s") {
        e.preventDefault();
        if (doc.modified || e.shiftKey || pendentes.length) aoSalvar(e.shiftKey);
      } else if (ctrl && !digitando(e) && e.key.toLowerCase() === "z") {
        e.preventDefault();
        aoHistorico(e.shiftKey);
      } else if (ctrl && !digitando(e) && e.key.toLowerCase() === "y") {
        e.preventDefault();
        aoHistorico(true);
      } else if (e.key === "F3" && resultado && resultado.hits.length > 0) {
        e.preventDefault();
        const n = resultado.hits.length;
        setAtivo((a) => (a + (e.shiftKey ? -1 : 1) + n) % n);
      } else if (e.key === "F11") {
        e.preventDefault();
        void alternarTelaCheia();
      } else if (e.key === "Escape" && !digitando(e)) {
        if (ferramenta) escolherFerramenta(null);
        else if (lupa) setLupa(null);
        else if (realceIA) setRealceIA(null);
        else if (leitura) setLeitura(false);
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
  }, [resultado, leitura, telaCheia, alternarTelaCheia, passoZoom, aplicarModo, aoFechar, irPara, layout, total, impressao, dialogo, nota, ferramenta, doc, areaEscolhida, textoAlvo, valores, ativa, realceIA, lupa]);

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
            <button className="acao" onClick={aoAbrir}>
              <FolderOpen size={18} aria-hidden />
              {t("ferr.abrir")}
            </button>
            <button className="acao" onClick={() => aoSalvar(false)} disabled={!doc.modified && pendentes.length === 0}>
              <Save size={18} aria-hidden />
              {t("ferr.salvar")}
            </button>
            <button className="icone" onClick={() => aoSalvar(true)} disabled={doc.protected} title={t("barra.salvarComo")} aria-label={t("barra.salvarComo")}>
              <SaveAll size={18} />
            </button>
            <button className="acao" onClick={() => setImpressao(true)}>
              <Printer size={18} aria-hidden />
              {t("ferr.imprimir")}
            </button>
            <button className="acao" onClick={() => void exportarDados()} disabled={doc.protected} title={t("barra.exportarDados")} aria-label={t("barra.exportarDados")}>
              <Download size={18} aria-hidden />
            </button>
            <button className="acao" onClick={() => setDialogo("pdfa")} disabled={doc.protected} title={t("pdfa.titulo")} aria-label={t("pdfa.titulo")}>
              <Archive size={18} aria-hidden />
            </button>
            <button className="acao" onClick={() => setDialogo("exportar")} disabled={doc.protected} title={t("exportar.titulo")} aria-label={t("exportar.titulo")}>
              <FileOutput size={18} aria-hidden />
            </button>
            <span className="separador" />
            <button className="icone" onClick={() => aoHistorico(false)} disabled={!doc.canUndo} title={t("barra.desfazer")} aria-label={t("barra.desfazer")}>
              <Undo2 size={18} />
            </button>
            <button className="icone" onClick={() => aoHistorico(true)} disabled={!doc.canRedo} title={t("barra.refazer")} aria-label={t("barra.refazer")}>
              <Redo2 size={18} />
            </button>
            {doc.pdfa && <span className="selo">{doc.pdfa}</span>}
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
            <button
              className="icone"
              onClick={() => setPropriedades(true)}
              title={t("barra.propriedades")}
              aria-label={t("barra.propriedades")}
            >
              <Info size={18} />
            </button>
          </div>
        </header>
      )}

      {!leitura && (
        <BarraEdicao
          doc={doc}
          ferramenta={ferramenta}
          cor={cor}
          aoCor={setCor}
          aoFerramenta={escolherFerramenta}
          aoMarcar={(tipo) => void marcarSelecao(tipo)}
          aoGirar={() => void editar({ type: "rotate", pages: [atual], degrees: 90 })}
          aoDialogo={setDialogo}
          aoPropriedades={() => setPropriedades(true)}
        />
      )}

      <div className="corpo">
        {!leitura && (
          <PainelLateral
            doc={doc}
            aba={aba}
            atual={atual}
            aoMudarAba={(nova) => {
              if (nova === "ia" && !vistaIA) setVistaIA("assistente");
              setAba(nova);
            }}
            largura={larguraPainel}
            aoLargura={setLarguraPainel}
            aoArrastar={(ativo) => (arrastandoPainel.current = ativo)}
            tituloIA={vistaIA === "sensiveis" ? t("sensiveis.titulo") : t("ia.titulo")}
            conteudoIA={
              vistaIA && (
                <ResultadosIA
                  doc={doc}
                  vista={vistaIA}
                  aoVista={setVistaIA}
                  irPara={irPara}
                  aoDestacar={destacar}
                  aoMarcar={(areas) => {
                    escolherFerramenta("tarja");
                    setTarjas((a) => [...a, ...areas]);
                  }}
                />
              )
            }
            irPara={irPara}
            aoExcluirAnotacao={(page, index) => void editar({ type: "deleteAnnotation", page, index })}
            aoGirar={(degrees) => void editar({ type: "rotate", pages: [atual], degrees })}
            aoExcluirPagina={() => void excluirPagina()}
            aoOrganizar={() => setDialogo("organizar")}
          />
        )}

        <div className="area-wrap">
          {ferramenta === "tarja" && !leitura && (
            <BarraTarja
              doc={doc}
              areas={tarjas}
              aoMarcar={(novas) => setTarjas((a) => [...a, ...novas])}
              aoLimpar={() => setTarjas([])}
              aoAplicar={(preto) => void aplicarTarjas(preto)}
            />
          )}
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
          {voz && ativa && (
            <LeituraVoz key={voz.n} doc={doc} inicio={voz.pagina} selecao={voz.selecao} aoDestacar={setFala} irPara={irPara} aoFechar={() => setVoz(null)} />
          )}
          {lupa && !ferramenta && !leitura && (
            <Lupa
              modo={lupa}
              doc={doc.id}
              revisao={doc.revision}
              area={area}
              paginas={paginas}
              nivel={nivelLupa}
              aoNivel={setNivelLupa}
              aoFechar={() => setLupa(null)}
            />
          )}
          <div
            ref={area}
            className={`area layout-${layout}${usarMao ? " mao" : ""}${lupa && !ferramenta ? ` com-lupa-${lupa}` : ""}`}
            {...puxar}
            onScroll={aoRolar}
            tabIndex={0}
            aria-label={doc.title || doc.fileName}
          >
            {linhas.map((linha) => (
              <div className="linha" key={linha.join("-")}>
                {linha.map((i) => (
                  <Pagina
                    key={`${doc.revision}-${i}`}
                    doc={doc.id}
                    revisao={doc.revision}
                    sobreposicao={
                      ferramenta === "objetos" ? (
                        <CamadaObjetos
                          doc={doc.id}
                          revisao={doc.revision}
                          pagina={i}
                          tamanho={doc.pages[i]}
                          escala={escala}
                          aoEditarTexto={(objeto) => setTextoAlvo({ pagina: i, objeto })}
                          aoAlterar={aplicarConteudo}
                          aoSoltarFora={(indice, ponteiro, caixa) => levarImagem(i, indice, ponteiro, caixa)}
                          escolhido={objetoEscolhido?.pagina === i ? objetoEscolhido.indice : null}
                          aoEscolher={(indice) => setObjetoEscolhido(indice === null ? null : { pagina: i, indice })}
                        />
                      ) : preenchendo ? (
                        <CamadaFormulario
                          campos={campos.filter((c) => c.page === i)}
                          valores={valores}
                          tamanho={doc.pages[i]}
                          escala={escala}
                          aoMudar={digitar}
                          aoExcluir={(name) =>
                            void ask(t("form.confirmarExclusao", { campo: name }), { title: t("form.excluir") }).then(
                              (sim) => void (sim && editar({ type: "deleteField", name })),
                            )
                          }
                        />
                      ) : (
                        ferramenta && (
                          <>
                            <CamadaDesenho
                              ferramenta={ferramenta}
                              tamanho={doc.pages[i]}
                              escala={escala}
                              cor={cor}
                              aoConcluir={(rects, strokes) => desenhado(i, rects, strokes)}
                            />
                            {ferramenta === "tarja" && (
                              <CamadaTarjas
                                areas={tarjas}
                                pagina={i}
                                doc={doc}
                                escala={escala}
                                aoRemover={(n) => setTarjas((a) => a.filter((_, k) => k !== n))}
                              />
                            )}
                          </>
                        )
                      )
                    }
                    indice={i}
                    tamanho={doc.pages[i]}
                    escala={escala}
                    raiz={area}
                    destaques={destaques.get(i)}
                    ativo={
                      fala?.page === i
                        ? fala.rects
                        : realceIA?.page === i
                          ? realceIA.rects
                          : hitAtivo?.page === i
                            ? hitAtivo.rects
                            : undefined
                    }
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
        {!leitura && (
          <PainelFerramentas
            aoIA={() => abrirIA("assistente")}
            aoVoz={lerEmVozAlta}
            bloqueado={doc.protected}
            aoCriar={aoCriar}
            aoFerramenta={escolherFerramenta}
            aoDialogo={setDialogo}
            aoComentarios={() => setAba("comentarios")}
          />
        )}
      </div>

      {/* Navegação, ferramentas de seleção, zoom e modo de exibição ficam no rodapé. */}
      {!leitura && (
        <footer className="barra rodape" role="toolbar" aria-label={t("barra.navegacao")}>
          {/* Coluna vazia à esquerda: mantém o grupo do meio centralizado. */}
          <div className="barra-grupo" />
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

            <button className={!mao && !lupa ? "icone ligado" : "icone"} onClick={() => (setMao(false), setLupa(null), escolherFerramenta(null))} aria-pressed={!mao && !lupa} title={t("ferr.selecionar")} aria-label={t("ferr.selecionar")}>
              <MousePointer2 size={18} />
            </button>
            <button className={mao && !lupa ? "icone ligado" : "icone"} onClick={() => (setMao(true), setLupa(null), escolherFerramenta(null))} aria-pressed={mao && !lupa} title={t("ferr.mao")} aria-label={t("ferr.mao")}>
              <Hand size={18} />
            </button>
            {(
              [
                ["janela", ScanSearch, "ferr.lupa"],
                ["lente", ScanEye, "ferr.ampliar"],
              ] as const
            ).map(([modo, Icone, rotulo]) => (
              <button
                key={modo}
                className={lupa === modo ? "icone ligado" : "icone"}
                onClick={() => {
                  escolherFerramenta(null);
                  setLupa(lupa === modo ? null : modo);
                }}
                aria-pressed={lupa === modo}
                title={t(rotulo)}
                aria-label={t(rotulo)}
              >
                <Icone size={18} />
              </button>
            ))}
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
          </div>
        </footer>
      )}

      {impressao && <DialogoImpressao doc={doc} atual={atual} aoFechar={() => setImpressao(false)} />}
      {dialogo === "exportar" && <DialogoExportar doc={doc} aoFechar={() => setDialogo(null)} />}
      {dialogo === "pdfa" && <DialogoPdfa doc={doc} aoFechar={() => setDialogo(null)} />}
      {dialogo === "ocr" && (
        <DialogoOcr doc={doc} atual={atual} aoAplicar={aplicarConteudo} aoFechar={() => setDialogo(null)} />
      )}
      {dialogo === "higienizar" && (
        <DialogoHigienizar
          doc={doc}
          aoFechar={() => setDialogo(null)}
          aoAplicar={(comments) => aplicarDialogo({ type: "sanitize", comments })}
        />
      )}
      {dialogo === "certificado" && (
        <DialogoCertificado doc={doc} atual={atual} aoAssinado={aoAbrirCaminho} aoFechar={() => setDialogo(null)} />
      )}
      {dialogo === "validar" && <DialogoValidar doc={doc} aoFechar={() => setDialogo(null)} />}
      {dialogo === "acessibilidade" && <DialogoAcessibilidade doc={doc} aoEditar={editar} aoFechar={() => setDialogo(null)} />}
      {dialogo === "padroes" && <DialogoPadroes doc={doc} aoFechar={() => setDialogo(null)} />}
      {dialogo === "comparar" && <DialogoComparar doc={doc} aoFechar={() => setDialogo(null)} />}
      {dialogo === "organizar" && <Organizar doc={doc} aoAplicar={aplicarDialogo} aoFechar={() => setDialogo(null)} />}
      {dialogo === "corte" && (
        <DialogoCorte doc={doc} atual={atual} aoAplicar={aplicarDialogo} aoFechar={() => setDialogo(null)} />
      )}
      {dialogo === "compactar" && <DialogoCompactar doc={doc} aoAplicar={aplicarDialogo} aoFechar={() => setDialogo(null)} />}
      {dialogo === "proteger" && (
        <DialogoProteger doc={doc} aoDocumento={aoDocumento} aoFechar={() => setDialogo(null)} />
      )}
      {nota && (
        <DialogoNota
          aoFechar={() => setNota(null)}
          aoConfirmar={(texto) => {
            setNota(null);
            setFerramenta(null);
            void anotar(nota.pagina, "note", nota.rects, [], texto);
          }}
        />
      )}
      {dialogo === "cabecalho" && (
        <DialogoCabecalho doc={doc} atual={atual} aoAplicar={aplicarConteudo} aoFechar={() => setDialogo(null)} />
      )}
      {dialogo === "marca" && (
        <DialogoMarca doc={doc} atual={atual} aoAplicar={aplicarConteudo} aoFechar={() => setDialogo(null)} />
      )}
      {dialogo === "assinatura" && (
        <DialogoAssinatura
          aoFechar={() => setDialogo(null)}
          aoEscolher={(escolhida) => {
            setAssinatura(escolhida);
            setDialogo(null);
            escolherFerramenta("assinar");
          }}
        />
      )}
      {areaEscolhida?.tipo === "texto" && (
        <DialogoTextoNovo pagina={areaEscolhida.pagina} rect={areaEscolhida.rect} aoAplicar={aplicarConteudo} aoFechar={() => setArea(null)} />
      )}
      {areaEscolhida?.tipo === "link" && (
        <DialogoLink
          doc={doc}
          sobreTexto={!!areaEscolhida.selecao}
          aoFechar={() => setArea(null)}
          aoConfirmar={(url, target, underline) => {
            setArea(null);
            const rects = areaEscolhida.selecao ?? [areaEscolhida.rect];
            void editar({ type: "link", page: areaEscolhida.pagina, rects, underline, url, target });
          }}
        />
      )}
      {areaEscolhida?.tipo === "campo" && (
        <DialogoCampo
          pagina={areaEscolhida.pagina}
          rect={areaEscolhida.rect}
          aoFechar={() => setArea(null)}
          aoConfirmar={(field) => {
            setArea(null);
            void editar({ type: "createField", field });
          }}
        />
      )}
      {textoAlvo && (
        <DialogoTextoExistente
          pagina={textoAlvo.pagina}
          objeto={textoAlvo.objeto}
          aoAplicar={aplicarConteudo}
          aoFechar={() => setTextoAlvo(null)}
        />
      )}
      {propriedades && <Propriedades doc={doc} aoFechar={() => setPropriedades(false)} />}
    </div>
  );
}
