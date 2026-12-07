// SPDX-License-Identifier: GPL-3.0-or-later
import { useState } from "react";
import { t } from "../i18n";
import Aviso from "./Aviso";

interface Props {
  arquivo: string;
  incorreta: boolean;
  aoEnviar: (senha: string) => void;
  aoCancelar: () => void;
}

export default function DialogoSenha({ arquivo, incorreta, aoEnviar, aoCancelar }: Props) {
  const [senha, setSenha] = useState("");
  const enviar = (e: React.FormEvent) => {
    e.preventDefault();
    if (senha) aoEnviar(senha);
  };
  return (
    <Aviso titulo={t("senha.titulo")} aoFechar={aoCancelar}>
      <form onSubmit={enviar} className="form-senha">
        <p>{t("senha.texto", { arquivo })}</p>
        <label>
          <span>{t("senha.campo")}</span>
          <input
            type="password"
            value={senha}
            onChange={(e) => setSenha(e.target.value)}
            autoComplete="off"
            aria-invalid={incorreta}
            aria-describedby={incorreta ? "senha-erro" : undefined}
          />
        </label>
        {incorreta && (
          <p id="senha-erro" className="erro" role="alert">
            {t("senha.incorreta")}
          </p>
        )}
        <div className="acoes">
          <button type="button" onClick={aoCancelar}>
            {t("senha.cancelar")}
          </button>
          <button type="submit" className="primario" disabled={!senha}>
            {t("senha.abrir")}
          </button>
        </div>
      </form>
    </Aviso>
  );
}
