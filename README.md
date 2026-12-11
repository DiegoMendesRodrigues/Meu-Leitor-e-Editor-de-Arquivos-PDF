# Meu Leitor e Editor de Arquivos PDF

[![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](https://tauri.app/)
[![Rust 2024](https://img.shields.io/badge/Rust-2024-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![React 19](https://img.shields.io/badge/React-19-61DAFB?logo=react&logoColor=black)](https://react.dev/)
[![TypeScript 7](https://img.shields.io/badge/TypeScript-7-3178C6?logo=typescript&logoColor=white)](https://www.typescriptlang.org/)
[![Vite 8](https://img.shields.io/badge/Vite-8-646CFF?logo=vite&logoColor=white)](https://vite.dev/)
[![PDFium](https://img.shields.io/badge/PDFium-4285F4?logo=googlechrome&logoColor=white)](https://pdfium.googlesource.com/pdfium/)
[![SQLite FTS5](https://img.shields.io/badge/SQLite-FTS5-003B57?logo=sqlite&logoColor=white)](https://www.sqlite.org/)
[![Tesseract OCR](https://img.shields.io/badge/Tesseract-OCR-5B6C7D)](https://github.com/tesseract-ocr/tesseract)
[![Ghostscript](https://img.shields.io/badge/Ghostscript-6E4C13)](https://www.ghostscript.com/)
[![qpdf](https://img.shields.io/badge/qpdf-4B5563)](https://qpdf.sourceforge.io/)
[![ONNX Runtime](https://img.shields.io/badge/ONNX%20Runtime-005CED?logo=onnx&logoColor=white)](https://onnxruntime.ai/)
[![Piper voz](https://img.shields.io/badge/Piper-voz-7C3AED)](https://github.com/rhasspy/piper)
[![Claude API](https://img.shields.io/badge/Claude-API-D97757?logo=claude&logoColor=white)](https://docs.claude.com/)
[![OpenAI API](https://img.shields.io/badge/OpenAI-API-412991)](https://platform.openai.com/docs)
[![DeepSeek API](https://img.shields.io/badge/DeepSeek-API-4D6BFE)](https://api-docs.deepseek.com/)
[![Ollama local](https://img.shields.io/badge/Ollama-local-000000?logo=ollama&logoColor=white)](https://ollama.com/)
[![Vitest](https://img.shields.io/badge/Vitest-6E9F18?logo=vitest&logoColor=white)](https://vitest.dev/)
[![GitHub Actions](https://img.shields.io/badge/GitHub%20Actions-2088FF?logo=githubactions&logoColor=white)](https://github.com/features/actions)

Leitor e editor de PDF para computador, de código aberto, em seis idiomas (português do Brasil e de Portugal, inglês, espanhol, francês e alemão). Abre, lê, organiza, edita, converte, protege e assina documentos PDF sem depender de servidor: tudo roda no seu computador. A inteligência artificial é opcional e usa a sua própria chave de API do Claude, do ChatGPT ou do DeepSeek, ou um modelo local (Ollama), sem internet.

- **Site:** <https://meuleitoreditordepdf.aplicativoia.online/>
- **Suporte:** <suporte@meuleitoreditordepdf.aplicativoia.online>
- **Desenvolvedor:** [Diego Mendes Rodrigues](https://www.linkedin.com/in/diegomendesrodrigues/)
- **Licença:** [GPL-3.0-or-later](LICENSE)
- **Versão atual:** 1.0.0 — baixe em [GitHub Releases](https://github.com/DiegoMendesRodrigues/Meu-Leitor-e-Editor-de-Arquivos-PDF/releases/latest) (Windows: também `winget install DiegoMendesRodrigues.MeuLeitorEditorPDF`)

## Propósito

Oferecer, de graça e com código aberto, as funções que o dia a dia exige de um aplicativo de PDF completo: ler com conforto, preencher e assinar formulários, organizar páginas, editar textos e imagens, converter de e para o Office, reconhecer texto em digitalizações (OCR), tarjar dados confidenciais de verdade e assinar com certificado digital ICP-Brasil. A interface é clara, moderna e imersiva, com tema claro e escuro, em seis idiomas, e funciona no Windows 11 e nas versões recentes do Debian, Ubuntu, Linux Mint e Fedora.

**Privacidade:** os documentos não saem do computador. O texto só é enviado pela internet quando você pede algo a um serviço de IA na nuvem, depois de um aviso de consentimento, direto para o serviço que você escolheu; com um modelo local, nada sai da máquina. A nuvem (OneDrive, Google Drive, Dropbox) só é usada quando você abre ou salva um arquivo nela.

## Formatos suportados

`.pdf`, `.fdf`, `.xfdf`, PDF/A-1b, PDF/A-2b e PDF/A-3b.

## Funcionalidades

### Fontes
- Famílias de fontes gratuitas embutidas (lista em `scripts/fontes.txt`); o aplicativo usa primeiro as fontes do sistema e, na falta delas, as embutidas.

### Leitura e visualização
- Abrir PDF, FDF e XFDF; várias abas de documentos. Os arquivos abrem também por dois cliques no explorador de arquivos (associação de arquivos no Windows e no Linux); com o aplicativo já aberto, eles chegam como novas abas da mesma janela.
- Tela inicial em duas colunas: os 20 arquivos recentes à esquerda (os que não existem mais saem da lista sozinhos) e as ferramentas rápidas à direita.
- **Faixa de opções** com abas (Início, Comentar, Editar, Páginas, Converter, Proteger e Ferramentas), botões agrupados por assunto, acesso rápido a Salvar/Desfazer/Refazer e opção de recolher.
- **Manual do usuário** nos seis idiomas da interface, com capturas de tela de cada recurso em cada idioma, aberto numa janela separada pelo botão "?" ou pelo link na tela inicial.
- Navegação entre páginas, modos contínuo, página única e duas páginas, zoom com ajuste à largura ou à página.
- Rodapé com navegação, ferramentas de seleção e mão, Lupa, Ampliar, zoom, modo de exibição, modo de leitura e tela cheia.
- **Lupa:** janela flutuante com a região sob o cursor ampliada (até 800%), com bloqueio da região por clique.
- **Ampliar:** lente redonda que segue o cursor; Ctrl + roda do mouse muda o aumento.
- Pesquisa de palavras e expressões, sem diferenciar acentos e maiúsculas.
- Seleção e cópia de texto.
- Painel lateral redimensionável: miniaturas, marcadores (sumário), anexos, comentários e a área de IA.
- Modo de leitura, tela cheia e leitura em voz alta com a voz neural Piper em português, incluída no aplicativo (ou as vozes do sistema).
- Propriedades do documento.
- **Idioma e tema:** a interface abre no idioma do sistema (ou em inglês, se ele não estiver entre os seis) e segue o tema claro ou escuro do sistema; os dois podem ser trocados na tela inicial.
- **Marcadores editáveis:** criar, renomear, reordenar e excluir marcadores que levam a uma página.

### Criação e importação
- PDF em branco, a partir de imagens (JPG, PNG, TIFF), texto, páginas da web, documentos digitalizados e vários arquivos juntos.
- Word, Excel e PowerPoint para PDF (pelo LibreOffice ou, no Windows, pelo Microsoft Office, se instalados).
- PDF/A-1b, PDF/A-2b e PDF/A-3b para arquivamento, PDF/X-1a e PDF/X-4 para gráficas (na aba Converter) e PDF protegido por senha.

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
- **Modelo local:** Ollama ou outro servidor compatível com a API de chat da OpenAI, nesta máquina; nada é enviado pela internet.
- **Idioma das respostas:** a IA responde no idioma da interface.
- **Relatórios por IA:** coleções de vários PDFs indexadas localmente (busca de texto completo, com OCR quando necessário); o relatório (resumo executivo, cronologia, riscos, pendências, valores, entidades, comparação, recomendações ou livre) é gerado a partir dos trechos escolhidos, que você vê antes do envio, e cada afirmação cita o trecho de origem. A janela ocupa 90% da tela, um ícone mostra a tarefa em andamento e o relatório é salvo em Markdown, HTML, Word (DOCX) ou PDF.
- **Tradução inteligente:** traduz o documento por blocos, mantendo o lugar de cada texto na página, com glossário por par de idiomas, memória de tradução (blocos aprovados não são reenviados), avisos de números, endereços e termos divergentes e revisão antes de gerar o PDF traduzido como arquivo novo.
- **Dados confidenciais:** CPF, CNPJ, RG, cartões, e-mails, telefones, CEP e dados bancários são achados localmente; nomes e endereços, com a IA. Cada item leva ao trecho destacado no documento e a lista pode ser tarjada de uma vez.

### Histórico de versões
- Cópias do documento guardadas localmente a cada salvamento (opcional) ou quando você pede, conferidas por SHA-256.
- Abrir, comparar, exportar, restaurar (a restauração vira uma versão nova; nada é apagado) e excluir versões, no painel **Versões**.

### Nuvem
- Abrir e salvar PDFs no **OneDrive**, no **Google Drive** e no **Dropbox**, com autorização OAuth no site do serviço (o aplicativo nunca vê a senha) e acesso guardado no cofre do sistema.
- O arquivo aberto da nuvem fica vinculado à versão remota: ao enviar as alterações, o aplicativo confere se ninguém mudou o arquivo na nuvem. Se mudou, **nada é sobrescrito**: você escolhe salvar uma cópia, comparar ou abrir a versão da nuvem.
- No Google Drive, o aplicativo usa a permissão mínima (só vê os arquivos que ele criou ou abriu).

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
| Dados locais | SQLite (`rusqlite`) para recentes, preferências, versões, vínculos com a nuvem, glossário e memória de tradução; índice de texto completo FTS5 dos relatórios |
| Chaves de API | Cofre do sistema (`keyring`: Gerenciador de Credenciais do Windows, Secret Service no Linux) |
| IA | APIs do Claude (Messages), da OpenAI (Responses) e do DeepSeek (Chat Completions), chamadas diretamente, sem servidor intermediário; modelos locais pelo Ollama |
| Nuvem | Microsoft Graph (OneDrive), Google Drive API v3 e Dropbox API v2, com OAuth 2.0 + PKCE e envio em partes retomáveis |
| Idiomas | Textos em JSON por idioma (`src/i18n/`), com teste de paridade entre eles |
| Voz | Piper com voz pt-BR, incluído; vozes do sistema como alternativa |
| Atualização | Atualizador do Tauri, com pacotes assinados publicados no GitHub Releases |
| Testes | `cargo test`, Vitest (interface), tauri-driver/WebDriver (ponta a ponta) e veraPDF (PDF/A) |

Programas separados que acompanham o aplicativo (no Windows, dentro do instalador; no Linux, como dependências do pacote): **Tesseract** (OCR, com português e inglês), **Ghostscript** (compactação máxima e PDF/A difíceis) e **qpdf** (reparo de PDFs danificados). Usados quando instalados: **LibreOffice** ou **Microsoft Office** (Office para PDF) e **Edge/Chrome/Chromium** (páginas da web para PDF).

Detalhes das decisões de arquitetura estão em [Arquitetura.md](Arquitetura.md).

## Estrutura do repositório

```
apps/desktop/          Aplicativo Tauri
  src/                 Interface React/TypeScript (textos em src/i18n/*.json)
  src-tauri/           Processo principal em Rust (comandos, imagens de página, IA, voz, nuvem)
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
