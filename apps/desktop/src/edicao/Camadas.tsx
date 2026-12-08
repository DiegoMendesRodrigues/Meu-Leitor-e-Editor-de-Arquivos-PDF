// SPDX-License-Identifier: GPL-3.0-or-later
// Camadas sobre a página: objetos editáveis e campos de formulário.
import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { ImageUp, RefreshCw, RotateCw, Trash2 } from "lucide-react";
import { api, type PageSize, type Rect } from "../api";
import { t } from "../i18n";
import { transformacaoCamada } from "../componentes/geometria";
import { FILTRO_IMAGEM, mostrarErro } from "./acoes";
import type { Campo, Conteudo, ObjetoPagina } from "./tipos";

/** Caixa do tamanho da página sem rotação, girada para coincidir com a imagem. */
function estiloCamada(p: PageSize, escala: number): React.CSSProperties {
  return { width: p.width * escala, height: p.height * escala, transform: transformacaoCamada(p, escala) };
}

const posicao = ([x, y, w, h]: Rect, escala: number): React.CSSProperties => ({
  left: x * escala,
  top: y * escala,
  width: w * escala,
  height: h * escala,
});

/** Deslocamento na tela convertido para o espaço sem rotação. */
function girarDeslocamento(dx: number, dy: number, p: PageSize): [number, number] {
  if (p.rotation === 90) return [dy, -dx];
  if (p.rotation === 180) return [-dx, -dy];
  if (p.rotation === 270) return [-dy, dx];
  return [dx, dy];
}

interface PropsObjetos {
  doc: number;
  revisao: number;
  pagina: number;
  tamanho: PageSize;
  escala: number;
  aoEditarTexto: (objeto: ObjetoPagina) => void;
  aoAlterar: (c: Conteudo) => void;
  /** Imagem solta fora da página: devolve `true` se foi para outra. */
  aoSoltarFora: (indice: number, ponteiro: [number, number], caixa: DOMRect) => boolean;
  /** Fica no visualizador para sobreviver à recriação da página após cada mudança. */
  escolhido: number | null;
  aoEscolher: (indice: number | null) => void;
}

