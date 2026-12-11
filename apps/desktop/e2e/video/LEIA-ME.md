# Vídeo de apresentação

Scripts que produzem o vídeo de apresentação da página inicial do site
(`website/public_html/assets/video/apresentacao-<idioma>.mp4`, com capa `.jpg`;
as legendas vão embutidas na imagem). Há vídeos nos seis idiomas da
interface: `pt-BR`, `pt-PT`, `en`, `es`, `fr` e `de`. Requer Python 3 com `pillow`, `numpy`, `reportlab`,
`pypdfium2` e `imageio-ffmpeg`
(`pip install pillow numpy reportlab pypdfium2 imageio-ffmpeg`).

1. **Documentos de exemplo** (fictícios, no idioma do vídeo; textos em
   `textos_docs.py`): `python gerar_relatorio.py <idioma>` e
   `python gerar_docs.py <idioma>` criam `docs/<idioma>/`.
2. **Capturas** (1600 × 1050; pt-BR em `cap/`, os demais em `cap/<idioma>/`;
   ficam fora do git, como `audio/`, `docs/` e `saida/`):
   `python capturar.py <idioma> [cena ...]`, no Windows, com o aplicativo
   compilado (`target/release`), o `tauri-driver` instalado e `NATIVE_DRIVER`
   apontando para o msedgedriver da versão do WebView2. O script copia os
   documentos para `C:\Users\Public\Documents\<pasta>`, abre o aplicativo com
   `MEU_LEITOR_PDF_TESTE=1` (recentes só na memória), troca o idioma da
   interface, percorre as cenas (passos em `passos/`, comandos de `wd.py`,
   diálogos nativos por `janelas.ps1`) e no fim devolve o idioma que estava.
   A cena de IA usa um modelo local (`ollama serve` com o llama3.1). Use só os
   documentos de exemplo: nada da conta, dos recentes, dos modelos de
   assinatura ou da nuvem de quem grava pode aparecer.
3. **Narração**: `python narrar.py <idioma>` lê `roteiro.<idioma>.json` e gera
   uma faixa por frase com a OpenAI (`gpt-4o-mini-tts`), usando a variável
   `OPENAI_API_KEY`. As faixas ficam em cache em `audio/` e só as frases
   alteradas são geradas de novo. `python conferir.py <idioma>` transcreve as
   faixas e compara com o roteiro.
4. **Montagem**: `python montar.py <idioma>` junta capturas, câmera, títulos,
   cursor, destaques, legendas embutidas, narração e trilha (`musica.py`, gerada
   aqui mesmo) em `saida/<idioma>/` (MP4 H.264 + AAC, `.srt`, `.vtt` e capa).
   `python montar.py <idioma> --previa 12 30` grava só esses quadros, para
   conferir. O que aparece em cada frase está em `cenas.py` (coordenadas das
   capturas em pt-BR; `AJUSTES` corrige o que muda de lugar em outro idioma).
   Os textos que aparecem na tela ficam em `rotulos`, no roteiro do idioma.
   Com `--sem-legendas`, a legenda não é desenhada na imagem e o resultado vai
   para `saida/<idioma>/site/`: é a versão do site.
5. **Publicação**: monte com `--sem-legendas` e copie `apresentacao-<idioma>.mp4`,
   `.jpg` e `.vtt` de `saida/<idioma>/site/` para
   `website/public_html/assets/video/`. A página usa o `.vtt` como faixa de
   legendas, ligada de início, e o visitante a oculta ou exibe no botão
   Legendas abaixo do vídeo ou no menu do player. A página usa o vídeo do idioma do
   visitante; se faltar, francês e alemão usam o vídeo em inglês e os demais,
   o de pt-BR, com um aviso.

Para outro idioma: acrescente os textos em `textos_docs.py`, traduza o roteiro
(`roteiro.<idioma>.json`, com as mesmas cenas e o mesmo número de frases) e
repita os passos 1 a 5.
