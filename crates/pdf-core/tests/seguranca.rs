// SPDX-License-Identifier: GPL-3.0-or-later
//! Tarja, higienização, assinatura digital e comparação com o PDFium real.
//! `dados/teste.pfx` é um certificado autoassinado só para testes (senha "teste").

use std::path::PathBuf;

use lopdf::dictionary;
use pdf_core::PdfEngine;
use pdf_core::edit::Operation;
use pdf_core::import::TempDir;
use pdf_core::sign::{SignRequest, Signer};

fn raiz(caminho: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(caminho)
}

fn motor() -> &'static PdfEngine {
    static MOTOR: std::sync::OnceLock<PdfEngine> = std::sync::OnceLock::new();
    MOTOR.get_or_init(|| {
        let pasta = raiz("../../apps/desktop/src-tauri/pdfium");
        let fontes = raiz("../../apps/desktop/src-tauri/fontes");
        PdfEngine::start(vec![pasta], vec![fontes]).expect("PDFium não encontrado: rode scripts/obter-pdfium")
    })
}

fn documento(pasta: &TempDir, nome: &str, texto: &str) -> PathBuf {
    let origem = pasta.0.join(format!("{nome}.txt"));
    std::fs::write(&origem, texto).unwrap();
    let pdf = pasta.0.join(format!("{nome}.pdf"));
    motor().create_pdf(vec![origem], None, pdf.clone()).unwrap();
    pdf
}

/// Todo o conteúdo do arquivo, com os fluxos descompactados.
fn tudo(caminho: &PathBuf) -> String {
    let mut doc = lopdf::Document::load(caminho).unwrap();
    doc.decompress();
    let mut saida = String::from_utf8_lossy(&std::fs::read(caminho).unwrap()).into_owned();
    for objeto in doc.objects.values() {
        saida += &format!("{objeto:?}");
        if let Ok(fluxo) = objeto.as_stream() {
            saida += &String::from_utf8_lossy(&fluxo.content);
        }
    }
    saida
}

#[test]
fn tarja_remove_o_conteudo() {
    let pasta = TempDir::new().unwrap();
    let motor = motor();
    let pdf = documento(&pasta, "tarja", "Cliente: Fulano\nSenha: XPTO998877\nFim do documento\n");
    let doc = motor.open(pdf, None).unwrap();
    let achado = motor.search(doc.id, "XPTO998877".into()).unwrap();
    let areas: Vec<(u32, [f32; 4])> = achado.hits[0].rects.iter().map(|r| (0, *r)).collect();
    motor.edit(doc.id, Operation::Redact { areas: Vec::clone(&areas), black: false }).unwrap();
    // Em fundo branco, a área apagada fica branca, sem caixa preta.
    let [x, y, w, h] = areas[0].1;
    let png = motor.render_png(doc.id, 0, 595).unwrap();
    let pagina = image::load_from_memory(&png).unwrap().into_rgb8();
    let cor = pagina.get_pixel((x + w / 2.0) as u32, (y + h / 2.0) as u32).0;
    assert!(cor.iter().all(|&c| c > 240), "{cor:?}");

    assert!(motor.search(doc.id, "XPTO998877".into()).unwrap().hits.is_empty());
    assert_eq!(motor.search(doc.id, "documento".into()).unwrap().hits.len(), 1);
    let saida = pasta.0.join("tarjado.pdf");
    motor.save(doc.id, Some(saida.clone())).unwrap();
    assert!(!tudo(&saida).contains("XPTO998877"));
    motor.close(doc.id).unwrap();
}

#[test]
fn higieniza_e_verifica() {
    let pasta = TempDir::new().unwrap();
    let motor = motor();
    let pdf = documento(&pasta, "meta", "Texto qualquer\n");
    let mut fonte = lopdf::Document::load(&pdf).unwrap();
    let info = fonte.add_object(dictionary! { "Author" => lopdf::Object::string_literal("AUTORSECRETO") });
    fonte.trailer.set("Info", info);
    let acao = fonte.add_object(dictionary! {
        "S" => "JavaScript", "JS" => lopdf::Object::string_literal("app.alert(1)"),
    });
    fonte.catalog_mut().unwrap().set("OpenAction", acao);
    fonte.save(&pdf).unwrap();

    let doc = motor.open(pdf, None).unwrap();
    let codigos: Vec<String> = motor.security_check(doc.id).unwrap().iter().map(|a| a.code.to_string()).collect();
    assert!(codigos.iter().any(|c| c == "javascript") && codigos.iter().any(|c| c == "metadados"), "{codigos:?}");
    motor.edit(doc.id, Operation::Sanitize { comments: false }).unwrap();
    assert!(motor.security_check(doc.id).unwrap().is_empty());
    let saida = pasta.0.join("limpo.pdf");
    motor.save(doc.id, Some(saida.clone())).unwrap();
    let conteudo = tudo(&saida);
    assert!(!conteudo.contains("AUTORSECRETO") && !conteudo.contains("app.alert"));
    motor.close(doc.id).unwrap();
}

