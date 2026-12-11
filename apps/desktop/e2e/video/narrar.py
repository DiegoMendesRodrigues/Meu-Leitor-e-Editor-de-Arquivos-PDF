# SPDX-License-Identifier: GPL-3.0-or-later
# Gera a narração do vídeo, uma frase por arquivo, com a API de voz da OpenAI
# (gpt-4o-mini-tts). A chave vem de OPENAI_API_KEY (ambiente ou variável do
# usuário no Windows). Frases já geradas ficam em cache (hash do texto e da voz).
# Uso: python narrar.py [idioma]   (padrão pt-BR)
import hashlib
import json
import os
import subprocess
import sys
import urllib.error
import urllib.request
import wave

AQUI = os.path.dirname(os.path.abspath(__file__))


def chave():
    k = os.environ.get("OPENAI_API_KEY", "")
    if not k and os.name == "nt":
        k = subprocess.run(
            ["powershell.exe", "-NoProfile", "-Command", "[Environment]::GetEnvironmentVariable('OPENAI_API_KEY','User')"],
            capture_output=True, text=True,
        ).stdout.strip()
    if not k:
        raise SystemExit("Defina OPENAI_API_KEY.")
    return k


def falar(k, texto, voz, instrucoes, destino):
    corpo = {"model": "gpt-4o-mini-tts", "voice": voz, "input": texto, "instructions": instrucoes, "response_format": "wav"}
    r = urllib.request.Request(
        "https://api.openai.com/v1/audio/speech",
        data=json.dumps(corpo).encode(),
        headers={"Authorization": "Bearer " + k, "Content-Type": "application/json"},
    )
    for tentativa in range(4):
        try:
            dados = urllib.request.urlopen(r, timeout=120).read()
            break
        except (urllib.error.URLError, TimeoutError) as e:
            if tentativa == 3:
                raise
            print("  nova tentativa:", e)
    open(destino, "wb").write(dados)


def duracao(arq):
    # O WAV da API vem com tamanho "infinito" no cabeçalho; mede pelos bytes.
    with open(arq, "rb") as f:
        dados = f.read()
    i = dados.find(b"data") + 8
    with wave.open(arq) as w:
        taxa, canais, larg = w.getframerate(), w.getnchannels(), w.getsampwidth()
    return (len(dados) - i) / (taxa * canais * larg)


def main():
    idioma = sys.argv[1] if len(sys.argv) > 1 else "pt-BR"
    rot = json.load(open(os.path.join(AQUI, f"roteiro.{idioma}.json"), encoding="utf8"))
    pasta = os.path.join(AQUI, "audio", idioma)
    os.makedirs(pasta, exist_ok=True)
    k = chave()
    saida = []
    for ci, cena in enumerate(rot["cenas"]):
        for fi, frase in enumerate(cena["frases"]):
            # Texto falado: igual à legenda, com as trocas de pronúncia do roteiro.
            falado = frase
            for de, para in rot.get("pronuncia", {}).items():
                falado = falado.replace(de, para)
            h = hashlib.sha1((rot["voz"] + "\n" + rot["instrucoes"] + "\n" + falado).encode()).hexdigest()[:10]
            arq = os.path.join(pasta, f"{ci:02d}_{fi:02d}_{h}.wav")
            if not os.path.exists(arq):
                print("gerando", os.path.basename(arq), frase[:60])
                falar(k, falado, rot["voz"], rot["instrucoes"], arq)
            saida.append({"cena": cena["id"], "frase": fi, "texto": frase, "arquivo": os.path.relpath(arq, AQUI), "duracao": round(duracao(arq), 3)})
    json.dump(saida, open(os.path.join(pasta, "frases.json"), "w", encoding="utf8"), ensure_ascii=False, indent=1)
    print("total:", round(sum(s["duracao"] for s in saida), 1), "s em", len(saida), "frases")


if __name__ == "__main__":
    main()
