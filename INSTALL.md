# Instalação

Este guia cobre dois cenários:

1. **Produção:** instalar o aplicativo para uso.
2. **Desenvolvimento:** preparar o ambiente para compilar, testar e gerar os instaladores.

Sistemas suportados: Windows 11 e versões recentes do Debian, Ubuntu, Linux Mint e Fedora (x86-64).

---

## 1. Produção

### 1.1 Obter o instalador

Os instaladores são gerados pela integração contínua (GitHub Actions) a partir do código público e publicados no **GitHub Releases**, que é a página de download: <https://github.com/DiegoMendesRodrigues/Meu-Leitor-e-Editor-de-Arquivos-PDF/releases/latest>. No Windows também é possível instalar pelo winget:

```powershell
winget install DiegoMendesRodrigues.MeuLeitorEditorPDF
```

| Sistema | Arquivo |
|---|---|
| Windows 11 | `.msi` ou `-setup.exe` (NSIS) |
| Debian, Ubuntu, Linux Mint | `.deb` |
| Fedora | `.rpm` |
| Qualquer Linux | `.AppImage` |

O PDFium, as fontes embutidas, o modelo de layout usado na exportação para Word e a voz neural em português já vêm dentro do instalador. No Windows, o instalador traz também o Tesseract (OCR em português e inglês), o Ghostscript e o qpdf; no Linux, eles são instalados como dependências dos pacotes `.deb` e `.rpm`.

### 1.2 Instalar

**Windows 11**

Dê dois cliques no `.msi` ou no `-setup.exe` e siga o assistente. O WebView2, necessário ao aplicativo, já faz parte do Windows 11. Os instaladores baixados do GitHub não têm assinatura de código, por isso o Windows SmartScreen pode pedir confirmação (*Mais informações* → *Executar assim mesmo*).

**Debian, Ubuntu e Linux Mint**

```sh
sudo apt install ./<arquivo-baixado>.deb
```

**Fedora**

```sh
sudo dnf install ./<arquivo-baixado>.rpm
```

**AppImage (qualquer distribuição)**

```sh
chmod +x ./<arquivo-baixado>.AppImage
./<arquivo-baixado>.AppImage
```

Os pacotes `.deb` e `.rpm` associam o aplicativo aos arquivos `.pdf`, `.fdf` e `.xfdf` e instalam junto o Tesseract (com o idioma português), o Ghostscript e o qpdf. Quem usa o AppImage instala esses três pelo gerenciador de pacotes da distribuição (veja 1.3).

### 1.3 Programas incluídos e opcionais

| Função | Programa | Windows | Linux (.deb/.rpm) |
|---|---|---|---|
| OCR (texto em digitalizações) | Tesseract, com português e inglês | incluído | dependência do pacote |
| Compactação máxima e PDF/A de arquivos difíceis | Ghostscript | incluído | dependência do pacote |
| Reparo de PDFs danificados | qpdf | incluído | dependência do pacote |
| Leitura em voz alta | Piper com voz pt-BR | incluído | incluído |
| Word, Excel e PowerPoint para PDF | LibreOffice (ou Microsoft Office, no Windows) | opcional | opcional |
| Página da web para PDF | Microsoft Edge, Google Chrome ou Chromium | opcional | opcional |

Os opcionais são usados se estiverem instalados; sem eles o aplicativo funciona normalmente e avisa quando uma função precisar de um deles.

**Windows** (PowerShell):

```powershell
winget install TheDocumentFoundation.LibreOffice
```

**Debian, Ubuntu e Linux Mint** (o LibreOffice; as três primeiras linhas só para quem usa o AppImage):

```sh
sudo apt install tesseract-ocr tesseract-ocr-por ghostscript qpdf libreoffice
```

**Fedora:**

```sh
sudo dnf install tesseract tesseract-langpack-por ghostscript qpdf libreoffice
```

### 1.4 Inteligência artificial (opcional)

A IA usa a sua própria chave de API. Abra um documento, vá à área **IA** no painel lateral, escolha **Claude**, **ChatGPT** ou **DeepSeek** e informe a chave:

- Claude: <https://console.anthropic.com/settings/keys>
- ChatGPT: <https://platform.openai.com/api-keys>
- DeepSeek: <https://platform.deepseek.com/api_keys>

A chave fica no cofre de senhas do sistema (Gerenciador de Credenciais no Windows, Secret Service/GNOME Keyring ou KWallet no Linux). O uso é cobrado na conta do serviço escolhido.

