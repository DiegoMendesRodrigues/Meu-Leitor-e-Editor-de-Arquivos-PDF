// SPDX-License-Identifier: GPL-3.0-or-later
//! Assinatura digital PAdES (níveis B-B, B-T e B-LT) e validação.
//!
//! Certificado A1 (arquivo .pfx/.p12): assinatura feita aqui. No Windows, os
//! certificados do repositório do sistema (inclusive tokens e cartões A3)
//! assinam pelo .NET. Tokens e cartões também assinam por PKCS#11 (ver
//! `token`). Carimbo de tempo e dados de longo prazo estão em `longterm`.
//! A cadeia de confiança é conferida pelo sistema.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use cms::cert::{CertificateChoices, IssuerAndSerialNumber};
use cms::content_info::{CmsVersion, ContentInfo};
use cms::signed_data::{
    CertificateSet, EncapsulatedContentInfo, SignedData, SignerIdentifier, SignerInfo, SignerInfos,
};
use der::asn1::{Any, ObjectIdentifier, OctetString, SetOfVec};
use der::{Decode, Encode, Sequence};
use lopdf::{Dictionary, Document, IncrementalDocument, Object, ObjectId, Stream, StringFormat, dictionary};
use sha2::{Digest, Sha256, Sha384, Sha512};
use spki::AlgorithmIdentifierOwned;
use x509_cert::Certificate;
use x509_cert::attr::Attribute;

use crate::error::PdfError;
use crate::import::TempDir;
use crate::longterm;
use crate::security::{helvetica, win_ansi};
use crate::token;
use crate::types::Rect;

/// Espaço reservado no arquivo para a assinatura (bytes).
const RESERVED: usize = 48 * 1024;
const MARK: i64 = 9_999_999_999;

const DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.1");
const SIGNED_DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.2");
const CONTENT_TYPE: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.3");
const MESSAGE_DIGEST: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.4");
const SIGNING_CERT_V2: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.16.2.47");
const SHA1: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.14.3.2.26");
const SHA256: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.1");
const SHA384: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.2");
const SHA512: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.3");
const RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
const EC: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.2.1");
const RSA_PSS: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.10");

fn failed(e: impl std::fmt::Display) -> PdfError {
    PdfError::Signature(e.to_string())
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Signer {
    /// Certificado A1 em arquivo.
    Pfx { path: PathBuf, password: String },
    /// Certificado do repositório do Windows, pela impressão digital.
    Store { thumbprint: String },
    /// Token ou cartão pela biblioteca PKCS#11; `id` em hexadecimal.
    Token { library: PathBuf, pin: String, id: String },
}

/// Senha e PIN nunca aparecem em registros.
impl std::fmt::Debug for Signer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Signer::Pfx { path, .. } => write!(f, "Pfx({path:?})"),
            Signer::Store { thumbprint } => write!(f, "Store({thumbprint})"),
            Signer::Token { library, .. } => write!(f, "Token({library:?})"),
        }
    }
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignRequest {
    pub signer: Signer,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub location: String,
    /// Data no formato PDF (`D:AAAAMMDDHHmmSS-03'00'`).
    pub date: String,
    /// Data por extenso, usada no quadro visível.
    #[serde(default)]
    pub shown_date: String,
    /// Quadro visível: página e área, no espaço sem rotação, origem no topo.
    #[serde(default)]
    pub place: Option<(u32, Rect)>,
    /// Endereço da autoridade de carimbo de tempo (nível B-T).
    #[serde(default)]
    pub timestamp_url: Option<String>,
    /// Guarda certificados e revogação no arquivo (B-LT); exige o carimbo.
    #[serde(default)]
    pub long_term: bool,
}

// ---- Assinar ---------------------------------------------------------------

#[derive(Sequence)]
struct EssCertIdV2 {
    // O algoritmo padrão (SHA-256) é omitido.
    cert_hash: OctetString,
}

#[derive(Sequence)]
struct SigningCertificateV2 {
    certs: Vec<EssCertIdV2>,
}

fn signing_certificate(cert_der: &[u8]) -> Result<Vec<u8>, PdfError> {
    let hash = OctetString::new(Sha256::digest(cert_der).to_vec()).map_err(failed)?;
    SigningCertificateV2 { certs: vec![EssCertIdV2 { cert_hash: hash }] }.to_der().map_err(failed)
}

fn attribute(oid: ObjectIdentifier, value: &[u8]) -> Result<Attribute, PdfError> {
    let mut values = SetOfVec::new();
    values.insert(Any::from_der(value).map_err(failed)?).map_err(failed)?;
    Ok(Attribute { oid, values })
}

fn algorithm(oid: ObjectIdentifier) -> AlgorithmIdentifierOwned {
    AlgorithmIdentifierOwned { oid, parameters: Some(Any::null()) }
}

#[derive(Sequence)]
struct DigestInfo {
    algorithm: AlgorithmIdentifierOwned,
    digest: OctetString,
}

/// Estrutura que a assinatura RSA PKCS#1 v1.5 cifra.
fn digest_info(oid: ObjectIdentifier, digest: &[u8]) -> Result<Vec<u8>, PdfError> {
    let digest = OctetString::new(digest.to_vec()).map_err(failed)?;
    DigestInfo { algorithm: algorithm(oid), digest }.to_der().map_err(failed)
}

