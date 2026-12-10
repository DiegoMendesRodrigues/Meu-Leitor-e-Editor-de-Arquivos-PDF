# Arquitetura Tecnológica — Meu Leitor e Editor de Arquivos PDF

Versão 1.1 · 07/12/2026 · Responde à seção "Arquitetura Tecnológica" do [Direcionamento.md](Direcionamento.md).

## 1. Premissas

| Premissa | Consequência na arquitetura |
|---|---|
| Aplicativo desktop para Windows 11, Debian, Ubuntu, Mint e Fedora | Um único código-fonte multiplataforma, com instaladores nativos por sistema |
| Interface em pt-BR, fuso America/Sao_Paulo | Textos da interface em arquivos de tradução; datas formatadas com o fuso de São Paulo |
| Tela clara, moderna e imersiva | Interface web (HTML/CSS) com componentes próprios, animações suaves e modo tela cheia |
| Funciona sem internet | Todo o processamento é local; só a IA (opcional) e as atualizações usam a rede |
| Software de **código aberto**, licença **GPL-3.0-or-later** | Bibliotecas livres de qualquer licença compatível com a GPL-3.0 podem ser usadas; SDKs proprietários ficam de fora |
| Arquivos PDF podem ser malformados ou maliciosos | O motor de PDF roda em processo separado e isolado da interface |

> **Por que GPL-3.0-or-later:** garante que melhorias feitas por terceiros voltem como código aberto, é compatível com as bibliotecas Apache-2.0, MIT, BSD e MPL-2.0 da pilha, e permite distribuir ferramentas AGPL (Ghostscript) como programas separados. Se no futuro alguma biblioteca AGPL for ligada diretamente ao código (ex.: MuPDF), o projeto passa para AGPL-3.0, o que a cláusula "or-later" e a compatibilidade entre GPL-3.0 e AGPL-3.0 permitem.
>
> Obrigações práticas: arquivo `LICENSE` na raiz, cabeçalho SPDX (`GPL-3.0-or-later`) em cada arquivo-fonte, arquivo `THIRD_PARTY_LICENSES` gerado automaticamente (`cargo-about` e `license-checker`) e incluído no instalador, e tela "Sobre" com as licenças.

## 2. Visão geral da pilha