**Modelo local (sem internet):** escolha **Local** na área IA. Se o [Ollama](https://ollama.com/) não estiver instalado, o botão **Instalar o Ollama** sugere um modelo conforme a memória do computador (`llama3.2:1b` abaixo de 8 GB, `llama3.2:3b` até 15 GB, `llama3.1:8b` com 16 GB ou mais, ou placa de vídeo com 8 GB) e, após a confirmação, instala: no Windows baixa o instalador oficial, confere a assinatura digital e instala na conta do usuário; no Linux abre um terminal com o comando oficial (`curl -fsSL https://ollama.com/install.sh | sh`), que pede a senha de sudo. Depois o modelo é baixado com progresso. Também há os botões **Abrir o Ollama** e **Baixar o modelo**, e salvar a configuração testa a conexão. O endereço padrão é `http://127.0.0.1:11434/v1/chat/completions` e pode ser trocado por outro servidor compatível com a API de chat da OpenAI, desde que seja desta máquina (`127.0.0.1`, `localhost` ou `[::1]`).

### 1.5 Nuvem (OneDrive, Google Drive e Dropbox)

Na tela inicial, **Abrir da nuvem** (ou, com um documento aberto, **Nuvem** na faixa de opções) mostra as contas. **Conectar** abre o site do serviço no navegador para você autorizar o aplicativo; ao terminar, volte ao aplicativo. O acesso fica no cofre do sistema e **Desconectar** o apaga (no Google Drive e no Dropbox, também o revoga no serviço). Os arquivos baixados ficam na pasta de dados do aplicativo, em `nuvem/`.

### 1.6 Atualizações

O aplicativo procura uma versão nova no GitHub Releases ao abrir (a opção fica na tela inicial, em *Procurar ao abrir o aplicativo*; o link *Procurar atualizações* faz a procura na hora). Se houver, ele pergunta antes de baixar e instalar; os pacotes são assinados e conferidos antes da instalação. No Windows e no AppImage a atualização é feita pelo próprio aplicativo; nos pacotes `.deb` e `.rpm`, se a instalação automática não for possível, o aplicativo leva à página de download.

### 1.7 Desinstalar

- **Windows:** Configurações → Aplicativos → Aplicativos instalados → *Meu Leitor e Editor de Arquivos PDF* → Desinstalar.
- **Debian/Ubuntu/Mint e Fedora:** remova pela loja de aplicativos da distribuição ou pelo terminal, com `sudo apt remove <pacote>` ou `sudo dnf remove <pacote>`; o nome do pacote aparece em `dpkg -l | grep -i leitor` ou `rpm -qa | grep -i leitor`.
- **AppImage:** apague o arquivo.

As preferências e os arquivos recentes ficam na pasta de dados do usuário (`%APPDATA%` no Windows, `~/.local/share` no Linux) e podem ser apagados à mão.

---

## 2. Desenvolvimento

### 2.1 Pré-requisitos

| Ferramenta | Versão |
|---|---|
| Rust | estável (no Windows, com o alvo MSVC) |
| Node.js | 24 |
| pnpm | 11 |
| Git | recente |

**Windows 11**

1. Instale o Visual Studio Build Tools com a carga de trabalho **Desenvolvimento para desktop com C++**.
2. Instale o Rust por <https://rustup.rs/> (alvo padrão `x86_64-pc-windows-msvc`).
3. Instale o Node.js 24 e ative o pnpm:

   ```powershell
   winget install OpenJS.NodeJS
   corepack enable
   corepack prepare pnpm@11 --activate
   ```

**Debian, Ubuntu e Linux Mint**

```sh
sudo apt update
sudo apt install build-essential curl wget file git \
  libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev \
  libxdo-dev libssl-dev patchelf rpm
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

**Fedora**

```sh
sudo dnf install webkit2gtk4.1-devel openssl-devel curl wget file git \
  libappindicator-gtk3-devel librsvg2-devel libxdo-devel
sudo dnf group install c-development
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

No Linux, instale o Node.js 24 pelo gerenciador de sua preferência (por exemplo, `nvm`) e ative o pnpm com `corepack enable`.

### 2.2 Obter o código

```sh
git clone https://github.com/DiegoMendesRodrigues/Meu-Leitor-e-Editor-de-Arquivos-PDF.git
cd Meu-Leitor-e-Editor-de-Arquivos-PDF
```

O diretório `Apoio/` é material local e não faz parte do repositório.

### 2.3 Baixar os componentes binários (uma vez)

Execute a partir da raiz do repositório. Cada script baixa para uma pasta ignorada pelo Git, dentro de `apps/desktop/src-tauri/`.

| Componente | Windows | Linux | Tamanho |
|---|---|---|---|
| PDFium (chromium/8179), obrigatório | `.\scripts\obter-pdfium.ps1` | `sh scripts/obter-pdfium.sh` | ~5 MB |
| Fontes embutidas | `.\scripts\obter-fontes.ps1` | `sh scripts/obter-fontes.sh` | ~40 MB |
| Modelo de layout e ONNX Runtime (exportação para Word) | `.\scripts\obter-modelos.ps1` | `sh scripts/obter-modelos.sh` | ~200 MB |
| Voz neural pt-BR (Piper) | `.\scripts\obter-voz.ps1` | `sh scripts/obter-voz.sh` | ~90 MB |
| Tesseract com português e inglês (só Windows; requer 7-Zip) | `.\scripts\obter-tesseract.ps1` | pacote `tesseract-ocr` / `tesseract` | ~200 MB |
| Ghostscript (só Windows; requer 7-Zip) | `.\scripts\obter-ghostscript.ps1` | pacote `ghostscript` | ~25 MB |
| qpdf (só Windows) | `.\scripts\obter-qpdf.ps1` | pacote `qpdf` | ~9 MB |
| veraPDF, para os testes de PDF/A (requer Java 11+); se estiver instalado no computador do usuário, o aplicativo também valida cada PDF/A exportado | — | `sh scripts/obter-verapdf.sh` | ~60 MB |

A versão do PDFium precisa casar com a feature `pdfium_latest` do `pdfium-render`; ao atualizar um, atualize o outro.

### 2.4 Instalar as dependências da interface

```sh
cd apps/desktop
pnpm install
```

### 2.5 Executar em modo de desenvolvimento

```sh
cd apps/desktop
pnpm tauri dev
```

O Vite serve a interface em `http://localhost:1420/` com recarga automática; mudanças em Rust recompilam e reabrem o aplicativo.

### 2.6 Testes e verificações

```sh
# Na raiz: testes do núcleo e do aplicativo em Rust
cargo test --workspace

# Testes que exigem Office, rede ou openssl
cargo test -p pdf-core -- --ignored

# Validação dos PDF/A gerados com o veraPDF (scripts/obter-verapdf.sh)
VERAPDF=.verapdf/verapdf cargo test -p pdf-core --test verapdf -- --ignored

# Em apps/desktop: verificação de tipos e testes da interface (Vitest)
pnpm typecheck
pnpm test

# Em apps/desktop: testes de ponta a ponta com o aplicativo compilado
# (cargo install tauri-driver --locked; no Linux, o pacote webkit2gtk-driver;
#  no Windows, o msedgedriver da mesma versão do WebView2, em NATIVE_DRIVER)
pnpm tauri build --debug --no-bundle
APP=../../target/debug/meu-leitor-pdf pnpm test:e2e

# Em apps/desktop: refazer as capturas de tela do Manual do usuário
# nos seis idiomas (pt-BR em public/manual/img/, os demais em img/<idioma>/,
# convertidas para WebP; requer o Pillow do Python). IDIOMAS=en,de limita a lista.
# No Windows, NATIVE_DRIVER aponta para o msedgedriver da mesma versão do WebView2.
APP=../../target/debug/meu-leitor-pdf pnpm manual:capturas
```

Os testes de ponta a ponta e as capturas usam `MEU_LEITOR_PDF_TESTE=1`, que guarda os arquivos recentes só na memória.

O vídeo de apresentação do site (capturas, narração com a API da OpenAI, legendas e montagem com ffmpeg) é gerado pelos scripts Python de `apps/desktop/e2e/video/`; o passo a passo está no `LEIA-ME.md` dessa pasta.

`crates/pdf-core/tests/dados/teste.pfx` é um certificado autoassinado descartável, só para testes (senha `teste`).

### 2.7 Gerar os instaladores

```sh
cd apps/desktop
pnpm tauri build
```

Os pacotes ficam em `target/release/bundle/`: `msi/` e `nsis/` no Windows; `deb/`, `rpm/` e `appimage/` no Linux. Cada sistema gera os próprios pacotes; para os dois, use a integração contínua.

### 2.8 Integração contínua e publicação

O fluxo `.github/workflows/ci.yml` roda em cada push na `master` e em cada pull request:

- **Windows e Ubuntu 22.04:** baixa os componentes, verifica os tipos, roda os testes da interface (Vitest) e do Rust, gera os instaladores como artefatos; no Ubuntu também valida os PDF/A com o veraPDF e roda os testes de ponta a ponta (tauri-driver, com tela virtual).
- **Fedora (contêiner):** testes, pacote `.rpm` e instalação com o `dnf`, conferindo as dependências.

**Publicar uma versão:** atualize a versão em `Cargo.toml` (`[workspace.package]`) e em `apps/desktop/package.json`, faça o commit na `master` e envie a tag:

```sh
git tag v1.0.1
git push origin v1.0.1
```

O fluxo `.github/workflows/release.yml` gera os instaladores, publica a versão no GitHub Releases e gera o `latest.json` assinado usado pela atualização automática. Ele exige os segredos `TAURI_SIGNING_PRIVATE_KEY` e `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (a chave de assinatura das atualizações; a chave pública está em `tauri.conf.json`). Guarde a chave privada fora do repositório: sem ela não é possível publicar atualizações para quem já instalou.

Quando a versão é publicada, `.github/workflows/winget.yml` envia os manifestos de `winget/` ao repositório `microsoft/winget-pkgs`. Ele exige o segredo `WINGET_TOKEN` (token clássico do GitHub com o escopo `public_repo`); sem o segredo, o envio é pulado. A primeira versão passa pela revisão da equipe do winget antes de aparecer.

No Windows, o aplicativo também será publicado na **Microsoft Store**, que assina o pacote MSIX. O empacotamento MSIX ainda não está no fluxo.

### 2.9 Nuvem: registro dos aplicativos

A nuvem só aparece ligada quando o aplicativo é compilado com os identificadores de cliente de cada serviço, lidos em tempo de compilação das variáveis abaixo (em modo de desenvolvimento, também na execução). Sem eles, o serviço aparece como indisponível. Os identificadores de aplicativos de computador não são segredos de verdade (o fluxo usa PKCE), mas ficam fora do repositório, como segredos do GitHub com os mesmos nomes, lidos pelo `release.yml`.

| Variável | Serviço | Como registrar |
|---|---|---|
| `MEU_LEITOR_ONEDRIVE_CLIENT_ID` | OneDrive | [Portal do Azure](https://portal.azure.com/) → Registros de aplicativo → Novo registro, para contas pessoais e corporativas. Em *Autenticação*, plataforma **Aplicativos móveis e da área de trabalho**, URI de redirecionamento `http://127.0.0.1` (a porta é ignorada; se o portal recusar, inclua em `replyUrlsWithType` no manifesto). Ative *Permitir fluxos de clientes públicos*. Permissões delegadas do Microsoft Graph: `Files.ReadWrite`, `User.Read` e `offline_access`. |
| `MEU_LEITOR_GOOGLE_CLIENT_ID` e `MEU_LEITOR_GOOGLE_CLIENT_SECRET` | Google Drive | [Google Cloud Console](https://console.cloud.google.com/) → ative a *Google Drive API* → Tela de consentimento OAuth com o escopo `https://www.googleapis.com/auth/drive.file` → Credenciais → ID do cliente OAuth do tipo **App para computador**. O Google entrega um "segredo" junto, que para esse tipo de cliente não é confidencial. |
| `MEU_LEITOR_DROPBOX_CLIENT_ID` | Dropbox | [App Console do Dropbox](https://www.dropbox.com/developers/apps) → Create app, acesso **Full Dropbox**. Em *Settings*, *Allow public clients (Implicit Grant & PKCE)* ligado e redirect URI `http://127.0.0.1:53682/`. Em *Permissions*: `account_info.read`, `files.metadata.read`, `files.content.read` e `files.content.write`. Use a **App key** como identificador. |

Exemplo em modo de desenvolvimento (PowerShell):

```powershell
$env:MEU_LEITOR_DROPBOX_CLIENT_ID = "sua-app-key"
pnpm tauri dev
```

### 2.10 Dicas

- **Antivírus:** alguns antivírus (por exemplo, o Kaspersky) bloqueiam os executáveis gerados pelo `cargo`. Se a compilação falhar com "Acesso negado" ou "arquivo em uso", adicione a pasta `target/` do repositório às exclusões.
- **Chaves de IA em desenvolvimento** ficam no mesmo cofre do sistema usado pela versão instalada.
