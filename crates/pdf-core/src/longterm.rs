// SPDX-License-Identifier: GPL-3.0-or-later
//! Carimbo de tempo (RFC 3161, nível B-T) e dados de validação guardados no
//! próprio arquivo (DSS, nível B-LT: certificados e listas de revogação).
//!
//! À autoridade de carimbo só vai o resumo da assinatura, nunca o documento.

use std::collections::BTreeSet;
use std::time::Duration;

use cms::content_info::ContentInfo;
use cms::signed_data::{SignedData, SignerInfos};
use der::asn1::{Any, ObjectIdentifier, OctetString, SetOfVec};
use der::{Decode, Encode, Sequence};
use lopdf::{Dictionary, Document, IncrementalDocument, Object, Stream, dictionary};
use sha2::{Digest, Sha256};
use spki::AlgorithmIdentifierOwned;
use x509_cert::Certificate;
use x509_cert::attr::Attribute;
use x509_cert::crl::CertificateList;
use x509_cert::ext::pkix::name::{DistributionPointName, GeneralName};
use x509_cert::ext::pkix::{CrlDistributionPoints, ExtendedKeyUsage};

use crate::error::PdfError;

pub(crate) const TIMESTAMP_ATTR: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.16.2.14");
pub(crate) const TST_INFO: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.16.1.4");
const TIME_STAMPING: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.6.1.5.5.7.3.8");
const SHA256: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.1");

fn failed(e: impl std::fmt::Display) -> PdfError {
    PdfError::Signature(e.to_string())
}

#[derive(Sequence)]
struct MessageImprint {
    algorithm: AlgorithmIdentifierOwned,
    digest: OctetString,
}

#[derive(Sequence)]
struct TimeStampReq {
    version: u8,
    imprint: MessageImprint,
    cert_req: bool,
}

/// POST (com corpo) ou GET, só por HTTP(S) e com tamanho limitado.
fn http(url: &str, body: Option<(&str, &[u8])>) -> Result<Vec<u8>, PdfError> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err(failed("o endereço deve começar com http:// ou https://"));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build()
        .into();
    let response = match body {
        Some((kind, data)) => agent.post(url).header("content-type", kind).send(data),
        None => agent.get(url).call(),
    };
    response
        .map_err(|e| failed(format!("{url}: {e}")))?
        .body_mut()
        .with_config()
        .limit(30 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| failed(format!("{url}: {e}")))
}

/// Pede o carimbo da assinatura e o acrescenta como atributo não assinado.
pub(crate) fn add_timestamp(cms: &[u8], url: &str) -> Result<Vec<u8>, PdfError> {
    let (info, mut signed) = parse(cms).map_err(failed)?;
    let mut signer = signed.signer_infos.0.iter().next().cloned().ok_or_else(|| failed("assinatura sem signatário"))?;
    let imprint = Sha256::digest(signer.signature.as_bytes()).to_vec();
    let request = TimeStampReq {
        version: 1,
        imprint: MessageImprint {
            algorithm: AlgorithmIdentifierOwned { oid: SHA256, parameters: Some(Any::null()) },
            digest: OctetString::new(imprint.clone()).map_err(failed)?,
        },
        cert_req: true,
    };
    let response = http(url, Some(("application/timestamp-query", &request.to_der().map_err(failed)?)))?;
    let token = token_of(&response).ok_or_else(|| failed("a autoridade não concedeu o carimbo de tempo"))?;
    let (_, stamped) = parse(&token).map_err(failed)?;
    if tst_info(&stamped).is_none_or(|(_, found)| found != imprint) {
        return Err(failed("o carimbo recebido não corresponde a esta assinatura"));
    }

    let mut values = SetOfVec::new();
    values.insert(Any::from_der(&token).map_err(failed)?).map_err(failed)?;
    let mut unsigned = SetOfVec::new();
    unsigned.insert(Attribute { oid: TIMESTAMP_ATTR, values }).map_err(failed)?;
    signer.unsigned_attrs = Some(unsigned);
    let mut signers = SetOfVec::new();
    signers.insert(signer).map_err(failed)?;
    signed.signer_infos = SignerInfos(signers);
    ContentInfo { content_type: info, content: Any::encode_from(&signed).map_err(failed)? }.to_der().map_err(failed)
}

