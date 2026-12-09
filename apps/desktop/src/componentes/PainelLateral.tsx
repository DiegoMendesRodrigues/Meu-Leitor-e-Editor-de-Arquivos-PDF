// SPDX-License-Identifier: GPL-3.0-or-later
import { memo, useEffect, useRef, useState } from "react";
import { save, message } from "@tauri-apps/plugin-dialog";
import { ArrowDown, ArrowLeftRight, ArrowUp, Bookmark, BookmarkPlus, Bot, ChevronDown, ChevronRight, Download, FileSymlink, History, LayoutGrid, MessageSquare, Paperclip, Pencil, RotateCcw, RotateCw, Trash2, X } from "lucide-react";
import { api, urlPagina, type AnnotationInfo, type DocumentInfo, type OutlineItem } from "../api";
import { dataPdf, formatarData, formatarTamanho, t, temChave } from "../i18n";
import { tamanhoExibido } from "./geometria";
import PainelVersoes from "../versoes/PainelVersoes";
import { inserir, mover, mudarPagina, remover, renomear, type Caminho } from "./marcadores";

export type Aba = "miniaturas" | "marcadores" | "anexos" | "comentarios" | "versoes" | "ia";

export const LARGURA_PAINEL_PADRAO = 300;
export const LARGURA_PAINEL_MIN = 200;
/** Fração máxima da janela que o painel pode ocupar. */
const FRACAO_MAX = 0.6;

export function limitarLargura(largura: number): number {
  const max = Math.max(LARGURA_PAINEL_MIN, window.innerWidth * FRACAO_MAX);
  return Math.round(Math.min(max, Math.max(LARGURA_PAINEL_MIN, largura)));
}

interface Props {
  doc: DocumentInfo;
  /** `null` deixa só o trilho de ícones. */
  aba: Aba | null;
  /** Largura do painel em pixels. */
  largura: number;
  aoLargura: (largura: number) => void;
  /** Avisa o início (`true`) e o fim (`false`) do arraste da borda. */
  aoArrastar: (ativo: boolean) => void;
  /** Conteúdo da aba "IA". Enquanto existir, fica montado mesmo com o painel fechado. */
  conteudoIA: React.ReactNode | null;
  tituloIA: string;
  atual: number;
  aoMudarAba: (aba: Aba | null) => void;
  aoGirar: (graus: number) => void;
  aoExcluirPagina: () => void;
  aoOrganizar: () => void;
  irPara: (pagina: number) => void;
  aoExcluirAnotacao: (pagina: number, indice: number) => void;
  aoMarcadores: (itens: OutlineItem[]) => void;
  /** Muda a cada pedido de "adicionar marcador" vindo de fora do painel. */
  pedidoMarcador: number;
  aoAbrirCaminho: (caminho: string) => void;
  aoCompararCom: (caminho: string) => void;
  aoRecarregar: () => void;
}

const ABAS: { id: Aba; icone: typeof LayoutGrid; rotulo: Parameters<typeof t>[0] }[] = [
  { id: "miniaturas", icone: LayoutGrid, rotulo: "painel.miniaturas" },
  { id: "marcadores", icone: Bookmark, rotulo: "painel.marcadores" },
  { id: "anexos", icone: Paperclip, rotulo: "painel.anexos" },
  { id: "comentarios", icone: MessageSquare, rotulo: "painel.comentarios" },
  { id: "versoes", icone: History, rotulo: "painel.versoes" },
  { id: "ia", icone: Bot, rotulo: "painel.ia" },
];

/** Borda arrastável que muda a largura do painel (também pelo teclado). */
function Alca({ largura, aoLargura, aoArrastar }: Pick<Props, "largura" | "aoLargura" | "aoArrastar">) {
  const inicio = useRef<{ x: number; largura: number } | null>(null);
  return (
    <div
      className="painel-alca"
      role="separator"
      aria-orientation="vertical"
      aria-valuenow={largura}
      aria-valuemin={LARGURA_PAINEL_MIN}
      aria-label={t("painel.redimensionar")}
      title={t("painel.redimensionar")}
      tabIndex={0}
      onPointerDown={(e) => {
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        inicio.current = { x: e.clientX, largura };
        aoArrastar(true);
      }}
      onPointerMove={(e) => {
        if (inicio.current) aoLargura(limitarLargura(inicio.current.largura + e.clientX - inicio.current.x));
      }}
      onPointerUp={(e) => {
        e.currentTarget.releasePointerCapture(e.pointerId);
        inicio.current = null;
        aoArrastar(false);
      }}
      onPointerCancel={() => {
        inicio.current = null;
        aoArrastar(false);
      }}
      onDoubleClick={() => aoLargura(limitarLargura(LARGURA_PAINEL_PADRAO))}
      onKeyDown={(e) => {
        const passo = e.shiftKey ? 64 : 16;
        if (e.key === "ArrowLeft") aoLargura(limitarLargura(largura - passo));
        else if (e.key === "ArrowRight") aoLargura(limitarLargura(largura + passo));
        else if (e.key === "Home") aoLargura(LARGURA_PAINEL_MIN);
        else return;
        e.preventDefault();
        e.stopPropagation();
      }}
    >
      <span className="painel-alca-botao" aria-hidden>
        <ArrowLeftRight size={16} />
      </span>
    </div>
  );
}

