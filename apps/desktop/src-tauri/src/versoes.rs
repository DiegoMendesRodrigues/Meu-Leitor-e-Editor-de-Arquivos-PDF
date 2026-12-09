// SPDX-License-Identifier: GPL-3.0-or-later
//! Histórico de versões próprio, independente do desfazer da sessão e do
//! histórico dos serviços de nuvem.
//!
//! Cada versão é uma cópia imutável do arquivo como ficou gravado no disco
//! (um PDF protegido continua protegido na cópia), guardada pelo SHA-256 numa
//! pasta do aplicativo. Os metadados ficam no SQLite. Restaurar não apaga
//! nada: a versão escolhida volta ao arquivo e vira uma versão nova.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::erro::{Erro, erro};

/// Maior arquivo guardado no histórico.
const MAX_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Origem {
    Automatica,
    Manual,
    Restauracao,
    Nuvem,
}

impl Origem {
    fn nome(self) -> &'static str {
        match self {
            Origem::Automatica => "automatica",
            Origem::Manual => "manual",
            Origem::Restauracao => "restauracao",
            Origem::Nuvem => "nuvem",
        }
    }
    fn de(nome: &str) -> Self {
        match nome {
            "manual" => Origem::Manual,
            "restauracao" => Origem::Restauracao,
            "nuvem" => Origem::Nuvem,
            _ => Origem::Automatica,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Versao {
    pub id: String,
    pub documento: String,
    pub pai: Option<String>,
    pub sequencia: u32,
    /// Milissegundos desde 1970.
    pub criada_em: i64,
    pub descricao: String,
    pub sha256: String,
    pub tamanho: u64,
    pub origem: Origem,
    pub atual: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Politica {
    /// Cria uma versão a cada gravação confirmada.
    pub automatica: bool,
    /// Acima disto o painel avisa; nada é apagado sem o usuário pedir.
    pub max_versoes: u32,
}

impl Default for Politica {
    fn default() -> Self {
        Politica { automatica: true, max_versoes: 50 }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Historico {
    pub versoes: Vec<Versao>,
    pub politica: Politica,
    pub limite_excedido: bool,
    pub bytes: u64,
}

pub struct Versoes {
    db: Connection,
    pasta: PathBuf,
}

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn novo_id() -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn agora_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Grava num arquivo temporário ao lado e troca de nome: quem lê nunca vê o
/// arquivo pela metade.
pub fn gravar_atomico(destino: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temp = destino.with_extension(format!("tmp-{}", novo_id()));
    std::fs::write(&temp, bytes)?;
    std::fs::rename(&temp, destino).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

/// Caminho normalizado, para reconhecer o mesmo arquivo aberto de jeitos diferentes.
fn chave_caminho(caminho: &Path) -> String {
    let c = std::fs::canonicalize(caminho).unwrap_or_else(|_| caminho.to_path_buf());
    let s = c.to_string_lossy().into_owned();
    if cfg!(windows) { s.to_lowercase() } else { s }
}

impl Versoes {
    pub fn abrir(pasta: PathBuf) -> rusqlite::Result<Self> {
        std::fs::create_dir_all(pasta.join("conteudo")).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
        let db = Connection::open(pasta.join("versoes.sqlite"))?;
        Self::preparar(db, pasta)
    }

    pub fn em_memoria(pasta: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(pasta.join("conteudo"));
        Self::preparar(Connection::open_in_memory().expect("SQLite em memória"), pasta).expect("tabelas")
    }

    fn preparar(db: Connection, pasta: PathBuf) -> rusqlite::Result<Self> {
        // Migrações numeradas: cada uma roda uma vez, na ordem.
        let versao: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if versao < 1 {
            db.execute_batch(
                "BEGIN;
                 CREATE TABLE IF NOT EXISTS documentos (
                   id TEXT PRIMARY KEY, caminho TEXT NOT NULL UNIQUE, nome TEXT NOT NULL,
                   criado_em INTEGER NOT NULL, versao_atual TEXT);
                 CREATE TABLE IF NOT EXISTS versoes (
                   id TEXT PRIMARY KEY, documento TEXT NOT NULL REFERENCES documentos(id),
                   pai TEXT, sequencia INTEGER NOT NULL, criada_em INTEGER NOT NULL,
                   descricao TEXT NOT NULL, sha256 TEXT NOT NULL, tamanho INTEGER NOT NULL,
                   origem TEXT NOT NULL);
                 CREATE INDEX IF NOT EXISTS versoes_documento ON versoes(documento, sequencia);
                 CREATE TABLE IF NOT EXISTS config (chave TEXT PRIMARY KEY, valor TEXT NOT NULL);
                 PRAGMA user_version = 1;
                 COMMIT;",
            )?;
        }
        db.execute_batch("PRAGMA foreign_keys = ON;")?;
        Ok(Versoes { db, pasta })
    }

    fn arquivo_conteudo(&self, sha: &str) -> PathBuf {
        self.pasta.join("conteudo").join(sha)
    }

    pub fn politica(&self) -> Politica {
        self.db
            .query_row("SELECT valor FROM config WHERE chave = 'politica'", [], |r| r.get::<_, String>(0))
            .ok()
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default()
    }

    pub fn definir_politica(&self, p: &Politica) -> Result<(), Erro> {
        let p = Politica { automatica: p.automatica, max_versoes: p.max_versoes.clamp(1, 10_000) };
        self.db
            .execute(
                "INSERT INTO config (chave, valor) VALUES ('politica', ?1)
                 ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
                [serde_json::to_string(&p).unwrap_or_default()],
            )
            .map_err(|e| erro("versaoBanco", e))?;
        Ok(())
    }

    fn documento(tx: &Transaction, caminho: &Path) -> rusqlite::Result<Option<(String, Option<String>)>> {
        tx.query_row(
            "SELECT id, versao_atual FROM documentos WHERE caminho = ?1",
            [chave_caminho(caminho)],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
    }

    /// Cria uma versão com o conteúdo atual do arquivo. Conteúdo igual ao da
    /// versão atual não gera versão nova (devolve `None`).
    pub fn registrar(&mut self, caminho: &Path, origem: Origem, descricao: &str) -> Result<Option<Versao>, Erro> {
        let tamanho = std::fs::metadata(caminho).map_err(|e| erro("versaoArquivo", e))?.len();
        if tamanho > MAX_BYTES {
            return Err(erro("versaoGrande", tamanho));
        }
        let bytes = std::fs::read(caminho).map_err(|e| erro("versaoArquivo", e))?;
        let sha = sha256(&bytes);
        let nome = caminho.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let destino = self.arquivo_conteudo(&sha);
        let tx = self.db.transaction().map_err(|e| erro("versaoBanco", e))?;
        let (doc, atual) = match Self::documento(&tx, caminho).map_err(|e| erro("versaoBanco", e))? {
            Some(d) => d,
            None => {
                let id = novo_id();
                tx.execute(
                    "INSERT INTO documentos (id, caminho, nome, criado_em) VALUES (?1, ?2, ?3, ?4)",
                    params![id, chave_caminho(caminho), nome, agora_ms()],
                )
                .map_err(|e| erro("versaoBanco", e))?;
                (id, None)
            }
        };
        if let Some(atual) = &atual {
            let sha_atual: Option<String> = tx
                .query_row("SELECT sha256 FROM versoes WHERE id = ?1", [atual], |r| r.get(0))
                .optional()
                .map_err(|e| erro("versaoBanco", e))?;
            if sha_atual.as_deref() == Some(sha.as_str()) {
                return Ok(None);
            }
        }
        // O conteúdo vai para o disco antes; o registro só existe se ele existir.
        if !destino.exists() {
            gravar_atomico(&destino, &bytes).map_err(|e| erro("versaoEspaco", e))?;
        }
        let sequencia: u32 = tx
            .query_row("SELECT COALESCE(MAX(sequencia), 0) + 1 FROM versoes WHERE documento = ?1", [&doc], |r| r.get(0))
            .map_err(|e| erro("versaoBanco", e))?;
        let versao = Versao {
            id: novo_id(),
            documento: doc.clone(),
            pai: atual,
            sequencia,
            criada_em: agora_ms(),
            descricao: descricao.chars().take(500).collect(),
            sha256: sha,
            tamanho,
            origem,
            atual: true,
        };
        tx.execute(
            "INSERT INTO versoes (id, documento, pai, sequencia, criada_em, descricao, sha256, tamanho, origem)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                versao.id,
                doc,
                versao.pai,
                versao.sequencia,
                versao.criada_em,
                versao.descricao,
                versao.sha256,
                versao.tamanho as i64,
                origem.nome()
            ],
        )
        .map_err(|e| erro("versaoBanco", e))?;
        tx.execute("UPDATE documentos SET versao_atual = ?1, nome = ?2 WHERE id = ?3", params![versao.id, nome, doc])
            .map_err(|e| erro("versaoBanco", e))?;
        tx.commit().map_err(|e| erro("versaoBanco", e))?;
        Ok(Some(versao))
    }

    pub fn listar(&self, caminho: &Path) -> Result<Historico, Erro> {
        let politica = self.politica();
        let doc: Option<(String, Option<String>)> = self
            .db
            .query_row(
                "SELECT id, versao_atual FROM documentos WHERE caminho = ?1",
                [chave_caminho(caminho)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| erro("versaoBanco", e))?;
        let Some((doc, atual)) = doc else {
            return Ok(Historico { versoes: vec![], politica, limite_excedido: false, bytes: 0 });
        };
        let mut consulta = self
            .db
            .prepare(
                "SELECT id, documento, pai, sequencia, criada_em, descricao, sha256, tamanho, origem
                 FROM versoes WHERE documento = ?1 ORDER BY sequencia DESC",
            )
            .map_err(|e| erro("versaoBanco", e))?;
        let versoes: Vec<Versao> = consulta
            .query_map([&doc], |r| {
                let id: String = r.get(0)?;
                Ok(Versao {
                    atual: atual.as_deref() == Some(id.as_str()),
                    id,
                    documento: r.get(1)?,
                    pai: r.get(2)?,
                    sequencia: r.get(3)?,
                    criada_em: r.get(4)?,
                    descricao: r.get(5)?,
                    sha256: r.get(6)?,
                    tamanho: r.get::<_, i64>(7)? as u64,
                    origem: Origem::de(&r.get::<_, String>(8)?),
                })
            })
            .map_err(|e| erro("versaoBanco", e))?
            .filter_map(Result::ok)
            .collect();
        let bytes = versoes.iter().map(|v| v.tamanho).sum();
        let limite_excedido = versoes.len() as u32 > politica.max_versoes;
        Ok(Historico { versoes, politica, limite_excedido, bytes })
    }

    fn buscar(&self, id: &str) -> Result<(String, String), Erro> {
        self.db
            .query_row("SELECT sha256, documento FROM versoes WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .map_err(|e| erro("versaoBanco", e))?
            .ok_or_else(|| erro("versaoInexistente", id))
    }

    /// Conteúdo da versão, conferido pelo SHA-256.
    pub fn ler(&self, id: &str) -> Result<Vec<u8>, Erro> {
        let (sha, _) = self.buscar(id)?;
        let bytes = std::fs::read(self.arquivo_conteudo(&sha)).map_err(|_| erro("versaoCorrompida", id))?;
        if sha256(&bytes) != sha {
            return Err(erro("versaoCorrompida", id));
        }
        Ok(bytes)
    }

    #[cfg(test)]
    pub fn verificar(&self, id: &str) -> bool {
        self.ler(id).is_ok()
    }

    pub fn exportar(&self, id: &str, destino: &Path) -> Result<(), Erro> {
        let bytes = self.ler(id)?;
        gravar_atomico(destino, &bytes).map_err(|e| erro("versaoArquivo", e))
    }

    /// Devolve a versão ao arquivo e registra isso como versão nova. Antes,
    /// guarda o conteúdo atual do arquivo se ele ainda não estiver no histórico.
    pub fn restaurar(&mut self, id: &str, caminho: &Path) -> Result<Option<Versao>, Erro> {
        let bytes = self.ler(id)?;
        let sequencia: u32 =
            self.db.query_row("SELECT sequencia FROM versoes WHERE id = ?1", [id], |r| r.get(0)).map_err(|e| erro("versaoBanco", e))?;
        if caminho.exists() {
            self.registrar(caminho, Origem::Automatica, "")?;
        }
        gravar_atomico(caminho, &bytes).map_err(|e| erro("versaoArquivo", e))?;
        self.registrar(caminho, Origem::Restauracao, &format!("#{sequencia}"))
    }

    /// Apaga a versão (e o conteúdo, se nenhuma outra usar o mesmo).
    pub fn excluir(&mut self, id: &str) -> Result<(), Erro> {
        let (sha, doc) = self.buscar(id)?;
        let tx = self.db.transaction().map_err(|e| erro("versaoBanco", e))?;
        tx.execute("UPDATE versoes SET pai = NULL WHERE pai = ?1", [id]).map_err(|e| erro("versaoBanco", e))?;
        tx.execute("DELETE FROM versoes WHERE id = ?1", [id]).map_err(|e| erro("versaoBanco", e))?;
        tx.execute(
            "UPDATE documentos SET versao_atual = (SELECT id FROM versoes WHERE documento = ?1 ORDER BY sequencia DESC LIMIT 1)
             WHERE id = ?1 AND versao_atual = ?2",
            params![doc, id],
        )
        .map_err(|e| erro("versaoBanco", e))?;
        let usos: i64 =
            tx.query_row("SELECT COUNT(*) FROM versoes WHERE sha256 = ?1", [&sha], |r| r.get(0)).map_err(|e| erro("versaoBanco", e))?;
        tx.commit().map_err(|e| erro("versaoBanco", e))?;
        if usos == 0 {
            let _ = std::fs::remove_file(self.arquivo_conteudo(&sha));
        }
        Ok(())
    }

    /// Cópia temporária da versão, para abrir ou comparar sem tocar no original.
    pub fn copia_temporaria(&self, id: &str, nome: &str) -> Result<PathBuf, Erro> {
        let bytes = self.ler(id)?;
        let pasta = std::env::temp_dir().join("meu-leitor-pdf-versoes");
        std::fs::create_dir_all(&pasta).map_err(|e| erro("versaoArquivo", e))?;
        let limpo: String = nome.chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')).collect();
        let destino = pasta.join(format!("{}-{limpo}", &id[..8.min(id.len())]));
        gravar_atomico(&destino, &bytes).map_err(|e| erro("versaoArquivo", e))?;
        Ok(destino)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mlp-versoes-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn cria_lista_restaura_e_nao_duplica() {
        let base = pasta("fluxo");
        let mut v = Versoes::em_memoria(base.join("hist"));
        let arquivo = base.join("doc.pdf");
        std::fs::write(&arquivo, b"%PDF-1 primeira").unwrap();
        let v1 = v.registrar(&arquivo, Origem::Automatica, "").unwrap().unwrap();
        assert!(v.registrar(&arquivo, Origem::Automatica, "").unwrap().is_none(), "igual não duplica");
        std::fs::write(&arquivo, b"%PDF-1 segunda").unwrap();
        let v2 = v.registrar(&arquivo, Origem::Manual, "marco").unwrap().unwrap();
        assert_eq!(v2.pai.as_deref(), Some(v1.id.as_str()));
        assert_eq!(v2.sequencia, 2);

        let r = v.restaurar(&v1.id, &arquivo).unwrap().unwrap();
        assert_eq!(r.origem, Origem::Restauracao);
        assert_eq!(std::fs::read(&arquivo).unwrap(), b"%PDF-1 primeira");
        let h = v.listar(&arquivo).unwrap();
        assert_eq!(h.versoes.len(), 3, "restaurar preserva as anteriores");
        assert!(h.versoes[0].atual && h.versoes[0].sequencia == 3);
    }

    #[test]
    fn detecta_corrupcao_e_exclui() {
        let base = pasta("corrupcao");
        let mut v = Versoes::em_memoria(base.join("hist"));
        let arquivo = base.join("doc.pdf");
        std::fs::write(&arquivo, b"um").unwrap();
        let a = v.registrar(&arquivo, Origem::Automatica, "").unwrap().unwrap();
        std::fs::write(&arquivo, b"dois").unwrap();
        let b = v.registrar(&arquivo, Origem::Automatica, "").unwrap().unwrap();
        std::fs::write(v.arquivo_conteudo(&a.sha256), b"adulterado").unwrap();
        assert_eq!(v.ler(&a.id).unwrap_err().code, "versaoCorrompida");
        assert!(v.verificar(&b.id));
        v.excluir(&b.id).unwrap();
        let h = v.listar(&arquivo).unwrap();
        assert_eq!(h.versoes.len(), 1);
        assert!(h.versoes[0].atual, "a anterior volta a ser a atual");
        assert!(!v.arquivo_conteudo(&b.sha256).exists());
    }

    #[test]
    fn avisa_limite_sem_apagar() {
        let base = pasta("limite");
        let mut v = Versoes::em_memoria(base.join("hist"));
        v.definir_politica(&Politica { automatica: true, max_versoes: 2 }).unwrap();
        let arquivo = base.join("doc.pdf");
        for i in 0..3 {
            std::fs::write(&arquivo, format!("conteudo {i}")).unwrap();
            v.registrar(&arquivo, Origem::Automatica, "").unwrap();
        }
        let h = v.listar(&arquivo).unwrap();
        assert_eq!(h.versoes.len(), 3);
        assert!(h.limite_excedido);
    }
}
