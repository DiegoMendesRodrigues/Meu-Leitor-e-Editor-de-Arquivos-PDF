# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project: Meu Leitor e Editor de Arquivos PDF

- Language for end-user: Brazilian Portuguese is the reference; the UI also ships in pt-PT, English, Spanish, French and German (opens in the OS language, falling back to English).
- Timezone: Sao Paulo.
- Developer: Diego Mendes Rodrigues, https://www.linkedin.com/in/diegomendesrodrigues/
- Website: https://meuleitoreeditordepdf.aplicativoia.online/
- Support e-mail: suporte@meuleitoreeditordepdf.aplicativoia.online
- Target platforms: Windows 11, and recent Debian-based Linux (Debian, Ubuntu, Mint) and Fedora.
- Public version 1.0.0 (2026-12-08). Downloads: GitHub Releases only (no Flatpak); also winget on Windows.
- Supported PDF formats: .pdf, .fdf, .xfdf, PDF/A-1b, PDF/A-2b, PDF/A-3b.
- Screen style: clean, modern, immersive.

## Guidance files

- Direcionamento.md — full feature list and project directions.
- README.md — purpose, features and technologies (pt-BR); INSTALL.md — production and development setup (pt-BR). Keep both current when features, tools or setup steps change.
- Diretorio 'Apoio' — do not read this directory or its contents.

## Technology choices

