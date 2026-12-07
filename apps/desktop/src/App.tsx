// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import { api, ehErroPdf, type DocumentInfo, type EstadoInicial } from "./api";
import { t, temChave } from "./i18n";
import Inicio from "./componentes/Inicio";
import Visualizador from "./componentes/Visualizador";
import DialogoSenha from "./componentes/DialogoSenha";
import Aviso from "./componentes/Aviso";

interface Aberto {
  doc: DocumentInfo;
  paginaInicial: number;
}

const EXTENSOES = ["pdf", "fdf", "xfdf"];

export default function App() {
  const [inicial, setInicial] = useState<EstadoInicial | null>(null);
  const [aberto, setAberto] = useState<Aberto | null>(null);
  const [pedirSenha, setPedirSenha] = useState<{ caminho: string; incorreta: boolean } | null>(null);
  const [erro, setErro] = useState<{ titulo?: string; mensagem: string; detalhe?: string } | null>(null);
  const [arrastando, setArrastando] = useState(false);
  const [abrindo, setAbrindo] = useState(false);
  const abertoRef = useRef<Aberto | null>(null);
  abertoRef.current = aberto;

  const abrirCaminho = useCallback(async (caminho: string, senha?: string, pdf?: string) => {
    const ext = caminho.split(".").pop()?.toLowerCase() ?? "";
    if (!EXTENSOES.includes(ext)) {
      setErro({ mensagem: t("erro.formato") });
      return;
    }
    setAbrindo(true);
    try {
      const r = await api.abrir(caminho, senha, pdf);
      const anterior = abertoRef.current;
      if (anterior) void api.fechar(anterior.doc.id);
      setPedirSenha(null);
      setAberto({ doc: r.documento, paginaInicial: r.ultimaPagina });
      if (r.documento.ignoredData) {
        setErro({ titulo: t("dados.titulo"), mensagem: t("dados.ignorados", { n: r.documento.ignoredData }) });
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
        if (typeof escolhido === "string") await abrirCaminho(caminho, undefined, escolhido);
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

  const escolherArquivo = useCallback(async () => {
    const escolhido = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "Documentos PDF", extensions: EXTENSOES }],
    });
    if (typeof escolhido === "string") await abrirCaminho(escolhido);
  }, [abrirCaminho]);

  const fecharDocumento = useCallback(() => {
    const atual = abertoRef.current;
    if (atual) void api.fechar(atual.doc.id);
    setAberto(null);
  }, []);

  useEffect(() => {
    api.estadoInicial().then((e) => {
      setInicial(e);
      if (e.erroMotor) setErro({ mensagem: t("erro.biblioteca"), detalhe: e.erroMotor });
      else if (e.arquivoInicial) void abrirCaminho(e.arquivoInicial);
    });
  }, [abrirCaminho]);

  // Título da janela acompanha o documento aberto.
  useEffect(() => {
    const nome = aberto ? aberto.doc.title || aberto.doc.fileName : null;
    void getCurrentWindow().setTitle(nome ? `${nome} — ${t("app.nome")}` : t("app.nome"));
  }, [aberto]);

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
    <div className="app" aria-busy={abrindo}>
      {aberto ? (
        <Visualizador
          key={aberto.doc.id}
          doc={aberto.doc}
          paginaInicial={aberto.paginaInicial}
          aoAbrir={escolherArquivo}
          aoFechar={fecharDocumento}
        />
      ) : (
        <Inicio versao={inicial?.versao ?? ""} aoEscolher={escolherArquivo} aoAbrirCaminho={abrirCaminho} />
      )}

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

      {erro && (
        <Aviso titulo={erro.titulo ?? t("erro.titulo")} aoFechar={() => setErro(null)}>
          <p>{erro.mensagem}</p>
          {erro.detalhe && <p className="detalhe">{t("erro.detalhe", { detalhe: erro.detalhe })}</p>}
        </Aviso>
      )}
    </div>
  );
}