export default function PainelLateral(p: Props) {
  const { doc, aba, atual, aoMudarAba, irPara, aoExcluirAnotacao } = p;
  const acao = (rotulo: string, filho: React.ReactNode, aoClicar: () => void, desabilitado = false) => (
    <button type="button" className="icone" title={rotulo} aria-label={rotulo} onClick={aoClicar} disabled={doc.protected || desabilitado}>
      {filho}
    </button>
  );
  return (
    <>
      <nav className="trilho" aria-label={t("barra.painel")}>
        {ABAS.map(({ id, icone: Icone, rotulo }) => (
          <button
            key={id}
            aria-pressed={aba === id}
            className={aba === id ? "ligado" : ""}
            onClick={() => aoMudarAba(aba === id ? null : id)}
          >
            <Icone size={22} aria-hidden />
            {t(rotulo)}
            {id === "anexos" && doc.attachments.length > 0 && <span className="contador">{doc.attachments.length}</span>}
          </button>
        ))}
      </nav>
      {(aba || p.conteudoIA) && (
        <aside className="painel" style={{ width: p.largura }} hidden={!aba}>
          <header className="painel-topo">
            <strong>{aba === "ia" ? p.tituloIA : aba ? t(ABAS.find((a) => a.id === aba)!.rotulo) : ""}</strong>
            <button type="button" className="icone" onClick={() => aoMudarAba(null)} aria-label={t("prop.fechar")} title={t("prop.fechar")}>
              <X size={16} />
            </button>
          </header>
          {aba === "miniaturas" && (
            <div className="painel-acoes">
              {acao(t("barra.organizar"), <LayoutGrid size={18} />, p.aoOrganizar)}
              <span className="separador" />
              {acao(t("painel.excluirPagina"), <Trash2 size={18} />, p.aoExcluirPagina, doc.pages.length < 2)}
              {acao(t("painel.girarEsquerda"), <RotateCcw size={18} />, () => p.aoGirar(270))}
              {acao(t("barra.girar"), <RotateCw size={18} />, () => p.aoGirar(90))}
            </div>
          )}
          <div className="painel-conteudo">
            {aba === "miniaturas" && <Miniaturas doc={doc} atual={atual} irPara={irPara} />}
            {aba === "versoes" && (
              <PainelVersoes doc={doc} aoAbrirCopia={p.aoAbrirCaminho} aoComparar={p.aoCompararCom} aoRecarregar={p.aoRecarregar} />
            )}
            {aba === "marcadores" && (
              <Marcadores
                itens={doc.outline}
                atual={atual}
                irPara={irPara}
                bloqueado={doc.protected}
                aoMudar={p.aoMarcadores}
                pedido={p.pedidoMarcador}
              />
            )}
            {aba === "anexos" && <Anexos doc={doc} />}
            {aba === "comentarios" && <Comentarios doc={doc} irPara={irPara} aoExcluir={aoExcluirAnotacao} />}
            {p.conteudoIA && (
              <div className="painel-ia" hidden={aba !== "ia"}>
                {p.conteudoIA}
              </div>
            )}
          </div>
          <Alca largura={p.largura} aoLargura={p.aoLargura} aoArrastar={p.aoArrastar} />
        </aside>
      )}
    </>
  );
}

const LARGURA_MINIATURA = 132;