/// Lê um CMS SignedData; os zeros que sobram no espaço reservado são ignorados.
pub(crate) fn parse(contents: &[u8]) -> der::Result<(ObjectIdentifier, SignedData)> {
    let mut reader = der::SliceReader::new(contents)?;
    let info = ContentInfo::decode(&mut reader)?;
    Ok((info.content_type, info.content.decode_as()?))
}

/// Extrai o token de um TimeStampResp concedido (status 0 ou 1).
fn token_of(response: &[u8]) -> Option<Vec<u8>> {
    let parts = Vec::<Any>::from_der(response).ok()?;
    let status = parts.first()?.to_der().ok()?;
    let status = Vec::<Any>::from_der(&status).ok()?.first()?.decode_as::<u8>().ok()?;
    (status <= 1).then(|| parts.get(1)?.to_der().ok()).flatten()
}

/// Data (`D:AAAAMMDDHHmmSSZ`) e resumo carimbado de um token.
pub(crate) fn tst_info(token: &SignedData) -> Option<(String, Vec<u8>)> {
    let content = &token.encap_content_info;
    if content.econtent_type != TST_INFO {
        return None;
    }
    let fields = Vec::<Any>::from_der(content.econtent.as_ref()?.value()).ok()?;
    let imprint = MessageImprint::from_der(&fields.get(2)?.to_der().ok()?).ok()?;
    // Lido à mão: o RFC 3161 permite frações de segundo.
    let time = std::str::from_utf8(fields.get(4)?.value()).ok()?;
    let seconds = time.get(..14).filter(|t| t.bytes().all(|b| b.is_ascii_digit()))?;
    (imprint.algorithm.oid == SHA256).then(|| (format!("D:{seconds}Z"), imprint.digest.as_bytes().to_vec()))
}

/// O certificado foi emitido para carimbar o tempo.
pub(crate) fn can_stamp(cert: &Certificate) -> bool {
    matches!(cert.tbs_certificate.get::<ExtendedKeyUsage>(), Ok(Some((_, usage))) if usage.0.contains(&TIME_STAMPING))
}

fn crl_urls(cert: &Certificate) -> Vec<String> {
    let Ok(Some((_, points))) = cert.tbs_certificate.get::<CrlDistributionPoints>() else { return Vec::new() };
    points
        .0
        .iter()
        .filter_map(|p| match &p.distribution_point {
            Some(DistributionPointName::FullName(names)) => Some(names),
            _ => None,
        })
        .flatten()
        .filter_map(|n| match n {
            GeneralName::UniformResourceIdentifier(u) if u.as_str().starts_with("http") => Some(u.to_string()),
            _ => None,
        })
        .collect()
}

/// Baixa a lista de revogação do certificado e confere se ele não está nela.
fn revocation_list(cert: &Certificate) -> Result<Vec<u8>, PdfError> {
    let name = cert.tbs_certificate.subject.to_string();
    let mut problem = failed(format!("o certificado não indica lista de revogação: {name}"));
    for url in crl_urls(cert) {
        let result = http(&url, None).and_then(|data| {
            // Algumas autoridades publicam em PEM.
            let der = if data.starts_with(b"-----") {
                der::pem::decode_vec(&data).map_err(failed)?.1
            } else {
                data
            };
            let list = CertificateList::from_der(&der).map_err(failed)?;
            let serial = &cert.tbs_certificate.serial_number;
            let revoked = list.tbs_cert_list.revoked_certificates.iter().flatten().any(|r| &r.serial_number == serial);
            if list.tbs_cert_list.issuer != cert.tbs_certificate.issuer {
                return Err(failed(format!("{url}: lista de outro emissor")));
            }
            if revoked {
                return Err(failed(format!("certificado revogado: {name}")));
            }
            Ok(der)
        });
        match result {
            Ok(list) => return Ok(list),
            Err(e) => problem = e,
        }
    }
    Err(problem)
}