export function CamadaObjetos({ doc, revisao, pagina, tamanho, escala, aoEditarTexto, aoAlterar, aoSoltarFora, escolhido, aoEscolher }: PropsObjetos) {
  const raiz = useRef<HTMLDivElement>(null);
  const [objetos, setObjetos] = useState<ObjetoPagina[]>([]);
  /** Ângulo mostrado enquanto o usuário gira (graus, sentido horário). */
  const [angulo, setAngulo] = useState(0);
  const giro = useRef<{ cx: number; cy: number; ultimo: number; total: number } | null>(null);
  const jaEscolhido = useRef(false);
  const [previa, setPrevia] = useState<Rect | null>(null);
  const arrasto = useRef<{ x: number; y: number; redimensionar: boolean; original: Rect; rolagem: number; caixa: DOMRect } | null>(null);
  const areaRolavel = () => raiz.current?.closest<HTMLElement>(".area") ?? null;

  // Só consulta as páginas que aparecem na tela.
  useEffect(() => {
    let vivo = true;
    const observador = new IntersectionObserver(([e]) => {
      if (!e.isIntersecting) return;
      observador.disconnect();
      api
        .objetosPagina(doc, pagina)
        .then((o) => vivo && setObjetos(o))
        .catch(mostrarErro);
    });
    if (raiz.current) observador.observe(raiz.current);
    return () => {
      vivo = false;
      observador.disconnect();
    };
  }, [doc, revisao, pagina]);

  const iniciar = (e: React.PointerEvent, o: ObjetoPagina, redimensionar: boolean) => {
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    jaEscolhido.current = escolhido === o.index;
    aoEscolher(o.index);
    setPrevia(null);
    const caixa = e.currentTarget.getBoundingClientRect();
    const rolagem = areaRolavel()?.scrollTop ?? 0;
    arrasto.current = { x: e.clientX, y: e.clientY, redimensionar, original: o.rect, rolagem, caixa };
  };
  const mover = (e: React.PointerEvent) => {
    const a = arrasto.current;
    if (!a) return;
    // Perto da borda a área rola, para alcançar outras páginas.
    const area = areaRolavel();
    if (area && !a.redimensionar) {
      const limites = area.getBoundingClientRect();
      if (e.clientY > limites.bottom - 40) area.scrollTop += 20;
      else if (e.clientY < limites.top + 40) area.scrollTop -= 20;
    }
    const rolou = (area?.scrollTop ?? 0) - a.rolagem;
    const [dx, dy] = girarDeslocamento((e.clientX - a.x) / escala, (e.clientY - a.y + rolou) / escala, tamanho);
    if (Math.abs(dx) + Math.abs(dy) < 2) return;
    const [x, y, w, h] = a.original;
    setPrevia(a.redimensionar ? [x, y, Math.max(8, w + dx), Math.max(8, h + dy)] : [x + dx, y + dy, w, h]);
  };
  const soltar = (e: React.PointerEvent, o: ObjetoPagina) => {
    const a = arrasto.current;
    arrasto.current = null;
    if (!a) return;
    if (!previa) {
      // O primeiro clique seleciona; o segundo abre o editor de texto.
      if (o.kind === "text" && jaEscolhido.current) aoEditarTexto(o);
    } else if (a.redimensionar) {
      aoAlterar({ type: "editImage", page: pagina, index: o.index, rect: previa });
    } else {
      const caixa = new DOMRect(
        e.clientX - (a.x - a.caixa.x),
        e.clientY - (a.y - a.caixa.y),
        a.caixa.width,
        a.caixa.height,
      );
      if (o.kind !== "text" && aoSoltarFora(o.index, [e.clientX, e.clientY], caixa)) {
        aoEscolher(null);
        return;
      }
      const [x, y] = a.original;
      aoAlterar({ type: "transform", page: pagina, index: o.index, dx: previa[0] - x, dy: previa[1] - y });
    }
  };

  const direcao = (e: React.PointerEvent, cx: number, cy: number) =>
    (Math.atan2(e.clientY - cy, e.clientX - cx) * 180) / Math.PI;

  const iniciarGiro = (e: React.PointerEvent) => {
    e.stopPropagation();
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    const caixa = e.currentTarget.parentElement!.getBoundingClientRect();
    const cx = caixa.left + caixa.width / 2;
    const cy = caixa.top + caixa.height / 2;
    giro.current = { cx, cy, ultimo: direcao(e, cx, cy), total: 0 };
  };
  const girando = (e: React.PointerEvent) => {
    e.stopPropagation();
    const g = giro.current;
    if (!g) return;
    const agora = direcao(e, g.cx, g.cy);
    // Soma o menor passo, para dar quantas voltas quiser nos dois sentidos.
    g.total += ((agora - g.ultimo + 540) % 360) - 180;
    g.ultimo = agora;
    setAngulo(e.shiftKey ? Math.round(g.total / 15) * 15 : Math.round(g.total));
  };
  const terminarGiro = (e: React.PointerEvent, o: ObjetoPagina) => {
    e.stopPropagation();
    giro.current = null;
    if (angulo % 360 !== 0) aoAlterar({ type: "transform", page: pagina, index: o.index, rotate: angulo });
    else setAngulo(0);
  };

  const excluir = (o: ObjetoPagina) => {
    aoEscolher(null);
    aoAlterar(
      o.kind === "text"
        ? { type: "editText", page: pagina, index: o.index, runs: [], rotate: 0 }
        : { type: "editImage", page: pagina, index: o.index, delete: true },
    );
  };

  /** Setas movem (Shift: de 10 em 10), Enter edita, R gira, Delete exclui. */
  const tecla = (e: React.KeyboardEvent, o: ObjetoPagina) => {
    const passo = e.shiftKey ? 10 : 1;
    const setas: Record<string, [number, number]> = {
      ArrowLeft: [-passo, 0],
      ArrowRight: [passo, 0],
      ArrowUp: [0, -passo],
      ArrowDown: [0, passo],
    };
    if (setas[e.key]) {
      const [dx, dy] = girarDeslocamento(...setas[e.key], tamanho);
      aoAlterar({ type: "transform", page: pagina, index: o.index, dx, dy });
    } else if (e.key === "Delete") excluir(o);
    else if (e.key === "Enter" && o.kind === "text") aoEditarTexto(o);
    else if (e.key.toLowerCase() === "r") aoAlterar({ type: "transform", page: pagina, index: o.index, rotate: 90 });
    else return;
    e.preventDefault();
    e.stopPropagation();
  };

  const substituir = async (o: ObjetoPagina) => {
    const path = await open({ multiple: false, directory: false, filters: FILTRO_IMAGEM });
    if (typeof path === "string") aoAlterar({ type: "editImage", page: pagina, index: o.index, path });
  };

  const acao = (rotulo: string, filho: React.ReactNode, aoClicar: () => void) => (
    <button type="button" className="icone pequeno" title={rotulo} aria-label={rotulo} onClick={aoClicar}>
      {filho}
    </button>
  );

  return (
    <div ref={raiz} className="camada-itens" style={estiloCamada(tamanho, escala)}>
      {objetos.map((o) => (
        <div
          key={o.index}
          className={`objeto ${o.kind === "text" ? "texto" : "imagem"}${escolhido === o.index ? " escolhido" : ""}`}
          style={{
            ...posicao(escolhido === o.index && previa ? previa : o.rect, escala),
            transform: escolhido === o.index && angulo ? `rotate(${angulo}deg)` : undefined,
          }}
          tabIndex={0}
          role="button"
          title={o.kind === "text" ? o.text : undefined}
          aria-label={o.kind === "text" ? `${t("objeto.editarTexto")}: ${o.text}` : t("objeto.imagem")}
          onPointerDown={(e) => iniciar(e, o, false)}
          onPointerMove={mover}
          onPointerUp={(e) => soltar(e, o)}
          onKeyDown={(e) => tecla(e, o)}
        >
          {escolhido === o.index && (
            <>
              <span
                className="objeto-acoes"
                onPointerDown={(e) => e.stopPropagation()}
                onPointerUp={(e) => e.stopPropagation()}
              >
                {acao(t("objeto.girar90"), <RotateCw size={14} />, () =>
                  aoAlterar({ type: "transform", page: pagina, index: o.index, rotate: 90 }),
                )}
                {o.kind === "image" && acao(t("objeto.substituir"), <ImageUp size={14} />, () => void substituir(o))}
                {acao(t("objeto.excluir"), <Trash2 size={14} />, () => excluir(o))}
              </span>
              <span
                className="objeto-giro"
                title={t("objeto.girarLivre")}
                onPointerDown={iniciarGiro}
                onPointerMove={girando}
                onPointerUp={(e) => terminarGiro(e, o)}
              >
                <RefreshCw size={14} aria-hidden />
              </span>
              {angulo !== 0 && <span className="objeto-angulo">{angulo}°</span>}
              {o.kind !== "text" && (
                <span
                  className="objeto-alca"
                  onPointerDown={(e) => iniciar(e, o, true)}
                  onPointerMove={mover}
                  onPointerUp={(e) => (e.stopPropagation(), soltar(e, o))}
                />
              )}
            </>
          )}
        </div>
      ))}
    </div>
  );
}

