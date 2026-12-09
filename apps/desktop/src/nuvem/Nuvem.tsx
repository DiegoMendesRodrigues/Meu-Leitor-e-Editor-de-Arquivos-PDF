// SPDX-License-Identifier: GPL-3.0-or-later
// Armazenamento em nuvem: contas (OneDrive, Google Drive, Dropbox), abrir um
// PDF da nuvem e enviar o documento. Um envio nunca sobrescreve uma versão
// mais nova na nuvem: o conflito é mostrado e o usuário escolhe o que fazer.
import { useEffect, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { ChevronRight, Cloud, FileText, Folder, Link2Off, LogOut, Upload } from "lucide-react";
import Aviso from "../componentes/Aviso";
import type { DocumentInfo } from "../api";
import { formatarData, formatarTamanho, t } from "../i18n";
import { ehErroPdf } from "../api";
import { mensagemErro } from "../edicao/acoes";

export type Servico = "onedrive" | "gdrive" | "dropbox";
const SERVICOS: Servico[] = ["onedrive", "gdrive", "dropbox"];
export const NOME_SERVICO: Record<Servico, string> = { onedrive: "OneDrive", gdrive: "Google Drive", dropbox: "Dropbox" };

interface Conta {
  servico: Servico;
  configurado: boolean;
  conectado: boolean;
  conta: string | null;
}

interface Item {
  id: string;
  nome: string;
  pasta: boolean;
  tamanho: number | null;
  modificado: string | null;
  versao: string;
  mime: string | null;
}

interface Vinculo {
  caminho: string;
  servico: Servico;
  id: string;
  nome: string;
  pasta: string | null;
  versao: string;
  sincronizadoEm: number;
}

type Envio = { tipo: "enviado"; item: Item } | { tipo: "conflito"; remota: Item };

interface Progresso {
  feitos: number;
  total: number;
}

const abrivel = (i: Item) =>
  /\.(pdf|fdf|xfdf)$/i.test(i.nome) || (!!i.mime?.startsWith("application/vnd.google-apps.") && !i.pasta);

function useContas() {
  const [contas, setContas] = useState<Conta[]>([]);
  const carregar = () => invoke<Conta[]>("nuvem_contas").then(setContas, () => setContas([]));
  useEffect(() => void carregar(), []);
  return { contas, carregar };
}

function BarraProgresso({ p }: { p: Progresso | null }) {
  if (!p) return null;
  return (
    <div className="nuvem-progresso" role="status">
      <progress value={p.feitos} max={Math.max(p.total, 1)} />
      <span>
        {formatarTamanho(p.feitos)} / {formatarTamanho(p.total)}
      </span>
      <button type="button" onClick={() => void invoke("nuvem_cancelar")}>
        {t("rel.cancelar")}
      </button>
    </div>
  );
}

/** Conectar e desconectar as contas. */
function Contas({ contas, aoMudar, servico }: { contas: Conta[]; aoMudar: () => void; servico?: Servico }) {
  const [conectando, setConectando] = useState<Servico | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const lista = servico ? contas.filter((c) => c.servico === servico) : contas;
  const conectar = async (s: Servico) => {
    setErro(null);
    setConectando(s);
    try {
      await invoke("nuvem_conectar", { servico: s });
    } catch (e) {
      if (!(ehErroPdf(e) && e.code === "cancelado")) setErro(mensagemErro(e));
    } finally {
      setConectando(null);
      aoMudar();
    }
  };
  return (
    <div className="nuvem-contas">
      {lista.map((c) => (
        <div key={c.servico} className="nuvem-conta">
          <Cloud size={18} aria-hidden />
          <strong>{NOME_SERVICO[c.servico]}</strong>
          <span className="dica">
            {!c.configurado ? t("nuvem.naoConfigurado") : c.conectado ? t("nuvem.conectadoComo", { conta: c.conta || "—" }) : t("nuvem.desconectado")}
          </span>
          {c.configurado &&
            (c.conectado ? (
              <button type="button" onClick={() => void invoke("nuvem_desconectar", { servico: c.servico }).then(aoMudar, (e) => setErro(mensagemErro(e)))}>
                <LogOut size={14} aria-hidden /> {t("nuvem.desconectar")}
              </button>
            ) : conectando === c.servico ? (
              <>
                <span role="status">{t("nuvem.noNavegador")}</span>
                <button type="button" onClick={() => void invoke("nuvem_cancelar")}>
                  {t("rel.cancelar")}
                </button>
              </>
            ) : (
              <button type="button" className="primario" disabled={!!conectando} onClick={() => void conectar(c.servico)}>
                {t("nuvem.conectar")}
              </button>
            ))}
        </div>
      ))}
      {erro && (
        <p className="ia-erro" role="alert">
          {erro}
        </p>
      )}
      <p className="dica">{t("nuvem.privacidade")}</p>
    </div>
  );
}

/** Navega pelas pastas; mostra os arquivos que o aplicativo abre. */
function Navegador({
  servico,
  soPastas,
  aoArquivo,
  aoPasta,
}: {
  servico: Servico;
  soPastas: boolean;
  aoArquivo?: (i: Item, pasta: string | null) => void;
  aoPasta?: (pasta: { id: string | null; nome: string }) => void;
}) {
  const [caminho, setCaminho] = useState<{ id: string | null; nome: string }[]>([{ id: null, nome: t("nuvem.raiz") }]);
  const [itens, setItens] = useState<Item[] | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const atual = caminho[caminho.length - 1];

  useEffect(() => {
    setCaminho([{ id: null, nome: t("nuvem.raiz") }]);
  }, [servico]);
  useEffect(() => {
    let vivo = true;
    setItens(null);
    setErro(null);
    invoke<Item[]>("nuvem_listar", { servico, pasta: atual.id }).then(
      (l) => vivo && setItens(l),
      (e) => vivo && setErro(mensagemErro(e)),
    );
    aoPasta?.(atual);
    return () => {
      vivo = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [servico, atual.id]);

  const visiveis = (itens ?? [])
    .filter((i) => i.pasta || (!soPastas && abrivel(i)))
    .sort((a, b) => Number(b.pasta) - Number(a.pasta) || a.nome.localeCompare(b.nome));

  return (
    <div className="nuvem-navegador">
      <nav className="nuvem-trilha" aria-label={t("nuvem.pastas")}>
        {caminho.map((p, i) => (
          <span key={`${p.id}-${i}`}>
            {i > 0 && <ChevronRight size={12} aria-hidden />}
            <button type="button" className="botao-texto" onClick={() => setCaminho(caminho.slice(0, i + 1))} disabled={i === caminho.length - 1}>
              {p.nome}
            </button>
          </span>
        ))}
      </nav>
      {erro && (
        <p className="ia-erro" role="alert">
          {erro}
        </p>
      )}
      {itens === null && !erro && <p className="dica">{t("nuvem.carregando")}</p>}
      {itens && visiveis.length === 0 && <p className="dica">{soPastas ? t("nuvem.semPastas") : t("nuvem.vazia")}</p>}
      <ul className="nuvem-itens">
        {visiveis.map((i) => (
          <li key={i.id}>
            <button
              type="button"
              onClick={() => (i.pasta ? setCaminho([...caminho, { id: i.id, nome: i.nome }]) : aoArquivo?.(i, atual.id))}
            >
              {i.pasta ? <Folder size={16} aria-hidden /> : <FileText size={16} aria-hidden />}
              <span className="nome">{i.nome}</span>
              <small>
                {i.tamanho != null && formatarTamanho(i.tamanho)}
                {i.modificado && ` · ${formatarData(Date.parse(i.modificado))}`}
              </small>
            </button>
          </li>
        ))}
      </ul>
      {servico === "gdrive" && <p className="dica">{t("nuvem.driveArquivos")}</p>}
    </div>
  );
}

function EscolhaServico({ valor, aoMudar }: { valor: Servico; aoMudar: (s: Servico) => void }) {
  return (
    <div className="segmentos" role="radiogroup" aria-label={t("nuvem.servico")}>
      {SERVICOS.map((s) => (
        <button key={s} type="button" role="radio" aria-checked={valor === s} className={valor === s ? "ligado" : ""} onClick={() => aoMudar(s)}>
          {NOME_SERVICO[s]}
        </button>
      ))}
    </div>
  );
}

/** Abrir um PDF da nuvem (tela inicial). */
export function DialogoAbrirNuvem({ aoFechar, aoAbrirCaminho }: { aoFechar: () => void; aoAbrirCaminho: (c: string) => void }) {
  const { contas, carregar } = useContas();
  const [servico, setServico] = useState<Servico>(() => (localStorage.getItem("nuvem-servico") as Servico) || "onedrive");
  const [progresso, setProgresso] = useState<Progresso | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const conta = contas.find((c) => c.servico === servico);
  useEffect(() => localStorage.setItem("nuvem-servico", servico), [servico]);

  const abrir = async (item: Item, pasta: string | null) => {
    setErro(null);
    setProgresso({ feitos: 0, total: item.tamanho ?? 0 });
    const canal = new Channel<Progresso>();
    canal.onmessage = setProgresso;
    try {
      const caminho = await invoke<string>("nuvem_abrir", { servico, id: item.id, pasta, canal });
      aoAbrirCaminho(caminho);
      aoFechar();
    } catch (e) {
      if (!(ehErroPdf(e) && e.code === "cancelado")) setErro(mensagemErro(e));
    } finally {
      setProgresso(null);
    }
  };

  return (
    <Aviso titulo={t("nuvem.abrirTitulo")} aoFechar={aoFechar} largo>
      <div className="nuvem">
        <EscolhaServico valor={servico} aoMudar={setServico} />
        {conta?.conectado ? (
          <Navegador servico={servico} soPastas={false} aoArquivo={(i, p) => void abrir(i, p)} />
        ) : (
          <Contas contas={contas} aoMudar={() => void carregar()} servico={servico} />
        )}
        <BarraProgresso p={progresso} />
        {erro && (
          <p className="ia-erro" role="alert">
            {erro}
          </p>
        )}
        {conta?.conectado && (
          <details>
            <summary>{t("nuvem.contas")}</summary>
            <Contas contas={contas} aoMudar={() => void carregar()} />
          </details>
        )}
      </div>
    </Aviso>
  );
}

/** Enviar o documento aberto para a nuvem, com tratamento de conflito. */
export function DialogoEnviarNuvem({
  doc,
  aoFechar,
  aoAbrirCaminho,
  aoComparar,
}: {
  doc: DocumentInfo;
  aoFechar: () => void;
  aoAbrirCaminho: (c: string) => void;
  aoComparar: (c: string) => void;
}) {
  const { contas, carregar } = useContas();
  const [vinculo, setVinculo] = useState<Vinculo | null | undefined>(undefined);
  const [servico, setServico] = useState<Servico>(() => (localStorage.getItem("nuvem-servico") as Servico) || "onedrive");
  const [pasta, setPasta] = useState<{ id: string | null; nome: string } | null>(null);
  const [progresso, setProgresso] = useState<Progresso | null>(null);
  const [conflito, setConflito] = useState<Item | null>(null);
  const [feito, setFeito] = useState<Item | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const conta = contas.find((c) => c.servico === (vinculo?.servico ?? servico));

  const carregarVinculo = () => invoke<Vinculo | null>("nuvem_vinculo", { caminho: doc.path }).then(setVinculo, () => setVinculo(null));
  useEffect(() => void carregarVinculo(), [doc.path]);

  const comProgresso = async <T,>(f: (canal: Channel<Progresso>) => Promise<T>): Promise<T | undefined> => {
    setErro(null);
    setProgresso({ feitos: 0, total: doc.fileSize });
    const canal = new Channel<Progresso>();
    canal.onmessage = setProgresso;
    try {
      return await f(canal);
    } catch (e) {
      if (!(ehErroPdf(e) && e.code === "cancelado")) setErro(mensagemErro(e));
      return undefined;
    } finally {
      setProgresso(null);
    }
  };

  const enviar = (comoCopia: boolean) =>
    comProgresso(async (canal) => {
      const r = await invoke<Envio>("nuvem_enviar", {
        caminho: doc.path,
        servico: vinculo?.servico ?? servico,
        pasta: pasta?.id ?? null,
        comoCopia,
        canal,
      });
      if (r.tipo === "conflito") {
        setConflito(r.remota);
      } else {
        setConflito(null);
        setFeito(r.item);
        await carregarVinculo();
      }
    });

  const baixarRemota = (depois: (c: string) => void) =>
    comProgresso(async (canal) => {
      const c = await invoke<string>("nuvem_baixar_remota", { caminho: doc.path, canal });
      depois(c);
      aoFechar();
    });

  return (
    <Aviso titulo={t("nuvem.enviarTitulo")} aoFechar={aoFechar} largo>
      <div className="nuvem">
        {doc.modified && <p className="aviso-texto">{t("nuvem.salveAntes")}</p>}
        {vinculo === undefined ? null : vinculo ? (
          <div className="nuvem-vinculo">
            <p>{t("nuvem.ligadoA", { servico: NOME_SERVICO[vinculo.servico], nome: vinculo.nome, data: formatarData(vinculo.sincronizadoEm) })}</p>
            {conta && !conta.conectado && <Contas contas={contas} aoMudar={() => void carregar()} servico={vinculo.servico} />}
            <div className="acoes">
              <button type="button" className="primario" disabled={doc.modified || !!progresso || !conta?.conectado} onClick={() => void enviar(false)}>
                <Upload size={15} aria-hidden /> {t("nuvem.enviarAlteracoes")}
              </button>
              <button
                type="button"
                disabled={!!progresso}
                onClick={() => void invoke("nuvem_desvincular", { caminho: doc.path }).then(carregarVinculo, (e) => setErro(mensagemErro(e)))}
              >
                <Link2Off size={15} aria-hidden /> {t("nuvem.desligar")}
              </button>
            </div>
          </div>
        ) : (
          <>
            <EscolhaServico valor={servico} aoMudar={setServico} />
            {conta?.conectado ? (
              <>
                <Navegador servico={servico} soPastas aoPasta={setPasta} />
                <div className="acoes">
                  <button type="button" className="primario" disabled={doc.modified || !!progresso || !pasta} onClick={() => void enviar(false)}>
                    <Upload size={15} aria-hidden /> {t("nuvem.enviarPara", { pasta: pasta?.nome ?? "" })}
                  </button>
                </div>
              </>
            ) : (
              <Contas contas={contas} aoMudar={() => void carregar()} servico={servico} />
            )}
          </>
        )}

        <BarraProgresso p={progresso} />

        {conflito && (
          <div className="nuvem-conflito" role="alert">
            <h4>{t("nuvem.conflitoTitulo")}</h4>
            <p>
              {t("nuvem.conflitoTexto", {
                nome: conflito.nome,
                data: conflito.modificado ? formatarData(Date.parse(conflito.modificado)) : "—",
              })}
            </p>
            <div className="acoes">
              <button type="button" className="primario" disabled={!!progresso} onClick={() => void enviar(true)}>
                {t("nuvem.salvarCopia")}
              </button>
              <button type="button" disabled={!!progresso} onClick={() => void baixarRemota(aoComparar)}>
                {t("nuvem.comparar")}
              </button>
              <button type="button" disabled={!!progresso} onClick={() => void baixarRemota(aoAbrirCaminho)}>
                {t("nuvem.abrirRemota")}
              </button>
            </div>
          </div>
        )}

        {feito && (
          <p className="nuvem-feito" role="status">
            {t("nuvem.enviado", { nome: feito.nome, servico: NOME_SERVICO[vinculo?.servico ?? servico] })}
          </p>
        )}
        {erro && (
          <p className="ia-erro" role="alert">
            {erro}
          </p>
        )}
      </div>
    </Aviso>
  );
}
