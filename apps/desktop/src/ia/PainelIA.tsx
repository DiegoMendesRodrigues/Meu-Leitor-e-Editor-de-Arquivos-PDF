// SPDX-License-Identifier: GPL-3.0-or-later
// Assistente de IA: resumo e perguntas sobre o documento, com a chave do usuário,
// pelo Claude, pelo ChatGPT ou pelo DeepSeek.
import { useEffect, useRef, useState } from "react";
import { Channel } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { KeyRound, MessageSquarePlus, Send, Sparkles, Square } from "lucide-react";
import { api, type DocumentInfo, type MensagemIA, type Rect } from "../api";
import { formatarNumero, idioma, t } from "../i18n";
import { mensagemErro } from "../edicao/acoes";
import { localizarCitacao } from "./localizar";
import Markdown from "./Markdown";
import { aoMudarProvedor, configLocal, escolherProvedor, PROVEDORES, provedorAtual, salvarConfigLocal, type Provedor } from "./provedor";

/** Acima disso o envio é confirmado antes. */
const ENVIO_GRANDE = 100_000;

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

/** Endereço e modelo do servidor local (Ollama ou compatível). */
export function ConfigModeloLocal() {
  const [config, setConfig] = useState(configLocal);
  const [estado, setEstado] = useState<"" | "salvo" | "erro">("");
  const guardar = async () => {
    try {
      await salvarConfigLocal({ endereco: config.endereco.trim(), modelo: config.modelo.trim() });
      setEstado("salvo");
    } catch {
      setEstado("erro");
    }
  };
  return (
    <details className="ia-local">
      <summary>{t("ia.local.titulo", { modelo: config.modelo })}</summary>
      <p className="dica">{t("ia.local.explicacao")}</p>
      <label>
        {t("ia.local.endereco")}
        <input value={config.endereco} onChange={(e) => setConfig({ ...config, endereco: e.target.value })} spellCheck={false} />
      </label>
      <label>
        {t("ia.local.modelo")}
        <input value={config.modelo} onChange={(e) => setConfig({ ...config, modelo: e.target.value })} spellCheck={false} />
      </label>
      <div className="acoes">
        <button type="button" onClick={() => void guardar()}>
          {t("ia.local.salvar")}
        </button>
        {estado === "salvo" && <span className="dica">{t("ia.local.salvo")}</span>}
        {estado === "erro" && <span className="ia-erro">{t("erro.iaLocalEndereco")}</span>}
      </div>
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