See Arquitetura.md (architecture, in pt-BR). Summary: Tauri 2 desktop shell, React + TypeScript UI, Rust core split into crates, PDFium (via pdfium-render) as the PDF engine on one dedicated thread, lopdf for low-level manipulation, Tesseract for OCR, LibreOffice headless (or MS Office on Windows) for Office → PDF. Arquitetura.md also plans qpdf, OpenCV and worker processes; the current code does not use them. The project is open source under GPL-3.0-or-later (decided 2026-12-07): any GPL-3.0-compatible library is allowed, proprietary SDKs are not; Ghostscript (AGPL) is used only as a separate command-line program. Every source file gets an SPDX header `GPL-3.0-or-later`. The app has no backend server: generative AI calls the Claude API, the OpenAI API (ChatGPT) or the DeepSeek API (user's choice, added 2026-12-08) directly with the user's own API key, stored in the OS credential vault (decided 2026-12-07). Open decisions are listed in Arquitetura.md section 11.

## Layout

- `crates/pdf-core/` — Rust PDF core (PDFium via pdfium-render). Inside a process, all PDFium calls run on one dedicated thread (`PdfEngine`). The app uses `remote::RemoteEngine`: one worker process per open document (the app's own exe started with `--motor-pdf`, which calls `remote::serve()`), plus one general worker; a crash or hang closes only that document (`documento-perdido` event). New engine methods must be added to the `metodos_documento!` list in `remote.rs`, and their argument/return types must be serde both ways. `src/bin/pdf-worker.rs` is the worker used by tests.
- `apps/desktop/` — Tauri 2 app. `src/` is the React/TS UI (user-facing strings in `src/i18n/<lang>.json`; pt-BR is the reference and `t()` falls back to it; every new key goes into all six files, and `src/i18n/paridade.test.ts` checks keys and `{params}` match), `src-tauri/` is the main process (commands, `pdfpage://` page-image protocol, recent files in SQLite).
- Conversion lives in `crates/pdf-core` (`convert`, `export`, `layout`, `import`, `ocr`, `scan`, `archive`). Tesseract, Ghostscript and qpdf (repairs PDFs PDFium rejects) are separate programs: bundled in the Windows installer (`scripts/obter-{tesseract,ghostscript,qpdf}.ps1`, found first via `import::set_bundled_dirs`) and deb/rpm dependencies on Linux. LibreOffice/MS Office and Edge/Chrome are used only if installed. Tests that need Office or network are `#[ignore]`d (`cargo test -p pdf-core -- --ignored`).
- Advanced security in `crates/pdf-core`: `security` (true redaction by re-rendering affected pages, sanitize, checks), `sign` (PAdES B-B/B-T/B-LT; A1 .pfx in Rust, Windows certificate store via .NET, tokens via PKCS#11 in `token`; RFC 3161 timestamp and DSS in `longterm`; trust chain checked by the OS), `layers` (removes hidden optional content), `compare`. The timestamp test needs `openssl` (`--ignored`). `tests/dados/teste.pfx` is a throwaway self-signed test certificate (password `teste`).
- AI and accessibility: `pdf-core` has `access` (PDF/UA common checks, auto-tagging, tag edits), `sensitive` (local CPF/CNPJ/card detection) and `standards` (PDF/A and PDF/X checks). The AI client is `apps/desktop/src-tauri/src/ia.rs`: raw HTTP to the Claude Messages API, the OpenAI Responses API (ChatGPT) or the DeepSeek Chat Completions API, as the user picks in the UI (`src/ia/provedor.ts`); one key per provider in the OS credential vault via `keyring`. Answers are simple Markdown rendered by `src/ia/Markdown.tsx`. A local model (Ollama or another OpenAI-compatible chat server on a loopback address) is the "local" provider; AI answers follow the UI language. Read-aloud uses Piper with a pt-BR voice from `src-tauri/voz/` (bundled), with the WebView voices as fallback; speech-dispatcher is not used.
- UI pieces worth knowing: `edicao/FaixaOpcoes.tsx` (the ribbon: tabs Início/Comentar/Editar/Páginas/Converter/Proteger/Ferramentas, also exports the `Dialogo` and `Acao` types), `componentes/Visualizador.tsx` (document view: ribbon on top, footer with navigation, select/hand, Lupa/Ampliar, zoom, layout, reading mode and full screen), `componentes/Lupa.tsx` (magnifier window and lens, drawn from a higher-resolution page image), `componentes/PainelLateral.tsx` (resizable side panel; the "IA" tab hosts `ia/ResultadosIA.tsx`). AI citations `[p. N: "trecho"]` are found in the page text by `ia/localizar.ts` and highlighted in the PDF.
- ET 4.x features in `src-tauri/src`: `versoes.rs` (version history, SHA-256 checked copies, restores never delete), `relatorios.rs` (multi-PDF AI reports: SQLite FTS5 index, text sent is always re-read from the index, citations validated), `traducao.rs` (translation by blocks with glossary and translation memory; `pdf-core` `content::translate` writes a new file), `nuvem.rs` (OneDrive/Google Drive/Dropbox with OAuth PKCE on a 127.0.0.1 loopback, refresh token in the OS vault; local files linked to the remote version and uploads check it, so nothing is ever overwritten). Cloud client ids are compile-time env vars `MEU_LEITOR_{ONEDRIVE,GOOGLE,DROPBOX}_CLIENT_ID` (+ `MEU_LEITOR_GOOGLE_CLIENT_SECRET`), see INSTALL.md 2.9.
- Files passed on the command line (file association) open at start; `tauri-plugin-single-instance` forwards later ones to the running window (`abrir-arquivos` event). Linux .desktop template in `src-tauri/linux/` (`%F`).
- User manual: static HTML in `apps/desktop/public/manual/` in the six UI languages (`index.html` is pt-BR, others `index.<lang>.html`; screenshots in `img/*.webp` for pt-BR and `img/<lang>/` for the rest), opened in the UI language in its own window by `src/manual/abrirManual.ts` (capability `manual.json`). Keep it current when features change; regenerate screenshots (all six languages; `IDIOMAS=en,de` limits) with `pnpm manual:capturas` (WebDriver script `e2e/capturar-manual.mjs` + `scripts/otimizar-manual.py`). `MEU_LEITOR_PDF_TESTE=1` keeps recents in memory (used by e2e and captures).
- `scripts/obter-pdfium.{ps1,sh}` — downloads the PDFium binary (chromium/8179, must match pdfium-render's `pdfium_latest`) into `apps/desktop/src-tauri/pdfium/` (git-ignored).

## Development commands

Run from the repo root unless noted. Requires Rust (stable, MSVC on Windows), Node 24 and pnpm.

- Download PDFium (once): `scripts/obter-pdfium.ps1` (Windows) or `scripts/obter-pdfium.sh` (Linux)
- Download bundled fonts (once, ~40 MB): `scripts/obter-fontes.ps1` or `.sh` (list in `scripts/fontes.txt`)
- Download the layout model and ONNX Runtime (once, ~200 MB, used by Word/HTML export): `scripts/obter-modelos.ps1` or `.sh`
- Download the pt-BR neural voice (~90 MB, bundled in installers): `scripts/obter-voz.ps1` or `.sh`
- Windows only, bundled in the installer (need 7-Zip): `scripts/obter-tesseract.ps1`, `scripts/obter-ghostscript.ps1`, `scripts/obter-qpdf.ps1`
- veraPDF for the PDF/A test (needs Java 11+): `sh scripts/obter-verapdf.sh`, then `VERAPDF=.verapdf/verapdf cargo test -p pdf-core --test verapdf -- --ignored`
- Install UI deps: `pnpm install` in `apps/desktop`
- Run the app in dev mode: `pnpm tauri dev` in `apps/desktop`
- Rust tests: `cargo test --workspace`
- UI type check and unit tests: `pnpm typecheck` and `pnpm test` (Vitest) in `apps/desktop`
- End-to-end tests: `pnpm test:e2e` in `apps/desktop` against a built app (`APP=...`; needs `tauri-driver`, and `NATIVE_DRIVER` pointing to msedgedriver on Windows)
- Installers: `pnpm tauri build` in `apps/desktop`
- Release: bump the version in root `Cargo.toml` and `apps/desktop/package.json`, then push a `vX.Y.Z` tag; `.github/workflows/release.yml` publishes to GitHub Releases (the download page) with the signed `latest.json` for the Tauri updater (secrets `TAURI_SIGNING_PRIVATE_KEY` and `_PASSWORD`); `winget.yml` submits `winget/` manifests if `WINGET_TOKEN` is set.
- After changing dependencies or bundled components: `python scripts/gerar-licencas.py` regenerates `THIRD_PARTY_LICENSES`.

On this Windows machine, Kaspersky blocks executables produced by cargo unless the `target` folder is excluded.