interface PropsCampos {
  campos: Campo[];
  valores: Record<string, string>;
  tamanho: PageSize;
  escala: number;
  aoMudar: (nome: string, valor: string) => void;
  aoExcluir: (nome: string) => void;
}

export function CamadaFormulario({ campos, valores, tamanho, escala, aoMudar, aoExcluir }: PropsCampos) {
  return (
    <div className="camada-itens" style={estiloCamada(tamanho, escala)}>
      {campos.map((c, i) => {
        const valor = valores[c.name] ?? c.value;
        const comum = {
          "aria-label": c.name,
          title: c.required ? `${c.name} (${t("form.obrigatorio")})` : c.name,
          disabled: c.readOnly,
          required: c.required,
        };
        const fonte = { fontSize: Math.min(11, c.rect[3] * 0.7) * escala };
        let controle;
        if (c.kind === "checkbox" || c.kind === "radio") {
          controle = (
            <input
              {...comum}
              required={false}
              type={c.kind === "checkbox" ? "checkbox" : "radio"}
              checked={valor === c.onValue}
              onChange={(e) => aoMudar(c.name, e.target.checked ? c.onValue : "Off")}
            />
          );
        } else if (c.kind === "choice") {
          controle = (
            <select {...comum} style={fonte} value={valor} onChange={(e) => aoMudar(c.name, e.target.value)}>
              <option value="" />
              {c.options.map((o) => (
                <option key={o}>{o}</option>
              ))}
            </select>
          );
        } else if (c.kind === "signature") {
          controle = <span className="campo-assinatura">{t("form.assinatura")}</span>;
        } else if (c.multiline) {
          controle = <textarea {...comum} style={fonte} value={valor} onChange={(e) => aoMudar(c.name, e.target.value)} />;
        } else {
          controle = <input {...comum} style={fonte} type="text" value={valor} onChange={(e) => aoMudar(c.name, e.target.value)} />;
        }
        return (
          <div key={`${c.name}-${i}`} className={c.required && !valor ? "campo pendente" : "campo"} style={posicao(c.rect, escala)}>
            {controle}
            <button
              type="button"
              className="icone pequeno campo-excluir"
              title={t("form.excluir")}
              aria-label={`${t("form.excluir")}: ${c.name}`}
              onClick={() => aoExcluir(c.name)}
            >
              <Trash2 size={12} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
