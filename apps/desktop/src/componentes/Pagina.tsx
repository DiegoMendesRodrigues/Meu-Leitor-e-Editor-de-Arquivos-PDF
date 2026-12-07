// SPDX-License-Identifier: GPL-3.0-or-later
import { memo, useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { api, urlPagina, type PageLink, type PageSize, type Rect, type TextSpan } from "../api";
import { t } from "../i18n";
import { tamanhoExibido, transformacaoCamada } from "./geometria";

interface TextoMedido extends TextSpan {
  /** Fator horizontal para o texto transparente cobrir exatamente o texto da imagem. */
  escalaX: number;
}

interface DadosPagina {
  textos: TextoMedido[];
  links: PageLink[];
}

// Texto e links não mudam enquanto o documento está aberto: guardados por documento/página.
const cache = new Map<string, DadosPagina>();
const CACHE_MAX = 400;

let canvas: CanvasRenderingContext2D | null = null;
function larguraEm100px(texto: string): number {
  canvas ??= document.createElement("canvas").getContext("2d");
  if (!canvas) return texto.length * 50;
  canvas.font = "100px sans-serif";
  return canvas.measureText(texto).width;
}

async function carregarDados(doc: number, pagina: number, revisao: number): Promise<DadosPagina> {
  const chave = `${doc}:${revisao}:${pagina}`;
  const existente = cache.get(chave);
  if (existente) return existente;
  const [spans, links] = await Promise.all([api.textoPagina(doc, pagina), api.linksPagina(doc, pagina)]);
  const textos = spans.map((s) => {
    const [, , w, h] = s.rect;
    const medida = (larguraEm100px(s.text) / 100) * h;
    return { ...s, escalaX: medida > 0 ? w / medida : 1 };
  });
  const dados = { textos, links };
  if (cache.size > CACHE_MAX) cache.delete(cache.keys().next().value!);
  cache.set(chave, dados);
  return dados;
}

export function limparCacheDocumento(doc: number) {
  for (const k of [...cache.keys()]) if (k.startsWith(`${doc}:`)) cache.delete(k);
}

interface Props {
  doc: number;
  revisao: number;
  /** Desenho de anotações, quando há uma ferramenta ativa. */
  sobreposicao?: ReactNode;
  indice: number;
  tamanho: PageSize;
  /** Pixels CSS por ponto PDF. */
  escala: number;
  raiz: RefObject<HTMLElement | null>;
  destaques?: Rect[];
  ativo?: Rect[];
  registrar: (indice: number, el: HTMLDivElement | null) => void;
  aoLink: (link: PageLink) => void;
}

function Pagina({ doc, revisao, sobreposicao, indice, tamanho, escala, raiz, destaques, ativo, registrar, aoLink }: Props) {
  const ref = useRef<HTMLDivElement | null>(null);
  const [perto, setPerto] = useState(false);
  const [src, setSrc] = useState<string | null>(null);
  const [dados, setDados] = useState<DadosPagina | null>(null);

  const [wExib, hExib] = tamanhoExibido(tamanho);
  const largura = wExib * escala;
  const altura = hExib * escala;
  const dpr = window.devicePixelRatio || 1;
  // Arredonda para múltiplos de 16 px: evita pedir nova imagem a cada pequeno ajuste.
  const larguraPx = Math.ceil((largura * dpr) / 16) * 16;
  const url = urlPagina(doc, indice, larguraPx, revisao);

  // Só trabalha nas páginas visíveis ou próximas da área visível.
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const obs = new IntersectionObserver(([e]) => setPerto(e.isIntersecting), {
      root: raiz.current,
      rootMargin: "150% 0px 150% 0px",
    });
    obs.observe(el);
    return () => obs.disconnect();
  }, [raiz]);

  // Troca a imagem só depois que a nova estiver decodificada (sem piscar ao mudar o zoom).
  useEffect(() => {
    if (!perto) {
      setSrc(null);
      return;
    }
    let cancelado = false;
    const img = new Image();
    img.src = url;
    img
      .decode()
      .then(() => !cancelado && setSrc(url))
      .catch(() => {});
    return () => {
      cancelado = true;
    };
  }, [perto, url]);

  useEffect(() => {
    if (!perto || dados) return;
    let cancelado = false;
    carregarDados(doc, indice, revisao)
      .then((d) => !cancelado && setDados(d))
      .catch(() => {});
    return () => {
      cancelado = true;
    };
  }, [perto, dados, doc, indice, revisao]);

  const caixa = (r: Rect) => ({
    left: r[0] * escala,
    top: r[1] * escala,
    width: r[2] * escala,
    height: r[3] * escala,
  });

  return (
    <div
      ref={(el) => {
        ref.current = el;
        registrar(indice, el);
      }}
      className="pagina"
      style={{ width: largura, height: altura }}
      role="region"
      aria-label={t("painel.paginaN", { n: indice + 1 })}
    >
      {src ? <img src={src} alt="" draggable={false} /> : <div className="pagina-carregando" aria-hidden />}
      {perto && (
        <div
          className="camada"
          style={{
            width: tamanho.width * escala,
            height: tamanho.height * escala,
            transform: transformacaoCamada(tamanho, escala),
          }}
        >
          {destaques?.map((r, i) => <div key={`d${i}`} className="destaque" style={caixa(r)} />)}
          {ativo?.map((r, i) => <div key={`a${i}`} className="destaque ativo" style={caixa(r)} />)}
          {dados?.textos.map((s, i) => (
            <span
              key={i}
              style={{
                left: s.rect[0] * escala,
                top: s.rect[1] * escala,
                fontSize: s.rect[3] * escala,
                transform: `scaleX(${s.escalaX})`,
              }}
            >
              {s.text.endsWith(" ") ? s.text : `${s.text} `}
            </span>
          ))}
          {dados?.links.map((l, i) => (
            <a
              key={`l${i}`}
              className="link"
              style={caixa(l.rect)}
              href={l.uri ?? `#pagina-${(l.page ?? 0) + 1}`}
              title={l.uri ?? t("painel.paginaN", { n: (l.page ?? 0) + 1 })}
              onClick={(e) => {
                e.preventDefault();
                aoLink(l);
              }}
            />
          ))}
        </div>
      )}
      {sobreposicao}
    </div>
  );
}

export default memo(Pagina);