const Miniaturas = memo(function Miniaturas({
  doc,
  atual,
  irPara,
}: {
  doc: DocumentInfo;
  atual: number;
  irPara: (p: number) => void;
}) {
  const lista = useRef<HTMLOListElement>(null);
  const dpr = window.devicePixelRatio || 1;

  useEffect(() => {
    lista.current?.children[atual]?.scrollIntoView({ block: "nearest" });
  }, [atual]);

  return (
    <ol className="miniaturas" ref={lista}>
      {doc.pages.map((p, i) => {
        const [w, h] = tamanhoExibido(p);
        return (
          <li key={i}>
            <button
              className={i === atual ? "miniatura atual" : "miniatura"}
              onClick={() => irPara(i)}
              aria-current={i === atual ? "page" : undefined}
              aria-label={t("painel.paginaN", { n: i + 1 })}
            >
              <img
                src={urlPagina(doc.id, i, LARGURA_MINIATURA * dpr, doc.revision)}
                width={LARGURA_MINIATURA}
                height={Math.round((LARGURA_MINIATURA * h) / w)}
                loading="lazy"
                decoding="async"
                alt=""
                draggable={false}
              />
              <span>{i + 1}</span>
            </button>
          </li>
        );
      })}
    </ol>
  );
});

interface PropsMarcadores {
  itens: OutlineItem[];
  atual: number;
  irPara: (p: number) => void;
  bloqueado: boolean;
  aoMudar: (itens: OutlineItem[]) => void;
  pedido: number;
}

