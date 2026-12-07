// SPDX-License-Identifier: GPL-3.0-or-later
//! Modelos reutilizáveis de assinatura. O conteúdo é cifrado pelo sistema:
//! DPAPI no Windows; no Linux fica no cofre (Secret Service, via `secret-tool`)
//! e o banco guarda só o nome.

use std::path::Path;

use pdf_core::PdfError;
use pdf_core::content::Signature;
use rusqlite::{Connection, params};
use serde::Serialize;

#[derive(Serialize)]
pub struct Modelo {
    pub id: i64,
    pub nome: String,
    pub assinatura: Signature,
}

pub struct Modelos {
    db: Connection,
}

fn erro(e: impl std::fmt::Display) -> PdfError {
    PdfError::Other(format!("assinaturas: {e}"))
}

impl Modelos {
    pub fn abrir(arquivo: &Path) -> rusqlite::Result<Self> {
        let db = Connection::open(arquivo)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS assinaturas (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nome TEXT NOT NULL,
                dados BLOB NOT NULL
            );",
        )?;
        Ok(Self { db })
    }

    pub fn salvar(&self, nome: &str, mut assinatura: Signature) -> Result<(), PdfError> {
        // Guarda a imagem em si: o arquivo original pode sumir.
        if let Signature::Image { path, data } = &mut assinatura
            && let Some(caminho) = path.take()
        {
            let bytes = std::fs::read(caminho).map_err(|_| PdfError::FileNotFound)?;
            if bytes.len() > 4 * 1024 * 1024 {
                return Err(PdfError::InvalidImage);
            }
            *data = Some(bytes);
        }
        let claro = serde_json::to_vec(&assinatura).map_err(erro)?;
        self.db
            .execute("INSERT INTO assinaturas (nome, dados) VALUES (?1, x'')", [nome])
            .map_err(erro)?;
        let id = self.db.last_insert_rowid();
        match cofre::guardar(id, &claro) {
            Ok(dados) => {
                self.db
                    .execute("UPDATE assinaturas SET dados = ?2 WHERE id = ?1", params![id, dados])
                    .map_err(erro)?;
                Ok(())
            }
            Err(e) => {
                self.apagar(id)?;
                Err(e)
            }
        }
    }

    pub fn listar(&self) -> Result<Vec<Modelo>, PdfError> {
        let mut st = self.db.prepare("SELECT id, nome, dados FROM assinaturas ORDER BY nome").map_err(erro)?;
        let linhas = st
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Vec<u8>>(2)?)))
            .map_err(erro)?;
        // Modelos que o sistema não consegue decifrar ficam de fora.
        Ok(linhas
            .filter_map(Result::ok)
            .filter_map(|(id, nome, dados)| {
                let claro = cofre::ler(id, &dados).ok()?;
                Some(Modelo { id, nome, assinatura: serde_json::from_slice(&claro).ok()? })
            })
            .collect())
    }

    fn apagar(&self, id: i64) -> Result<(), PdfError> {
        self.db.execute("DELETE FROM assinaturas WHERE id = ?1", [id]).map_err(erro)?;
        Ok(())
    }

    pub fn remover(&self, id: i64) -> Result<(), PdfError> {
        cofre::esquecer(id);
        self.apagar(id)
    }
}

#[cfg(windows)]
mod cofre {
    use pdf_core::PdfError;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };

    fn dpapi(entrada: &[u8], cifrar: bool) -> Result<Vec<u8>, PdfError> {
        let origem = CRYPT_INTEGER_BLOB { cbData: entrada.len() as u32, pbData: entrada.as_ptr().cast_mut() };
        let mut saida = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: os ponteiros valem durante a chamada; a API não altera a
        // entrada e a saída é copiada antes de ser liberada com LocalFree.
        unsafe {
            let ok = if cifrar {
                CryptProtectData(&origem, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut saida)
            } else {
                CryptUnprotectData(
                    &origem,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut saida,
                )
            };
            if ok == 0 {
                return Err(PdfError::Vault);
            }
            let bytes = std::slice::from_raw_parts(saida.pbData, saida.cbData as usize).to_vec();
            LocalFree(saida.pbData.cast());
            Ok(bytes)
        }
    }

    pub fn guardar(_id: i64, claro: &[u8]) -> Result<Vec<u8>, PdfError> {
        dpapi(claro, true)
    }

    pub fn ler(_id: i64, dados: &[u8]) -> Result<Vec<u8>, PdfError> {
        dpapi(dados, false)
    }

    pub fn esquecer(_id: i64) {}
}

#[cfg(not(windows))]
mod cofre {
    use std::io::Write;
    use std::process::{Command, Stdio};

    use pdf_core::PdfError;

    fn comando(acao: &str, id: i64) -> Command {
        let mut c = Command::new("secret-tool");
        c.arg(acao);
        if acao == "store" {
            c.arg("--label=Assinatura - Meu Leitor PDF");
        }
        c.args(["aplicativo", "meu-leitor-pdf", "assinatura", &id.to_string()]);
        c
    }

    pub fn guardar(id: i64, claro: &[u8]) -> Result<Vec<u8>, PdfError> {
        let mut filho = comando("store", id).stdin(Stdio::piped()).spawn().map_err(|_| PdfError::Vault)?;
        let escrito = filho.stdin.take().is_some_and(|mut e| e.write_all(claro).is_ok());
        let ok = filho.wait().is_ok_and(|s| s.success());
        if escrito && ok { Ok(Vec::new()) } else { Err(PdfError::Vault) }
    }

    pub fn ler(id: i64, _dados: &[u8]) -> Result<Vec<u8>, PdfError> {
        let saida = comando("lookup", id).output().map_err(|_| PdfError::Vault)?;
        if saida.status.success() { Ok(saida.stdout) } else { Err(PdfError::Vault) }
    }

    pub fn esquecer(id: i64) {
        let _ = comando("clear", id).status();
    }
}

#[cfg(all(test, windows))]
mod testes {
    use super::*;

    #[test]
    fn guarda_cifrado_e_recupera() {
        let m = Modelos::abrir(Path::new(":memory:")).unwrap();
        m.salvar("Rubrica", Signature::Typed { name: "Fulano de Tal".into() }).unwrap();
        let bruto: Vec<u8> = m.db.query_row("SELECT dados FROM assinaturas", [], |r| r.get(0)).unwrap();
        assert!(!bruto.windows(6).any(|j| j == b"Fulano"));
        let lista = m.listar().unwrap();
        assert!(matches!(&lista[0].assinatura, Signature::Typed { name } if name == "Fulano de Tal"));
        m.remover(lista[0].id).unwrap();
        assert!(m.listar().unwrap().is_empty());
    }
}
