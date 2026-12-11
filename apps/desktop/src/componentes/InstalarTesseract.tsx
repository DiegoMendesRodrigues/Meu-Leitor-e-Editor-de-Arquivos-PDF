// SPDX-License-Identifier: GPL-3.0-or-later
import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Download } from "lucide-react";
import { t } from "../i18n";
import { mensagemErro } from "../edicao/acoes";

/** Aparece junto da mensagem de que falta o Tesseract e abre o instalador dele. */
export default function InstalarTesseract({ erro }: { erro: string }) {
  const [aviso, setAviso] = useState<string | null>(null);
  if (erro !== t("erro.sem_ocr")) return null;
  const instalar = () =>
    invoke("ocr_instalar").then(
      () => setAviso(t("ocr.instalarAberto")),
      (e) => setAviso(mensagemErro(e)),
    );
  return (
    <div className="instalar-ocr">
      <button type="button" className="botao-texto" onClick={() => void instalar()}>
        <Download size={15} aria-hidden /> {t("ocr.instalar")}
      </button>
      {aviso && (
        <p className="dica" role="status">
          {aviso}
        </p>
      )}
    </div>
  );
}
