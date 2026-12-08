// SPDX-License-Identifier: GPL-3.0-or-later
//! Carimbo de tempo e longo prazo com uma autoridade local feita pelo OpenSSL.
//! Precisa do `openssl` no PATH: `cargo test -p pdf-core --test carimbo -- --ignored`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;

use lopdf::{Document, Object, Stream, dictionary};
use pdf_core::sign::{self, SignRequest, Signer};

fn openssl(folder: &Path, args: &str) {
    let out = Command::new("openssl").current_dir(folder).args(args.split_whitespace()).output().expect("openssl");
    assert!(out.status.success(), "openssl {args}: {}", String::from_utf8_lossy(&out.stderr));
}

/// Autoridade certificadora, carimbadora e lista de revogação em `folder`.
fn authority(folder: &Path, crl_url: &str) {
    let write = |name: &str, text: String| std::fs::write(folder.join(name), text).unwrap();
    write(
        "ca.cnf",
        "[req]\ndistinguished_name=dn\n[dn]\n[v3]\nbasicConstraints=critical,CA:TRUE\n\
         [ca]\ndefault_ca=a\n[a]\ndatabase=index.txt\ndefault_md=sha256\ndefault_crl_days=30\ncrl_extensions=c\n[c]\nauthorityKeyIdentifier=keyid\n"
            .into(),
    );
    write(
        "tsa.ext",
        format!("extendedKeyUsage=critical,timeStamping\ncrlDistributionPoints=URI:{crl_url}\n"),
    );
    write(
        "tsa.cnf",
        "[tsa]\ndefault_tsa=t\n[t]\nserial=serie\nsigner_cert=tsa.crt\nsigner_key=tsa.key\ncerts=ca.crt\n\
         signer_digest=sha256\ndefault_policy=1.2.3.4\ndigests=sha256\n"
            .into(),
    );
    write("serie", "01\n".into());
    write("index.txt", String::new());
    openssl(folder, "req -x509 -newkey rsa:2048 -nodes -keyout ca.key -out ca.crt -subj /CN=CA -days 30 -config ca.cnf -extensions v3");
    openssl(folder, "req -newkey rsa:2048 -nodes -keyout tsa.key -out tsa.csr -subj /CN=Carimbadora -config ca.cnf");
    openssl(folder, "x509 -req -in tsa.csr -CA ca.crt -CAkey ca.key -CAcreateserial -out tsa.crt -days 30 -extfile tsa.ext");
    openssl(folder, "ca -gencrl -config ca.cnf -cert ca.crt -keyfile ca.key -out ca.pem");
    openssl(folder, "crl -in ca.pem -outform DER -out ca.crl");
}

fn serve(listener: TcpListener, folder: PathBuf) {
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let (mut first, mut length) = (String::new(), 0);
            reader.read_line(&mut first).unwrap();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let answer = if first.starts_with("POST") {
                std::fs::write(folder.join("pedido.tsq"), body).unwrap();
                openssl(&folder, "ts -reply -config tsa.cnf -queryfile pedido.tsq -out resposta.tsr");
                std::fs::read(folder.join("resposta.tsr")).unwrap()
            } else {
                std::fs::read(folder.join("ca.crl")).unwrap()
            };
            let mut stream = reader.into_inner();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", answer.len()).unwrap();
            stream.write_all(&answer).unwrap();
        }
    });
}

fn pdf() -> Vec<u8> {
    let mut doc = Document::with_version("1.7");
    let pages = doc.new_object_id();
    let content = doc.add_object(Stream::new(dictionary! {}, Vec::new()));
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Contents" => content,
        "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()],
    });
    let kids = vec![Object::from(page)];
    doc.objects.insert(pages, dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => 1 }.into());
    let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", root);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

#[test]
#[ignore]
fn assina_com_carimbo_e_longo_prazo() {
    let folder = std::env::temp_dir().join(format!("mlp-carimbo-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    authority(&folder, &format!("{url}/ca.crl"));
    serve(listener, folder.clone());

    let request = SignRequest {
        signer: Signer::Pfx {
            path: Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/dados/teste.pfx"),
            password: "teste".into(),
        },
        reason: String::new(),
        location: String::new(),
        date: "D:20261208120000-03'00'".into(),
        shown_date: String::new(),
        place: None,
        timestamp_url: Some(url),
        long_term: true,
    };
    let signed = sign::sign(&pdf(), &request).unwrap();
    let report = sign::validate(&signed).unwrap().remove(0);
    assert!(report.intact, "{:?}", report.problem);
    assert!(report.whole_file, "os dados de validação não contam como alteração");
    assert!(report.long_term);
    assert_eq!(report.timestamp.unwrap().authority, "Carimbadora");

    // Uma segunda assinatura é um acréscimo e continua sendo avisada.
    let second = sign::sign(&signed, &SignRequest { timestamp_url: None, long_term: false, ..request.clone() }).unwrap();
    assert!(!sign::validate(&second).unwrap()[0].whole_file);
    std::fs::remove_dir_all(folder).ok();
}
