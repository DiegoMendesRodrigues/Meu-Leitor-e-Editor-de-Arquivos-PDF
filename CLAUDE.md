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
- Diretorio 'Apoio' — do not read this directory or its contents.

## Technology choices

See Arquitetura.md (architecture, in pt-BR). Summary: Tauri 2 desktop shell, React + TypeScript UI, Rust core split into crates, PDFium (via pdfium-render) as the PDF engine in isolated worker processes, lopdf + qpdf for low-level manipulation, Tesseract + OpenCV for OCR, LibreOffice headless for Office → PDF. The project is open source under GPL-3.0-or-later (decided 2026-12-07): any GPL-3.0-compatible library is allowed, proprietary SDKs are not; Ghostscript (AGPL) is used only as a separate command-line program. Every source file gets an SPDX header `GPL-3.0-or-later`. The app has no backend server: generative AI calls the Claude API directly with the user's own API key, stored in the OS credential vault (decided 2026-12-07). Open decisions are listed in Arquitetura.md section 11.

## Development commands

No source code exists yet, so there are no build, test, or lint commands. Once the project is scaffolded, add the corresponding commands here.