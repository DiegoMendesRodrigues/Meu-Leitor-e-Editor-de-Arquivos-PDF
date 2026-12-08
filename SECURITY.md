# Política de segurança

## Versões com correções de segurança

| Versão | Recebe correções |
| ------ | ---------------- |
| 1.x    | Sim              |
| < 1.0  | Não              |

Recomendamos sempre a versão mais recente, publicada em [GitHub Releases](https://github.com/DiegoMendesRodrigues/Meu-Leitor-e-Editor-de-Arquivos-PDF/releases). O aplicativo avisa quando há uma versão nova.

## Como relatar uma vulnerabilidade

**Não abra uma issue pública** para relatar uma falha de segurança.

Envie um e-mail para **<suporte@meuleitoreeditordepdf.aplicativoia.online>** com o assunto começando por `[SEGURANÇA]` e, se possível:

- a versão do aplicativo e o sistema operacional;
- a descrição da falha e o impacto esperado;
- os passos para reproduzir e, quando fizer sentido, um PDF de exemplo (sem dados pessoais reais);
- se a falha já é pública ou conhecida por terceiros.

Você receberá uma confirmação em até **5 dias úteis**. Manteremos você informado sobre a análise e a correção, e combinaremos a data de divulgação. Com a sua permissão, o crédito pela descoberta aparece nas notas da versão que trouxer a correção.

## Escopo

Interessam especialmente:

- arquivos PDF, FDF ou XFDF que travam, corrompem memória ou executam código ao serem abertos;
- tarjas (redação) que deixam o conteúdo original recuperável;
- falhas na assinatura digital ou na verificação de assinaturas e carimbos do tempo;
- vazamento das chaves de API guardadas no cofre de credenciais do sistema;
- envio de dados à IA sem o consentimento do usuário;
- falhas na atualização automática (pacotes não assinados aceitos, por exemplo).

Falhas em programas de terceiros (PDFium, Tesseract, Ghostscript, LibreOffice) devem também ser relatadas aos respectivos projetos; avise-nos para atualizarmos a versão incluída.
