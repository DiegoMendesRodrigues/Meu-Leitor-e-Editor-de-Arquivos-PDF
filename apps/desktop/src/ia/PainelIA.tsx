// SPDX-License-Identifier: GPL-3.0-or-later
// Assistente de IA: resumo e perguntas sobre o documento, com a chave do usuário,
// pelo Claude, pelo ChatGPT ou pelo DeepSeek.
import { useEffect, useRef, useState } from "react";
import { Channel } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { KeyRound, MessageSquarePlus, Send, Sparkles, Square } from "lucide-react";
import { api, type DocumentInfo, type MensagemIA, type ProgressoLocal, type Rect, type SituacaoLocal } from "../api";
import { formatarNumero, idioma, t } from "../i18n";
import { mensagemErro } from "../edicao/acoes";
import { localizarCitacao } from "./localizar";
import Markdown from "./Markdown";
import { aoMudarProvedor, configLocal, escolherProvedor, PROVEDORES, provedorAtual, salvarConfigLocal, type Provedor } from "./provedor";

/** Acima disso o envio é confirmado antes. */
const ENVIO_GRANDE = 100_000;
const URL_OLLAMA = "https://ollama.com/download";
const eLinux = navigator.userAgent.includes("Linux");

/** O consentimento vale para cada empresa que recebe o texto. */
const chaveConsentimento = (p: Provedor) => (p === "claude" ? "ia-consentimento" : `ia-consentimento-${p}`);

/** Pede o consentimento no primeiro uso de cada serviço e a confirmação de envios grandes. */
export async function autorizarEnvio(doc: DocumentInfo, provedor: Provedor): Promise<boolean> {
  // O modelo local roda nesta máquina: nada é enviado.
  if (provedor === "local") return true;
  const chave = chaveConsentimento(provedor);
  if (localStorage.getItem(chave) !== "sim") {
    const { nome, empresa } = PROVEDORES[provedor];
    const destino = nome === empresa ? nome : `${empresa} (${nome})`;
    if (!(await ask(t("ia.consentimento", { destino }), { title: t("ia.titulo"), kind: "warning" })))
      return false;
    localStorage.setItem(chave, "sim");
  }
  const caracteres = (await api.textoDocumento(doc.id)).reduce((s, p) => s + p.length, 0);
  if (caracteres <= ENVIO_GRANDE) return true;
  // Estimativa usual de um token para cada quatro caracteres.
  const tokens = formatarNumero(Math.round(caracteres / 4000));
  return ask(t("ia.envioGrande", { paginas: doc.pages.length, tokens }), { title: t("ia.titulo") });
}

/** Provedor escolhido, acompanhando a troca feita em qualquer painel. */
export function useProvedor(): Provedor {
  const [provedor, setProvedor] = useState(provedorAtual);
  useEffect(() => aoMudarProvedor(() => setProvedor(provedorAtual())), []);
  return provedor;
}

