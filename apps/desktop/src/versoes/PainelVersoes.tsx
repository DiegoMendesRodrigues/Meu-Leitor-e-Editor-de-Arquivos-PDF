// SPDX-License-Identifier: GPL-3.0-or-later
// Histórico de versões do documento: criar marcos, abrir, comparar, exportar,
// restaurar e excluir. As versões ficam guardadas pelo aplicativo, fora do arquivo.
import { useCallback, useEffect, useState } from "react";
import { ask, message, save } from "@tauri-apps/plugin-dialog";
import { Download, Eye, GitCompare, History, Plus, RotateCcw, Trash2 } from "lucide-react";
import { api, type DocumentInfo, type Historico, type Versao } from "../api";
import { formatarData, formatarTamanho, t, type Chave } from "../i18n";
import { mensagemErro } from "../edicao/acoes";

interface Props {
  doc: DocumentInfo;
  /** Abre uma cópia da versão numa aba nova. */
  aoAbrirCopia: (caminho: string) => void;
  /** Abre a comparação da versão com o documento atual. */
  aoComparar: (caminho: string) => void;
  /** Depois de restaurar: fecha e abre de novo o arquivo. */
  aoRecarregar: () => void;
}

const ORIGEM: Record<Versao["origem"], Chave> = {
  automatica: "versoes.origem.automatica",
  manual: "versoes.origem.manual",
  restauracao: "versoes.origem.restauracao",
  nuvem: "versoes.origem.nuvem",
};

export default function PainelVersoes({ doc, aoAbrirCopia, aoComparar, aoRecarregar }: Props) {
  const [historico, setHistorico] = useState<Historico | null>(null);
  const [descricao, setDescricao] = useState("");
  const [erro, setErro] = useState<string | null>(null);
  const [ocupado, setOcupado] = useState(false);

  const carregar = useCallback(() => {
    api.versoesListar(doc.path).then(setHistorico, (e) => setErro(mensagemErro(e)));
  }, [doc.path]);
  // Recarrega depois de cada gravação (o arquivo deixa de estar modificado).
  useEffect(carregar, [carregar, doc.modified, doc.revision]);

  const rodar = async (f: () => Promise<void>) => {
    setErro(null);
    setOcupado(true);
    try {
      await f();
    } catch (e) {
      setErro(mensagemErro(e));
    } finally {
      setOcupado(false);
      carregar();
    }
  };

  const nome = (v: Versao) => `${t("versoes.versaoN", { n: v.sequencia })} - ${doc.fileName}`;

  const criar = () =>
    rodar(async () => {
      if (doc.modified) {
        await message(t("versoes.salveAntes"), { title: t("versoes.titulo"), kind: "warning" });
        return;
      }
      const v = await api.versoesCriar(doc.path, descricao.trim());
      setDescricao("");
      if (!v) await message(t("versoes.semMudanca"), { title: t("versoes.titulo") });
    });

  const restaurar = (v: Versao) =>
    rodar(async () => {
      if (doc.modified) {
        await message(t("versoes.salveAntes"), { title: t("versoes.titulo"), kind: "warning" });
        return;
      }
      const ok = await ask(t("versoes.confirmarRestaurar", { n: v.sequencia }), { title: t("versoes.restaurar"), kind: "warning" });
      if (!ok) return;
      await api.versoesRestaurar(v.id, doc.path);
      aoRecarregar();
    });

  const excluir = (v: Versao) =>
    rodar(async () => {
      const ok = await ask(t("versoes.confirmarExcluir", { n: v.sequencia }), { title: t("versoes.excluir"), kind: "warning" });
      if (ok) await api.versoesExcluir(v.id);
    });

  const exportar = (v: Versao) =>
    rodar(async () => {
      const destino = await save({ defaultPath: doc.path.replace(/\.[^.\\/]+$/, ` (v${v.sequencia}).pdf`), filters: [{ name: "PDF", extensions: ["pdf"] }] });
      if (destino) await api.versoesExportar(v.id, destino);
    });

  const abrir = (v: Versao) => rodar(async () => aoAbrirCopia(await api.versoesCopia(v.id, nome(v))));
  const comparar = (v: Versao) => rodar(async () => aoComparar(await api.versoesCopia(v.id, nome(v))));

  const politica = historico?.politica;
  const botao = (rotulo: Chave, Icone: typeof History, f: () => void, desabilitado = false) => (
    <button type="button" className="icone pequeno" title={t(rotulo)} aria-label={t(rotulo)} onClick={f} disabled={ocupado || desabilitado}>
      <Icone size={15} />
    </button>
  );

  return (
    <div className="versoes" aria-busy={ocupado}>
      <div className="versoes-criar">
        <input
          value={descricao}
          maxLength={500}
          onChange={(e) => setDescricao(e.target.value)}
          placeholder={t("versoes.descricao")}
          aria-label={t("versoes.descricao")}
          onKeyDown={(e) => e.key === "Enter" && void criar()}
        />
        <button type="button" className="botao-texto" onClick={() => void criar()} disabled={ocupado}>
          <Plus size={15} aria-hidden /> {t("versoes.criar")}
        </button>
      </div>
      {politica && (
        <label className="versoes-auto">
          <input
            type="checkbox"
            checked={politica.automatica}
            onChange={(e) => void rodar(() => api.versoesPolitica({ ...politica, automatica: e.target.checked }))}
          />
          {t("versoes.automatica")}
        </label>
      )}
      {historico?.limiteExcedido && (
        <p className="aviso-texto" role="status">
          {t("versoes.limite", { n: historico.politica.maxVersoes })}
        </p>
      )}
      {erro && (
        <p className="ia-erro" role="alert">
          {erro}
        </p>
      )}
      {historico && historico.versoes.length === 0 && <p className="vazio">{t("versoes.vazio")}</p>}
      <ol className="versoes-lista">
        {historico?.versoes.map((v) => (
          <li key={v.id} className={v.atual ? "atual" : ""}>
            <div className="versoes-cabeca">
              <strong>{t("versoes.versaoN", { n: v.sequencia })}</strong>
              {v.atual && <span className="selo">{t("versoes.atual")}</span>}
              <small>{t(ORIGEM[v.origem])}</small>
            </div>
            <div className="versoes-meta">
              {formatarData(v.criadaEm)} · {formatarTamanho(v.tamanho)}
            </div>
            {v.descricao && <div className="versoes-descricao">{v.origem === "restauracao" ? t("versoes.restauradaDe", { n: v.descricao }) : v.descricao}</div>}
            <div className="versoes-acoes">
              {botao("versoes.abrir", Eye, () => void abrir(v))}
              {botao("versoes.comparar", GitCompare, () => void comparar(v), v.atual)}
              {botao("versoes.exportar", Download, () => void exportar(v))}
              {botao("versoes.restaurar", RotateCcw, () => void restaurar(v), v.atual)}
              {botao("versoes.excluir", Trash2, () => void excluir(v))}
            </div>
          </li>
        ))}
      </ol>
      {historico && historico.versoes.length > 0 && (
        <p className="dica">{t("versoes.espaco", { tamanho: formatarTamanho(historico.bytes) })}</p>
      )}
    </div>
  );
}
