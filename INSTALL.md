# Instalação

Este guia cobre dois cenários:

1. **Produção:** instalar o aplicativo para uso.
2. **Desenvolvimento:** preparar o ambiente para compilar, testar e gerar os instaladores.

Sistemas suportados: Windows 11 e versões recentes do Debian, Ubuntu, Linux Mint e Fedora (x86-64).

---

## 1. Produção

### 1.1 Obter o instalador

Os instaladores são gerados pela integração contínua (GitHub Actions) a partir do código público. Baixe a versão mais recente na página de versões do repositório ou no site <https://meuleitoreeditordepdf.aplicativoia.online/>.

| Sistema | Arquivo |
|---|---|
| Windows 11 | `.msi` ou `-setup.exe` (NSIS) |
| Debian, Ubuntu, Linux Mint | `.deb` |
| Fedora | `.rpm` |
| Qualquer Linux | `.AppImage` |

O PDFium, as fontes embutidas e o modelo de layout usado na exportação para Word já vêm dentro do instalador.

### 1.2 Instalar

**Windows 11**

Dê dois cliques no `.msi` ou no `-setup.exe` e siga o assistente. O WebView2, necessário ao aplicativo, já faz parte do Windows 11. Os instaladores oficiais serão assinados pela SignPath Foundation; enquanto isso, o Windows SmartScreen pode pedir confirmação (*Mais informações* → *Executar assim mesmo*).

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

Os pacotes `.deb` e `.rpm` associam o aplicativo aos arquivos `.pdf`, `.fdf` e `.xfdf`.

### 1.3 Programas opcionais

Algumas funções usam programas externos, se estiverem instalados. Sem eles o aplicativo funciona normalmente e avisa quando uma função precisar de um deles.

| Função | Programa |
|---|---|
| OCR (texto em digitalizações) | Tesseract, com o idioma português |
| Word, Excel e PowerPoint para PDF | LibreOffice (ou Microsoft Office, no Windows) |
| Página da web para PDF | Microsoft Edge, Google Chrome ou Chromium |
| Compactação máxima e PDF/A de arquivos difíceis | Ghostscript |
| Leitura em voz alta no Linux | speech-dispatcher (`spd-say`) |

**Windows** (PowerShell):

```powershell
winget install UB-Mannheim.TesseractOCR
winget install TheDocumentFoundation.LibreOffice
winget install ArtifexSoftware.GhostScript
```

No instalador do Tesseract, marque o idioma **Portuguese** em *Additional language data*.

**Debian, Ubuntu e Linux Mint:**

```sh
sudo apt install tesseract-ocr tesseract-ocr-por libreoffice ghostscript speech-dispatcher
```

**Fedora:**

```sh
sudo dnf install tesseract tesseract-langpack-por libreoffice ghostscript speech-dispatcher-utils
```

### 1.4 Inteligência artificial (opcional)

A IA usa a sua própria chave de API. Abra um documento, vá à área **IA** no painel lateral, escolha **Claude**, **ChatGPT** ou **DeepSeek** e informe a chave:

- Claude: <https://console.anthropic.com/settings/keys>
- ChatGPT: <https://platform.openai.com/api-keys>
- DeepSeek: <https://platform.deepseek.com/api_keys>

A chave fica no cofre de senhas do sistema (Gerenciador de Credenciais no Windows, Secret Service/GNOME Keyring ou KWallet no Linux). O uso é cobrado na conta do serviço escolhido.

### 1.5 Desinstalar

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
| Voz neural pt-BR (Piper), opcional | `.\scripts\obter-voz.ps1` | `sh scripts/obter-voz.sh` | ~90 MB |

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

# Em apps/desktop: verificação de tipos da interface
pnpm typecheck
```

`crates/pdf-core/tests/dados/teste.pfx` é um certificado autoassinado descartável, só para testes (senha `teste`).

### 2.7 Gerar os instaladores

```sh
cd apps/desktop
pnpm tauri build
```

Os pacotes ficam em `target/release/bundle/`: `msi/` e `nsis/` no Windows; `deb/`, `rpm/` e `appimage/` no Linux. Cada sistema gera os próprios pacotes; para os dois, use a integração contínua.

### 2.8 Integração contínua e publicação

O fluxo `.github/workflows/ci.yml` roda em cada push na `master` e em cada pull request, no Windows e no Ubuntu 22.04: baixa os componentes, verifica os tipos, compila, roda `cargo test --workspace` e gera os instaladores como artefatos.

A assinatura de código dos instaladores do Windows foi decidida com a **SignPath Foundation** (gratuita para código aberto) e será feita dentro da integração contínua; nada será assinado a partir de compilação local. A etapa ainda não está no fluxo.

### 2.9 Dicas

- **Antivírus:** alguns antivírus (por exemplo, o Kaspersky) bloqueiam os executáveis gerados pelo `cargo`. Se a compilação falhar com "Acesso negado" ou "arquivo em uso", adicione a pasta `target/` do repositório às exclusões.
- **Chaves de IA em desenvolvimento** ficam no mesmo cofre do sistema usado pela versão instalada.