/** Endereço e modelo do servidor local (Ollama ou compatível), com instalação guiada. */
export function ConfigModeloLocal() {
  const [config, setConfig] = useState(configLocal);
  const [situacao, setSituacao] = useState<SituacaoLocal | null>(null);
  const [aviso, setAviso] = useState("");
  const [salvo, setSalvo] = useState(false);
  const [progresso, setProgresso] = useState<ProgressoLocal | null>(null);
  const [trabalhando, setTrabalhando] = useState(false);

  const conferir = async (c = config) => {
    const s = await api.iaLocalSituacao(c.endereco.trim(), c.modelo.trim()).catch(() => null);
    setSituacao(s);
    return s;
  };
  useEffect(() => {
    void conferir();
    return () => void api.iaLocalCancelar();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const guardar = async (c = config) => {
    setSalvo(false);
    setAviso("");
    try {
      await salvarConfigLocal({ endereco: c.endereco.trim(), modelo: c.modelo.trim() });
    } catch {
      setAviso(t("erro.iaLocalEndereco"));
      return;
    }
    const s = await conferir(c);
    if (!s?.servidor) setAviso(t(s?.instalado ? "ia.local.parado" : "ia.local.semOllama"));
    else if (!s.modeloPronto) setAviso(t("ia.local.semModelo", { modelo: c.modelo.trim() }));
    else setSalvo(true);
  };

  const executar = async (f: (canal: Channel<ProgressoLocal>) => Promise<void>) => {
    setTrabalhando(true);
    setAviso("");
    const canal = new Channel<ProgressoLocal>();
    canal.onmessage = setProgresso;
    try {
      await f(canal);
      return true;
    } catch (e) {
      setAviso(mensagemErro(e));
      return false;
    } finally {
      setTrabalhando(false);
      setProgresso(null);
      // Mesmo após uma falha no meio, os botões refletem o que já foi feito.
      void conferir();
    }
  };

  const baixarModelo = async (modelo: string) => {
    const c = { ...config, modelo };
    setConfig(c);
    if (await executar((canal) => api.iaLocalBaixar(c.endereco.trim(), modelo, canal))) await guardar(c);
  };

  const instalar = async () => {
    const r = await api.iaLocalRecomendar();
    const memoria = formatarNumero(Math.round(r.memoriaGb));
    const texto = [
      t("ia.local.instalarExplica", { memoria, modelo: r.modelo, tamanho: formatarNumero(r.tamanhoGb) }),
      r.fraco ? t("ia.local.fraco") : "",
      t(eLinux ? "ia.local.instalarLinux" : "ia.local.instalarWindows"),
    ]
      .filter(Boolean)
      .join("\n\n");
    if (!(await ask(texto, { title: t("ia.local.instalar"), kind: r.fraco ? "warning" : "info" }))) return;
    if (!(await executar((canal) => api.iaLocalInstalar(canal)))) return;
    if (eLinux) {
      // O instalador roda no terminal; ao terminar, o usuário volta e baixa o modelo.
      setAviso(t("ia.local.terminal"));
      setConfig({ ...config, modelo: r.modelo });
      return;
    }
    await baixarModelo(r.modelo);
  };

  const abrir = async () => {
    if (await executar(() => api.iaLocalAbrir())) await guardar();
  };

  const porcentagem = progresso && progresso.total > 0 ? Math.round((progresso.feito / progresso.total) * 100) : null;
  return (
    <details className="ia-local" open={situacao !== null && !(situacao.servidor && situacao.modeloPronto)}>
      <summary>{t("ia.local.titulo", { modelo: config.modelo })}</summary>
      <p className="dica">{t("ia.local.explicacao")}</p>
      <label>
        {t("ia.local.endereco")}
        <input value={config.endereco} onChange={(e) => setConfig({ ...config, endereco: e.target.value })} spellCheck={false} />
      </label>
      <label>
        {t("ia.local.modelo")}
        <input
          value={config.modelo}
          onChange={(e) => setConfig({ ...config, modelo: e.target.value })}
          spellCheck={false}
          list="ia-local-modelos"
        />
        <datalist id="ia-local-modelos">
          {situacao?.modelos.map((m) => <option key={m} value={m} />)}
        </datalist>
      </label>
      <div className="acoes">
        <button type="button" disabled={trabalhando} onClick={() => void guardar()}>
          {t("ia.local.salvar")}
        </button>
        {situacao && !situacao.instalado && !situacao.servidor && (
          <button type="button" className="primario" disabled={trabalhando} onClick={() => void instalar()}>
            {t("ia.local.instalar")}
          </button>
        )}
        {situacao?.instalado && !situacao.servidor && (
          <button type="button" className="primario" disabled={trabalhando} onClick={() => void abrir()}>
            {t("ia.local.abrir")}
          </button>
        )}
        {situacao?.servidor && !situacao.modeloPronto && (
          <button type="button" className="primario" disabled={trabalhando} onClick={() => void baixarModelo(config.modelo.trim())}>
            {t("ia.local.baixar")}
          </button>
        )}
        {trabalhando && (
          <button type="button" onClick={() => void api.iaLocalCancelar()}>
            {t("ia.local.cancelar")}
          </button>
        )}
      </div>
      {progresso && (
        <p className="dica" aria-live="polite">
          {t(`ia.local.etapa.${progresso.etapa}`)}
          {porcentagem !== null && ` ${porcentagem}%`}
          {porcentagem !== null && <progress max={100} value={porcentagem} />}
        </p>
      )}
      {salvo && <span className="dica">{t("ia.local.salvo")}</span>}
      {aviso && (
        <p className="ia-erro" role="alert">
          {aviso}{" "}
          {situacao && !situacao.instalado && !situacao.servidor && (
            <a href={URL_OLLAMA} onClick={(e) => (e.preventDefault(), void openUrl(URL_OLLAMA))}>
              ollama.com
            </a>
          )}
        </p>
      )}
    </details>
  );
}

/** Botões Claude | ChatGPT | DeepSeek | Local, acima das abas da área de IA. */
export function EscolhaProvedor() {
  const provedor = useProvedor();
  return (
    <div className="segmentos ia-provedor" role="radiogroup" aria-label={t("ia.provedor")}>
      {(Object.keys(PROVEDORES) as Provedor[]).map((p) => (
        <button
          key={p}
          type="button"
          role="radio"
          aria-checked={provedor === p}
          className={provedor === p ? "ligado" : ""}
          onClick={() => escolherProvedor(p)}
        >
          {PROVEDORES[p].nome}
        </button>
      ))}
    </div>
  );
}

interface Props {
  doc: DocumentInfo;
  irPara: (pagina: number) => void;
  aoDestacar: (pagina: number, areas: Rect[]) => void;
  aoSensiveis: () => void;
}

/** Conversa com o assistente. Exibida na aba "IA" do painel lateral. */
export default function PainelIA({ doc, irPara, aoDestacar, aoSensiveis }: Props) {
  const provedor = useProvedor();
  const { nome, chaves: urlChaves } = PROVEDORES[provedor];
  const [temChave, setTemChave] = useState<boolean | null>(null);
  const [chave, setChave] = useState("");
  const [mensagens, setMensagens] = useState<MensagemIA[]>([]);
  const [pergunta, setPergunta] = useState("");
  const [ocupado, setOcupado] = useState(false);
  const [erro, setErro] = useState("");
  const fim = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let atual = true;
    setTemChave(null);
    setChave("");
    setErro("");
    api
      .iaTemChave(provedor)
      .then((v) => atual && setTemChave(v))
      .catch(() => atual && setTemChave(false));
    return () => {
      atual = false;
    };
  }, [provedor]);
  useEffect(() => () => void api.iaCancelar(), []);
  // Chaves obrigatórias: no WebView2 atual scrollIntoView devolve uma Promise, que o React recusa.
  useEffect(() => {
    fim.current?.scrollIntoView({ block: "end" });
  }, [mensagens]);

  const guardar = async (valor: string) => {
    setErro("");
    try {
      await api.iaSalvarChave(provedor, valor);
      setChave("");
      setTemChave(!!valor.trim());
    } catch (e) {
      setErro(mensagemErro(e));
    }
  };

  const citar = async (paginas: number[], trecho: string, contexto: string) => {
    const achado = await localizarCitacao(doc.id, paginas, trecho, contexto).catch(() => null);
    if (achado) aoDestacar(achado.page, achado.rects);
    else irPara(paginas[0]);
  };

  const enviar = async (texto: string) => {
    if (ocupado || !texto.trim()) return;
    setErro("");
    setOcupado(true);
    try {
      if (!(await autorizarEnvio(doc, provedor))) return;
      const historico: MensagemIA[] = [...mensagens, { papel: "user", texto }];
      setMensagens([...historico, { papel: "assistant", texto: "" }]);
      setPergunta("");
      let resposta = "";
      const canal = new Channel<string>();
      canal.onmessage = (trecho) => {
        resposta += trecho;
        setMensagens([...historico, { papel: "assistant", texto: resposta }]);
      };
      await api.iaPerguntar(provedor, idioma(), doc.id, historico, canal);
    } catch (e) {
      setErro(mensagemErro(e));
      // Sem resposta, a pergunta volta para a caixa.
      setMensagens((m) => (m.at(-1)?.texto ? m : m.slice(0, -2)));
      setPergunta(texto);
    } finally {
      setOcupado(false);
    }
  };

  const atalhos = (
    <>
      <button type="button" disabled={ocupado} onClick={() => void enviar(t("ia.pedirResumo"))}>
        <Sparkles size={15} aria-hidden />
        {t("ia.resumir")}
      </button>
      <button type="button" disabled={ocupado} onClick={() => void enviar(t("ia.pedirPontos"))}>
        <Sparkles size={15} aria-hidden />
        {t("ia.pontos")}
      </button>
      <button type="button" onClick={aoSensiveis}>
        <Sparkles size={15} aria-hidden />
        {t("sensiveis.titulo")}
      </button>
    </>
  );

  return (
    <div className="ia">
      {provedor === "local" && <ConfigModeloLocal />}
      {temChave === false && (
        <form
          className="ia-chave"
          onSubmit={(e) => {
            e.preventDefault();
            void guardar(chave);
          }}
        >
          <p>{t("ia.explicacao", { nome })}</p>
          <label>
            {t("ia.chave", { nome })}
            <input type="password" value={chave} onChange={(e) => setChave(e.target.value)} autoComplete="off" />
          </label>
          <button type="submit" className="primario" disabled={!chave.trim()}>
            {t("ia.salvarChave")}
          </button>
          <a href={urlChaves} onClick={(e) => (e.preventDefault(), void openUrl(urlChaves))}>
            {t("ia.obterChave", { nome })}
          </a>
          <button type="button" onClick={aoSensiveis}>
            {t("sensiveis.titulo")}
          </button>
        </form>
      )}

      {temChave && (
        <>
          <div className="ia-conversa" aria-live="polite">
            {mensagens.length === 0 && <div className="ia-atalhos">{atalhos}</div>}
            {mensagens.map((m, i) => (
              <div key={i} className={`ia-mensagem ${m.papel}`}>
                {!m.texto ? (
                  t("ia.pensando")
                ) : m.papel === "assistant" ? (
                  <Markdown texto={m.texto} aoCitar={(p, tr, ctx) => void citar(p, tr, ctx)} />
                ) : (
                  m.texto
                )}
              </div>
            ))}
            <div ref={fim} />
          </div>
          {mensagens.length > 0 && (
            <div className="ia-atalhos compactos">
              {atalhos}
              <button
                type="button"
                disabled={ocupado}
                onClick={() => {
                  setMensagens([]);
                  setErro("");
                }}
              >
                <MessageSquarePlus size={15} aria-hidden />
                {t("ia.novaConversa")}
              </button>
            </div>
          )}
          <form
            className="ia-entrada"
            onSubmit={(e) => {
              e.preventDefault();
              void enviar(pergunta);
            }}
          >
            <input
              value={pergunta}
              onChange={(e) => setPergunta(e.target.value)}
              placeholder={t("ia.perguntar")}
              aria-label={t("ia.perguntar")}
            />
            {ocupado ? (
              <button type="button" onClick={() => void api.iaCancelar()} title={t("ia.parar")} aria-label={t("ia.parar")}>
                <Square size={15} />
              </button>
            ) : (
              <button type="submit" className="primario" title={t("ia.enviar")} aria-label={t("ia.enviar")}>
                <Send size={15} />
              </button>
            )}
          </form>
          <p className="ia-aviso">
            {t("ia.aviso")}{" "}
            {provedor !== "local" && (
            <button
              type="button"
              className="ia-link"
              onClick={() =>
                void ask(t("ia.confirmarRemocao", { nome }), { title: t("ia.removerChave") }).then(
                  (sim) => void (sim && guardar("")),
                )
              }
            >
              <KeyRound size={12} aria-hidden />
              {t("ia.removerChave")}
            </button>
            )}
          </p>
        </>
      )}
      {erro && (
        <p className="ia-erro" role="alert">
          {erro}
        </p>
      )}
    </div>
  );
}