/// CMS destacado, assinado com a chave RSA de um arquivo PKCS#12.
fn sign_pfx(data: &[u8], path: &Path, password: &str) -> Result<(Vec<u8>, String), PdfError> {
    use rsa::pkcs8::DecodePrivateKey;

    let file = std::fs::read(path).map_err(|_| PdfError::FileNotFound)?;
    let store = p12_keystore::KeyStore::from_pkcs12(&file, password, p12_keystore::Pkcs12ImportPolicy::Strict)
        .map_err(|_| PdfError::CertificatePassword)?;
    let (_, chain) = store.private_key_chain().ok_or_else(|| failed("o arquivo não tem chave privada"))?;
    let certs = chain
        .certs()
        .iter()
        .map(|c| Certificate::from_der(c.as_der()).map_err(failed))
        .collect::<Result<Vec<_>, _>>()?;
    let leaf = certs.first().ok_or_else(|| failed("o arquivo não tem certificado"))?;
    let leaf_der = leaf.to_der().map_err(failed)?;
    let key = rsa::RsaPrivateKey::from_pkcs8_der(chain.key().as_der())
        .map_err(|_| failed("só certificados com chave RSA são aceitos"))?;
    let name = common_name(leaf);
    let cms = build_cms(data, certs, &leaf_der, |info| {
        key.sign(rsa::Pkcs1v15Sign::new_unprefixed(), info).map_err(failed)
    })?;
    Ok((cms, name))
}

/// CMS destacado com a chave de um token PKCS#11.
fn sign_token(data: &[u8], library: &Path, pin: &str, id: &str) -> Result<(Vec<u8>, String), PdfError> {
    let id = unhex(id).ok_or_else(|| failed("identificador de certificado inválido"))?;
    let (mut own, mut others) = (None, Vec::new());
    for (found, der) in token::certificates(library)? {
        let Ok(cert) = Certificate::from_der(&der) else { continue };
        if found == id && own.is_none() {
            own = Some((cert, der));
        } else {
            others.push(cert);
        }
    }
    let (leaf, leaf_der) = own.ok_or_else(|| failed("certificado não encontrado no token"))?;
    let name = common_name(&leaf);
    let mut certs = vec![leaf];
    certs.append(&mut others);
    let cms = build_cms(data, certs, &leaf_der, |info| token::sign(library, pin, &id, info))?;
    // Confere antes de gravar: pega chave que não é RSA ou não é a do certificado.
    check_cms(&cms, data, false).1.map_err(failed)?;
    Ok((cms, name))
}

fn unhex(value: &str) -> Option<Vec<u8>> {
    if !value.len().is_multiple_of(2) || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..value.len()).step_by(2).map(|i| u8::from_str_radix(&value[i..i + 2], 16).ok()).collect()
}

/// Monta o CMS; `sign` recebe o DigestInfo e devolve a assinatura RSA.
fn build_cms(
    data: &[u8],
    certs: Vec<Certificate>,
    leaf_der: &[u8],
    sign: impl FnOnce(&[u8]) -> Result<Vec<u8>, PdfError>,
) -> Result<Vec<u8>, PdfError> {
    let leaf = certs.first().ok_or_else(|| failed("sem certificado"))?;
    let digest = OctetString::new(Sha256::digest(data).to_vec()).map_err(failed)?;
    let mut attributes = SetOfVec::new();
    for a in [
        attribute(CONTENT_TYPE, &DATA.to_der().map_err(failed)?)?,
        attribute(MESSAGE_DIGEST, &digest.to_der().map_err(failed)?)?,
        attribute(SIGNING_CERT_V2, &signing_certificate(leaf_der)?)?,
    ] {
        attributes.insert(a).map_err(failed)?;
    }
    let message = attributes.to_der().map_err(failed)?;
    let signature = sign(&digest_info(SHA256, &Sha256::digest(&message))?)?;

    let signer = SignerInfo {
        version: CmsVersion::V1,
        sid: SignerIdentifier::IssuerAndSerialNumber(IssuerAndSerialNumber {
            issuer: leaf.tbs_certificate.issuer.clone(),
            serial_number: leaf.tbs_certificate.serial_number.clone(),
        }),
        digest_alg: algorithm(SHA256),
        signed_attrs: Some(attributes),
        signature_algorithm: algorithm(RSA),
        signature: OctetString::new(signature).map_err(failed)?,
        unsigned_attrs: None,
    };
    let mut digests = SetOfVec::new();
    digests.insert(algorithm(SHA256)).map_err(failed)?;
    let mut set = SetOfVec::new();
    for cert in certs {
        set.insert(CertificateChoices::Certificate(cert)).map_err(failed)?;
    }
    let mut signers = SetOfVec::new();
    signers.insert(signer).map_err(failed)?;
    let signed = SignedData {
        version: CmsVersion::V1,
        digest_algorithms: digests,
        encap_content_info: EncapsulatedContentInfo { econtent_type: DATA, econtent: None },
        certificates: Some(CertificateSet(set)),
        crls: None,
        signer_infos: SignerInfos(signers),
    };
    let info = ContentInfo { content_type: SIGNED_DATA, content: Any::encode_from(&signed).map_err(failed)? };
    info.to_der().map_err(failed)
}

