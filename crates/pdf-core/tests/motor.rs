// SPDX-License-Identifier: GPL-3.0-or-later
//! Teste de integração com o PDFium real (baixado por scripts/obter-pdfium).

use std::path::PathBuf;

use pdf_core::PdfEngine;

/// O PDFium só pode ser ligado uma vez por processo: os testes dividem o motor.
fn motor() -> &'static PdfEngine {
    static MOTOR: std::sync::OnceLock<PdfEngine> = std::sync::OnceLock::new();
    MOTOR.get_or_init(|| {
        let pasta = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/pdfium");
        let fontes = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/fontes");
        PdfEngine::start(vec![pasta], vec![fontes]).expect("PDFium não encontrado: rode scripts/obter-pdfium")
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

#[test]
fn edita_conteudo_formularios_e_assinaturas() {
    use pdf_core::edit::Operation;
    use serde_json::{Value, json};

    let raiz = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let motor = motor();
    let doc = motor.open(raiz.join("tests/dados/duas-paginas.pdf"), None).unwrap();
    let id = doc.id;
    let aplicar = |op: Value| {
        let op: Operation = serde_json::from_value(op).unwrap();
        motor.edit(id, op).unwrap()
    };
    let conteudo = |c: Value| aplicar(json!({"type": "content", "content": c}));
    let estilo = json!({"font": "Arial", "size": 14, "color": "#112233"});
    let texto = |p: u32| motor.page_text(id, p).unwrap().iter().map(|s| s.text.clone()).collect::<Vec<_>>().join(" ");
    let objetos = |p: u32| motor.page_objects(id, p).unwrap();

    let trecho = |texto: &str| json!({"text": texto, "color": "#112233"});
    let editar = |index: u32, runs: Value| conteudo(json!({"type": "editText", "page": 0, "index": index, "runs": runs}));
    let achar = |t: &str| objetos(0).into_iter().find(|o| o.text == t).unwrap_or_else(|| panic!("sem {t}: {:?}", objetos(0)));

    conteudo(json!({"type": "addText", "page": 0, "rect": [50, 300, 200, 20], "runs": [trecho("Ação nova")],
        "font": "Arial", "size": 14}));
    let novo = achar("Ação nova");
    assert!((novo.rect[0] - 50.0).abs() < 3.0 && (novo.rect[1] - 300.0).abs() < 8.0, "{:?}", novo.rect);

    // Mesmos caracteres e estilo: mantém o objeto.
    editar(novo.index, json!([trecho("nova Ação")]));
    // Duas linhas, com uma palavra colorida, em negrito e sublinhada.
    editar(achar("nova Ação").index, json!([
        trecho("Zebra "),
        {"text": "azul", "color": "#0000ff", "bold": true, "italic": true, "underline": true},
        trecho("\nSegunda linha"),
    ]));
    let (zebra, azul, segunda) = (achar("Zebra"), achar("azul"), achar("Segunda linha"));
    assert!(azul.bold && azul.italic && azul.underline && !zebra.underline);
    assert_eq!(azul.color, "#0000ff");
    assert!(azul.rect[0] > zebra.rect[0] + zebra.rect[2] && segunda.rect[1] > zebra.rect[1] + 8.0);

    // Mover leva o sublinhado junto; girar troca largura por altura.
    conteudo(json!({"type": "transform", "page": 0, "index": azul.index, "dx": 100, "dy": 50}));
    let movido = achar("azul");
    assert!((movido.rect[0] - azul.rect[0] - 100.0).abs() < 1.0 && (movido.rect[1] - azul.rect[1] - 50.0).abs() < 1.0);
    assert!(movido.underline);
    conteudo(json!({"type": "transform", "page": 0, "index": segunda.index, "rotate": 90}));
    let girada = achar("Segunda linha");
    assert!(girada.rect[3] > girada.rect[2], "{:?}", girada.rect);

    for t in ["Zebra", "azul", "Segunda linha"] {
        editar(achar(t).index, json!([]));
    }
    assert!(!texto(0).contains("Zebra"));

    let imagem = std::env::temp_dir().join(format!("meu-leitor-img-{}.png", std::process::id()));
    image::RgbImage::from_pixel(40, 20, image::Rgb([200, 0, 0])).save(&imagem).unwrap();
    conteudo(json!({"type": "addImage", "page": 0, "rect": [100, 100, 80, 40], "path": imagem}));
    let figura = objetos(0).into_iter().find(|o| o.kind == "image").expect("imagem");
    conteudo(json!({"type": "editImage", "page": 0, "index": figura.index, "rect": [10, 20, 120, 60]}));
    let movida = objetos(0).into_iter().find(|o| o.kind == "image").unwrap();
    assert!(movida.rect.iter().zip([10.0, 20.0, 120.0, 60.0]).all(|(a, b)| (a - b).abs() < 1.0), "{:?}", movida.rect);
    conteudo(json!({"type": "editImage", "page": 0, "index": movida.index, "delete": true}));
    assert!(objetos(0).iter().all(|o| o.kind != "image"));

    conteudo(json!({"type": "stamps", "pages": [0, 1], "stamps": [{"position": "bc", "text": "Folha {n} de {total}"}],
        "style": estilo, "margin": 20, "firstNumber": 1, "date": "07/12/2026"}));
    assert!(texto(1).contains("Folha 2 de 2"), "{}", texto(1));
    conteudo(json!({"type": "watermark", "pages": [0], "text": "RASCUNHO", "style": estilo, "opacity": 0.3, "angle": 45}));
    conteudo(json!({"type": "watermark", "pages": [1], "text": "CANTO", "style": estilo, "opacity": 0.5, "angle": 0, "position": "br"}));
    let canto = objetos(1).into_iter().find(|o| o.text == "CANTO").unwrap();
    assert!(canto.rect[0] > doc.pages[1].width / 2.0 && canto.rect[1] > doc.pages[1].height / 2.0, "{:?}", canto.rect);
    assert!(texto(0).contains("RASCUNHO"));

    conteudo(json!({"type": "sign", "page": 0, "rect": [50, 400, 200, 60], "color": "#000080",
        "signature": {"kind": "draw", "strokes": [[0, 0, 10, 20, 30, 5]]}}));
    conteudo(json!({"type": "sign", "page": 0, "rect": [50, 500, 200, 60], "color": "#000080",
        "signature": {"kind": "typed", "name": "Maria da Silva"}}));
    // Cada assinatura é um bloco que pode ser movido e redimensionado.
    let blocos: Vec<_> = objetos(0).into_iter().filter(|o| o.kind == "block").collect();
    assert_eq!(blocos.len(), 2);
    conteudo(json!({"type": "editImage", "page": 0, "index": blocos[1].index, "rect": [20, 600, 300, 90]}));
    let maior = objetos(0).into_iter().filter(|o| o.kind == "block").nth(1).unwrap();
    assert!((maior.rect[0] - 20.0).abs() < 2.0 && maior.rect[2] > blocos[1].rect[2], "{:?}", maior.rect);
    let png = image::load_from_memory(&motor.render_png(id, 0, 600).unwrap()).unwrap().into_rgb8();
    let escala = png.width() as f32 / doc.pages[0].width;
    let azuis = png.enumerate_pixels()
        .filter(|(_, y, c)| *y as f32 > 600.0 * escala && c.0[2] > 90 && c.0[0] < 90)
        .count();
    assert!(azuis > 30, "assinatura não desenhada");
    conteudo(json!({"type": "sign", "page": 0, "rect": [300, 500, 80, 40], "color": "#000000",
        "signature": {"kind": "image", "path": imagem}}));

    aplicar(json!({"type": "link", "page": 0, "rects": [[10, 10, 50, 20]], "underline": true, "url": "https://example.com/"}));
    assert!(motor.page_links(id, 0).unwrap().iter().any(|l| l.uri.as_deref() == Some("https://example.com/")));

    // Formulário com cálculo, caixa, grupo de opções e lista.
    let campo = |c: Value| aplicar(json!({"type": "createField", "field": c}));
    campo(json!({"page": 1, "rect": [50, 50, 100, 20], "kind": "text", "name": "a", "required": true}));
    campo(json!({"page": 1, "rect": [50, 80, 100, 20], "kind": "text", "name": "b"}));
    campo(json!({"page": 1, "rect": [50, 110, 100, 20], "kind": "text", "name": "total",
        "calculation": {"op": "SUM", "fields": ["a", "b"]}}));
    campo(json!({"page": 1, "rect": [50, 140, 14, 14], "kind": "checkbox", "name": "aceito"}));
    campo(json!({"page": 1, "rect": [50, 170, 14, 14], "kind": "radio", "name": "cor", "value": "azul"}));
    campo(json!({"page": 1, "rect": [80, 170, 14, 14], "kind": "radio", "name": "cor", "value": "verde"}));
    campo(json!({"page": 1, "rect": [50, 200, 100, 20], "kind": "choice", "name": "uf", "options": ["SP", "RJ"]}));
    assert_eq!(motor.fields(id).unwrap().len(), 7);

    aplicar(json!({"type": "fill", "values": [["a", "1.000,50"], ["b", "2"], ["aceito", "Yes"], ["cor", "verde"], ["uf", "RJ"]]}));
    let campos = motor.fields(id).unwrap();
    let valor = |n: &str| campos.iter().find(|c| c.name == n).unwrap().value.clone();
    assert_eq!(valor("total"), "1002,50");
    assert_eq!((valor("aceito"), valor("cor"), valor("uf")), ("Yes".into(), "verde".into(), "RJ".into()));
    assert!(campos.iter().find(|c| c.name == "a").unwrap().required);

    // O valor preenchido aparece desenhado na página.
    let tinta = |png: Vec<u8>| {
        let img = image::load_from_memory(&png).unwrap().into_rgb8();
        let escala = img.width() as f32 / motor.fields(id).map(|_| doc.pages[1].width).unwrap();
        let mut escuros = 0;
        for y in (52.0 * escala) as u32..(68.0 * escala) as u32 {
            for x in (52.0 * escala) as u32..(148.0 * escala) as u32 {
                escuros += u32::from(img.get_pixel(x, y).0[0] < 100);
            }
        }
        escuros
    };
    assert!(tinta(motor.render_png(id, 1, 800).unwrap()) > 20, "campo preenchido sem desenho");

    let xfdf = imagem.with_extension("xfdf");
    motor.export_form(id, xfdf.clone()).unwrap();
    assert!(std::fs::read_to_string(&xfdf).unwrap().contains("<field name=\"uf\"><value>RJ</value>"));

    aplicar(json!({"type": "deleteField", "name": "cor"}));
    assert_eq!(motor.fields(id).unwrap().len(), 5);
    let _ = std::fs::remove_file(imagem);
    let _ = std::fs::remove_file(xfdf);
    motor.close(id).unwrap();
}

#[test]
fn cria_renomeia_e_apaga_marcadores() {
    use pdf_core::OutlineItem;
    use pdf_core::edit::Operation;
    let raiz = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let motor = motor();
    let doc = motor.open(raiz.join("tests/dados/duas-paginas.pdf"), None).unwrap();
    let item = |title: &str, page, children| OutlineItem { title: title.into(), page: Some(page), children };
    let arvore = vec![item("Introdução (parte 1)", 0, vec![item("Detalhe", 1, vec![])]), item("Fim", 1, vec![])];
    let d = motor.edit(doc.id, Operation::Outline { items: arvore }).unwrap();
    assert_eq!(d.outline.len(), 2);
    assert_eq!(d.outline[0].title, "Introdução (parte 1)");
    assert_eq!(d.outline[0].children[0].page, Some(1));
    assert_eq!(d.outline[1].page, Some(1));
    let d = motor.edit(doc.id, Operation::Outline { items: vec![] }).unwrap();
    assert!(d.outline.is_empty());
    motor.close(doc.id).unwrap();
}

#[test]
fn traduz_mantendo_o_lugar_do_texto() {
    let raiz = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let motor = motor();
    let doc = motor.open(raiz.join("tests/dados/duas-paginas.pdf"), None).unwrap();
    let spans = motor.page_text(doc.id, 1).unwrap();
    let alvo = spans.iter().find(|s| s.text.contains("Pagina 2")).expect("trecho").clone();
    let destino = std::env::temp_dir().join(format!("mlp-traducao-{}.pdf", std::process::id()));
    let bloco = pdf_core::content::TranslatedBlock {
        page: 1,
        rect: alvo.rect,
        size: alvo.rect[3] / 1.15,
        text: "Page two, translated".into(),
    };
    let estouro = motor.translate(doc.id, vec![bloco], destino.clone()).unwrap();
    assert!(estouro.is_empty() || estouro == vec![1]);
    let novo = motor.open(destino.clone(), None).unwrap();
    let texto: String = motor.page_text(novo.id, 1).unwrap().into_iter().map(|t| t.text + " ").collect();
    assert!(texto.contains("translated"), "{texto}");
    assert!(!texto.contains("Pagina 2"), "{texto}");
    // A outra página e o original não mudam.
    let original: String = motor.page_text(doc.id, 1).unwrap().into_iter().map(|t| t.text).collect();
    assert!(original.contains("Pagina 2"));
    motor.close(novo.id).unwrap();
    motor.close(doc.id).unwrap();
    let _ = std::fs::remove_file(destino);
}
