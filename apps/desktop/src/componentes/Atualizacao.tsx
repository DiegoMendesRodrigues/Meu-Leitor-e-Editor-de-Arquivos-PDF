// SPDX-License-Identifier: GPL-3.0-or-later
// Procura versões novas no GitHub Releases e instala com a confirmação do usuário.
import { useCallback, useEffect, useRef, useState } from "react";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { openUrl } from "@tauri-apps/plugin-opener";
import { formatarNumero, t } from "../i18n";
import Aviso from "./Aviso";
import { pacoteDaLoja } from "../loja";

const PREFERENCIA = "atualizar-automaticamente";
const EVENTO = "procurar-atualizacao";
const PAGINA_VERSOES = "https://github.com/DiegoMendesRodrigues/Meu-Leitor-e-Editor-de-Arquivos-PDF/releases/latest";

export const procuraAutomatica = () => localStorage.getItem(PREFERENCIA) !== "nao";
export const definirProcuraAutomatica = (sim: boolean) => localStorage.setItem(PREFERENCIA, sim ? "sim" : "nao");

/** Pede uma procura feita pelo usuário (mostra também "nenhuma versão nova"). */
export const procurarAtualizacao = () => window.dispatchEvent(new Event(EVENTO));

type Estado =
  | { tipo: "nada" }
  | { tipo: "procurando" }
  | { tipo: "sem-novidade" }
  | { tipo: "disponivel"; update: Update }
  | { tipo: "baixando"; update: Update; recebido: number; total: number }
  | { tipo: "pronta" }
  | { tipo: "falhou"; detalhe: string };

/** Formata bytes em MB, com uma casa. */
const mb = (n: number) => formatarNumero(n / 1048576);

export default function Atualizacao() {
  const [estado, setEstado] = useState<Estado>({ tipo: "nada" });
  const pedidoPeloUsuario = useRef(false);

  const procurar = useCallback(async (manual: boolean) => {
    pedidoPeloUsuario.current = manual;
    if (manual) setEstado({ tipo: "procurando" });
    try {
      if (await pacoteDaLoja()) return;
      const update = await check();
      if (update) setEstado({ tipo: "disponivel", update });
      else setEstado(manual ? { tipo: "sem-novidade" } : { tipo: "nada" });
    } catch (e) {
      // Sem internet ou em desenvolvimento: a procura automática fica em silêncio.
      setEstado(manual ? { tipo: "falhou", detalhe: String(e) } : { tipo: "nada" });
    }
  }, []);

  useEffect(() => {
    const manual = () => void procurar(true);
    window.addEventListener(EVENTO, manual);
    const espera = procuraAutomatica() ? setTimeout(() => void procurar(false), 4000) : undefined;
    return () => {
      window.removeEventListener(EVENTO, manual);
      clearTimeout(espera);
    };
  }, [procurar]);

  const instalar = async (update: Update) => {
    let recebido = 0;
    let total = 0;
    setEstado({ tipo: "baixando", update, recebido, total });
    try {
      await update.downloadAndInstall((ev) => {
        if (ev.event === "Started") total = ev.data.contentLength ?? 0;
        if (ev.event === "Progress") recebido += ev.data.chunkLength;
        setEstado({ tipo: "baixando", update, recebido, total });
      });
      setEstado({ tipo: "pronta" });
    } catch (e) {
      setEstado({ tipo: "falhou", detalhe: String(e) });
    }
  };

  const fechar = () => setEstado({ tipo: "nada" });
  const botao = (texto: string, acao: () => void, primario = false) => (
    <button className={primario ? "primario" : undefined} onClick={acao}>
      {texto}
    </button>
  );

  switch (estado.tipo) {
    case "nada":
      return null;
    case "procurando":
      return (
        <Aviso titulo={t("atualizacao.titulo")} aoFechar={fechar}>
          <p>{t("atualizacao.procurando")}</p>
        </Aviso>
      );
    case "sem-novidade":
      return (
        <Aviso titulo={t("atualizacao.titulo")} aoFechar={fechar} rodape={botao(t("atualizacao.ok"), fechar, true)}>
          <p>{t("atualizacao.emDia")}</p>
        </Aviso>
      );
    case "disponivel":
      return (
        <Aviso
          titulo={t("atualizacao.titulo")}
          aoFechar={fechar}
          rodape={
            <>
              {botao(t("atualizacao.depois"), fechar)}
              {botao(t("atualizacao.instalar"), () => void instalar(estado.update), true)}
            </>
          }
        >
          <p>{t("atualizacao.disponivel", { versao: estado.update.version, atual: estado.update.currentVersion })}</p>
          {estado.update.body && <p className="detalhe atualizacao-notas">{estado.update.body}</p>}
        </Aviso>
      );
    case "baixando":
      return (
        <Aviso titulo={t("atualizacao.titulo")} aoFechar={() => undefined}>
          <p>
            {estado.total > 0
              ? t("atualizacao.baixando", { recebido: mb(estado.recebido), total: mb(estado.total) })
              : t("atualizacao.baixandoSemTotal", { recebido: mb(estado.recebido) })}
          </p>
          <progress max={estado.total || undefined} value={estado.total ? estado.recebido : undefined} />
        </Aviso>
      );
    case "pronta":
      return (
        <Aviso
          titulo={t("atualizacao.titulo")}
          aoFechar={fechar}
          rodape={
            <>
              {botao(t("atualizacao.depois"), fechar)}
              {botao(t("atualizacao.reiniciar"), () => void relaunch(), true)}
            </>
          }
        >
          <p>{t("atualizacao.pronta")}</p>
        </Aviso>
      );
    case "falhou":
      return (
        <Aviso
          titulo={t("atualizacao.titulo")}
          aoFechar={fechar}
          rodape={
            <>
              {botao(t("atualizacao.ok"), fechar)}
              {botao(t("atualizacao.abrirPagina"), () => void openUrl(PAGINA_VERSOES), true)}
            </>
          }
        >
          <p>{t("atualizacao.falhou")}</p>
          <p className="detalhe">{t("erro.detalhe", { detalhe: estado.detalhe })}</p>
        </Aviso>
      );
  }
}
