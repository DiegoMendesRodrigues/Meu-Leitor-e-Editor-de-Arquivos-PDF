// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import { api, ehErroPdf, type DocumentInfo, type EstadoInicial } from "./api";
import { aoMudarIdioma, idioma, t, temChave } from "./i18n";
import Inicio from "./componentes/Inicio";
import Visualizador from "./componentes/Visualizador";
import DialogoSenha from "./componentes/DialogoSenha";
import Aviso from "./componentes/Aviso";
import DialogoJuntar from "./componentes/DialogoJuntar";
import DialogoCriar from "./componentes/DialogoCriar";
import Atualizacao from "./componentes/Atualizacao";
import { FileText, Home, Plus, X } from "lucide-react";
import type { Acao } from "./edicao/FaixaOpcoes";
import { podeDescartar } from "./edicao/acoes";
import Relatorios from "./ia/Relatorios";
import { DialogoAbrirNuvem } from "./nuvem/Nuvem";

interface Aberto {
  doc: DocumentInfo;
  paginaInicial: number;
  pedido: Pedido | null;
}

/** Ferramenta e/ou página pedidas de fora do documento; `n` muda a cada pedido. */
export interface Pedido {
  acao: Acao | null;
  pagina?: number;
  n: number;
}

const EXTENSOES = ["pdf", "fdf", "xfdf"];

