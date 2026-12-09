# Como contribuir

Obrigado pelo interesse em melhorar o **Meu Leitor e Editor de Arquivos PDF**! Toda ajuda é bem-vinda: relatos de erros, sugestões, traduções de textos, testes e código.

Ao participar, você concorda em seguir o [Código de Conduta](CODE_OF_CONDUCT.md).

## Relatar erros e sugerir melhorias

- Procure antes nas [issues](https://github.com/DiegoMendesRodrigues/Meu-Leitor-e-Editor-de-Arquivos-PDF/issues) se o assunto já foi tratado.
- Para erros, informe a versão do aplicativo, o sistema operacional e os passos para reproduzir. Se puder, anexe um PDF de exemplo **sem dados pessoais**.
- Falhas de segurança **não** devem ser relatadas em issues públicas: veja o [SECURITY.md](SECURITY.md).

## Preparar o ambiente

Siga o [INSTALL.md](INSTALL.md), seção de desenvolvimento. Em resumo: Rust estável, Node 24 e pnpm; baixe o PDFium e os demais componentes com os scripts de `scripts/`; rode `pnpm install` e `pnpm tauri dev` em `apps/desktop`.

## Enviar alterações

1. Faça um fork e crie um branch a partir do `master`.
2. Mantenha cada pull request focado em um assunto.
3. Antes de enviar, rode na raiz e em `apps/desktop`:
   - `cargo test --workspace`
   - `pnpm typecheck`
   - `pnpm test`
4. Descreva no pull request o que mudou e como testou. A CI roda os testes no Windows, Ubuntu e Fedora.

## Convenções do projeto

- **Idioma:** todo texto visto pelo usuário é em português do Brasil e fica em `apps/desktop/src/i18n/pt-BR.json`. Comentários e mensagens de commit também em português.
- **Licença:** cada arquivo de código começa com `SPDX-License-Identifier: GPL-3.0-or-later`. Ao contribuir, você aceita licenciar sua contribuição sob a GPL-3.0-or-later.
- **Dependências:** só bibliotecas compatíveis com a GPL-3.0; SDKs proprietários não são aceitos. Programas sob AGPL (como o Ghostscript) só como processo separado. Ao incluir uma dependência, rode `python scripts/gerar-licencas.py` para atualizar o `THIRD_PARTY_LICENSES`.
- **PDFium:** todas as chamadas passam pelo processo do motor (`crates/pdf-core`); nada de PDFium em outras threads.
- **Privacidade:** nenhum dado do usuário sai do computador sem o consentimento explícito dele.
- **Estilo:** `cargo fmt` e `cargo clippy` no Rust; TypeScript estrito na interface.
- **Documentação:** atualize o README.md e o INSTALL.md quando mudar funções, ferramentas ou passos de instalação.

## Dúvidas

Escreva para <suporte@meuleitoreeditordepdf.aplicativoia.online>.
