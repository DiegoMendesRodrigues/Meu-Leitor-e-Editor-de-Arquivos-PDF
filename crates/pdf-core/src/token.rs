// SPDX-License-Identifier: GPL-3.0-or-later
//! Token ou cartão A3 pela interface padrão PKCS#11 (a biblioteca do
//! fabricante). É o caminho no Linux; no Windows também há o repositório do
//! sistema. O PIN só é usado para assinar: não é guardado nem registrado.

use std::path::Path;

use cryptoki::context::{CInitializeArgs, CInitializeFlags, Pkcs11};
use cryptoki::error::{Error, RvError};
use cryptoki::mechanism::Mechanism;
use cryptoki::object::{Attribute, AttributeType, ObjectClass};
use cryptoki::session::{Session, UserType};
use cryptoki::types::AuthPin;

use crate::error::PdfError;

fn failed(e: impl std::fmt::Display) -> PdfError {
    PdfError::Signature(format!("token: {e}"))
}

/// Abre o primeiro token presente. Só um é usado, para nunca gastar uma
/// tentativa de PIN no cartão errado.
fn open(library: &Path) -> Result<(Pkcs11, Session), PdfError> {
    let module = Pkcs11::new(library).map_err(failed)?;
    match module.initialize(CInitializeArgs::new(CInitializeFlags::OS_LOCKING_OK)) {
        Ok(()) | Err(Error::Pkcs11(RvError::CryptokiAlreadyInitialized, _)) => {}
        Err(e) => return Err(failed(e)),
    }
    let slot = *module
        .get_slots_with_token()
        .map_err(failed)?
        .first()
        .ok_or_else(|| failed("nenhum token ou cartão conectado"))?;
    let session = module.open_ro_session(slot).map_err(failed)?;
    Ok((module, session))
}

/// Certificados do token como pares (identificador, certificado DER).
fn read(session: &Session) -> Result<Vec<(Vec<u8>, Vec<u8>)>, PdfError> {
    let objects = session.find_objects(&[Attribute::Class(ObjectClass::CERTIFICATE)]).map_err(failed)?;
    let mut found = Vec::new();
    for object in objects {
        let (mut id, mut value) = (Vec::new(), Vec::new());
        for a in session.get_attributes(object, &[AttributeType::Id, AttributeType::Value]).map_err(failed)? {
            match a {
                Attribute::Id(v) => id = v,
                Attribute::Value(v) => value = v,
                _ => {}
            }
        }
        if !value.is_empty() {
            found.push((id, value));
        }
    }
    Ok(found)
}

/// Os certificados são públicos: listar não pede PIN.
pub(crate) fn certificates(library: &Path) -> Result<Vec<(Vec<u8>, Vec<u8>)>, PdfError> {
    let (_module, session) = open(library)?;
    read(&session)
}

/// Assina `message` (já no formato DigestInfo) com a chave RSA de `id`.
pub(crate) fn sign(library: &Path, pin: &str, id: &[u8], message: &[u8]) -> Result<Vec<u8>, PdfError> {
    let (_module, session) = open(library)?;
    session
        .login(UserType::User, Some(&AuthPin::from(pin.to_string())))
        .map_err(|e| match e {
            Error::Pkcs11(RvError::PinIncorrect, _) => failed("PIN incorreto"),
            Error::Pkcs11(RvError::PinLocked, _) => failed("PIN bloqueado"),
            other => failed(other),
        })?;
    let key = *session
        .find_objects(&[Attribute::Class(ObjectClass::PRIVATE_KEY), Attribute::Id(id.to_vec())])
        .map_err(failed)?
        .first()
        .ok_or_else(|| failed("a chave deste certificado não está no token"))?;
    session.sign(&Mechanism::RsaPkcs, key, message).map_err(failed)
}
