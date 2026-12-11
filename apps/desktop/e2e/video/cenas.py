# SPDX-License-Identifier: GPL-3.0-or-later
# Roteiro visual do vídeo: que captura aparece em cada frase, para onde a câmera
# vai, o que é destacado e por onde o cursor passa. Coordenadas em pixels das
# capturas (1600 x 1050). Câmera: (centro x, centro y, zoom), 1 = tela inteira.
# "frase": índice da frase da cena em que a tomada começa; "atraso": segundos
# depois do início dessa frase. Destaques e cursor usam frações da tomada (0 a 1).
# Textos "@chave" vêm de "rotulos" no roteiro do idioma. Capturas de outro idioma
# ficam em cap/<idioma>/; AJUSTES corrige o que muda de lugar nelas.
import copy
import json
import os
INTEIRA = (800, 525, 1.0)

CENAS = {
    "abertura": [
        {"tipo": "cartao_urgente", "frase": 0},
        {"tipo": "cartao_logo", "frase": 2},
        {"img": "inicio", "frase": 2, "atraso": 4.6, "cam": [(800, 525, 1.25), INTEIRA]},
    ],
    "editar": [
        {"img": "editar1", "frase": 0, "cam": [INTEIRA, (800, 560, 1.5)],
         "destaques": [((318, 582, 1290, 628), 0.45, 1.0)]},
        {"img": "editar1", "frase": 1, "cam": [(400, 330, 2.0), (400, 330, 2.0)],
         "cursor": [(0.0, 700, 600), (0.45, 75, 135, "clique"), (1.0, 75, 135)]},
        {"img": "editar2", "frase": 1, "atraso": 3.2, "cam": [(800, 540, 1.35), (800, 450, 1.9)],
         "destaques": [((448, 325, 1152, 415), 0.35, 1.0)]},
        {"img": "editar3", "frase": 2, "cam": [(800, 560, 1.45), (805, 590, 1.55)],
         "destaques": [((318, 582, 1290, 628), 0.1, 1.0)], "selo": ("@corrigido", (1130, 720), 0.2)},
    ],
    "organizar": [
        {"img": "organizar1", "frase": 0, "cam": [(780, 380, 1.25), (760, 340, 1.4)]},
        {"img": "organizar2", "frase": 1, "cam": [(760, 340, 1.4), (760, 330, 1.45)],
         "cursor": [(0.0, 900, 300), (0.25, 300, 35, "clique"), (0.6, 120, 35, "clique"), (1.0, 120, 35)],
         "destaques": [((418, 158, 602, 438), 0.3, 1.0), ((816, 158, 1000, 438), 0.3, 1.0)]},
    ],
    "converter": [
        {"img": "criar", "frase": 0, "cam": [(1000, 525, 1.3), (1020, 525, 1.4)],
         "fichas": ("@fichas_criar", (1340, 300), 0.25)},
        {"img": "exportar", "frase": 1, "cam": [(1000, 525, 1.35), (1000, 500, 1.6)],
         "fichas": ("@fichas_exportar", (1340, 300), 0.2)},
        {"img": "aba-converter", "frase": 2, "cam": [(700, 380, 1.5), (560, 260, 2.1)],
         "destaques": [((392, 95, 625, 180), 0.25, 1.0)]},
    ],
    "ocr": [
        {"img": "ocr0", "frase": 0, "cam": [(1000, 600, 1.2), (1000, 560, 1.45)]},
        {"img": "ocr1", "frase": 1, "cam": [(800, 525, 1.2), (800, 500, 1.6)]},
        {"img": "ocr2", "frase": 1, "atraso": 2.6, "cam": [(800, 525, 1.6), (800, 520, 1.9)]},
        {"img": "ocr3", "frase": 2, "cam": [(1000, 520, 1.15), (1000, 430, 1.75)],
         "destaques": [((1062, 486, 1116, 512), 0.35, 1.0), ((1048, 280, 1566, 342), 0.35, 1.0)]},
    ],
    "assinar": [
        {"img": "form2", "frase": 0, "cam": [(800, 600, 1.15), (800, 640, 1.35)]},
        {"img": "assinar1", "frase": 1, "cam": [(800, 525, 1.3), (800, 520, 1.75)],
         "destaques": [((450, 490, 1150, 562), 0.4, 1.0)]},
        {"img": "assinar2", "frase": 1, "atraso": 3.1, "cam": [(830, 700, 1.4), (935, 860, 2.4)]},
        {"img": "certificado", "frase": 2, "cam": [(800, 400, 1.4), (800, 560, 1.4)],
         "destaques": [((450, 238, 1150, 282), 0.15, 0.6), ((450, 750, 1150, 794), 0.6, 1.0)]},
    ],
    "seguranca": [
        {"img": "tarja1", "frase": 0, "cam": [(800, 560, 1.2), (720, 660, 1.65)],
         "destaques": [((712, 664, 1048, 770), 0.5, 1.0)],
         "cursor": [(0.0, 1300, 500), (0.7, 1455, 237, "clique"), (1.0, 1455, 237)]},
        {"img": "tarja2", "frase": 1, "cam": [(720, 660, 1.65), (730, 670, 1.8)],
         "selo": ("@removido", (870, 830), 0.15)},
        {"img": "senha", "frase": 2, "cam": [(800, 525, 1.3), (800, 520, 1.8)]},
        {"img": "higienizar", "frase": 2, "atraso": 4.2, "cam": [(800, 525, 1.4), (800, 520, 1.9)]},
    ],
    "ia": [
        {"img": "ia1", "frase": 0, "cam": [INTEIRA, (330, 640, 1.65)],
         "cursor": [(0.0, 900, 700), (0.35, 190, 836, "clique"), (1.0, 190, 836)]},
        {"img": "ia1", "frase": 1, "cam": [(330, 380, 2.0), (300, 330, 2.3)],
         "destaques": [((95, 262, 440, 298), 0.15, 1.0)]},
        {"img": "ia2", "frase": 2, "cam": [(800, 560, 1.15), (760, 560, 1.25)],
         "cursor": [(0.0, 600, 900), (0.3, 301, 808, "clique"), (1.0, 301, 808)],
         "destaques": [((284, 796, 320, 820), 0.3, 1.0), ((1170, 468, 1212, 490), 0.45, 1.0)]},
    ],
    "nuvem": [
        {"img": "inicio", "frase": 0, "cam": [(1100, 420, 1.3), (1340, 430, 1.9)],
         "destaques": [((1132, 375, 1550, 488), 0.2, 1.0)],
         "fichas": ("@fichas_nuvem", (300, 380), 0.3)},
        {"img": "versoes", "frase": 1, "cam": [(560, 420, 1.6), (420, 380, 2.1)],
         "destaques": [((84, 300, 452, 470), 0.3, 1.0)]},
    ],
    "fim": [
        {"tipo": "cartao_fim", "frase": 0},
    ],
}