fn pedido(senha: &str) -> SignRequest {
    SignRequest {
        signer: Signer::Pfx { path: raiz("tests/dados/teste.pfx"), password: senha.into() },
        reason: "Aprovação".into(),
        location: "São Paulo".into(),
        date: "D:20261208120000-03'00'".into(),
        shown_date: "08/12/2026 12:00".into(),
        place: Some((0, [300.0, 700.0, 220.0, 60.0])),
        timestamp_url: None,
        long_term: false,
    }
}

#[test]
fn assina_valida_e_detecta_alteracao() {
    let pasta = TempDir::new().unwrap();
    let motor = motor();
    let doc = motor.open(documento(&pasta, "contrato", "Contrato de teste\n"), None).unwrap();
    let uma = pasta.0.join("assinado.pdf");
    assert_eq!(motor.sign(doc.id, pedido("errada"), uma.clone()).unwrap_err().code(), "certificado_senha");
    motor.sign(doc.id, pedido("teste"), uma.clone()).unwrap();
    motor.close(doc.id).unwrap();

    let assinado = motor.open(uma.clone(), None).unwrap();
    assert!(assinado.signed);
    let lista = motor.signatures(assinado.id).unwrap();
    assert_eq!(lista.len(), 1);
    assert!(lista[0].intact && lista[0].whole_file, "{:?}", lista[0]);
    assert_eq!(lista[0].name, "Certificado de Teste");
    // Autoassinado: o sistema não pode confiar.
    if cfg!(windows) {
        assert_eq!(lista[0].trusted, Some(false), "{}", lista[0].trust_detail);
    }

    // Segunda assinatura: a primeira continua íntegra, sem cobrir o arquivo todo.
    let duas = pasta.0.join("duas.pdf");
    motor.sign(assinado.id, pedido("teste"), duas.clone()).unwrap();
    motor.close(assinado.id).unwrap();
    let doc = motor.open(duas, None).unwrap();
    let lista = motor.signatures(doc.id).unwrap();
    assert_eq!(lista.len(), 2);
    assert!(lista[0].intact && !lista[0].whole_file, "{:?}", lista[0]);
    assert!(lista[1].intact && lista[1].whole_file, "{:?}", lista[1]);
    motor.close(doc.id).unwrap();

    // Um byte trocado antes da assinatura a invalida.
    let mut bytes = std::fs::read(&uma).unwrap();
    bytes[7] = if bytes[7] == b'4' { b'5' } else { b'4' };
    let alterado = pdf_core::sign::validate(&bytes).unwrap();
    assert!(!alterado[0].intact);
}

#[test]
fn compara_texto() {
    let pasta = TempDir::new().unwrap();
    let motor = motor();
    let a = motor.open(documento(&pasta, "a", "O prazo é de 30 dias.\nValor fixo.\n"), None).unwrap();
    let b = motor.open(documento(&pasta, "b", "O prazo é de 45 dias.\nValor fixo.\nNova cláusula.\n"), None).unwrap();
    let resultado = motor.compare(a.id, b.id).unwrap();
    let tudo = format!("{:?}", resultado.differences);
    assert!(tudo.contains("45") && tudo.contains("Nova cláusula."), "{tudo}");
    assert!(motor.compare(a.id, a.id).unwrap().differences.is_empty());
    let relatorio = pasta.0.join("relatorio.pdf");
    motor.comparison_report(a.id, b.id, &relatorio).unwrap();
    assert!(lopdf::Document::load(&relatorio).unwrap().get_pages().len() >= 2);
    motor.close(a.id).unwrap();
    motor.close(b.id).unwrap();
}