function Marcadores({ itens, atual, irPara, bloqueado, aoMudar, pedido }: PropsMarcadores) {
  const [editando, setEditando] = useState<string | null>(null);
  const adicionar = () => {
    const { itens: novos, caminho } = inserir(itens, { title: t("marcador.novo", { n: atual + 1 }), page: atual, children: [] });
    aoMudar(novos);
    setEditando(caminho.join("."));
  };
  const ultimoPedido = useRef(pedido);
  useEffect(() => {
    if (pedido !== ultimoPedido.current && !bloqueado) adicionar();
    ultimoPedido.current = pedido;
    // Só quando chega um pedido novo.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pedido]);
  const ctx: CtxMarcador = { itens, atual, irPara, bloqueado, aoMudar, editando, setEditando };
  return (
    <>
      <div className="painel-acoes marcadores-acoes">
        <button type="button" className="botao-texto" onClick={adicionar} disabled={bloqueado} title={t("marcador.adicionarDica")}>
          <BookmarkPlus size={16} aria-hidden /> {t("marcador.adicionar")}
        </button>
      </div>
      {itens.length === 0 ? (
        <p className="vazio">{t("painel.semMarcadores")}</p>
      ) : (
        <ul className="arvore" role="tree" aria-label={t("painel.marcadores")}>
          {itens.map((item, i) => (
            <ItemMarcador key={i} item={item} caminho={[i]} ctx={ctx} />
          ))}
        </ul>
      )}
    </>
  );
}

interface CtxMarcador extends Omit<PropsMarcadores, "pedido"> {
  editando: string | null;
  setEditando: (c: string | null) => void;
}

function ItemMarcador({ item, caminho, ctx }: { item: OutlineItem; caminho: Caminho; ctx: CtxMarcador }) {
  const nivel = caminho.length;
  const chave = caminho.join(".");
  const [aberto, setAberto] = useState(nivel === 1 && item.children.length <= 12);
  const temFilhos = item.children.length > 0;
  const editando = ctx.editando === chave;
  const mudar = (itens: OutlineItem[]) => ctx.aoMudar(itens);
  const acao = (rotulo: string, Icone: typeof Pencil, f: () => void) => (
    <button type="button" className="icone pequeno" title={rotulo} aria-label={rotulo} onClick={f} disabled={ctx.bloqueado}>
      <Icone size={14} />
    </button>
  );
  return (
    <li role="treeitem" aria-expanded={temFilhos ? aberto : undefined} aria-level={nivel}>
      <div className={item.page === ctx.atual ? "marcador atual" : "marcador"}>
        {temFilhos ? (
          <button className="icone pequeno" onClick={() => setAberto(!aberto)} aria-label={item.title} tabIndex={-1}>
            {aberto ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
          </button>
        ) : (
          <span className="recuo" />
        )}
        {editando ? (
          <input
            className="marcador-edicao"
            defaultValue={item.title}
            autoFocus
            maxLength={500}
            aria-label={t("marcador.renomear")}
            onFocus={(e) => e.currentTarget.select()}
            onBlur={(e) => {
              const titulo = e.currentTarget.value.trim();
              ctx.setEditando(null);
              if (titulo && titulo !== item.title) mudar(renomear(ctx.itens, caminho, titulo));
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") e.currentTarget.blur();
              else if (e.key === "Escape") {
                e.currentTarget.value = item.title;
                e.currentTarget.blur();
              }
              e.stopPropagation();
            }}
          />
        ) : (
          <button
            className="marcador-titulo"
            onClick={() => item.page !== null && ctx.irPara(item.page)}
            onDoubleClick={() => !ctx.bloqueado && ctx.setEditando(chave)}
            title={item.page !== null ? `${item.title} — ${t("painel.paginaN", { n: item.page + 1 })}` : item.title}
          >
            {item.title || "—"}
          </button>
        )}
        {!editando && (
          <span className="marcador-botoes">
            {acao(t("marcador.renomear"), Pencil, () => ctx.setEditando(chave))}
            {acao(t("marcador.paginaAtual"), FileSymlink, () => mudar(mudarPagina(ctx.itens, caminho, ctx.atual)))}
            {acao(t("marcador.subir"), ArrowUp, () => mudar(mover(ctx.itens, caminho, -1)))}
            {acao(t("marcador.descer"), ArrowDown, () => mudar(mover(ctx.itens, caminho, 1)))}
            {acao(t("marcador.excluir"), Trash2, () => mudar(remover(ctx.itens, caminho)))}
          </span>
        )}
      </div>
      {temFilhos && aberto && (
        <ul role="group">
          {item.children.map((c, i) => (
            <ItemMarcador key={i} item={c} caminho={[...caminho, i]} ctx={ctx} />
          ))}
        </ul>
      )}
    </li>
  );
}

function Anexos({ doc }: { doc: DocumentInfo }) {
  if (doc.attachments.length === 0) return <p className="vazio">{t("painel.semAnexos")}</p>;
  const salvar = async (indice: number, nome: string) => {
    const destino = await save({ defaultPath: nome, title: t("painel.salvarAnexo") });
    if (!destino) return;
    try {
      await api.salvarAnexo(doc.id, indice, destino);
      await message(t("painel.anexoSalvo"), { title: t("painel.anexos"), kind: "info" });
    } catch (e) {
      await message(String((e as { detail?: string }).detail ?? e), { title: t("erro.titulo"), kind: "error" });
    }
  };
  return (
    <ul className="lista">
      {doc.attachments.map((a) => (
        <li key={a.index} className="anexo">
          <Paperclip size={16} aria-hidden />
          <span className="anexo-nome" title={a.name}>
            {a.name}
            <small>{formatarTamanho(a.size)}</small>
          </span>
          <button
            className="icone"
            onClick={() => salvar(a.index, a.name)}
            title={t("painel.salvarAnexo")}
            aria-label={`${t("painel.salvarAnexo")}: ${a.name}`}
          >
            <Download size={16} />
          </button>
        </li>
      ))}
    </ul>
  );
}

function Comentarios({
  doc,
  irPara,
  aoExcluir,
}: {
  doc: DocumentInfo;
  irPara: (p: number) => void;
  aoExcluir: (pagina: number, indice: number) => void;
}) {
  const [itens, setItens] = useState<AnnotationInfo[] | null>(null);
  useEffect(() => {
    let cancelado = false;
    api
      .anotacoes(doc.id)
      .then((r) => !cancelado && setItens(r))
      .catch(() => !cancelado && setItens([]));
    return () => {
      cancelado = true;
    };
  }, [doc.id, doc.revision]);

  if (!itens) return <p className="vazio">{t("painel.carregando")}</p>;
  if (itens.length === 0) return <p className="vazio">{t("painel.semComentarios")}</p>;
  return (
    <ul className="lista">
      {itens.map((a, i) => {
        const chave = `anot.${a.kind}`;
        const data = dataPdf(a.modified);
        return (
          <li key={i} className="comentario-linha">
            <button className="comentario" onClick={() => irPara(a.page)}>
              <span className="comentario-topo">
                <strong>{temChave(chave) ? t(chave) : t("anot.outro")}</strong>
                <small>{t("painel.paginaN", { n: a.page + 1 })}</small>
              </span>
              {a.contents && <span className="comentario-texto">{a.contents}</span>}
              {(a.author || data) && (
                <small className="comentario-autor">
                  {[a.author, data && formatarData(data)].filter(Boolean).join(" · ")}
                </small>
              )}
            </button>
            {!doc.protected && (
              <button
                className="icone pequeno"
                onClick={() => aoExcluir(a.page, a.index)}
                title={t("painel.excluirComentario")}
                aria-label={t("painel.excluirComentario")}
              >
                <Trash2 size={14} />
              </button>
            )}
          </li>
        );
      })}
    </ul>
  );
}
