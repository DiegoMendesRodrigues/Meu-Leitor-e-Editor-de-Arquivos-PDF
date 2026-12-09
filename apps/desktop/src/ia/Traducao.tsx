// SPDX-License-Identifier: GPL-3.0-or-later
// Tradução inteligente: blocos do PDF traduzidos pela IA (com memória de
// tradução e glossário), revisados e aprovados pelo usuário, e um PDF novo com
// a tradução no lugar do texto original. Não é tradução juramentada.
import { useEffect, useMemo, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { ask, save } from "@tauri-apps/plugin-dialog";
import { Check, Languages, Square, Trash2 } from "lucide-react";
import Aviso from "../componentes/Aviso";
import type { DocumentInfo, Rect } from "../api";
import { formatarNumero, idioma, t, type Chave } from "../i18n";
import { mensagemErro } from "../edicao/acoes";
import { ConfigModeloLocal, EscolhaProvedor, useProvedor } from "./PainelIA";
import { PROVEDORES } from "./provedor";

export const IDIOMAS_TRADUCAO = ["pt-BR", "pt-PT", "en", "es", "fr", "de", "it", "nl"] as const;

interface Segmento {
  id: number;
  pagina: number;
  rect: Rect;
  tamanho: number;
  texto: string;
}

interface Termo {
  id: number;
  termo: string;
  traducao: string;
}

interface Traduzido {
  id: number;
  traducao: string;
  origem: "memoria" | "ia";
  alertas: string[];
}

interface Progresso {
  feitos: number;
  total: number;
  resultados: Traduzido[];
}

interface Item extends Traduzido {
  aprovado: boolean;
}

/** Idioma de destino sugerido: o da interface, ou inglês quando ela está em português. */
function destinoPadrao(): string {
  const i = idioma();
  return i.startsWith("pt") ? "en" : i;
}

export default function Traducao({ doc, aoFechar, aoAbrirCaminho }: { doc: DocumentInfo; aoFechar: () => void; aoAbrirCaminho: (c: string) => void }) {
  const provedor = useProvedor();
  const [segmentos, setSegmentos] = useState<Segmento[] | null>(null);
  const [origem, setOrigem] = useState("auto");
  const [destino, setDestino] = useState(destinoPadrao);
  const [glossario, setGlossario] = useState<Termo[]>([]);
  const [novoTermo, setNovoTermo] = useState({ termo: "", traducao: "" });
  const [itens, setItens] = useState<Map<number, Item>>(new Map());
  const [progresso, setProgresso] = useState<{ feitos: number; total: number } | null>(null);
  const [soAlertas, setSoAlertas] = useState(false);
  const [ocupado, setOcupado] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  const [pronto, setPronto] = useState<{ caminho: string; estouro: number[] } | null>(null);

  useEffect(() => {
    invoke<Segmento[]>("trad_segmentar", { id: doc.id }).then(setSegmentos, (e) => setErro(mensagemErro(e)));
    return () => void invoke("ia_cancelar");
  }, [doc.id]);

  const carregarGlossario = () =>
    invoke<Termo[]>("trad_glossario", { origem, destino }).then(setGlossario, (e) => setErro(mensagemErro(e)));
  useEffect(() => void carregarGlossario(), [origem, destino]);

  const rodar = async (f: () => Promise<void>) => {
    setErro(null);
    setOcupado(true);
    try {
      await f();
    } catch (e) {
      setErro(mensagemErro(e));
    } finally {
      setOcupado(false);
    }
  };

  const caracteres = useMemo(() => (segmentos ?? []).reduce((s, x) => s + x.texto.length, 0), [segmentos]);

  const traduzir = () =>
    rodar(async () => {
      if (!segmentos?.length) return;
      if (provedor !== "local") {
        const { nome, empresa } = PROVEDORES[provedor];
        const ok = await ask(t("trad.consentimento", { destino: `${empresa} (${nome})`, caracteres: formatarNumero(caracteres) }), {
          title: t("trad.titulo"),
          kind: "warning",
        });
        if (!ok) return;
      }
      setPronto(null);
      setItens(new Map());
      setProgresso({ feitos: 0, total: segmentos.length });
      const canal = new Channel<Progresso>();
      canal.onmessage = (p) => {
        setProgresso({ feitos: p.feitos, total: p.total });
        setItens((m) => {
          const novo = new Map(m);
          for (const r of p.resultados) novo.set(r.id, { ...r, aprovado: r.origem === "memoria" });
          return novo;
        });
      };
      try {
        await invoke("trad_traduzir", {
          provedor,
          origem,
          destino,
          pedidos: segmentos.map((s) => ({ id: s.id, texto: s.texto })),
          canal,
        });
      } finally {
        setProgresso(null);
      }
    });

  const editar = (id: number, traducao: string) =>
    setItens((m) => {
      const atual = m.get(id);
      if (!atual) return m;
      return new Map(m).set(id, { ...atual, traducao, aprovado: false });
    });

  const aprovar = (ids: number[]) =>
    setItens((m) => {
      const novo = new Map(m);
      for (const id of ids) {
        const it = novo.get(id);
        if (it?.traducao.trim()) novo.set(id, { ...it, aprovado: true });
      }
      return novo;
    });

  const gerar = () =>
    rodar(async () => {
      if (!segmentos) return;
      const prontos = segmentos.filter((s) => itens.get(s.id)?.traducao.trim());
      if (prontos.length === 0) return;
      const pendentes = prontos.filter((s) => !itens.get(s.id)?.aprovado).length;
      if (pendentes > 0 && !(await ask(t("trad.pendentes", { n: pendentes }), { title: t("trad.titulo") }))) return;
      const base = doc.fileName.replace(/\.[^.\\/]+$/, "");
      const caminho = await save({ defaultPath: `${base} (${destino}).pdf`, filters: [{ name: "PDF", extensions: ["pdf"] }] });
      if (!caminho) return;
      const aprovados = prontos.filter((s) => itens.get(s.id)?.aprovado).map((s) => [s.texto, itens.get(s.id)!.traducao]);
      if (aprovados.length) await invoke("trad_aprovar", { origem, destino, pares: aprovados });
      const blocos = prontos.map((s) => ({ page: s.pagina, rect: s.rect, size: s.tamanho, text: itens.get(s.id)!.traducao }));
      const estouro = await invoke<number[]>("trad_gerar", { id: doc.id, blocos, destino: caminho });
      setPronto({ caminho, estouro });
    });

  const visiveis = (segmentos ?? []).filter((s) => !soAlertas || (itens.get(s.id)?.alertas.length ?? 0) > 0);
  const traduzidos = [...itens.values()].filter((i) => i.traducao.trim()).length;
  const comAlertas = [...itens.values()].filter((i) => i.alertas.length > 0).length;

  return (
    <Aviso titulo={t("trad.titulo")} aoFechar={aoFechar} largo>
      <div className="traducao" aria-busy={ocupado}>
        <p className="aviso-texto">{t("trad.aviso")}</p>
        <div className="trad-opcoes">
          <label>
            {t("trad.origem")}
            <select value={origem} onChange={(e) => setOrigem(e.target.value)} disabled={ocupado}>
              <option value="auto">{t("trad.detectar")}</option>
              {IDIOMAS_TRADUCAO.map((i) => (
                <option key={i} value={i}>
                  {t(`trad.idioma.${i}` as Chave)}
                </option>
              ))}
            </select>
          </label>
          <label>
            {t("trad.destino")}
            <select value={destino} onChange={(e) => setDestino(e.target.value)} disabled={ocupado}>
              {IDIOMAS_TRADUCAO.map((i) => (
                <option key={i} value={i}>
                  {t(`trad.idioma.${i}` as Chave)}
                </option>
              ))}
            </select>
          </label>
          <EscolhaProvedor />
        </div>
        {provedor === "local" && <ConfigModeloLocal />}

        <details className="trad-glossario">
          <summary>{t("trad.glossario", { n: glossario.length })}</summary>
          <p className="dica">{t("trad.glossarioDica")}</p>
          <ul>
            {glossario.map((g) => (
              <li key={g.id}>
                <span>
                  {g.termo} → {g.traducao}
                </span>
                <button
                  type="button"
                  className="icone pequeno"
                  title={t("trad.excluirTermo")}
                  aria-label={t("trad.excluirTermo")}
                  onClick={() => void rodar(async () => (await invoke("trad_excluir_termo", { id: g.id }), await carregarGlossario()))}
                >
                  <Trash2 size={14} />
                </button>
              </li>
            ))}
          </ul>
          <form
            className="trad-termo"
            onSubmit={(e) => {
              e.preventDefault();
              void rodar(async () => {
                await invoke("trad_salvar_termo", { origem, destino, ...novoTermo });
                setNovoTermo({ termo: "", traducao: "" });
                await carregarGlossario();
              });
            }}
          >
            <input value={novoTermo.termo} onChange={(e) => setNovoTermo({ ...novoTermo, termo: e.target.value })} placeholder={t("trad.termo")} aria-label={t("trad.termo")} maxLength={300} />
            <input value={novoTermo.traducao} onChange={(e) => setNovoTermo({ ...novoTermo, traducao: e.target.value })} placeholder={t("trad.traducaoTermo")} aria-label={t("trad.traducaoTermo")} maxLength={300} />
            <button type="submit" disabled={!novoTermo.termo.trim() || !novoTermo.traducao.trim()}>
              {t("trad.adicionarTermo")}
            </button>
          </form>
        </details>

        <div className="acoes">
          <span className="dica">
            {segmentos === null ? t("trad.lendo") : t("trad.resumo", { blocos: segmentos.length, paginas: doc.pages.length })}
          </span>
          {progresso ? (
            <>
              <span role="status">{t("trad.progresso", { feitos: progresso.feitos, total: progresso.total })}</span>
              <button type="button" onClick={() => void invoke("ia_cancelar")}>
                <Square size={14} aria-hidden /> {t("rel.parar")}
              </button>
            </>
          ) : (
            <button type="button" className="primario" onClick={() => void traduzir()} disabled={ocupado || !segmentos?.length || origem === destino}>
              <Languages size={16} aria-hidden /> {itens.size ? t("trad.traduzirDeNovo") : t("trad.traduzir")}
            </button>
          )}
        </div>

        {erro && (
          <p className="ia-erro" role="alert">
            {erro}
          </p>
        )}

        {itens.size > 0 && (
          <>
            <div className="acoes">
              <span>{t("trad.revisao", { traduzidos, alertas: comAlertas })}</span>
              <label className="trad-filtro">
                <input type="checkbox" checked={soAlertas} onChange={(e) => setSoAlertas(e.target.checked)} /> {t("trad.soAlertas")}
              </label>
              <button type="button" onClick={() => aprovar([...itens.keys()])} disabled={ocupado}>
                <Check size={15} aria-hidden /> {t("trad.aprovarTodos")}
              </button>
              <button type="button" className="primario" onClick={() => void gerar()} disabled={ocupado || !!progresso || traduzidos === 0}>
                {t("trad.gerar")}
              </button>
            </div>
            <ol className="trad-lista">
              {visiveis.map((s) => {
                const it = itens.get(s.id);
                return (
                  <li key={s.id} className={it?.aprovado ? "aprovado" : undefined}>
                    <div className="trad-original">
                      <small>{t("rel.paginaCurta", { n: s.pagina + 1 })}</small> {s.texto}
                    </div>
                    {it ? (
                      <div className="trad-revisar">
                        <textarea value={it.traducao} onChange={(e) => editar(s.id, e.target.value)} rows={Math.min(8, Math.ceil(s.texto.length / 90) + 1)} aria-label={t("trad.traducaoDe", { n: s.id + 1 })} />
                        <div className="trad-estado">
                          {it.origem === "memoria" && <span className="etiqueta">{t("trad.daMemoria")}</span>}
                          {it.alertas.map((a) => (
                            <span key={a} className="etiqueta alerta">
                              {t(`trad.alerta.${a}` as Chave)}
                            </span>
                          ))}
                          <label>
                            <input type="checkbox" checked={it.aprovado} onChange={(e) => (e.target.checked ? aprovar([s.id]) : editar(s.id, it.traducao))} />{" "}
                            {t("trad.aprovado")}
                          </label>
                        </div>
                      </div>
                    ) : (
                      <div className="dica">{progresso ? t("trad.aguardando") : t("trad.semTraducao")}</div>
                    )}
                  </li>
                );
              })}
            </ol>
          </>
        )}

        {pronto && (
          <div className="trad-pronto" role="status">
            <p>{t("trad.pronto")}</p>
            {pronto.estouro.length > 0 && (
              <p className="aviso-texto">{t("trad.estouro", { paginas: pronto.estouro.map((p) => p + 1).join(", ") })}</p>
            )}
            <button type="button" className="primario" onClick={() => aoAbrirCaminho(pronto.caminho)}>
              {t("trad.abrir")}
            </button>
          </div>
        )}
      </div>
    </Aviso>
  );
}