export default function App() {
  const [inicial, setInicial] = useState<EstadoInicial | null>(null);
  // Trocar o idioma redesenha a interface inteira com os novos textos.
  const [idiomaAtual, setIdiomaAtual] = useState(idioma);
  useEffect(() => aoMudarIdioma(() => setIdiomaAtual(idioma())), []);
  const [abertos, setAbertos] = useState<Aberto[]>([]);
  /** Documento na tela; `null` é a tela inicial. */
  const [ativo, setAtivo] = useState<number | null>(null);
  const pedidos = useRef(0);
  const [pedirSenha, setPedirSenha] = useState<{ caminho: string; incorreta: boolean } | null>(null);
  const [erro, setErro] = useState<{ titulo?: string; mensagem: string; detalhe?: string } | null>(null);
  const [arrastando, setArrastando] = useState(false);
  const [abrindo, setAbrindo] = useState(false);
  const [juntando, setJuntando] = useState(false);
  const [criando, setCriando] = useState(false);
  const [relatorios, setRelatorios] = useState(false);
  const [abrirNuvem, setAbrirNuvem] = useState(false);
  const abertosRef = useRef<Aberto[]>([]);
  abertosRef.current = abertos;
  const ativoRef = useRef<number | null>(null);
  ativoRef.current = ativo;

  const abrirCaminho = useCallback(async (caminho: string, senha?: string, pdf?: string, acao?: Acao, pagina?: number) => {
    const ext = caminho.split(".").pop()?.toLowerCase() ?? "";
    if (!EXTENSOES.includes(ext)) {
      setErro({ mensagem: t("erro.formato") });
      return;
    }
    const pedido = acao || pagina !== undefined ? { acao: acao ?? null, pagina, n: ++pedidos.current } : null;
    // Já aberto: só mostra a aba.
    const existente = abertosRef.current.find((a) => a.doc.path === caminho);
    if (existente) {
      setAbertos((l) => l.map((a) => (a === existente ? { ...a, pedido } : a)));
      setAtivo(existente.doc.id);
      return;
    }
    setAbrindo(true);
    try {
      const r = await api.abrir(caminho, senha, pdf);
      setPedirSenha(null);
      setAbertos((l) => [...l, { doc: r.documento, paginaInicial: pagina ?? r.ultimaPagina, pedido }]);
      setAtivo(r.documento.id);
      if (r.documento.ignoredData) {
        setErro({ titulo: t("dados.titulo"), mensagem: t("dados.ignorados", { n: r.documento.ignoredData }) });
      } else if (r.documento.repaired) {
        setErro({ titulo: t("reparo.titulo"), mensagem: t("reparo.mensagem") });
      }
    } catch (e) {
      if (ehErroPdf(e) && e.code === "pdf_de_referencia" && !pdf) {
        // O PDF indicado não está disponível: o usuário aponta onde ele está.
        const escolhido = await open({
          multiple: false,
          directory: false,
          title: t("dados.escolherPdf"),
          filters: [{ name: "Documentos PDF", extensions: ["pdf"] }],
        });
        if (typeof escolhido === "string") await abrirCaminho(caminho, undefined, escolhido, acao);
      } else if (ehErroPdf(e) && (e.code === "senha_necessaria" || e.code === "senha_incorreta")) {
        setPedirSenha({ caminho, incorreta: e.code === "senha_incorreta" });
      } else if (ehErroPdf(e)) {
        const chave = `erro.${e.code}`;
        setPedirSenha(null);
        setErro({ mensagem: temChave(chave) ? t(chave) : t("erro.outro"), detalhe: e.detail });
      } else {
        setErro({ mensagem: t("erro.outro"), detalhe: String(e) });
      }
    } finally {
      setAbrindo(false);
    }
  }, []);

  const escolherArquivo = useCallback(
    async (acao?: Acao) => {
      const escolhido = await open({
        multiple: false,
        directory: false,
        filters: [{ name: "Documentos PDF", extensions: EXTENSOES }],
      });
      if (typeof escolhido === "string") await abrirCaminho(escolhido, undefined, undefined, acao);
    },
    [abrirCaminho],
  );

  const atualizarDocumento = useCallback((doc: DocumentInfo) => {
    setAbertos((l) => l.map((a) => (a.doc.id === doc.id ? { ...a, doc } : a)));
  }, []);

  /** Abre os arquivos um depois do outro (cada um pode pedir senha). */
  const abrirVarios = useCallback(
    async (caminhos: string[]) => {
      for (const c of caminhos) await abrirCaminho(c);
    },
    [abrirCaminho],
  );

  const fecharDocumento = useCallback(async (id: number) => {
    const lista = abertosRef.current;
    const posicao = lista.findIndex((a) => a.doc.id === id);
    if (posicao < 0 || !(await podeDescartar(lista[posicao].doc))) return;
    void api.fechar(id);
    const resto = lista.filter((a) => a.doc.id !== id);
    setAbertos(resto);
    if (ativoRef.current === id) setAtivo(resto[Math.min(posicao, resto.length - 1)]?.doc.id ?? null);
  }, []);

  // Depois de restaurar uma versão: abre o arquivo de novo no lugar da aba.
  const recarregarDocumento = useCallback(
    async (id: number) => {
      const item = abertosRef.current.find((a) => a.doc.id === id);
      if (!item) return;
      try {
        const r = await api.abrir(item.doc.path);
        void api.fechar(id);
        setAbertos((l) => l.map((a) => (a.doc.id === id ? { doc: r.documento, paginaInicial: r.ultimaPagina, pedido: null } : a)));
        if (ativoRef.current === id) setAtivo(r.documento.id);
      } catch {
        // Arquivo com senha, por exemplo: fecha e abre pelo caminho normal.
        void api.fechar(id);
        setAbertos((l) => l.filter((a) => a.doc.id !== id));
        abertosRef.current = abertosRef.current.filter((a) => a.doc.id !== id);
        void abrirCaminho(item.doc.path);
      }
    },
    [abrirCaminho],
  );

  // Documento cujo processo do motor de PDF falhou ou travou: já foi fechado.
  useEffect(() => {
    const desligar = listen<number>("documento-perdido", ({ payload: id }) => {
      const lista = abertosRef.current;
      const posicao = lista.findIndex((a) => a.doc.id === id);
      if (posicao < 0) return;
      const doc = lista[posicao].doc;
      const resto = lista.filter((a) => a.doc.id !== id);
      setAbertos(resto);
      if (ativoRef.current === id) setAtivo(resto[Math.min(posicao, resto.length - 1)]?.doc.id ?? null);
      setErro({ titulo: t("erro.documentoPerdidoTitulo"), mensagem: t("erro.documentoPerdido", { nome: doc.title || doc.fileName }) });
    });
    return () => void desligar.then((f) => f());
  }, []);

  useEffect(() => {
    api.estadoInicial().then((e) => {
      setInicial(e);
      if (e.erroMotor) setErro({ mensagem: t("erro.biblioteca"), detalhe: e.erroMotor });
      else void abrirVarios(e.arquivosIniciais);
    });
  }, [abrirCaminho, abrirVarios]);

  // Arquivos abertos pelo explorador com o aplicativo já aberto.
  useEffect(() => {
    const desligar = listen<string[]>("abrir-arquivos", ({ payload }) => void abrirVarios(payload));
    return () => void desligar.then((f) => f());
  }, [abrirVarios]);

  // Título da janela acompanha o documento aberto.
  useEffect(() => {
    const doc = abertos.find((a) => a.doc.id === ativo)?.doc;
    const nome = doc ? doc.title || doc.fileName : null;
    void getCurrentWindow().setTitle(nome ? `${nome} — ${t("app.nome")}` : t("app.nome"));
  }, [abertos, ativo, idiomaAtual]);

  // Arrastar e soltar arquivos na janela.
  useEffect(() => {
    const desligar = getCurrentWebview().onDragDropEvent((ev) => {
      const p = ev.payload;
      if (p.type === "enter" || p.type === "over") setArrastando(true);
      else if (p.type === "leave") setArrastando(false);
      else if (p.type === "drop") {
        setArrastando(false);
        if (p.paths.length > 0) void abrirCaminho(p.paths[0]);
      }
    });
    return () => {
      void desligar.then((f) => f());
    };
  }, [abrirCaminho]);

  // Fechar a janela com alterações não salvas pede confirmação.
  useEffect(() => {
    const desligar = getCurrentWindow().onCloseRequested(async (ev) => {
      for (const { doc } of abertosRef.current) {
        if (!(await podeDescartar(doc))) {
          ev.preventDefault();
          return;
        }
      }
    });
    return () => {
      void desligar.then((f) => f());
    };
  }, []);

  // Ctrl+O em qualquer tela.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "o") {
        e.preventDefault();
        void escolherArquivo();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [escolherArquivo]);

  return (
    <div className="app" aria-busy={abrindo} lang={idiomaAtual}>
      <nav className="abas">
        <button
          className={ativo === null ? "aba-inicio ligado" : "aba-inicio"}
          onClick={() => setAtivo(null)}
          aria-label={t("barra.inicio")}
          title={t("barra.inicio")}
        >
          <Home size={18} />
        </button>
        {abertos.map(({ doc }) => (
          <div key={doc.id} className={doc.id === ativo ? "aba-doc ligado" : "aba-doc"}>
            <button onClick={() => setAtivo(doc.id)} title={doc.path} aria-current={doc.id === ativo ? "page" : undefined}>
              <FileText size={16} aria-hidden />
              <span>
                {doc.fileName}
                {doc.modified && " •"}
              </span>
            </button>
            <button onClick={() => void fecharDocumento(doc.id)} aria-label={`${t("prop.fechar")}: ${doc.fileName}`} title={t("prop.fechar")}>
              <X size={14} />
            </button>
          </div>
        ))}
        <button className="aba-nova" onClick={() => void escolherArquivo()} aria-label={t("barra.abrir")} title={t("barra.abrir")}>
          <Plus size={18} />
        </button>
      </nav>

      <div className="vistas">
        {ativo === null && (
          <div className="vista">
            <Inicio
              versao={inicial?.versao ?? ""}
              aoEscolher={() => void escolherArquivo()}
              aoAbrirCaminho={(c) => void abrirCaminho(c)}
              aoFerramenta={(a) => void escolherArquivo(a)}
              aoJuntar={() => setJuntando(true)}
              aoCriar={() => setCriando(true)}
              aoRelatorios={() => setRelatorios(true)}
              aoNuvem={() => setAbrirNuvem(true)}
            />
          </div>
        )}
        {/* Os documentos ficam montados para guardar zoom, posição e ferramenta. */}
        {abertos.map(({ doc, paginaInicial, pedido }) => (
          <div key={doc.id} className={doc.id === ativo ? "vista" : "vista oculta"}>
            <Visualizador
              doc={doc}
              ativa={doc.id === ativo}
              pedido={pedido}
              paginaInicial={paginaInicial}
              aoAbrir={() => void escolherArquivo()}
              aoAbrirNuvem={() => setAbrirNuvem(true)}
              aoFechar={() => void fecharDocumento(doc.id)}
              aoDocumento={atualizarDocumento}
              aoAbrirCaminho={(c) => void abrirCaminho(c)}
              aoCriar={() => setCriando(true)}
              aoRecarregar={() => void recarregarDocumento(doc.id)}
              aoRelatorios={() => setRelatorios(true)}
            />
          </div>
        ))}
      </div>

      {juntando && <DialogoJuntar aoJuntado={(c) => void abrirCaminho(c)} aoFechar={() => setJuntando(false)} />}

      {abrirNuvem && <DialogoAbrirNuvem aoFechar={() => setAbrirNuvem(false)} aoAbrirCaminho={(c) => void abrirCaminho(c)} />}

      {relatorios && (
        <Relatorios aoFechar={() => setRelatorios(false)} aoAbrirNaPagina={(c, p) => void abrirCaminho(c, undefined, undefined, undefined, p)} />
      )}

      {criando && <DialogoCriar aoCriado={(c) => void abrirCaminho(c)} aoFechar={() => setCriando(false)} />}

      {arrastando && (
        <div className="soltar" aria-live="polite">
          <div className="soltar-caixa">{t("inicio.soltar")}</div>
        </div>
      )}

      {pedirSenha && (
        <DialogoSenha
          arquivo={pedirSenha.caminho.split(/[\\/]/).pop() ?? pedirSenha.caminho}
          incorreta={pedirSenha.incorreta}
          aoEnviar={(senha) => abrirCaminho(pedirSenha.caminho, senha)}
          aoCancelar={() => setPedirSenha(null)}
        />
      )}

      <Atualizacao />

      {erro && (
        <Aviso titulo={erro.titulo ?? t("erro.titulo")} aoFechar={() => setErro(null)}>
          <p>{erro.mensagem}</p>
          {erro.detalhe && <p className="detalhe">{t("erro.detalhe", { detalhe: erro.detalhe })}</p>}
        </Aviso>
      )}
    </div>
  );
}