/// Certificado do repositório do usuário, para escolher na tela.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StoreCertificate {
    pub thumbprint: String,
    pub name: String,
    pub issuer: String,
    pub expires: String,
}

/// Roda um script do Windows PowerShell; os valores vão por variáveis de
/// ambiente, nunca dentro do texto do script.
fn powershell(script: &str, variables: &[(&str, &std::ffi::OsStr)]) -> Result<String, PdfError> {
    let mut command = Command::new("powershell.exe");
    command.args(["-NoProfile", "-NonInteractive", "-Command", script]).stdin(Stdio::null());
    // O PowerShell 7 do usuário não deve emprestar módulos ao 5.1.
    command.env_remove("PSModulePath");
    for (name, value) in variables {
        command.env(name, value);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // sem janela
    }
    let output = command.output().map_err(failed)?;
    if !output.status.success() {
        return Err(failed(String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn store_certificates() -> Result<Vec<StoreCertificate>, PdfError> {
    if !cfg!(windows) {
        return Ok(Vec::new());
    }
    let out = powershell(
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-ChildItem Cert:\\CurrentUser\\My | \
         Where-Object { $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date) } | ForEach-Object { \
         $_.Thumbprint + \"`t\" + $_.GetNameInfo('SimpleName',$false) + \"`t\" + \
         $_.GetNameInfo('SimpleName',$true) + \"`t\" + $_.NotAfter.ToString('dd/MM/yyyy') }",
        &[],
    )?;
    Ok(out
        .lines()
        .filter_map(|line| {
            let mut f = line.split('\t').map(str::to_string);
            Some(StoreCertificate { thumbprint: f.next()?, name: f.next()?, issuer: f.next()?, expires: f.next()? })
        })
        .collect())
}

const STORE_SCRIPT: &str = r#"$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Security
[Console]::OutputEncoding=[Text.Encoding]::UTF8
if ($env:MLP_PFX) { $cert = New-Object Security.Cryptography.X509Certificates.X509Certificate2($env:MLP_PFX, $env:MLP_SENHA) }
else { $cert = Get-Item ('Cert:\CurrentUser\My\' + $env:MLP_DIGITAL) }
$sha = [Security.Cryptography.SHA256]::Create()
$hash = $sha.ComputeHash($cert.RawData)
# SigningCertificateV2 com um único SHA-256.
$der = [byte[]](0x30,0x26,0x30,0x24,0x30,0x22,0x04,0x20) + $hash
$content = New-Object Security.Cryptography.Pkcs.ContentInfo(,[IO.File]::ReadAllBytes($env:MLP_DADOS))
$cms = New-Object Security.Cryptography.Pkcs.SignedCms($content, $true)
$signer = New-Object Security.Cryptography.Pkcs.CmsSigner($cert)
$signer.DigestAlgorithm = New-Object Security.Cryptography.Oid('2.16.840.1.101.3.4.2.1')
$signer.IncludeOption = 'WholeChain'
$attr = New-Object Security.Cryptography.AsnEncodedData('1.2.840.113549.1.9.16.2.47', $der)
[void]$signer.SignedAttributes.Add($attr)
$cms.ComputeSignature($signer, $false)
[IO.File]::WriteAllBytes($env:MLP_SAIDA, $cms.Encode())
$cert.GetNameInfo('SimpleName',$false)"#;

/// CMS destacado feito pelo Windows: o token pede o PIN na própria janela.
fn sign_store(data: &[u8], thumbprint: &str) -> Result<(Vec<u8>, String), PdfError> {
    if !cfg!(windows) || thumbprint.is_empty() || !thumbprint.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(failed("certificado do sistema indisponível"));
    }
    let folder = TempDir::new()?;
    let (input, output) = (folder.0.join("dados"), folder.0.join("assinatura"));
    std::fs::write(&input, data).map_err(failed)?;
    let name = powershell(
        STORE_SCRIPT,
        &[("MLP_DIGITAL", thumbprint.as_ref()), ("MLP_DADOS", input.as_ref()), ("MLP_SAIDA", output.as_ref())],
    )?;
    Ok((std::fs::read(output).map_err(failed)?, name))
}

/// Certificados de um token PKCS#11; `thumbprint` leva o identificador.
pub fn token_certificates(library: &Path) -> Result<Vec<StoreCertificate>, PdfError> {
    Ok(token::certificates(library)?
        .into_iter()
        .filter_map(|(id, der)| {
            let cert = Certificate::from_der(&der).ok()?;
            // Certificados de autoridade não servem para assinar documentos.
            use x509_cert::ext::pkix::BasicConstraints;
            if id.is_empty() || matches!(cert.tbs_certificate.get::<BasicConstraints>(), Ok(Some((_, b))) if b.ca) {
                return None;
            }
            let end = cert.tbs_certificate.validity.not_after.to_date_time();
            Some(StoreCertificate {
                thumbprint: id.iter().map(|b| format!("{b:02x}")).collect(),
                name: common_name(&cert),
                issuer: cert.tbs_certificate.issuer.to_string(),
                expires: format!("{:02}/{:02}/{}", end.day(), end.month(), end.year()),
            })
        })
        .collect())
}

fn common_name(cert: &Certificate) -> String {
    let subject = cert.tbs_certificate.subject.to_string();
    subject
        .split(',')
        .find_map(|p| p.trim().strip_prefix("CN="))
        .unwrap_or(&subject)
        .to_string()
}

/// Nome do titular, necessário antes de desenhar o quadro.
fn holder(signer: &Signer) -> Result<String, PdfError> {
    match signer {
        Signer::Pfx { path, password } => Ok(sign_pfx(b"", path, password)?.1),
        Signer::Store { thumbprint } => Ok(store_certificates()?
            .into_iter()
            .find(|c| &c.thumbprint == thumbprint)
            .ok_or_else(|| failed("certificado não encontrado"))?
            .name),
        Signer::Token { library, id, .. } => Ok(token_certificates(library)?
            .into_iter()
            .find(|c| &c.thumbprint == id)
            .ok_or_else(|| failed("certificado não encontrado no token"))?
            .name),
    }
}

fn text(value: &str) -> Object {
    if value.is_ascii() {
        return Object::string_literal(value);
    }
    let mut bytes = vec![0xfe, 0xff];
    bytes.extend(value.encode_utf16().flat_map(u16::to_be_bytes));
    Object::String(bytes, StringFormat::Hexadecimal)
}

/// Acrescenta a assinatura numa revisão nova: os bytes anteriores não mudam,
/// então assinaturas já existentes continuam válidas.
pub fn sign(bytes: &[u8], request: &SignRequest) -> Result<Vec<u8>, PdfError> {
    let previous = Document::load_mem(bytes).map_err(failed)?;
    if previous.is_encrypted() {
        return Err(PdfError::ProtectedDocument);
    }
    let name = holder(&request.signer)?;
    let pages = previous.get_pages();
    let number = request.place.map_or(1, |(p, _)| p + 1);
    let page_id = *pages.get(&number).ok_or(PdfError::PageOutOfRange)?;
    let root = previous.trailer.get(b"Root").and_then(Object::as_reference).map_err(failed)?;
    let count = previous.objects.values().filter(|o| is_signature(o)).count();
    let mut doc = IncrementalDocument::create_from(bytes.to_vec(), previous);
    doc.new_document.version = doc.get_prev_documents().version.clone();

    let signature = doc.new_document.add_object(dictionary! {
        "Type" => "Sig",
        "Filter" => "Adobe.PPKLite",
        "SubFilter" => "ETSI.CAdES.detached",
        "ByteRange" => vec![0.into(), MARK.into(), MARK.into(), MARK.into()],
        "Contents" => Object::String(vec![0; RESERVED], StringFormat::Hexadecimal),
        "M" => Object::string_literal(request.date.as_str()),
        "Name" => text(&name),
        "Reason" => text(&request.reason),
        "Location" => text(&request.location),
    });

    // Quadro invisível quando nenhuma área foi escolhida.
    let box_of = request.place.map(|(_, r)| r);
    let mut widget = dictionary! {
        "Type" => "Annot", "Subtype" => "Widget", "FT" => "Sig",
        "T" => text(&format!("Assinatura {}", count + 1)),
        "V" => signature, "P" => page_id, "F" => 132,
        "Rect" => vec![0.into(), 0.into(), 0.into(), 0.into()],
    };
    if let Some([x, y, w, h]) = box_of {
        let (left, top) = page_corner(doc.get_prev_documents(), page_id);
        let rect = [left + x, top - y - h, left + x + w, top - y];
        widget.set("Rect", rect.map(Object::from).to_vec());
        let appearance = appearance(&mut doc.new_document, w, h, &name, request)?;
        widget.set("AP", dictionary! { "N" => appearance });
    }
    let widget = doc.new_document.add_object(widget);

    append(&mut doc, page_id, b"Annots", widget)?;
    let form = doc.get_prev_documents().get_dictionary(root).map_err(failed)?.get(b"AcroForm").ok().cloned();
    let form_id = match form {
        Some(Object::Reference(id)) => id,
        other => {
            let dict = other.and_then(|o| o.as_dict().ok().cloned()).unwrap_or_default();
            let id = doc.new_document.add_object(dict);
            doc.opt_clone_object_to_new_document(root).map_err(failed)?;
            doc.new_document.get_dictionary_mut(root).map_err(failed)?.set("AcroForm", id);
            id
        }
    };
    append(&mut doc, form_id, b"Fields", widget)?;
    doc.new_document.get_dictionary_mut(form_id).map_err(failed)?.set("SigFlags", 3);

    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(failed)?;
    let url = request.timestamp_url.as_deref().map(str::trim).filter(|u| !u.is_empty());
    if request.long_term && url.is_none() {
        return Err(failed("a validação de longo prazo exige o carimbo de tempo"));
    }
    let (signed, cms) = fill(out, bytes.len(), &request.signer, url)?;
    if request.long_term {
        return longterm::add_validation_data(&signed, &cms);
    }
    Ok(signed)
}

/// Acrescenta uma referência à lista `key` do objeto, na revisão nova.
fn append(doc: &mut IncrementalDocument, id: ObjectId, key: &[u8], value: ObjectId) -> Result<(), PdfError> {
    if doc.new_document.get_dictionary(id).is_err() {
        doc.opt_clone_object_to_new_document(id).map_err(failed)?;
    }
    let prev = doc.get_prev_documents();
    let mut list = doc
        .new_document
        .get_dictionary(id)
        .map_err(failed)?
        .get(key)
        .ok()
        .and_then(|v| match v {
            Object::Reference(r) => prev.get_object(*r).ok(),
            other => Some(other),
        })
        .and_then(|v| v.as_array().ok().cloned())
        .unwrap_or_default();
    list.push(value.into());
    doc.new_document.get_dictionary_mut(id).map_err(failed)?.set(key.to_vec(), list);
    Ok(())
}

/// Canto superior esquerdo da área visível da página.
fn page_corner(doc: &Document, mut id: ObjectId) -> (f32, f32) {
    let mut media = None;
    for _ in 0..64 {
        let Ok(dict) = doc.get_dictionary(id) else { break };
        let read = |key: &[u8]| {
            let (_, v) = doc.dereference(dict.get(key).ok()?).ok()?;
            let n: Vec<f32> = v.as_array().ok()?.iter().filter_map(|o| o.as_float().ok()).collect();
            (n.len() == 4).then(|| (n[0].min(n[2]), n[1].max(n[3])))
        };
        if let Some(crop) = read(b"CropBox") {
            return crop;
        }
        media = media.or_else(|| read(b"MediaBox"));
        let Ok(parent) = dict.get(b"Parent").and_then(Object::as_reference) else { break };
        id = parent;
    }
    media.unwrap_or((0.0, 842.0))
}

fn appearance(doc: &mut Document, w: f32, h: f32, name: &str, request: &SignRequest) -> Result<ObjectId, PdfError> {
    use lopdf::content::{Content, Operation as Op};
    let font = helvetica(doc);
    let mut lines = vec!["Assinado digitalmente por".to_string(), name.to_string(), request.shown_date.clone()];
    if !request.reason.is_empty() {
        lines.push(format!("Motivo: {}", request.reason));
    }
    let widest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1) as f32;
    let size = (h / (lines.len() as f32 * 1.25 + 0.5)).min(w / (widest * 0.55)).clamp(3.0, 14.0);
    let mut ops = vec![
        Op::new("RG", [0.25, 0.35, 0.65].map(Object::from).to_vec()),
        Op::new("re", [0.5, 0.5, w - 1.0, h - 1.0].map(Object::from).to_vec()),
        Op::new("S", vec![]),
        Op::new("BT", vec![]),
        Op::new("Tf", vec!["F".into(), Object::from(size)]),
        Op::new("Tm", [1.0, 0.0, 0.0, 1.0, size * 0.4, h - size * 1.25].map(Object::from).to_vec()),
        Op::new("TL", vec![Object::from(size * 1.25)]),
    ];
    for line in lines {
        ops.push(Op::new("Tj", vec![Object::string_literal(win_ansi(&line))]));
        ops.push(Op::new("T*", vec![]));
    }
    ops.push(Op::new("ET", vec![]));
    let dict = dictionary! {
        "Type" => "XObject", "Subtype" => "Form",
        "BBox" => vec![0.into(), 0.into(), Object::from(w), Object::from(h)],
        "Resources" => dictionary! { "Font" => dictionary! { "F" => font } },
    };
    Ok(doc.add_object(Stream::new(dict, Content { operations: ops }.encode().map_err(failed)?)))
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    haystack.get(from..)?.windows(needle.len()).position(|w| w == needle).map(|p| p + from)
}

/// Grava o intervalo assinado e a assinatura nos espaços reservados.
fn fill(
    mut out: Vec<u8>,
    previous: usize,
    signer: &Signer,
    timestamp: Option<&str>,
) -> Result<(Vec<u8>, Vec<u8>), PdfError> {
    let missing = || failed("espaço da assinatura não encontrado");
    let zeros = [b'0'; 64];
    let start = find(&out, &zeros, previous).ok_or_else(missing)?;
    let open = start.checked_sub(1).filter(|&i| out[i] == b'<').ok_or_else(missing)?;
    let close = open + 1 + RESERVED * 2;
    if out.get(close) != Some(&b'>') {
        return Err(missing());
    }
    let range = find(&out, b"/ByteRange", previous).ok_or_else(missing)?;
    let from = find(&out, b"[", range).ok_or_else(missing)?;
    let to = find(&out, b"]", from).ok_or_else(missing)?;
    let numbers = format!("[0 {open} {} {}", close + 1, out.len() - close - 1);
    if numbers.len() > to - from {
        return Err(missing());
    }
    let padded = format!("{numbers:<width$}", width = to - from);
    out[from..to].copy_from_slice(padded.as_bytes());

    let mut data = out[..open].to_vec();
    data.extend_from_slice(&out[close + 1..]);
    let (mut cms, _) = match signer {
        Signer::Pfx { path, password } => sign_pfx(&data, path, password)?,
        Signer::Store { thumbprint } => sign_store(&data, thumbprint)?,
        Signer::Token { library, pin, id } => sign_token(&data, library, pin, id)?,
    };
    if let Some(url) = timestamp {
        cms = longterm::add_timestamp(&cms, url)?;
    }
    if cms.len() > RESERVED {
        return Err(failed("a cadeia do certificado é grande demais"));
    }
    let hex: String = cms.iter().map(|b| format!("{b:02x}")).collect();
    out[open + 1..open + 1 + hex.len()].copy_from_slice(hex.as_bytes());
    Ok((out, cms))
}

// ---- Validar ---------------------------------------------------------------

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureReport {
    pub name: String,
    pub issuer: String,
    pub date: Option<String>,
    pub reason: Option<String>,
    /// O trecho assinado confere com a assinatura.
    pub intact: bool,
    /// A assinatura cobre o arquivo inteiro (nada foi acrescentado depois).
    pub whole_file: bool,
    /// `None` quando não foi possível conferir a cadeia.
    pub trusted: Option<bool>,
    pub trust_detail: String,
    pub icp_brasil: bool,
    /// O certificado estava vencido ou ainda não valia na data da assinatura.
    pub expired: bool,
    /// Motivo de a integridade não ter sido confirmada.
    pub problem: Option<String>,
    /// Carimbo de tempo que confere com a assinatura.
    pub timestamp: Option<Stamp>,
    /// Há carimbo e o arquivo guarda dados para validar no futuro.
    pub long_term: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stamp {
    pub date: String,
    pub authority: String,
    pub trusted: Option<bool>,
}

fn is_signature(object: &Object) -> bool {
    object.as_dict().is_ok_and(|d| d.has(b"ByteRange") && d.has(b"Contents"))
}

fn read_text(dict: &Dictionary, key: &[u8]) -> Option<String> {
    let bytes = dict.get(key).ok()?.as_str().ok()?;
    let value = if bytes.starts_with(&[0xfe, 0xff]) {
        let units: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        bytes.iter().map(|&b| b as char).collect()
    };
    (!value.is_empty()).then_some(value)
}

fn hash(oid: ObjectIdentifier, data: &[u8]) -> Result<Vec<u8>, String> {
    match oid {
        SHA1 => Ok(sha1::Sha1::digest(data).to_vec()),
        SHA256 => Ok(Sha256::digest(data).to_vec()),
        SHA384 => Ok(Sha384::digest(data).to_vec()),
        SHA512 => Ok(Sha512::digest(data).to_vec()),
        other => Err(format!("algoritmo de resumo não reconhecido ({other})")),
    }
}

fn verify(cert: &Certificate, digest_oid: ObjectIdentifier, message: &[u8], signature: &[u8]) -> Result<(), String> {
    let key = &cert.tbs_certificate.subject_public_key_info;
    let digest = hash(digest_oid, message)?;
    let wrong = |_| "a assinatura não confere com o certificado".to_string();
    match key.algorithm.oid {
        RSA => {
            use rsa::pkcs8::DecodePublicKey;
            let key = rsa::RsaPublicKey::from_public_key_der(&key.to_der().map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            let info = digest_info(digest_oid, &digest).map_err(|e| e.to_string())?;
            key.verify(rsa::Pkcs1v15Sign::new_unprefixed(), &info, signature).map_err(wrong)
        }
        EC => {
            use p256::ecdsa::signature::hazmat::PrehashVerifier;
            let point = key.subject_public_key.raw_bytes();
            let bad = |_| "a assinatura não confere com o certificado".to_string();
            if point.len() == 65 {
                let key = p256::ecdsa::VerifyingKey::from_sec1_bytes(point).map_err(bad)?;
                let sig = p256::ecdsa::Signature::from_der(signature).map_err(bad)?;
                key.verify_prehash(&digest, &sig).map_err(bad)
            } else {
                let key = p384::ecdsa::VerifyingKey::from_sec1_bytes(point).map_err(bad)?;
                let sig = p384::ecdsa::Signature::from_der(signature).map_err(bad)?;
                key.verify_prehash(&digest, &sig).map_err(bad)
            }
        }
        other => Err(format!("tipo de chave não reconhecido ({other})")),
    }
}

pub(crate) fn certificates_of(signed: &SignedData) -> Vec<Certificate> {
    signed
        .certificates
        .iter()
        .flat_map(|set| set.0.iter())
        .filter_map(|c| match c {
            CertificateChoices::Certificate(c) => Some(c.clone()),
            _ => None,
        })
        .collect()
}

/// Carimbo da assinatura, aceito só se for deste signatário e estiver íntegro.
fn stamp_of(contents: &[u8]) -> Option<Stamp> {
    let (_, signed) = longterm::parse(contents).ok()?;
    let signer = signed.signer_infos.0.iter().next()?;
    let token = signer
        .unsigned_attrs
        .as_ref()?
        .iter()
        .find(|a| a.oid == longterm::TIMESTAMP_ATTR)?
        .values
        .iter()
        .next()?
        .to_der()
        .ok()?;
    let (_, stamped) = longterm::parse(&token).ok()?;
    let (date, imprint) = longterm::tst_info(&stamped)?;
    let (certs, result) = check_cms(&token, &[], true);
    let leaf = certs.first()?;
    if result.is_err() || imprint != Sha256::digest(signer.signature.as_bytes()).to_vec() || !longterm::can_stamp(leaf) {
        return None;
    }
    Some(Stamp { date, authority: common_name(leaf), trusted: trust(&certs).0 })
}

/// Confere o CMS e devolve o certificado do signatário e a cadeia incluída.
/// `stamp` indica um token de carimbo, cujo conteúdo vai dentro do próprio CMS.
fn check_cms(contents: &[u8], data: &[u8], stamp: bool) -> (Vec<Certificate>, Result<(), String>) {
    let signed = match longterm::parse(contents) {
        Ok((_, s)) => s,
        Err(e) => return (Vec::new(), Err(format!("assinatura ilegível ({e})"))),
    };
    let mut certs = certificates_of(&signed);
    let Some(signer) = signed.signer_infos.0.iter().next() else {
        return (certs, Err("assinatura sem signatário".into()));
    };
    if let SignerIdentifier::IssuerAndSerialNumber(id) = &signer.sid
        && let Some(i) = certs.iter().position(|c| {
            c.tbs_certificate.serial_number == id.serial_number && c.tbs_certificate.issuer == id.issuer
        }) {
            certs.swap(0, i);
        }
    let result = (|| -> Result<(), String> {
        let cert = certs.first().ok_or("o certificado não acompanha a assinatura")?;
        if signer.signature_algorithm.oid == RSA_PSS {
            return Err("RSA-PSS ainda não é conferido".into());
        }
        // No formato antigo adbe.pkcs7.sha1 o conteúdo é o SHA-1 do arquivo.
        let embedded = signed.encap_content_info.econtent.as_ref().map(|c| c.value().to_vec());
        let content = match embedded {
            Some(c) if stamp && signed.encap_content_info.econtent_type == longterm::TST_INFO => c,
            _ if stamp => return Err("carimbo de tempo inválido".into()),
            Some(c) if c == sha1::Sha1::digest(data).to_vec() => c,
            Some(_) => return Err("o documento foi alterado".into()),
            None => data.to_vec(),
        };
        let message = match &signer.signed_attrs {
            Some(attributes) => {
                let expected = hash(signer.digest_alg.oid, &content)?;
                let found = attributes
                    .iter()
                    .find(|a| a.oid == MESSAGE_DIGEST)
                    .and_then(|a| a.values.iter().next())
                    .ok_or("assinatura sem resumo do documento")?;
                if found.value() != expected.as_slice() {
                    return Err("o documento foi alterado".into());
                }
                attributes.to_der().map_err(|e| e.to_string())?
            }
            None => content,
        };
        verify(cert, signer.digest_alg.oid, &message, signer.signature.as_bytes())
    })();
    (certs, result)
}

/// Confere a cadeia pelo repositório de confiança do sistema.
fn trust(certs: &[Certificate]) -> (Option<bool>, String, bool) {
    let run = || -> Result<(bool, String, bool), PdfError> {
        let folder = TempDir::new()?;
        let mut paths = Vec::new();
        for (i, cert) in certs.iter().take(10).enumerate() {
            let path = folder.0.join(format!("{i}.cer"));
            std::fs::write(&path, cert.to_der().map_err(failed)?).map_err(failed)?;
            paths.push(path);
        }
        if !cfg!(windows) {
            return openssl(&folder, certs);
        }
        let script = r#"$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.Encoding]::UTF8
$files = Get-ChildItem -LiteralPath $env:MLP_PASTA -Filter *.cer | Sort-Object Name
$certs = @($files | ForEach-Object { New-Object Security.Cryptography.X509Certificates.X509Certificate2($_.FullName) })
$chain = New-Object Security.Cryptography.X509Certificates.X509Chain
foreach ($c in $certs) { [void]$chain.ChainPolicy.ExtraStore.Add($c) }
$chain.ChainPolicy.RevocationMode = 'Online'
$chain.ChainPolicy.UrlRetrievalTimeout = [TimeSpan]::FromSeconds(10)
$ok = $chain.Build($certs[0])
"$ok"
(($chain.ChainStatus | ForEach-Object { $_.Status.ToString() }) -join ', ')
(($chain.ChainElements | ForEach-Object { $_.Certificate.Subject }) -join ' | ')"#;
        let out = powershell(script, &[("MLP_PASTA", folder.0.as_ref())])?;
        let mut lines = out.lines();
        let ok = lines.next().is_some_and(|l| l.trim() == "True");
        let status = lines.next().unwrap_or_default().to_string();
        let chain = lines.next().unwrap_or_default();
        Ok((ok, status, ok && chain.contains("O=ICP-Brasil")))
    };
    match run() {
        Ok((ok, detail, icp)) => (Some(ok), detail, icp),
        Err(e) => (None, e.to_string(), false),
    }
}

fn openssl(folder: &TempDir, certs: &[Certificate]) -> Result<(bool, String, bool), PdfError> {
    use der::EncodePem;
    let pem = |c: &Certificate| c.to_pem(der::pem::LineEnding::LF).map_err(failed);
    let (leaf, chain) = (folder.0.join("folha.pem"), folder.0.join("cadeia.pem"));
    std::fs::write(&leaf, pem(&certs[0])?).map_err(failed)?;
    let mut others = String::new();
    for c in &certs[1..] {
        others += &pem(c)?;
    }
    std::fs::write(&chain, others).map_err(failed)?;
    let out = Command::new("openssl")
        .arg("verify")
        .arg("-untrusted")
        .arg(&chain)
        .arg(&leaf)
        .output()
        .map_err(failed)?;
    let ok = out.status.success();
    let icp = ok && certs.iter().any(|c| c.tbs_certificate.issuer.to_string().contains("O=ICP-Brasil"));
    Ok((ok, String::from_utf8_lossy(&out.stderr).trim().to_string(), icp))
}

/// Valida todas as assinaturas do arquivo.
pub fn validate(bytes: &[u8]) -> Result<Vec<SignatureReport>, PdfError> {
    let doc = Document::load_mem(bytes).map_err(failed)?;
    let mut found: Vec<&Dictionary> =
        doc.objects.values().filter(|o| is_signature(o)).filter_map(|o| o.as_dict().ok()).collect();
    let range = |d: &Dictionary| -> Option<[usize; 4]> {
        let values: Vec<usize> = d
            .get(b"ByteRange")
            .ok()?
            .as_array()
            .ok()?
            .iter()
            .filter_map(|v| usize::try_from(v.as_i64().ok()?).ok())
            .collect();
        values.try_into().ok()
    };
    found.sort_by_key(|d| range(d).map_or(0, |r| r[2].saturating_add(r[3])));
    Ok(found
        .into_iter()
        .take(20)
        .map(|dict| {
            let contents = dict.get(b"Contents").and_then(Object::as_str).unwrap_or(b"");
            // O trecho fora da assinatura tem de ser só o próprio /Contents.
            let valid = range(dict).filter(|&[a, b, c, d]| {
                a == 0
                    && b < c
                    && c.checked_add(d).is_some_and(|end| end <= bytes.len())
                    && bytes[b] == b'<'
                    && bytes[c - 1] == b'>'
                    && bytes[b + 1..c - 1].iter().all(u8::is_ascii_hexdigit)
                    && c - b - 2 == contents.len() * 2
            });
            let (certs, mut result) = match valid {
                Some([_, b, c, d]) => {
                    let mut data = bytes[..b].to_vec();
                    data.extend_from_slice(&bytes[c..c + d]);
                    check_cms(contents, &data, false)
                }
                None => (Vec::new(), Err("intervalo assinado inválido".to_string())),
            };
            if certs.is_empty() && result.is_ok() {
                result = Err("assinatura sem certificado".into());
            }
            let leaf = certs.first();
            let (trusted, trust_detail, icp_brasil) =
                if certs.is_empty() { (None, String::new(), false) } else { trust(&certs) };
            let date = read_text(dict, b"M");
            let expired = leaf.zip(date.as_deref()).is_some_and(|(c, date)| {
                let digits = |s: &str| s.chars().filter(char::is_ascii_digit).take(8).collect::<String>();
                let day = digits(date);
                let validity = &c.tbs_certificate.validity;
                let of = |t: x509_cert::time::Time| {
                    let d = t.to_date_time();
                    format!("{:04}{:02}{:02}", d.year(), d.month(), d.day())
                };
                day.len() == 8 && (day < of(validity.not_before) || day > of(validity.not_after))
            });
            let timestamp = if result.is_ok() { stamp_of(contents) } else { None };
            let whole_file = valid.is_some_and(|[_, _, c, d]| {
                c + d == bytes.len() || longterm::only_validation_data(&bytes[..c + d], &doc)
            });
            SignatureReport {
                long_term: timestamp.is_some() && doc.catalog().is_ok_and(|c| c.has(b"DSS")),
                timestamp,
                name: leaf.map(common_name).or_else(|| read_text(dict, b"Name")).unwrap_or_default(),
                issuer: leaf.map(|c| c.tbs_certificate.issuer.to_string()).unwrap_or_default(),
                date,
                reason: read_text(dict, b"Reason"),
                intact: result.is_ok(),
                whole_file,
                trusted,
                trust_detail,
                icp_brasil,
                expired,
                problem: result.err(),
            }
        })
        .collect())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn lista_os_certificados_do_usuario() {
        store_certificates().unwrap();
    }

    /// O mesmo script usado com o repositório do Windows, com o certificado de
    /// teste em arquivo para não instalar nada no sistema.
    #[test]
    fn assina_pelo_windows() {
        let folder = TempDir::new().unwrap();
        let (input, output) = (folder.0.join("dados"), folder.0.join("assinatura"));
        let data = b"conteudo a assinar".to_vec();
        std::fs::write(&input, &data).unwrap();
        let pfx = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/dados/teste.pfx");
        let name = powershell(
            STORE_SCRIPT,
            &[
                ("MLP_PFX", pfx.as_ref()),
                ("MLP_SENHA", "teste".as_ref()),
                ("MLP_DADOS", input.as_ref()),
                ("MLP_SAIDA", output.as_ref()),
            ],
        )
        .unwrap();
        assert_eq!(name, "Certificado de Teste");
        let (_, result) = check_cms(&std::fs::read(output).unwrap(), &data, false);
        result.unwrap();
    }
}