TITULOS_ORDEM = ["editar", "organizar", "converter", "ocr", "assinar", "seguranca", "ia", "nuvem"]


# (cena, índice da tomada) -> campos que substituem os de CENAS nesse idioma.
AJUSTES = {
    "en": {},
    "es": {},
    # Número de segurança social mais comprido.
    "fr": {("seguranca", 0): {"destaques": [((712, 664, 1100, 770), 0.5, 1.0)]}},
    # A página rolou ~50 px a mais na captura da tarja.
    "de": {("seguranca", 0): {"cam": [(800, 560, 1.2), (720, 711, 1.65)], "destaques": [((626, 716, 1051, 822), 0.5, 1.0)]}},
    # IBAN português comprido: enquadramento mais aberto para caber a tarja inteira.
    "pt-PT": {("seguranca", 0): {"cam": [(800, 560, 1.2), (790, 660, 1.5)], "destaques": [((712, 664, 1197, 770), 0.5, 1.0)]},
              ("seguranca", 1): {"cam": [(790, 660, 1.5), (800, 670, 1.6)]}},
}


def cenas_para(idioma):
    c = copy.deepcopy(CENAS)
    for (cena, i), campos in AJUSTES.get(idioma, {}).items():
        c[cena][i].update(campos)
    # A resposta da IA muda a cada idioma: capturar.py grava onde ficaram o botão
    # de resumo, a citação clicada e o trecho destacado no PDF.
    arq = os.path.join(os.path.dirname(os.path.abspath(__file__)), "cap", idioma, "pos.json")
    if idioma != "pt-BR" and os.path.exists(arq):
        pos = json.load(open(arq))
        centro = lambda r: ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
        folga = lambda r, m=4: (r[0] - m, r[1] - m, r[2] + m, r[3] + m)
        if pos.get("resumir"):
            x, y = centro(pos["resumir"])
            c["ia"][0]["cursor"] = [(0.0, 900, 700), (0.35, x, y, "clique"), (1.0, x, y)]
        if pos.get("citacao"):
            x, y = centro(pos["citacao"])
            c["ia"][2]["cursor"] = [(0.0, 600, 900), (0.3, x, y, "clique"), (1.0, x, y)]
            d = [(folga(pos["citacao"]), 0.3, 1.0)]
            if pos.get("destaque"):
                d.append((folga(pos["destaque"]), 0.45, 1.0))
            c["ia"][2]["destaques"] = d
    return c
