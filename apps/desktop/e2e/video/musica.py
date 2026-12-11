# SPDX-License-Identifier: GPL-3.0-or-later
# Trilha de fundo do vídeo, sintetizada aqui (sem amostras de terceiros):
# acordes suaves, arpejo dedilhado, baixo, batida leve e chocalho, 104 bpm.
import numpy as np

TAXA = 48000
BPM = 104
BATIDA = 60 / BPM
COMPASSO = 4 * BATIDA

# Dó - Sol - Lá menor - Fá (graus em semitons a partir de Dó 4 = 60)
ACORDES = [[60, 64, 67, 72], [55, 59, 62, 67], [57, 60, 64, 69], [53, 57, 60, 65]]
BAIXOS = [36, 43, 45, 41]


def hz(n):
    return 440.0 * 2 ** ((n - 69) / 12)


def pluck(freq, dur):
    """Karplus-Strong: corda dedilhada."""
    n = int(dur * TAXA)
    p = max(2, int(TAXA / freq))
    buf = np.random.uniform(-1, 1, p)
    out = np.empty(n)
    for i in range(n):
        k = i % p
        out[i] = buf[k]
        buf[k] = 0.996 * 0.5 * (buf[k] + buf[(k + 1) % p])
    env = np.exp(-np.linspace(0, 6, n))
    return out * env


def nota_pluck_cache():
    cache = {}

    def f(n, dur):
        k = (n, round(dur, 3))
        if k not in cache:
            cache[k] = pluck(hz(n), dur)
        return cache[k]

    return f


def gerar(duracao, seed=7):
    np.random.seed(seed)
    final = int(duracao * TAXA)
    n = final + int(2 * COMPASSO * TAXA)  # folga para a última nota; cortada no fim
    pad = np.zeros(n)
    arp = np.zeros(n)
    baixo = np.zeros(n)
    bat = np.zeros(n)
    t_comp = np.arange(int(COMPASSO * TAXA)) / TAXA
    pl = nota_pluck_cache()
    c = 0
    while c * COMPASSO < duracao:
        i0 = int(c * COMPASSO * TAXA)
        ac = ACORDES[c % 4]
        # Acorde: senoides levemente desafinadas, ataque e saída suaves.
        env = np.minimum(1, t_comp / 0.4) * np.minimum(1, (COMPASSO - t_comp) / 0.5)
        s = sum(np.sin(2 * np.pi * hz(m) * t_comp * (1 + d)) for m in ac for d in (-0.0015, 0.0015))
        s = s / (2 * len(ac)) * env
        seg = slice(i0, min(n, i0 + len(s)))
        pad[seg] += s[: seg.stop - seg.start]
        # Baixo: uma nota por tempo, senoide com envelope curto.
        for b in range(4):
            j0 = i0 + int(b * BATIDA * TAXA)
            tt = np.arange(int(BATIDA * TAXA)) / TAXA
            nb = np.sin(2 * np.pi * hz(BAIXOS[c % 4]) * tt) * np.exp(-tt * 3.5)
            sl = slice(j0, min(n, j0 + len(nb)))
            baixo[sl] += nb[: sl.stop - sl.start]
            # Bumbo leve nos tempos 1 e 3, chocalho nos contratempos.
            if b % 2 == 0:
                fk = 90 * np.exp(-tt * 30) + 45
                k = np.sin(2 * np.pi * np.cumsum(fk) / TAXA) * np.exp(-tt * 18)
                bat[sl] += k[: sl.stop - sl.start] * 0.9
            for h in (0.5,):
                h0 = j0 + int(h * BATIDA * TAXA)
                th = np.arange(int(0.06 * TAXA)) / TAXA
                ruido = np.random.uniform(-1, 1, len(th))
                ruido = np.diff(np.concatenate([[0], ruido]))
                ch = ruido * np.exp(-th * 70) * 0.18
                slh = slice(h0, min(n, h0 + len(ch)))
                bat[slh] += ch[: slh.stop - slh.start]
        # Arpejo em colcheias, notas do acorde uma oitava acima.
        ordem = [0, 1, 2, 3, 2, 1, 2, 3]
        for e in range(8):
            j0 = i0 + int(e * BATIDA / 2 * TAXA)
            nota = ac[ordem[e]] + 12
            p = pl(nota, 0.7)
            sl = slice(j0, min(n, j0 + len(p)))
            arp[sl] += p[: sl.stop - sl.start] * (0.9 if e % 2 == 0 else 0.6)
        c += 1
    mix = (0.30 * pad + 0.22 * arp + 0.30 * baixo + 0.35 * bat)[:final]
    # Entrada e saída.
    fade = int(1.5 * TAXA)
    mix[:fade] *= np.linspace(0, 1, fade)
    mix[-int(3 * TAXA):] *= np.linspace(1, 0, int(3 * TAXA))
    mix /= np.max(np.abs(mix)) + 1e-9
    return mix.astype(np.float32)
