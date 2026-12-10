# SPDX-License-Identifier: GPL-3.0-or-later
"""Converte as capturas do Manual do usuário (PNG) para WebP, bem menores.

Uso (na raiz): python scripts/otimizar-manual.py
Rodado por `pnpm manual:capturas`, depois de e2e/capturar-manual.mjs.
Requer o Pillow (pip install pillow).
"""

from pathlib import Path

from PIL import Image

PASTA = Path(__file__).resolve().parent.parent / "apps/desktop/public/manual/img"

for png in sorted(PASTA.rglob("*.png")):
    destino = png.with_suffix(".webp")
    with Image.open(png) as img:
        img.convert("RGB").save(destino, "WEBP", quality=82, method=6)
    png.unlink()
    print(f"{destino.relative_to(PASTA)}: {destino.stat().st_size // 1024} KB")
