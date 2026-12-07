// SPDX-License-Identifier: GPL-3.0-or-later
//! Teste de integração com o PDFium real (baixado por scripts/obter-pdfium).

use std::path::PathBuf;

use pdf_core::PdfEngine;

/// O PDFium só pode ser ligado uma vez por processo: os testes dividem o motor.
fn motor() -> &'static PdfEngine {
    static MOTOR: std::sync::OnceLock<PdfEngine> = std::sync::OnceLock::new();
    MOTOR.get_or_init(|| {
        let pasta = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/pdfium");
        PdfEngine::start(vec![pasta], Vec::new()).expect("PDFium não encontrado: rode scripts/obter-pdfium")
    })
}

#[test]
fn abre_renderiza_extrai_e_pesquisa() {
    let raiz = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let motor = motor();

    let doc = motor
        .open(raiz.join("tests/dados/duas-paginas.pdf"), None)
        .unwrap();
    assert_eq!(doc.pages.len(), 2);

    let png = motor.render_png(doc.id, 0, 400).unwrap();
    assert!(png.starts_with(b"\x89PNG"));

    let texto: String = motor
        .page_text(doc.id, 1)
        .unwrap()
        .into_iter()
        .map(|t| t.text)
        .collect();
    assert!(texto.contains("Pagina 2"), "texto extraído: {texto}");

    // A busca ignora acentos e maiúsculas.
    let achados = motor.search(doc.id, "CONFIGURAÇÃO".into()).unwrap();
    assert_eq!(achados.hits.len(), 2);

    // Impressão: duas páginas numa folha, e a folha não sai em branco.
    let paginas = motor.print_pages(doc.id, String::new()).unwrap();
    let folha = motor.render_sheet(doc.id, paginas.clone(), 2, (600, 850), true).unwrap();
    assert!(folha.pixels().any(|p| p.0[0] < 128));

    let pdf = motor.print_pdf(doc.id, paginas, 2, true).unwrap();
    let temporario = std::env::temp_dir().join("meu-leitor-teste-folhas.pdf");
    std::fs::write(&temporario, pdf).unwrap();
    let folhas = motor.open(temporario.clone(), None).unwrap();
    assert_eq!(folhas.pages.len(), 1);
    let imagem = motor.render_sheet(folhas.id, vec![0], 1, (600, 850), true).unwrap();
    assert!(imagem.pixels().any(|p| p.0[0] < 128));
    motor.close(folhas.id).unwrap();
    let _ = std::fs::remove_file(temporario);

    motor.close(doc.id).unwrap();
}

#[test]
fn aplica_xfdf_ao_pdf_de_referencia() {
    let raiz = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let motor = motor();
    let doc = motor.open_data(raiz.join("tests/dados/preenchido.xfdf"), None).unwrap();
    assert_eq!(doc.ignored_data, Some(1));
    assert_eq!(motor.annotations(doc.id).unwrap().len(), 2);

    // Página de 300 pt em 300 px: confere se cada item foi desenhado.
    let folha = motor.render_sheet(doc.id, vec![0], 1, (300, 300), true).unwrap();
    let escuro = |x0: u32, y0: u32, x1: u32, y1: u32| {
        (x0..x1).any(|x| (y0..y1).any(|y| folha.get_pixel(x, y).0[0] < 128))
    };
    assert!(escuro(22, 62, 278, 98), "texto do campo não apareceu");
    assert!(escuro(30, 170, 50, 190), "caixa de seleção não marcada");
    assert!(escuro(230, 240, 250, 260), "retângulo não apareceu");
    motor.close(doc.id).unwrap();
}

