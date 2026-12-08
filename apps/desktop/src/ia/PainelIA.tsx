// SPDX-License-Identifier: GPL-3.0-or-later
// Assistente de IA: resumo e perguntas sobre o documento, com a chave do usuário.
import { useEffect, useRef, useState } from "react";
import { Channel } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { KeyRound, Send, Sparkles, Square, X } from "lucide-react";
import { api, type DocumentInfo, type MensagemIA } from "../api";
import { t } from "../i18n";
import { mensagemErro } from "../edicao/acoes";

const CONSOLE = "https://console.anthropic.com/settings/keys";
/** Acima disso o envio é confirmado antes. */
const ENVIO_GRANDE = 100_000;

export const consentiu = () => localStorage.getItem("ia-consentimento") === "sim";

/** Pede o consentimento no primeiro uso e a confirmação de envios grandes. */
export async function autorizarEnvio(doc: DocumentInfo): Promise<boolean> {
  if (!consentiu()) {
    if (!(await ask(t("ia.consentimento"), { title: t("ia.titulo"), kind: "warning" }))) return false;
    localStorage.setItem("ia-consentimento", "sim");
  }
  const caracteres = (await api.textoDocumento(doc.id)).reduce((s, p) => s + p.length, 0);
  if (caracteres <= ENVIO_GRANDE) return true;
  // Estimativa usual de um token para cada quatro caracteres.
  const tokens = Math.round(caracteres / 4000).toLocaleString("pt-BR");
  return ask(t("ia.envioGrande", { paginas: doc.pages.length, tokens }), { title: t("ia.titulo") });
}

/** Troca "[p. 3]" por um botão que leva à página. */
function comPaginas(texto: string, irPara: (pagina: number) => void) {
  return texto.split(/(\[p\.\s*\d+(?:\s*[,–-]\s*\d+)*\])/g).map((parte, i) => {
    const pagina = /^\[p\.\s*(\d+)/.exec(parte)?.[1];
    return pagina ? (
      <button key={i} type="button" className="ia-pagina" onClick={() => irPara(Number(pagina) - 1)}>
        {parte.slice(1, -1)}
      </button>
    ) : (
      parte
    );
  });
}

interface Props {
  doc: DocumentInfo;
  irPara: (pagina: number) => void;
  aoFechar: () => void;
  aoSensiveis: () => void;
}

export default function PainelIA({ doc, irPara, aoFechar, aoSensiveis }: Props) {
  const [temChave, setTemChave] = useState<boolean | null>(null);
  const [chave, setChave] = useState("");
  const [mensagens, setMensagens] = useState<MensagemIA[]>([]);
  const [pergunta, setPergunta] = useState("");
  const [ocupado, setOcupado] = useState(false);
  const [erro, setErro] = useState("");
  const fim = useRef<HTMLDivElement>(null);

  useEffect(() => {
    api.iaTemChave().then(setTemChave).catch(() => setTemChave(false));
    return () => void api.iaCancelar();
  }, []);
  useEffect(() => fim.current?.scrollIntoView({ block: "end" }), [mensagens]);

  const guardar = async (valor: string) => {
    setErro("");
    try {
      await api.iaSalvarChave(valor);
      setChave("");
      setTemChave(!!valor.trim());
    } catch (e) {
      setErro(mensagemErro(e));
    }
  };

  const enviar = async (texto: string) => {
    if (ocupado || !texto.trim()) return;
    setErro("");
    setOcupado(true);
    try {
      if (!(await autorizarEnvio(doc))) return;
      const historico: MensagemIA[] = [...mensagens, { papel: "user", texto }];
      setMensagens([...historico, { papel: "assistant", texto: "" }]);
      setPergunta("");
      let resposta = "";
      const canal = new Channel<string>();
      canal.onmessage = (trecho) => {
        resposta += trecho;
        setMensagens([...historico, { papel: "assistant", texto: resposta }]);
      };
      await api.iaPerguntar(doc.id, historico, canal);
    } catch (e) {
      setErro(mensagemErro(e));
      // Sem resposta, a pergunta volta para a caixa.
      setMensagens((m) => (m.at(-1)?.texto ? m : m.slice(0, -2)));
      setPergunta(texto);
    } finally {
      setOcupado(false);
    }
  };

  return (
    <aside className="ia" aria-label={t("ia.titulo")}>
      <header className="painel-topo">
        <strong>{t("ia.titulo")}</strong>
        <span>
          {temChave && (
            <button
              type="button"
              className="icone"
              title={t("ia.removerChave")}
              aria-label={t("ia.removerChave")}
              onClick={() =>
                void ask(t("ia.confirmarRemocao"), { title: t("ia.removerChave") }).then((sim) => void (sim && guardar("")))
              }
            >
              <KeyRound size={16} />
            </button>
          )}
          <button type="button" className="icone" onClick={aoFechar} title={t("prop.fechar")} aria-label={t("prop.fechar")}>
            <X size={16} />
          </button>
        </span>
      </header>

      {temChave === false && (
        <form
          className="ia-chave"
          onSubmit={(e) => {
            e.preventDefault();
            void guardar(chave);
          }}
        >
          <p>{t("ia.explicacao")}</p>
          <label>
            {t("ia.chave")}
            <input type="password" value={chave} onChange={(e) => setChave(e.target.value)} autoComplete="off" />
          </label>
          <button type="submit" className="primario" disabled={!chave.trim()}>
            {t("ia.salvarChave")}
          </button>
          <a href={CONSOLE} onClick={(e) => (e.preventDefault(), void openUrl(CONSOLE))}>
            {t("ia.obterChave")}
          </a>
          <button type="button" onClick={aoSensiveis}>
            {t("sensiveis.titulo")}
          </button>
        </form>
      )}

      {temChave && (
        <>
          <div className="ia-conversa" aria-live="polite">
            {mensagens.length === 0 && (
              <div className="ia-atalhos">
                <button type="button" onClick={() => void enviar(t("ia.pedirResumo"))}>
                  <Sparkles size={15} aria-hidden />
                  {t("ia.resumir")}
                </button>
                <button type="button" onClick={() => void enviar(t("ia.pedirPontos"))}>
                  <Sparkles size={15} aria-hidden />
                  {t("ia.pontos")}
                </button>
                <button type="button" onClick={aoSensiveis}>
                  <Sparkles size={15} aria-hidden />
                  {t("sensiveis.titulo")}
                </button>
              </div>
            )}
            {mensagens.map((m, i) => (
              <div key={i} className={`ia-mensagem ${m.papel}`}>
                {m.texto ? comPaginas(m.texto, irPara) : t("ia.pensando")}
              </div>
            ))}
            <div ref={fim} />
          </div>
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
          <p className="ia-aviso">{t("ia.aviso")}</p>
        </>
      )}
      {erro && (
        <p className="ia-erro" role="alert">
          {erro}
        </p>
      )}
    </aside>
  );
}
