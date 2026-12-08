// SPDX-License-Identifier: GPL-3.0-or-later
//! Lista de arquivos recentes, guardada em SQLite na pasta de dados do aplicativo.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, params};
use serde::Serialize;

const LIMITE: i64 = 20;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recente {
    pub caminho: String,
    pub nome: String,
    pub paginas: u32,
    pub ultima_pagina: u32,
    /// Milissegundos desde 1970 (UTC); a interface mostra no fuso de São Paulo.
    pub aberto_em: i64,
    pub existe: bool,
}

pub struct Recentes {
    db: Connection,
}

impl Recentes {
    pub fn abrir(arquivo: &Path) -> rusqlite::Result<Self> {
        let db = Connection::open(arquivo)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS recentes (
                caminho TEXT PRIMARY KEY,
                nome TEXT NOT NULL,
                paginas INTEGER NOT NULL,
                ultima_pagina INTEGER NOT NULL DEFAULT 0,
                aberto_em INTEGER NOT NULL
            );",
        )?;
        Ok(Self { db })
    }

    pub fn em_memoria() -> Self {
        Self::abrir(Path::new(":memory:")).expect("SQLite em memória")
    }

    /// Registra a abertura e devolve a última página lida (0 se for a primeira vez).
    pub fn registrar(&self, caminho: &str, nome: &str, paginas: u32) -> u32 {
        let anterior: u32 = self
            .db
            .query_row("SELECT ultima_pagina FROM recentes WHERE caminho = ?1", [caminho], |r| r.get(0))
            .unwrap_or(0);
        let _ = self.db.execute(
            "INSERT INTO recentes (caminho, nome, paginas, ultima_pagina, aberto_em)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(caminho) DO UPDATE SET nome = ?2, paginas = ?3, aberto_em = ?5",
            params![caminho, nome, paginas, anterior, agora()],
        );
        let _ = self.db.execute(
            "DELETE FROM recentes WHERE caminho NOT IN
             (SELECT caminho FROM recentes ORDER BY aberto_em DESC LIMIT ?1)",
            [LIMITE],
        );
        if anterior < paginas { anterior } else { 0 }
    }

    pub fn guardar_pagina(&self, caminho: &str, pagina: u32) {
        let _ = self
            .db
            .execute("UPDATE recentes SET ultima_pagina = ?2 WHERE caminho = ?1", params![caminho, pagina]);
    }

    pub fn remover(&self, caminho: &str) {
        let _ = self.db.execute("DELETE FROM recentes WHERE caminho = ?1", [caminho]);
    }

    /// Os últimos 20 arquivos abertos. Os que não existem mais saem da lista.
    pub fn listar(&self) -> Vec<Recente> {
        let Ok(mut st) = self.db.prepare(
            "SELECT caminho, nome, paginas, ultima_pagina, aberto_em FROM recentes ORDER BY aberto_em DESC",
        ) else {
            return Vec::new();
        };
        let todos: Vec<Recente> = st
            .query_map([], |r| {
                let caminho: String = r.get(0)?;
                Ok(Recente {
                    existe: Path::new(&caminho).is_file(),
                    caminho,
                    nome: r.get(1)?,
                    paginas: r.get(2)?,
                    ultima_pagina: r.get(3)?,
                    aberto_em: r.get(4)?,
                })
            })
            .map(|linhas| linhas.filter_map(Result::ok).collect())
            .unwrap_or_default();
        drop(st);
        let (existentes, sumidos): (Vec<_>, Vec<_>) = todos.into_iter().partition(|r| r.existe);
        for r in &sumidos {
            self.remover(&r.caminho);
        }
        existentes.into_iter().take(LIMITE as usize).collect()
    }
}

fn agora() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn guarda_e_recupera_ultima_pagina() {
        let r = Recentes::em_memoria();
        assert_eq!(r.registrar("/a.pdf", "a.pdf", 10), 0);
        r.guardar_pagina("/a.pdf", 7);
        assert_eq!(r.registrar("/a.pdf", "a.pdf", 10), 7);
        // Página fora do documento (arquivo mudou) volta para o início.
        assert_eq!(r.registrar("/a.pdf", "a.pdf", 5), 0);
        // Arquivo que não existe mais sai da lista sozinho.
        assert!(r.listar().is_empty());
    }

    #[test]
    fn lista_os_vinte_ultimos_que_existem() {
        let r = Recentes::em_memoria();
        let pasta = std::env::temp_dir().join(format!("mlp-recentes-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        for i in 0..25 {
            let arquivo = pasta.join(format!("{i}.pdf"));
            std::fs::write(&arquivo, b"%PDF").unwrap();
            r.registrar(arquivo.to_str().unwrap(), &format!("{i}.pdf"), 1);
        }
        let lista = r.listar();
        assert_eq!(lista.len(), 20);
        std::fs::remove_file(pasta.join("24.pdf")).unwrap();
        let lista = r.listar();
        assert!(lista.iter().all(|x| x.existe && x.nome != "24.pdf"));
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
