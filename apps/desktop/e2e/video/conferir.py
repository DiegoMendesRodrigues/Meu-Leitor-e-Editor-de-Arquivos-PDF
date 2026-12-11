# SPDX-License-Identifier: GPL-3.0-or-later
# Transcreve cada frase narrada (whisper-1) e mostra lado a lado com o roteiro,
# para conferir pronúncia e palavras trocadas. Uso: python conferir.py [idioma]
import json
import os
import sys
import urllib.request
import uuid

from narrar import AQUI, chave


def transcrever(k, arq, idioma):
    limite = uuid.uuid4().hex
    partes = []
    for nome, valor in (("model", "whisper-1"), ("language", idioma.split("-")[0]), ("response_format", "text")):
        partes.append(f'--{limite}\r\nContent-Disposition: form-data; name="{nome}"\r\n\r\n{valor}\r\n'.encode())
    partes.append(f'--{limite}\r\nContent-Disposition: form-data; name="file"; filename="a.wav"\r\nContent-Type: audio/wav\r\n\r\n'.encode() + open(arq, "rb").read() + b"\r\n")
    partes.append(f"--{limite}--\r\n".encode())
    r = urllib.request.Request(
        "https://api.openai.com/v1/audio/transcriptions",
        data=b"".join(partes),
        headers={"Authorization": "Bearer " + k, "Content-Type": f"multipart/form-data; boundary={limite}"},
    )
    return urllib.request.urlopen(r, timeout=120).read().decode().strip()


idioma = sys.argv[1] if len(sys.argv) > 1 else "pt-BR"
k = chave()
for f in json.load(open(os.path.join(AQUI, "audio", idioma, "frases.json"), encoding="utf8")):
    print("R:", f["texto"])
    print("O:", transcrever(k, os.path.join(AQUI, f["arquivo"]), idioma))
