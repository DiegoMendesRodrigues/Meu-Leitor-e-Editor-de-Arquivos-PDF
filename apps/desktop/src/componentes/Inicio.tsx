// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { FileText, FolderOpen, X } from "lucide-react";
import { api, type Recente } from "../api";
import { formatarData, t } from "../i18n";
import Logo from "./Logo";

const DESENVOLVEDOR = "Diego Mendes Rodrigues";
const LINKEDIN = "https://www.linkedin.com/in/diegomendesrodrigues/";
const SITE = "https://meuleitoreeditordepdf.aplicativoia.online/";
const SUPORTE = "suporte@meuleitoreeditordepdf.aplicativoia.online";

interface Props {
  versao: string;
  aoEscolher: () => void;
  aoAbrirCaminho: (caminho: string) => void;
  aoJuntar: () => void;
  aoCriar: () => void;
}

function pasta(caminho: string): string {
  const i = Math.max(caminho.lastIndexOf("\\"), caminho.lastIndexOf("/"));
  return i > 0 ? caminho.slice(0, i) : caminho;
}

export default function Inicio({ versao, aoEscolher, aoAbrirCaminho, aoJuntar, aoCriar }: Props) {
  const [recentes, setRecentes] = useState<Recente[] | null>(null);

  useEffect(() => {
    api.listarRecentes().then(setRecentes).catch(() => setRecentes([]));
  }, []);

  const remover = async (caminho: string) => {
    await api.removerRecente(caminho);
    setRecentes((r) => r?.filter((x) => x.caminho !== caminho) ?? null);
  };

  return (
    <main className="inicio">
      <section className="inicio-heroi">
        <Logo tamanho={56} />
        <h1>{t("inicio.titulo")}</h1>
        <p>{t("inicio.subtitulo")}</p>
        <button className="primario grande" onClick={aoEscolher}>
          <FolderOpen size={20} aria-hidden />
          {t("inicio.abrir")}
        </button>
        <button onClick={aoCriar}>{t("criar.titulo")}</button>
        <button onClick={aoJuntar}>{t("inicio.juntar")}</button>
      </section>

      <section className="inicio-recentes" aria-labelledby="titulo-recentes">
        <h2 id="titulo-recentes">{t("inicio.recentes")}</h2>
        {recentes && recentes.length === 0 && <p className="vazio">{t("inicio.semRecentes")}</p>}
        <ul>
          {recentes?.map((r) => (
            <li key={r.caminho} className={r.existe ? "recente" : "recente indisponivel"}>
              <button
                className="recente-abrir"
                onClick={() => aoAbrirCaminho(r.caminho)}
                disabled={!r.existe}
                title={r.caminho}
              >
                <FileText size={28} aria-hidden className="recente-icone" />
                <span className="recente-texto">
                  <strong>{r.nome}</strong>
                  <span className="recente-pasta">{pasta(r.caminho)}</span>
                  <span className="recente-info">
                    {r.existe
                      ? `${t("inicio.paginaDe", { pagina: r.ultimaPagina + 1, total: r.paginas })} · ${formatarData(r.abertoEm)}`
                      : t("inicio.naoEncontrado")}
                  </span>
                </span>
              </button>
              <button
                className="icone recente-remover"
                onClick={() => remover(r.caminho)}
                aria-label={`${t("inicio.remover")}: ${r.nome}`}
                title={t("inicio.remover")}
              >
                <X size={16} />
              </button>
            </li>
          ))}
        </ul>
      </section>

      <footer className="inicio-rodape">
        <span>
          {t("app.nome")} {versao && `· ${t("app.versao", { versao })}`}
        </span>
        <span>
          {t("inicio.desenvolvidoPor")}{" "}
          <a href={LINKEDIN} onClick={(e) => (e.preventDefault(), void openUrl(LINKEDIN))}>
            {DESENVOLVEDOR}
          </a>
        </span>
        <span>
          <a href={SITE} onClick={(e) => (e.preventDefault(), void openUrl(SITE))}>
            {t("inicio.site")}
          </a>
          {" · "}
          {t("inicio.suporte")}:{" "}
          <a href={`mailto:${SUPORTE}`} onClick={(e) => (e.preventDefault(), void openUrl(`mailto:${SUPORTE}`))}>
            {SUPORTE}
          </a>
        </span>
      </footer>
    </main>
  );
}