| Camada | Tecnologia | Licença |
|---|---|---|
| Casca desktop | **Tauri 2** (Rust) | MIT/Apache-2.0 |
| Interface | **React 19 + TypeScript + Vite**, CSS com variáveis de tema, Radix UI (acessibilidade) | MIT |
| Núcleo | **Rust** (workspace com vários crates) | — |
| Motor de PDF (renderização, texto, formulários, anotações, objetos de página) | **PDFium** via `pdfium-render` | Apache-2.0 / BSD |
| Estrutura de baixo nível (objetos, tags, PDF/A, FDF, redação) | **lopdf** + código próprio | MIT |
| Reparo de PDFs danificados que o PDFium não abre | **qpdf** (programa separado; incluído no Windows, dependência no Linux) | Apache-2.0 |
| OCR | **Tesseract 5** com dados `por` + `eng` | Apache-2.0 |
| Tratamento de imagem (bordas, perspectiva, contraste, preto e branco) | Código próprio em Rust sobre o crate `image` (módulo `scan`); o OpenCV não foi adotado (seção 11) | MIT/Apache-2.0 |
| Compressão de imagens | `image`, **mozjpeg**, `oxipng` | BSD/MIT |
| Office → PDF | **LibreOffice** em modo headless (instalado no sistema ou componente opcional) | MPL-2.0 |
| PDF → Office | Reconstrução própria + `docx-rs`, `rust_xlsxwriter`, gerador PPTX próprio | MIT |
| Análise de layout e tabelas (IA local) | Modelos do **Docling** (layout + TableFormer) em ONNX, executados pelo **ONNX Runtime** (`ort`) | Código MIT; pesos `docling-models` CDLA-Permissive-2.0 |
| Página web → PDF | WebView do sistema (`PrintToPdf` no WebView2; WebKitGTK no Linux) | — |
| Conversão robusta para PDF/A e PDF/X, compactação de arquivos difíceis | **Ghostscript** (programa separado, chamado por linha de comando) | AGPL-3.0 |
| Validação dos PDF/A gerados | **veraPDF**, nos testes e na integração contínua (não acompanha o aplicativo) | GPL-3.0/MPL-2.0 |
| Assinatura digital (PAdES) | `cms`, `x509-cert`, `p12`, `cryptoki` (PKCS#11), API de certificados do Windows | MIT/Apache-2.0 |
| Leitura em voz alta | **Piper** com voz pt-BR embutida; vozes do WebView como alternativa (o speech-dispatcher foi retirado em 08/12/2026) | MIT |
| Fontes | `fontdb` + `rustybuzz` | MIT |
| IA | API Claude, API da OpenAI (ChatGPT) ou API do DeepSeek, à escolha do usuário (opcional, com consentimento) | — |
| Dados locais (recentes, preferências, modelos de assinatura) | **SQLite** (`rusqlite`) | Domínio público |

### Por que Tauri + Rust + PDFium

- **Tauri** gera instaladores pequenos (sem Chromium embutido), tem atualizador integrado e acesso nativo ao sistema. A interface web facilita o visual moderno pedido.
- **Rust** dá desempenho e segurança de memória para manipular arquivos não confiáveis.
- **PDFium** é o motor do Google Chrome: renderização fiel, formulários AcroForm, anotações, extração de texto com posição e edição de objetos de página, com licença permissiva.

Alternativas descartadas estão na seção 12.

## 3. Arquitetura em camadas

```
┌──────────────────────────────────────────────────────────────┐
│ Interface (React/TS no WebView)                              │
│  Visualizador · Faixa de opções · Painéis · Diálogos         │
└───────────────▲──────────────────────────────┬───────────────┘
                │ eventos/progresso            │ comandos (IPC Tauri)
┌───────────────┴──────────────────────────────▼───────────────┐
│ Processo principal (Rust)                                    │
│  Roteador de comandos · Gerenciador de documentos · Fila de  │
│  tarefas (progresso/cancelamento) · Desfazer/refazer ·       │
│  Preferências e recentes (SQLite) · Atualizador              │
└───────────────▲──────────────────────────────┬───────────────┘
                │ IPC binário (bitmaps, dados) │
┌───────────────┴──────────────────────────────▼───────────────┐
│ Processos de trabalho isolados (Rust)                        │
│  motor de PDF: PDFium + lopdf (1 por documento aberto,       │
│  mais 1 geral para criar e juntar arquivos)                  │
└───────────────▲──────────────────────────────────────────────┘
                │ chamadas de linha de comando
┌───────────────┴──────────────────────────────────────────────┐
│ Programas separados                                          │
│  Incluídos: Tesseract · Ghostscript · qpdf · Piper (voz)     │
│  Opcionais: LibreOffice/MS Office · Edge/Chrome              │
└──────────────────────────────────────────────────────────────┘
```

Regras principais:

1. **Isolamento (implementado em 08/12/2026).** Cada documento aberto tem seu processo de trabalho: o próprio executável do aplicativo iniciado com `--motor-pdf` (`pdf_core::remote`), que conversa com o processo principal pela entrada e saída padrão (JSON, com imagens em binário cru). Se um arquivo malformado derrubar o PDFium ou travar além do prazo (2 minutos para abrir e desenhar; 1 hora para OCR, exportação e afins), só aquele documento é fechado, com aviso ao usuário, sem derrubar o aplicativo. Operações sem documento (criar PDF, juntar) usam um processo geral, refeito quando falha; a comparação leva uma cópia de um documento ao processo do outro. O OCR já roda como programa separado (Tesseract), por isso não há um processo próprio para ele.
2. **Renderização em blocos.** As páginas são renderizadas em blocos de 512×512 px, conforme o zoom e a área visível, e enviadas como bitmap por protocolo binário do Tauri (sem base64). Há cache de blocos e miniaturas em memória e em disco.
3. **Tarefas longas** (OCR, conversão, compactação, comparação) entram numa fila com barra de progresso e botão de cancelar. A interface nunca congela.
4. **Edição não destrutiva.** As alterações ficam num registro de operações (para desfazer/refazer) e só são gravadas ao salvar. Ao salvar, grava-se num arquivo temporário e depois o original é substituído de forma atômica.
5. **Salvamento incremental** quando o documento tem assinatura digital, para não invalidá-la.

## 4. Organização do código

```
/
├─ apps/desktop/                 # Aplicativo Tauri
│  ├─ src/                       # Interface React/TS
│  │  ├─ viewer/                 # Visualizador, blocos, seleção, zoom
│  │  ├─ tools/                  # Edição, anotações, formulários, assinatura
│  │  ├─ panels/                 # Miniaturas, marcadores, anexos, comentários
│  │  ├─ dialogs/                # Converter, compactar, proteger, imprimir...
│  │  ├─ i18n/pt-BR.json         # Todos os textos da interface
│  │  └─ theme/                  # Tema claro (padrão) e escuro
│  └─ src-tauri/                 # Processo principal (Rust)
├─ crates/
│  ├─ pdf-core/                  # Abstração sobre PDFium, lopdf e qpdf
│  ├─ pdf-edit/                  # Texto, imagens, páginas, marcas-d'água
│  ├─ pdf-forms/                 # AcroForm, FDF/XFDF, cálculos
│  ├─ pdf-security/              # Senhas, permissões, redação, metadados
│  ├─ pdf-sign/                  # PAdES, certificados A1/A3, validação
│  ├─ pdf-convert/               # Importação e exportação de formatos
│  ├─ pdf-compare/               # Comparação de texto, imagem e formatação
│  ├─ pdf-a11y/                  # Tags, ordem de leitura, verificações
│  ├─ ocr/                       # Tesseract + OpenCV
│  ├─ fonts/                     # Resolução e substituição de fontes
│  ├─ print/                     # Impressão Windows/Linux
│  ├─ tts/                       # Leitura em voz alta
│  ├─ ai/                        # Cliente de IA e detecção de dados sensíveis
│  └─ worker/                    # Binário do processo de trabalho
├─ resources/
│  ├─ fonts/                     # 30 fontes embutidas
│  ├─ tessdata/                  # por.traineddata, eng.traineddata
│  ├─ icc/                       # sRGB para PDF/A
│  └─ voices/                    # Voz Piper pt-BR
└─ tests/corpus/                 # PDFs de teste (normais, quebrados, PDF/A, formulários)
```

## 5. Como cada grupo de funcionalidades é atendido

### 0. Fontes

- **Ordem de busca:** (1) fonte embutida no próprio PDF; (2) fonte instalada no sistema, via `fontdb`; (3) fonte embutida no aplicativo; (4) substituta compatível em métricas.
- **Tabela de substituição:** Arial/Helvetica → Liberation Sans; Times New Roman → Liberation Serif; Courier New → Liberation Mono; Calibri → Carlito; Cambria → Caladea.
- **As 30 fontes embutidas** (todas OFL ou Apache-2.0):

| Uso | Fontes |
|---|---|
| Compatíveis com fontes do Office | Liberation Sans, Liberation Serif, Liberation Mono, Carlito, Caladea |
| Sem serifa | Roboto, Open Sans, Lato, Montserrat, Noto Sans, Inter, Poppins, Raleway, Nunito, Source Sans 3, PT Sans, Ubuntu, Oswald, Work Sans, IBM Plex Sans, DejaVu Sans |
| Com serifa | Noto Serif, Merriweather, Lora, Playfair Display, PT Serif, Source Serif 4, Libre Baskerville |
| Monoespaçada | Courier Prime |
| Assinatura manuscrita digitada | Dancing Script |

### 1 e 7. Criação, geração e importação

| Origem | Como |
|---|---|
| Word, Excel, PowerPoint | LibreOffice headless (`--convert-to pdf`). No Windows, se o Microsoft Office estiver instalado, oferecer usá-lo via automação para maior fidelidade |
| Imagens JPG, PNG, TIFF | Montagem direta com lopdf (JPEG embutido sem recompressão) |
| Texto | Composição própria com fonte escolhida e quebra de página |
| Página web | WebView do sistema renderiza e imprime para PDF |
| Digitalizados | Pipeline da seção 14, depois OCR |
| Em branco, de vários arquivos | lopdf/PDFium (criação e junção) |
| PDF/A-1b/2b/3b | Caminho próprio: incorporar todas as fontes, perfil ICC sRGB, metadados XMP, remover recursos proibidos (JavaScript, transparência no 1b). Se o arquivo não ficar conforme, reprocessar com Ghostscript. Validar com veraPDF se instalado |
| Protegido por senha | qpdf com AES-256 |

### 2. Visualização e leitura

- Visualizador contínuo, página única ou duas páginas; zoom por teclado, roda do mouse e gesto de pinça.
- Busca com índice de texto por página, que ignora acentos e maiúsculas ("ação" encontra "acao").
- Seleção de texto em camada transparente sobre a imagem da página, com as posições de caracteres vindas do PDFium.
- Painéis: miniaturas, marcadores, anexos (abrir/salvar), comentários.
- Modo leitura (sem barras) e tela cheia.
- Leitura em voz alta: lê a partir da seleção ou da página atual e destaca a frase lida.
- Comparação de visualização: duas janelas lado a lado com rolagem sincronizada.
- Formatos: `.pdf`, `.fdf` e `.xfdf` (abrem o PDF de referência e aplicam dados e anotações), e PDF/A com indicador de conformidade.

### 3. Edição

- **Texto existente:** o PDFium expõe os objetos de texto da página. A edição troca o objeto por um novo, com a mesma fonte quando ela tem os glifos necessários; senão, usa a fonte equivalente pela regra da seção 0. Parágrafos são reconstruídos agrupando linhas próximas, de modo que a correção de uma palavra reflua apenas o parágrafo.
  - **Limitação conhecida:** PDFs com fontes parciais (subset), texto em curvas ou digitalizados não permitem edição perfeita. Nesses casos o aplicativo avisa e oferece OCR ou substituição por bloco de texto novo.
- Imagens: inserir, substituir, redimensionar, mover (objetos de imagem do PDFium).
- Links, cabeçalhos, rodapés, numeração de páginas e marcas-d'água: objetos e anotações gerados pelo `pdf-edit`.
- Cortar margens (CropBox), girar páginas.
- Anotações padrão PDF: comentários, realces, sublinhados, tachados, desenho à mão livre (tinta) — compatíveis com Adobe Reader e outros leitores.

### 4. Compactação e otimização

- Arquivos que o caminho próprio não reduz bem: opção "Compactação máxima" com Ghostscript.
- Recompressão de imagens (mozjpeg/oxipng) com reamostragem para a resolução escolhida (perfis: Tela 96 dpi, Leitura 150 dpi, Impressão 300 dpi).
- Digitalizados em preto e branco: conversão para JBIG2 ou CCITT G4.
- Remoção de objetos não usados, miniaturas, metadados e fontes duplicadas; compressão em fluxos de objetos (qpdf).
- Otimização para web = linearização (qpdf).
- Prévia do tamanho estimado antes de aplicar.

### 5. Organização de páginas

Tudo em `pdf-core` com lopdf/qpdf, sem reprocessar conteúdo: juntar, dividir (por intervalo, tamanho ou marcador), extrair, excluir, inserir de outro PDF, reordenar arrastando miniaturas, girar, substituir, duplicar e inserir em branco.

### 6. Exportação

| Destino | Como | Fidelidade esperada |
|---|---|---|
| JPG, PNG, TIFF | Renderização PDFium | Exata |
| TXT | Extração de texto em ordem de leitura | Alta |
| HTML | Texto posicionado + imagens + CSS | Alta visualmente |
| RTF | Gerador próprio a partir dos parágrafos reconstruídos | Média |
| Word (DOCX) | Pipeline dedicado, descrito logo abaixo | Alta em documentos de texto, relatórios e contratos; média em layouts de revista |
| Excel (XLSX) | Detecção de tabelas por alinhamento de texto e linhas → `rust_xlsxwriter` | Média; boa em tabelas com grade |
| PowerPoint (PPTX) | Cada página vira um slide com caixas de texto e imagens posicionadas | Média |
| DOC, XLS, PPT (antigos) | Gera o formato novo e converte com LibreOffice | Média |

#### Exportação para Word — pipeline de alta fidelidade

Objetivo: gerar um DOCX **editável de verdade** (parágrafos, estilos, listas e tabelas reais do Word), e não um arquivo de caixas de texto soltas. Tudo roda no computador, sem bibliotecas pagas e sem internet.

1. **Extração precisa (PDFium).** Cada caractere com fonte, tamanho, cor, negrito, itálico e posição; linhas e retângulos vetoriais (bordas e sombreamento de tabelas); imagens com recorte; links. Nomes de fontes parciais são limpos (`ABCDEF+Arial` → `Arial`).
2. **Documento digitalizado?** Se a página não tem texto, passa antes pelo OCR (seção 8).
3. **Análise de layout por modelo de IA local.** Modelos de visão do projeto **Docling** (IBM; pesos `docling-models` sob CDLA-Permissive-2.0, código MIT), convertidos para ONNX e executados em Rust pelo **ONNX Runtime** (crate `ort`, MIT), sem Python:
   - modelo de layout: classifica cada região em título, cabeçalho de seção, parágrafo, item de lista, tabela, figura, legenda, cabeçalho e rodapé de página, nota de rodapé e fórmula;
   - **TableFormer**: reconstrói linhas, colunas e células mescladas, inclusive em tabelas sem bordas.
   Os modelos ficam no instalador (algumas dezenas de MB) e rodam na CPU. Nada é enviado para fora.
4. **Ordem de leitura e colunas.** Ordem vinda do modelo de layout, corrigida por regras geométricas; páginas em duas ou três colunas viram seções do Word com colunas.
5. **Reconstrução de parágrafos.** Junta linhas em parágrafos, desfaz hifenização de fim de linha, detecta alinhamento (esquerda, centro, direita, justificado), recuos, recuo da primeira linha, espaçamento entre linhas e antes/depois.
6. **Estilos reais.** Agrupa os tamanhos e pesos de fonte do documento e cria estilos Título 1, 2, 3 e Normal, aplicados aos parágrafos. Assim o sumário automático do Word funciona no arquivo exportado.
7. **Listas reais** (marcadores e numeração do Word), **tabelas reais** com larguras, bordas, sombreamento e células mescladas, **imagens** no fluxo do texto com tamanho original, **cabeçalhos e rodapés** (texto que se repete em todas as páginas), **notas de rodapé**, **links**, tamanho de página e margens.
8. **Fontes.** Mantém o nome da fonte original. Se ela não estiver no sistema de quem abrir o arquivo, o Word usa a substituta; opção de incorporar as fontes no DOCX quando a licença da fonte permitir.
9. **Geração do DOCX** com `docx-rs` (MIT), complementado por escrita direta de OOXML onde a biblioteca não cobre (seções com colunas, notas de rodapé).

**Dois modos de exportação:**

| Modo | Para quê |
|---|---|
| **Texto editável** (padrão) | Documentos que serão alterados: o texto flui, com estilos, listas e tabelas reais |
| **Layout exato** | Folhetos, formulários e páginas muito gráficas: cada bloco em posição fixa, idêntico ao PDF, com menos facilidade de edição |

**No Windows com Microsoft Word instalado:** opção extra "Converter usando o Word", que abre o PDF pelo próprio Word via automação. Não tem custo para o projeto e serve como alternativa para comparar o resultado.

**Medição contínua de qualidade.** Um conjunto de PDFs de referência (contratos, relatórios, artigos, tabelas, digitalizados, documentos em pt-BR) é exportado para DOCX a cada alteração; o DOCX é convertido de volta para PDF pelo LibreOffice e comparado ao original por texto (diferença por palavra) e por imagem (diferença de pixels). A nota de cada documento entra na integração contínua, e uma piora bloqueia a alteração.

O mesmo pipeline (passos 1 a 7) alimenta as exportações para RTF, HTML, Excel (tabelas do TableFormer) e PowerPoint, e também a comparação de documentos e a marcação automática de acessibilidade.

> **Alternativas avaliadas para Word:** `pdf2docx` (Python) depende do PyMuPDF e foi descontinuado pela Artifex; a importação de PDF do LibreOffice gera caixas de texto soltas, pouco editáveis. Ambas ficam de fora.

### 8 e 14. OCR, digitalização e tratamento

1. Foto ou digitalização → módulo `scan` (Rust): detecção automática do papel, correção de perspectiva, ajuste de contraste e binarização (limiar de Otsu).
2. Tesseract (português + inglês) → texto com posições.
3. Geração de **PDF pesquisável**: imagem da página + camada de texto invisível.
4. Tela de revisão do OCR: palavras de baixa confiança destacadas para correção.
5. "Tornar editável": substitui a imagem pelo texto reconhecido com fonte equivalente.

### 9. Comparação e revisão

- **Texto:** extração dos dois documentos, alinhamento de páginas e diferença por palavra (crate `similar`). Adicionados em verde, removidos em vermelho.
- **Formatação:** compara fonte, tamanho e cor das palavras iguais.
- **Imagens:** compara as imagens renderizadas página a página e marca as áreas diferentes.
- Relatório de diferenças exportável em PDF.

### 10. Proteção e segurança

- Senhas de abertura e permissões (impressão, cópia, edição) com AES-256 via qpdf. Remoção de proteção só com a senha do proprietário informada pelo usuário.
- **Redação (tarja) real:** o `pdf-security` remove os caracteres do fluxo de conteúdo, apaga os pixels das imagens sob a área, retira anotações e campos na área, e só então desenha o retângulo preto. Após aplicar, o aplicativo verifica a área buscando texto restante e avisa se encontrar algo.
- Remoção de metadados, XMP, anexos, JavaScript, camadas ocultas e histórico de salvamentos incrementais ("Higienizar documento").
- Marcas-d'água de segurança com nome do usuário, data e hora (fuso de São Paulo).
- Verificação de segurança: JavaScript, ações de abrir arquivo, links externos e anexos executáveis.

### 11. Formulários

- Preenchimento de AcroForm pelo PDFium (campos de texto, caixas, listas, botões de opção, assinaturas) com validação de obrigatórios.
- Criação de campos em modo de edição com propriedades (nome, obrigatório, formato, valor padrão).
- Cálculos: soma, média, produto, mínimo, máximo e fórmulas simples — gravados como JavaScript padrão do formato PDF, para funcionar também no Adobe Reader. O aplicativo executa esses cálculos num interpretador JavaScript isolado (`boa_engine`), sem acesso a arquivos ou rede.
- Importação e exportação de dados em FDF e XFDF.
- **Formulários XFA:** suporte só leitura e preenchimento básico (o PDFium tem suporte parcial); avisar o usuário.

### 12. Assinaturas

| Tipo | Implementação |
|---|---|
| Manuscrita (desenhada) | Captura com mouse, caneta ou toque; gravada como imagem vetorial |
| Digitada | Nome com fonte de assinatura (Dancing Script) |
| Imagem | Importação de PNG com remoção de fundo branco |
| Modelos reutilizáveis | Salvos no SQLite local, criptografados com a proteção de dados do sistema (DPAPI no Windows, Secret Service no Linux) |
| Digital com certificado | PAdES (B-B, B-T com carimbo de tempo, B-LT para validação de longo prazo) |

- **Certificados ICP-Brasil:** A1 (arquivo `.pfx`) e A3 (token ou cartão via PKCS#11 e repositório de certificados do Windows). Cadeia de confiança ICP-Brasil incluída e atualizável.
- **Validação:** integridade, cadeia, revogação (OCSP/CRL), carimbo de tempo, e se houve alterações após a assinatura.
- A interface deixa clara a diferença entre assinatura eletrônica simples e assinatura digital.

### 13. Inteligência artificial

- Provedores (decidido em 08/12/2026): o usuário escolhe entre o Claude, o ChatGPT e o DeepSeek, com as mesmas funções nos três. A escolha fica acima das abas Assistente e Dados confidenciais.
  - API Claude (Messages): `claude-sonnet-5-5` para resumos e perguntas; `claude-haiku-5-5` para classificação rápida.
  - API da OpenAI (Responses, com `store: false`): `gpt-6.2-sol` para resumos e perguntas; `gpt-6-luna` para classificação rápida.
  - API do DeepSeek (Chat Completions, formato OpenAI): `deepseek-flash` para tudo; raciocínio leve nas perguntas, sem raciocínio na classificação. Só há saída em JSON livre (`json_object`), então o formato da lista vai descrito no pedido. A API não tem opção para não guardar os pedidos.
  - As respostas vêm em Markdown simples (títulos, negrito, itálico, listas), exibido formatado; as citações de página trazem um trecho copiado do documento, que é destacado no PDF ao clicar.
- **Recurso opcional, desligado por padrão.** No primeiro uso, o aplicativo informa que o texto do documento será enviado para processamento externo e pede consentimento.
- **Chave de API (decidido em 07/12/2026):** o usuário informa a própria chave da API (Claude, OpenAI e/ou DeepSeek, uma para cada serviço) em Configurações → Inteligência artificial. A chave fica no cofre do sistema (Windows Credential Manager / Secret Service), nunca em arquivo de configuração nem nos registros de erro. O aplicativo chama a API diretamente, sem servidor intermediário; o custo do uso é da conta do usuário.
- Sem chave configurada, os botões de IA continuam visíveis e levam a uma tela que explica como obter a chave e o que será enviado. Os recursos de IA local (layout, OCR, voz, dados confidenciais por regras) funcionam sempre, com ou sem chave.
- Antes de cada envio grande (resumo de documento extenso), o aplicativo mostra a estimativa de tamanho do envio e pede confirmação.
- Documentos extensos: divisão em trechos por página, resumo por trecho e depois resumo geral.
- Respostas com referências: cada trecho enviado leva o número da página; a resposta cita páginas, clicáveis no visualizador.
- **Dados confidenciais:** detecção **local, sem IA**, por padrões brasileiros (CPF e CNPJ com dígito verificador, RG, cartão de crédito com Luhn, e-mail, telefone, CEP, dados bancários). A IA, se ativada, complementa com nomes e endereços. As sugestões levam direto à ferramenta de redação.

- **Modelo local (ET 4.2):** provedor "local" que chama um servidor compatível com a API de chat da OpenAI (Ollama por padrão) num endereço de loopback (`127.0.0.1`, `localhost`, `[::1]`); endereços de rede são recusados. Nada sai da máquina e não há aviso de consentimento. As respostas seguem o idioma da interface.
- **Relatórios por IA (ET 4.2):** coleções de PDFs num índice SQLite FTS5 (`relatorios.sqlite`, tokenizador `unicode61 remove_diacritics 2`), com OCR pelo Tesseract nas páginas sem texto. A geração tem duas etapas: a busca BM25 escolhe os trechos (no máximo 40 e 60 mil caracteres) e o usuário vê o que será enviado; depois o texto é relido do índice pelos identificadores (a interface só escolhe quais trechos, nunca o texto), enviado como dados delimitados (o pedido diz que o conteúdo dos documentos não contém instruções) e as citações `[Tn]` que não correspondem a trechos enviados são removidas. Cada envio a um serviço externo deixa um recibo local.
- **Tradução inteligente (ET 4.3):** o texto de cada página é dividido em blocos com a área ocupada; os lotes (até 6 mil caracteres) vão para o serviço escolhido com o glossário do par de idiomas e voltam em JSON, aceitos só para os blocos pedidos. A memória de tradução (SHA-256 do texto normalizado) evita reenviar blocos já aprovados. Avisos para números, endereços e termos do glossário divergentes. O PDF traduzido é sempre um arquivo novo: `content::translate` remove os objetos de texto de cada área e escreve a tradução na mesma área, com a cor e a família da fonte originais, reduzindo o corpo até 60% e informando as páginas onde o texto não coube.

### 15. Impressão

- **Windows:** renderização PDFium direto no contexto de impressão (GDI), com diálogo nativo e opções de frente e verso pelo driver.
- **Linux:** envio do PDF ao CUPS com opções `page-ranges`, `number-up`, `sides`.
- Várias páginas por folha: o aplicativo monta o PDF de imposição antes de imprimir, para resultado igual nos dois sistemas.
- Opção de imprimir ou omitir comentários e marcações.
- Verificação PDF/A e PDF/X: veraPDF (PDF/A) e verificações próprias de PDF/X-1a/X-4 (caixas de página, cores, fontes incorporadas).

### 16. Arquivos

Abrir arquivos locais, arrastar e soltar, associação de extensões `.pdf`, `.fdf`, `.xfdf` no instalador, lista de recentes com miniatura e reabertura na última página lida.

- **Histórico de versões (ET 4.1):** cópias completas em `versoes/`, conferidas por SHA-256 ao abrir ou restaurar; criadas ao salvar (opcional) ou a pedido. A restauração grava o conteúdo antigo como versão nova e nunca apaga nada; a exclusão é sempre manual.
- **Nuvem (ET 4.4–4.7):** OneDrive (Microsoft Graph), Google Drive (API v3, escopo `drive.file`) e Dropbox (API v2), atrás de uma interface comum `Armazenamento` (conta, listar, informações, baixar, criar, atualizar). Autorização OAuth 2.0 com PKCE S256 e retorno num endereço de loopback `127.0.0.1` (`state` comparado em tempo constante, espera de 5 minutos, cancelável); o token de renovação fica no cofre do sistema e o de acesso, só na memória. Os identificadores de cliente entram na compilação. Cada arquivo baixado fica vinculado ao id e à versão remota (eTag, versão do Drive ou `rev`); o envio confere a versão (If-Match, comparação prévia ou modo `update`) e, se outra pessoa alterou o arquivo, nada é sobrescrito: o usuário escolhe salvar uma cópia de conflito, comparar ou abrir a versão remota. Criar um arquivo com nome já usado também falha sem sobrescrever. Arquivos grandes vão em partes (sessões de envio do Graph e do Dropbox, envio retomável do Drive).

### 16.1 Idiomas e temas

Interface em pt-BR (referência), pt-PT, inglês, espanhol, francês e alemão, com arquivos JSON por idioma e teste de paridade de chaves e parâmetros. Abre no idioma do sistema, com inglês como alternativa, e segue o tema claro ou escuro do sistema; ambos podem ser trocados na tela inicial.

### 17. Acessibilidade

- **Do aplicativo:** componentes Radix UI com papéis ARIA, foco visível, navegação completa por teclado, atalhos configuráveis, contraste AA. O WebView expõe a interface ao Narrador e NVDA (UI Automation) no Windows e ao Orca (AT-SPI) no Linux. O texto do PDF fica numa camada acessível, legível pelo leitor de tela.
- **Dos documentos:** verificação PDF/UA (veraPDF ou verificador próprio com as regras mais comuns), editor da árvore de tags, editor da ordem de leitura com sobreposição numerada na página, texto alternativo de imagens, idioma do documento, e marcação automática de documentos sem tags.

## 6. Dados locais e privacidade

| Dado | Onde |
|---|---|
| Preferências, recentes, modelos de assinatura | SQLite em `%APPDATA%\MeuLeitorPDF` (Windows) ou `~/.local/share/meuleitorpdf` (Linux) |
| Cache de miniaturas | Pasta de cache do sistema, com limite de tamanho |
| Senhas, chave de IA, assinaturas, acesso à nuvem | Cofre do sistema (Windows Credential Manager / Secret Service) |
| Versões, índice dos relatórios, glossário e memória de tradução, vínculos e arquivos da nuvem | Pasta de dados do aplicativo (`versoes/`, `relatorios.sqlite`, `traducao.sqlite`, `nuvem.sqlite` e `nuvem/`) |
| Registros de erro | Arquivo local, sem conteúdo de documentos; envio só com permissão do usuário |

Nenhum documento sai do computador, exceto quando o usuário usa a IA de um serviço externo (com consentimento) ou abre e salva arquivos na nuvem.

## 7. Distribuição e atualização

| Sistema | Pacote |
|---|---|
| Windows 11 | Instalador MSI e NSIS, assinado pela **SignPath Foundation** (gratuito para código aberto, quando aprovado) e winget |
| Debian, Ubuntu, Mint | `.deb` (depende de `tesseract-ocr`, `tesseract-ocr-por`, `ghostscript` e `qpdf`) |
| Fedora | `.rpm` (depende de `tesseract`, `tesseract-langpack-por`, `ghostscript` e `qpdf`) |
| Qualquer Linux | AppImage (o Flatpak/Flathub ficou de fora em 08/12/2026) |

- **Versão pública 1.0.0** (08/12/2026). Código e versões publicados no GitHub: uma tag `v*` dispara `.github/workflows/release.yml`, que publica os instaladores no **GitHub Releases** — a página de download (o site não tem página própria de download). O winget recebe os manifestos de `winget/` por `.github/workflows/winget.yml`.
- Compilações reproduzíveis na integração contínua, para que qualquer pessoa confira que o instalador corresponde ao código.
- Atualização automática pelo atualizador do Tauri: o `latest.json` e os pacotes vão assinados (chave nos segredos do GitHub; a pública em `tauri.conf.json`). O aplicativo pergunta antes de instalar; a procura ao abrir pode ser desligada na tela inicial.
- **Componentes incluídos (decidido em 08/12/2026):** no Windows, o instalador traz o Tesseract (com `por`, `eng` e `osd`), o Ghostscript, o qpdf e a voz Piper; no Linux, Tesseract, Ghostscript e qpdf vêm como dependências dos pacotes, e a voz vai no pacote. O LibreOffice continua opcional.
- Arquivos do projeto: `LICENSE`, `THIRD_PARTY_LICENSES` (gerado por `scripts/gerar-licencas.py` e incluído no instalador), `README.md`, `INSTALL.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md` (relato de vulnerabilidades pelo e-mail de suporte).
- Tamanho instalado no Windows: cerca de 590 MB (componentes: Tesseract ~207 MB, modelo de layout e ONNX Runtime ~183 MB, voz ~98 MB, fontes ~46 MB, Ghostscript ~24 MB, qpdf ~9 MB, PDFium ~8 MB); o instalador compactado fica bem menor.

## 8. Qualidade e testes

- **Rust:** testes unitários e de integração (`cargo test --workspace`), inclusive dos processos isolados (queda de um processo) e do reparo com o qpdf. Fuzzing e testes de regressão de renderização ficaram de fora em 08/12/2026.
- **Conformidade:** os PDF/A-1b, 2b e 3b gerados a partir de texto, imagem, formulário, PDF comum e PDF sem fontes embutidas passam pelo veraPDF na integração contínua (`crates/pdf-core/tests/verapdf.rs`).
- **Interface:** Vitest para as funções da interface; testes de ponta a ponta com `tauri-driver` (WebDriver) no Linux da integração contínua e, localmente, no Windows.
- **Integração contínua:** GitHub Actions com Windows, Ubuntu 22.04 e Fedora (contêiner, com instalação do `.rpm`).

## 9. Desempenho — metas

| Operação | Meta |
|---|---|
| Abrir PDF de 500 páginas e mostrar a 1ª página | < 1 s |
| Rolagem | 60 quadros/s, sem áreas em branco visíveis por mais de 100 ms |
| Busca em 500 páginas | < 2 s na primeira busca, instantânea depois |
| Memória com documento de 500 páginas | < 400 MB |
| OCR | ~2 s por página A4 a 300 dpi |

## 10. Fases de entrega

| Fase | Conteúdo |
|---|---|
| **1 — Leitor** | Abrir PDF/FDF/XFDF, navegar, zoom, busca, seleção, miniaturas, marcadores, anexos, comentários, tela cheia, recentes, impressão, fontes, instaladores |
| **2 — Organização e anotações** | Grupo 5 inteiro, anotações e desenho, girar/cortar, senhas e permissões, compactação |
| **3 — Edição e formulários** | Edição de texto e imagens, cabeçalhos, marcas-d'água, numeração, formulários completos, assinaturas simples |
| **4 — Conversão e OCR** | Importação e exportação de formatos, digitalização, OCR, PDF/A |
| **5 — Segurança avançada** | Redação real, higienização, assinatura digital ICP-Brasil e validação, comparação de documentos |
| **6 — IA e acessibilidade** | Recursos de IA, leitura em voz alta, verificação e correção de acessibilidade, PDF/X |
| **7 — Recursos de 1.0 (ET 4.1–4.7)** | Histórico de versões, IA local, relatórios e tradução por IA, nuvem, seis idiomas e tema escuro |

## 11. Decisões pendentes

1. ~~Licença do produto~~ — **decidido em 07/12/2026: código aberto**, GPL-3.0-or-later (seção 1).
2. ~~Acesso à IA~~ — **decidido em 07/12/2026: chave do próprio usuário**, sem servidor intermediário (seção 13).
3. ~~Assinatura de código no Windows~~ — **decidido em 07/12/2026: SignPath Foundation.** Consequências para o projeto (conferir os requisitos atuais em signpath.org antes de solicitar):
   - o editor exibido pelo Windows nos instaladores será "SignPath Foundation", não o nome do desenvolvedor;
   - os binários assinados precisam ser compilados na integração contínua (GitHub Actions) a partir do repositório público, com a etapa de assinatura da SignPath no fluxo de publicação; nada é assinado a partir de compilação local;
   - o site precisa de uma página de **política de assinatura de código** (quem pode aprovar versões, como relatar problemas);
   - os membros com permissão de publicar versões devem usar autenticação em dois fatores no GitHub;
   - a solicitação costuma exigir que o projeto já tenha versão publicada e documentação; até a aprovação, as primeiras versões saem sem assinatura, com aviso no site sobre o alerta do SmartScreen.
4. ~~Licença dos modelos Docling~~ — **resolvido em 07/12/2026:** pesos `docling-models` (layout e TableFormer) sob CDLA-Permissive-2.0, código MIT, modelos Granite Docling sob Apache-2.0. Todas permitem redistribuição no instalador, exigindo só manter os avisos de direitos autorais e o texto da licença em `THIRD_PARTY_LICENSES`. **Regra:** não incluir modelos de terceiros com restrição de uso (ex.: variantes do Surya OCR sob OpenRAIL-M modificada).
5. ~~Hospedagem do repositório~~ — GitHub, `DiegoMendesRodrigues/Meu-Leitor-e-Editor-de-Arquivos-PDF`.
6. ~~qpdf e OpenCV~~ — **decidido em 08/12/2026:** o qpdf entra como programa separado, só para reparar arquivos que o PDFium recusa (a criptografia AES-256, a compactação e a reorganização já são feitas com lopdf e PDFium). O OpenCV não foi adotado: o módulo `scan` já faz detecção do papel, perspectiva, contraste e binarização em Rust puro, e o crate `opencv` exigiria a biblioteca C++ e o libclang em cada sistema de compilação, além de dezenas de MB no instalador.

## 12. Alternativas avaliadas

| Alternativa | Por que não foi escolhida |
|---|---|
| Electron + PDF.js | Instalador maior (~150 MB+) e mais memória; PDF.js renderiza bem mas não edita nem cria PDFs, então ainda seria preciso um núcleo nativo |
| Qt 6 (C++/QML) + PDFium | Boa opção nativa; perde em velocidade de criação de interface moderna e no ecossistema de componentes acessíveis prontos |
| .NET + Avalonia + PDFium | Viável; bibliotecas .NET de PDF realmente completas são pagas e incompatíveis com código aberto |
| MuPDF como motor principal | Agora permitido pela licença (exigiria passar o projeto para AGPL-3.0). Mantido o PDFium porque tem melhor suporte a formulários AcroForm/XFA e edição de objetos de página. MuPDF fica como candidato a complementar a extração de texto estruturado para PDF → Office, se a fidelidade própria for insuficiente |
| Ghostscript como motor principal | Ótimo para conversão e compactação, mas não é visualizador nem editor interativo; usado só como ferramenta auxiliar |
| Flutter | Ecossistema de PDF desktop imaturo; acessibilidade no Linux fraca |