/// Certificados da assinatura e do carimbo.
fn all_certificates(cms: &[u8]) -> Result<Vec<Certificate>, PdfError> {
    let (_, signed) = parse(cms).map_err(failed)?;
    let mut certs = crate::sign::certificates_of(&signed);
    let stamp = signed
        .signer_infos
        .0
        .iter()
        .flat_map(|s| s.unsigned_attrs.iter().flat_map(|a| a.iter()))
        .find(|a| a.oid == TIMESTAMP_ATTR)
        .and_then(|a| a.values.iter().next());
    if let Some(token) = stamp {
        let (_, token) = parse(&token.to_der().map_err(failed)?).map_err(failed)?;
        certs.extend(crate::sign::certificates_of(&token));
    }
    Ok(certs)
}

/// Acrescenta ao arquivo assinado, em nova revisão, o dicionário DSS.
pub(crate) fn add_validation_data(signed: &[u8], cms: &[u8]) -> Result<Vec<u8>, PdfError> {
    let (mut certs, mut lists) = (BTreeSet::new(), BTreeSet::new());
    for cert in all_certificates(cms)? {
        certs.insert(cert.to_der().map_err(failed)?);
        // Raízes autoassinadas não têm revogação a consultar.
        if cert.tbs_certificate.issuer != cert.tbs_certificate.subject {
            lists.insert(revocation_list(&cert)?);
        }
    }

    let previous = Document::load_mem(signed).map_err(failed)?;
    let root = previous.trailer.get(b"Root").and_then(Object::as_reference).map_err(failed)?;
    let existing: Dictionary = previous
        .catalog()
        .and_then(|c| c.get(b"DSS"))
        .and_then(|d| previous.dereference(d))
        .and_then(|(_, d)| d.as_dict().cloned())
        .unwrap_or_default();
    let mut doc = IncrementalDocument::create_from(signed.to_vec(), previous);
    doc.new_document.version = doc.get_prev_documents().version.clone();
    let mut dss = existing.clone();
    dss.set("Type", "DSS");
    for (key, items) in [("Certs", certs), ("CRLs", lists)] {
        let mut array = existing
            .get(key.as_bytes())
            .and_then(|a| doc.get_prev_documents().dereference(a))
            .and_then(|(_, a)| a.as_array().cloned())
            .unwrap_or_default();
        for data in items {
            let mut stream = Stream::new(dictionary! {}, data);
            stream.compress().map_err(failed)?;
            array.push(doc.new_document.add_object(stream).into());
        }
        dss.set(key, array);
    }
    let dss = doc.new_document.add_object(dss);
    doc.opt_clone_object_to_new_document(root).map_err(failed)?;
    doc.new_document.get_dictionary_mut(root).map_err(failed)?.set("DSS", dss);
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(failed)?;
    Ok(out)
}

/// O que veio depois da assinatura é só material de validação (DSS)?
pub(crate) fn only_validation_data(signed: &[u8], full: &Document) -> bool {
    let Ok(before) = Document::load_mem(signed) else { return false };
    let Ok(root) = before.trailer.get(b"Root").and_then(Object::as_reference) else { return false };
    if full.trailer.get(b"Root").and_then(Object::as_reference).ok() != Some(root) {
        return false;
    }
    let without_dss = |doc: &Document| {
        doc.get_dictionary(root).ok().map(|c| {
            let mut c = c.clone();
            c.remove(b"DSS");
            c
        })
    };
    full.catalog().is_ok_and(|c| c.has(b"DSS"))
        && without_dss(&before) == without_dss(full)
        && before.objects.iter().all(|(id, object)| *id == root || full.objects.get(id) == Some(object))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recusa_resposta_negada_e_endereco_estranho() {
        // SEQUENCE { SEQUENCE { INTEGER 2 } }: pedido rejeitado.
        assert!(token_of(&[0x30, 0x05, 0x30, 0x03, 0x02, 0x01, 0x02]).is_none());
        assert!(http("file:///etc/passwd", None).is_err());
    }
}
