# Meu Leitor e Editor de Arquivos PDF

Leitor e editor de PDF para computador, de código aberto, em português do Brasil. Abre, lê, organiza, edita, converte, protege e assina documentos PDF sem depender de servidor: tudo roda no seu computador. A inteligência artificial é opcional e usa a sua própria chave de API do Claude, do ChatGPT ou do DeepSeek.

- **Site:** <https://meuleitoreeditordepdf.aplicativoia.online/>
- **Suporte:** <suporte@meuleitoreeditordepdf.aplicativoia.online>
- **Desenvolvedor:** [Diego Mendes Rodrigues](https://www.linkedin.com/in/diegomendesrodrigues/)
- **Licença:** [GPL-3.0-or-later](LICENSE)
- **Versão atual:** 1.0.0 — baixe em [GitHub Releases](https://github.com/DiegoMendesRodrigues/Meu-Leitor-e-Editor-de-Arquivos-PDF/releases/latest) (Windows: também `winget install DiegoMendesRodrigues.MeuLeitorEditorPDF`)

## Propósito

Oferecer, de graça e com código aberto, as funções que o dia a dia exige de um aplicativo de PDF completo: ler com conforto, preencher e assinar formulários, organizar páginas, editar textos e imagens, converter de e para o Office, reconhecer texto em digitalizações (OCR), tarjar dados confidenciais de verdade e assinar com certificado digital ICP-Brasil. A interface é clara, moderna e imersiva, toda em português, e funciona no Windows 11 e nas versões recentes do Debian, Ubuntu, Linux Mint e Fedora.

**Privacidade:** os documentos não saem do computador. O texto só é enviado pela internet quando você pede algo à IA, depois de um aviso de consentimento, direto para o serviço que você escolheu.

## Formatos suportados

`.pdf`, `.fdf`, `.xfdf`, PDF/A-1b, PDF/A-2b e PDF/A-3b.

## Funcionalidades

### Fontes
- Famílias de fontes gratuitas embutidas (lista em `scripts/fontes.txt`); o aplicativo usa primeiro as fontes do sistema e, na falta delas, as embutidas.

### Leitura e visualização
- Abrir PDF, FDF e XFDF; várias abas de documentos. Os arquivos abrem também por dois cliques no explorador de arquivos (associação de arquivos no Windows e no Linux); com o aplicativo já aberto, eles chegam como novas abas da mesma janela.
- Tela inicial em duas colunas: os 20 arquivos recentes à esquerda (os que não existem mais saem da lista sozinhos) e as ferramentas rápidas à direita.
- **Faixa de opções** com abas (Início, Comentar, Editar, Páginas, Converter, Proteger e Ferramentas), botões agrupados por assunto, acesso rápido a Salvar/Desfazer/Refazer e opção de recolher.
- **Manual do usuário** com capturas de tela de cada recurso, aberto numa janela separada pelo botão "?" ou pelo link na tela inicial.
- Navegação entre páginas, modos contínuo, página única e duas páginas, zoom com ajuste à largura ou à página.
- Rodapé com navegação, ferramentas de seleção e mão, Lupa, Ampliar, zoom, modo de exibição, modo de leitura e tela cheia.
- **Lupa:** janela flutuante com a região sob o cursor ampliada (até 800%), com bloqueio da região por clique.
- **Ampliar:** lente redonda que segue o cursor; Ctrl + roda do mouse muda o aumento.
- Pesquisa de palavras e expressões, sem diferenciar acentos e maiúsculas.
- Seleção e cópia de texto.
- Painel lateral redimensionável: miniaturas, marcadores (sumário), anexos, comentários e a área de IA.
- Modo de leitura, tela cheia e leitura em voz alta com a voz neural Piper em português, incluída no aplicativo (ou as vozes do sistema).
- Propriedades do documento.

### Criação e importação
- PDF em branco, a partir de imagens (JPG, PNG, TIFF), texto, páginas da web, documentos digitalizados e vários arquivos juntos.
- Word, Excel e PowerPoint para PDF (pelo LibreOffice ou, no Windows, pelo Microsoft Office, se instalados).
- PDF/A para arquivamento e PDF protegido por senha.

### Edição
- Editar, inserir e excluir textos; alterar fonte, tamanho e cor.
- Inserir, substituir e redimensionar imagens.
- Links, cabeçalhos e rodapés, marcas-d'água e numeração de páginas.
- Cortar margens e girar páginas.
- Comentários, realce, sublinhado, tachado e desenho à mão livre.
- Desfazer e refazer.

### Organização de páginas
- Juntar PDFs, dividir, extrair, excluir, inserir de outro PDF, reordenar, girar, substituir, duplicar e inserir páginas em branco.

### Compactação e otimização
- Compactar e reduzir o tamanho, otimizar e reamostrar imagens, remover dados desnecessários, otimizar para a web e reduzir digitalizações (com o Ghostscript, incluído, na compactação máxima).

### Exportação
- Word (DOCX) com análise de layout por IA local (modelo Docling em ONNX, sem enviar nada), Excel, PowerPoint, imagens JPG/PNG/TIFF, texto, HTML e RTF.

### OCR e digitalização
- Reconhecimento de texto com o Tesseract (português e inglês), tornando digitalizações pesquisáveis e editáveis.
- Fotos para PDF com detecção de bordas, correção de perspectiva e ajuste de cor e contraste.

### Comparação
- Comparar dois PDFs: textos adicionados e removidos, imagens e formatação diferentes, com as diferenças destacadas.

### Proteção e segurança
- Abrir PDFs com senha, definir senha de abertura e restrições de impressão, cópia e edição, remover a proteção dos próprios documentos.
- **Tarja (redação) real:** o conteúdo tarjado é removido do arquivo, não só coberto.
- Remover metadados, conteúdo oculto e camadas escondidas; marcas-d'água de segurança.
- Verificação de problemas de segurança e acessibilidade.

### Formulários
- Preencher, salvar e assinar formulários.
- Criar formulários: campos de texto, caixas de seleção, listas, botões de opção e campos de assinatura, campos obrigatórios e cálculos automáticos.

### Assinaturas
- Eletrônica simples: manuscrita, digitada ou por imagem, com modelos reutilizáveis.
- **Digital com certificado (PAdES):** certificado A1 (.pfx), repositório de certificados do Windows e token ou cartão A3 (PKCS#11), com carimbo do tempo (RFC 3161) e dados para validação de longo prazo (B-T e B-LT).
- Validação das assinaturas, com a cadeia de confiança conferida pelo sistema.

### Inteligência artificial (opcional)
- Escolha do serviço: **Claude** (Anthropic), **ChatGPT** (OpenAI) ou **DeepSeek**, cada um com a sua chave, guardada no cofre de senhas do sistema.
- Resumir documentos (inclusive os extensos, por partes), identificar informações importantes e fazer perguntas sobre o conteúdo.
- Respostas formatadas, com citações de página clicáveis que levam à página e destacam o trecho citado.
- **Dados confidenciais:** CPF, CNPJ, RG, cartões, e-mails, telefones, CEP e dados bancários são achados localmente; nomes e endereços, com a IA. Cada item leva ao trecho destacado no documento e a lista pode ser tarjada de uma vez.

### Impressão
- Escolha de páginas, várias páginas por folha, frente e verso e impressão de comentários.
- Verificação de PDF/A e PDF/X.

### Robustez e atualizações
- Cada documento aberto roda num **processo isolado** do motor de PDF: um arquivo malformado que derrube ou trave o motor fecha só aquele documento, com aviso, sem derrubar o aplicativo.
- PDFs danificados que o motor não abre são **reparados com o qpdf** e abertos como alteração a salvar.
- **Atualização automática:** o aplicativo avisa quando há versão nova no GitHub Releases e a instala com a sua confirmação (pode ser desligada na tela inicial).

### Acessibilidade
- Interface navegável por teclado e compatível com leitores de tela.
- Verificação de acessibilidade do PDF (PDF/UA), correção de problemas comuns, marcação automática (tags), edição da estrutura e da ordem de leitura.

## Tecnologias

| Camada | Tecnologia |
|---|---|
| Aplicativo desktop | [Tauri 2](https://tauri.app/) (WebView2 no Windows, WebKitGTK no Linux) |
| Interface | React 19, TypeScript 7, Vite 8, ícones Lucide |
| Núcleo | Rust (crate `crates/pdf-core`) |
| Motor de PDF | [PDFium](https://pdfium.googlesource.com/pdfium/) via `pdfium-render`, um processo isolado por documento |
| Manipulação de baixo nível | `lopdf` |
| Assinatura digital | `cms`, `x509-cert`, `rsa`, `p256`/`p384`, `p12-keystore`, `cryptoki` (PKCS#11) |
| Análise de layout (exportação para Word) | Modelo Docling em ONNX, executado pelo ONNX Runtime (`ort`) |
| Dados locais | SQLite (`rusqlite`) para recentes e preferências |
| Chaves de API | Cofre do sistema (`keyring`: Gerenciador de Credenciais do Windows, Secret Service no Linux) |
| IA | APIs do Claude (Messages), da OpenAI (Responses) e do DeepSeek (Chat Completions), chamadas diretamente, sem servidor intermediário |
| Voz | Piper com voz pt-BR, incluído; vozes do sistema como alternativa |
| Atualização | Atualizador do Tauri, com pacotes assinados publicados no GitHub Releases |
| Testes | `cargo test`, Vitest (interface), tauri-driver/WebDriver (ponta a ponta) e veraPDF (PDF/A) |

Programas separados que acompanham o aplicativo (no Windows, dentro do instalador; no Linux, como dependências do pacote): **Tesseract** (OCR, com português e inglês), **Ghostscript** (compactação máxima e PDF/A difíceis) e **qpdf** (reparo de PDFs danificados). Usados quando instalados: **LibreOffice** ou **Microsoft Office** (Office para PDF) e **Edge/Chrome/Chromium** (páginas da web para PDF).

Detalhes das decisões de arquitetura estão em [Arquitetura.md](Arquitetura.md).

## Estrutura do repositório

```
apps/desktop/          Aplicativo Tauri
  src/                 Interface React/TypeScript (textos em src/i18n/pt-BR.json)
  src-tauri/           Processo principal em Rust (comandos, imagens de página, IA, voz)
crates/pdf-core/       Núcleo de PDF em Rust (leitura, edição, conversão, segurança, assinatura)
scripts/               Download de PDFium, fontes, modelos, voz, Tesseract, Ghostscript e qpdf
winget/                Manifestos do winget (preenchidos a cada versão)
.github/workflows/     Integração contínua, publicação de versões e envio ao winget
```

## Instalação

Veja [INSTALL.md](INSTALL.md) para instalar o aplicativo e para preparar o ambiente de desenvolvimento.

## Contribuir

Veja [CONTRIBUTING.md](CONTRIBUTING.md) e o [Código de Conduta](CODE_OF_CONDUCT.md). Falhas de segurança: [SECURITY.md](SECURITY.md).

## Licença

Copyright © 2026 Diego Mendes Rodrigues.

Este programa é software livre: você pode redistribuí-lo e modificá-lo nos termos da Licença Pública Geral GNU, versão 3 ou (a seu critério) qualquer versão posterior, publicada pela Free Software Foundation. Ele é distribuído na esperança de ser útil, mas SEM NENHUMA GARANTIA. Veja o arquivo [LICENSE](LICENSE).

Cada arquivo de código traz o identificador `SPDX-License-Identifier: GPL-3.0-or-later`. Componentes de terceiros mantêm as próprias licenças (PDFium: BSD-3-Clause e Apache-2.0; Tesseract e qpdf: Apache-2.0; Ghostscript: AGPL-3.0, usado como programa separado; ONNX Runtime: MIT; modelo Docling: Apache-2.0; Piper: MIT, com o eSpeak NG sob GPL-3.0; fontes: licenças de cada família, como a SIL Open Font License). A lista completa está em [THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES).