#[test]
fn edita_salva_protege_e_junta() {
    use pdf_core::PdfError;
    use pdf_core::edit::{AnnotationKind, NewAnnotation, Operation, PageSource, Protection};

    let raiz = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let motor = motor();
    let original = raiz.join("tests/dados/duas-paginas.pdf");
    let pasta = std::env::temp_dir().join(format!("meu-leitor-edicao-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    let doc = motor.open(original.clone(), None).unwrap();
    let texto = |id, p| motor.page_text(id, p).unwrap().into_iter().map(|t| t.text).collect::<String>();

    // Reordena, duplica, insere em branco e traz uma página de outro arquivo.
    let paginas = vec![
        PageSource::Doc { page: 1, rotate: 90 },
        PageSource::Doc { page: 0, rotate: 0 },
        PageSource::Doc { page: 0, rotate: 0 },
        PageSource::Blank { width: 200.0, height: 300.0 },
        PageSource::File { file: 0, page: 1, rotate: 0 },
    ];
    let d = motor.edit(doc.id, Operation::Arrange { pages: paginas, files: vec![original.clone()] }).unwrap();
    assert_eq!(d.pages.len(), 5);
    assert_eq!(d.pages[0].rotation, 90);
    assert!(d.modified && d.can_undo);
    assert!(texto(d.id, 0).contains("Pagina 2") && texto(d.id, 4).contains("Pagina 2"));

    assert_eq!(motor.history(d.id, false).unwrap().pages.len(), 2);
    assert_eq!(motor.history(d.id, true).unwrap().pages.len(), 5);
    motor.history(d.id, false).unwrap();

    // Corte: a página encolhe e o texto continua alinhado à nova origem.
    let antes = motor.page_text(doc.id, 0).unwrap()[0].rect;
    let d = motor
        .edit(doc.id, Operation::Crop { pages: vec![0], top: 20.0, right: 0.0, bottom: 0.0, left: 30.0 })
        .unwrap();
    assert!((d.pages[0].width - 565.0).abs() < 0.5);
    let depois = motor.page_text(doc.id, 0).unwrap()[0].rect;
    assert!((antes[0] - depois[0] - 30.0).abs() < 0.5 && (antes[1] - depois[1] - 20.0).abs() < 0.5);

    // Cada tipo de anotação é desenhado onde foi pedido.
    for (i, kind) in [AnnotationKind::Highlight, AnnotationKind::Square, AnnotationKind::Circle, AnnotationKind::Ink, AnnotationKind::Note]
        .into_iter()
        .enumerate()
    {
        let y = 300.0 + 60.0 * i as f32;
        let annotation = NewAnnotation {
            page: 0,
            kind,
            rects: vec![[100.0, y, 80.0, 30.0]],
            strokes: vec![vec![100.0, y, 180.0, y + 30.0]],
            color: "#000000".into(),
            contents: "Observação".into(),
            author: String::new(),
            date: String::new(),
        };
        let d = motor.edit(doc.id, Operation::Annotate { annotation }).unwrap();
        let (w, h) = (d.pages[0].width as u32, d.pages[0].height as u32);
        let folha = motor.render_sheet(doc.id, vec![0], 1, (w, h), true).unwrap();
        let y = y as u32;
        assert!(
            (95..185).any(|x| (y - 2..y + 32).any(|y| folha.get_pixel(x, y).0 != [255, 255, 255])),
            "{kind:?} não apareceu"
        );
    }
    assert_eq!(motor.annotations(doc.id).unwrap().len(), 5);
    motor.edit(doc.id, Operation::DeleteAnnotation { page: 0, index: 0 }).unwrap();
    assert_eq!(motor.annotations(doc.id).unwrap().len(), 4);
    motor.edit(doc.id, Operation::Compress { dpi: 150, quality: 70 }).unwrap();

    // Salva protegido; o original não é tocado.
    let protegido = pasta.join("protegido.pdf");
    let protecao = Protection {
        open_password: "abrir".into(),
        owner_password: "dono".into(),
        print: false,
        copy: false,
        modify: false,
        annotate: false,
    };
    motor.set_protection(doc.id, Some(protecao)).unwrap();
    assert!(!motor.save(doc.id, Some(protegido.clone())).unwrap().modified);
    assert!(matches!(motor.open(protegido.clone(), None), Err(PdfError::PasswordRequired)));
    let p = motor.open(protegido.clone(), Some("abrir".into())).unwrap();
    assert!(p.protected);
    assert!(matches!(motor.print_pages(p.id, String::new()), Err(PdfError::PrintForbidden)));
    assert!(matches!(
        motor.edit(p.id, Operation::Rotate { pages: vec![0], degrees: 90 }),
        Err(PdfError::ProtectedDocument)
    ));
    assert!(matches!(motor.remove_protection(p.id, "abrir".into()), Err(PdfError::NotOwner)));
    let livre = motor.remove_protection(p.id, "dono".into()).unwrap();
    assert!(!livre.protected && livre.modified);
    motor.save(p.id, None).unwrap();
    assert!(!motor.open(protegido, None).unwrap().protected);

    // Extrair, dividir e juntar.
    let outro = motor.open(original.clone(), None).unwrap();
    motor.extract(outro.id, vec![1], pasta.join("extraida.pdf")).unwrap();
    assert_eq!(motor.split(outro.id, 1, pasta.clone()).unwrap(), 2);
    assert!(matches!(motor.split(outro.id, 1, pasta.clone()), Err(PdfError::AlreadyExists)));
    pdf_core::merge(&[original, pasta.join("extraida.pdf")], &pasta.join("junto.pdf")).unwrap();
    assert_eq!(motor.open(pasta.join("junto.pdf"), None).unwrap().pages.len(), 3);
    std::fs::remove_dir_all(pasta).unwrap();
}
