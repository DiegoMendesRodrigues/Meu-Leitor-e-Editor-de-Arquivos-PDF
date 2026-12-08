# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project: Meu Leitor e Editor de Arquivos PDF

- Language for end-user: Brazilian Portuguese.
- Timezone: Sao Paulo.
- Developer: Diego Mendes Rodrigues, https://www.linkedin.com/in/diegomendesrodrigues/
- Website: https://meuleitoreeditordepdf.aplicativoia.online/
- Support e-mail: suporte@meuleitoreeditordepdf.aplicativoia.online
- Target platforms: Windows 11, and recent Debian-based Linux (Debian, Ubuntu, Mint) and Fedora.
- Supported PDF formats: .pdf, .fdf, .xfdf, PDF/A-1b, PDF/A-2b, PDF/A-3b.
- Screen style: clean, modern, immersive.

## Guidance files

- Direcionamento.md — full feature list and project directions.
- README.md — purpose, features and technologies (pt-BR); INSTALL.md — production and development setup (pt-BR). Keep both current when features, tools or setup steps change.
- Diretorio 'Apoio' — do not read this directory or its contents.

## Technology choices

See Arquitetura.md (architecture, in pt-BR). Summary: Tauri 2 desktop shell, React + TypeScript UI, Rust core split into crates, PDFium (via pdfium-render) as the PDF engine on one dedicated thread, lopdf for low-level manipulation, Tesseract for OCR, LibreOffice headless (or MS Office on Windows) for Office → PDF. Arquitetura.md also plans qpdf, OpenCV and worker processes; the current code does not use them. The project is open source under GPL-3.0-or-later (decided 2026-12-07): any GPL-3.0-compatible library is allowed, proprietary SDKs are not; Ghostscript (AGPL) is used only as a separate command-line program. Every source file gets an SPDX header `GPL-3.0-or-later`. The app has no backend server: generative AI calls the Claude API, the OpenAI API (ChatGPT) or the DeepSeek API (user's choice, added 2026-12-08) directly with the user's own API key, stored in the OS credential vault (decided 2026-12-07). Open decisions are listed in Arquitetura.md section 11.

## Layout

- `crates/pdf-core/` — Rust PDF core (PDFium via pdfium-render). All PDFium calls run on one dedicated thread (`PdfEngine`); documents never leave it.
- `apps/desktop/` — Tauri 2 app. `src/` is the React/TS UI (all user-facing strings in `src/i18n/pt-BR.json`), `src-tauri/` is the main process (commands, `pdfpage://` page-image protocol, recent files in SQLite).
- Conversion lives in `crates/pdf-core` (`convert`, `export`, `layout`, `import`, `ocr`, `scan`, `archive`). Tesseract, LibreOffice/MS Office, Edge/Chrome and Ghostscript are external programs, used only if installed. Tests that need Office or network are `#[ignore]`d (`cargo test -p pdf-core -- --ignored`).
- Advanced security in `crates/pdf-core`: `security` (true redaction by re-rendering affected pages, sanitize, checks), `sign` (PAdES B-B/B-T/B-LT; A1 .pfx in Rust, Windows certificate store via .NET, tokens via PKCS#11 in `token`; RFC 3161 timestamp and DSS in `longterm`; trust chain checked by the OS), `layers` (removes hidden optional content), `compare`. The timestamp test needs `openssl` (`--ignored`). `tests/dados/teste.pfx` is a throwaway self-signed test certificate (password `teste`).
- AI and accessibility: `pdf-core` has `access` (PDF/UA common checks, auto-tagging, tag edits), `sensitive` (local CPF/CNPJ/card detection) and `standards` (PDF/A and PDF/X checks). The AI client is `apps/desktop/src-tauri/src/ia.rs`: raw HTTP to the Claude Messages API, the OpenAI Responses API (ChatGPT) or the DeepSeek Chat Completions API, as the user picks in the UI (`src/ia/provedor.ts`); one key per provider in the OS credential vault via `keyring`. Answers are simple Markdown rendered by `src/ia/Markdown.tsx`. Read-aloud uses the WebView voices, with `spd-say` as the Linux fallback; Piper with a pt-BR voice is used instead when present in `src-tauri/voz/`.
- UI pieces worth knowing: `componentes/Visualizador.tsx` (document view: header with file actions, footer with navigation, select/hand, Lupa/Ampliar, zoom, layout, reading mode and full screen), `componentes/Lupa.tsx` (magnifier window and lens, drawn from a higher-resolution page image), `componentes/PainelLateral.tsx` (resizable side panel; the "IA" tab hosts `ia/ResultadosIA.tsx`). AI citations `[p. N: "trecho"]` are found in the page text by `ia/localizar.ts` and highlighted in the PDF.
- `scripts/obter-pdfium.{ps1,sh}` — downloads the PDFium binary (chromium/8179, must match pdfium-render's `pdfium_latest`) into `apps/desktop/src-tauri/pdfium/` (git-ignored).

## Development commands

Run from the repo root unless noted. Requires Rust (stable, MSVC on Windows), Node 24 and pnpm.

- Download PDFium (once): `scripts/obter-pdfium.ps1` (Windows) or `scripts/obter-pdfium.sh` (Linux)
- Download bundled fonts (once, ~40 MB): `scripts/obter-fontes.ps1` or `.sh` (list in `scripts/fontes.txt`)
- Download the layout model and ONNX Runtime (once, ~200 MB, used by Word/HTML export): `scripts/obter-modelos.ps1` or `.sh`
- Download the pt-BR neural voice (optional, ~90 MB): `scripts/obter-voz.ps1` or `.sh`
- Install UI deps: `pnpm install` in `apps/desktop`
- Run the app in dev mode: `pnpm tauri dev` in `apps/desktop`
- Rust tests: `cargo test --workspace`
- UI type check: `pnpm typecheck` in `apps/desktop`
- Installers: `pnpm tauri build` in `apps/desktop`

On this Windows machine, Kaspersky blocks executables produced by cargo unless the `target` folder is excluded.