"""Desenha o ícone do app: `python instalador/icone.py`. Gera icone.ico, icone.res e o PNG da janela."""
import math, struct, zlib, pathlib

AQUI = pathlib.Path(__file__).parent
ASSETS = AQUI.parent / "crates/app/assets"
FUNDO, LARANJA, AZUL = (0x1B, 0x1D, 0x22), (0xF7, 0x8F, 0x1E), (0x3B, 0x8E, 0xF0)


def curva(desvio, fase):
    return [(x / 60, 0.5 + desvio + 0.2 * math.sin(x / 60 * 5.2 + fase)) for x in range(10, 51)]


def dist(p, linha):
    d = 9.0
    for a, b in zip(linha, linha[1:]):
        vx, vy = b[0] - a[0], b[1] - a[1]
        t = max(0, min(1, ((p[0] - a[0]) * vx + (p[1] - a[1]) * vy) / (vx * vx + vy * vy)))
        d = min(d, math.hypot(p[0] - a[0] - t * vx, p[1] - a[1] - t * vy))
    return d


def desenha(n):
    azul, laranja, px = curva(0.07, 0.0), curva(-0.05, 0.35), 1 / n
    cobre = lambda d: max(0.0, min(1.0, 0.5 - d / px))
    linhas = []
    for y in range(n):
        linha = []
        for x in range(n):
            p = ((x + 0.5) / n, (y + 0.5) / n)
            q = [max(abs(c - 0.5) - 0.29, 0) for c in p]
            cor, alfa = list(FUNDO), cobre(math.hypot(*q) - 0.19)
            for tinta, l in ((AZUL, azul), (LARANJA, laranja)):
                k = cobre(dist(p, l) - max(0.045, 0.8 * px))
                cor = [c + (t - c) * k for c, t in zip(cor, tinta)]
            linha.append((*[round(c) for c in cor], round(alfa * 255)))
        linhas.append(linha)
    return linhas


def png(img):
    n = len(img)
    cru = b"".join(b"\0" + b"".join(bytes(p) for p in l) for l in img)
    bloco = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    cab = struct.pack(">IIBBBBB", n, n, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + bloco(b"IHDR", cab) + bloco(b"IDAT", zlib.compress(cru, 9)) + bloco(b"IEND", b"")


def bmp(img):
    n = len(img)
    corpo = b"".join(bytes((p[2], p[1], p[0], p[3])) for l in reversed(img) for p in l)
    mascara = bytes(((n + 31) // 32) * 4 * n)
    return struct.pack("<IiiHHIIiiII", 40, n, n * 2, 1, 32, 0, len(corpo) + len(mascara), 0, 0, 0, 0) + corpo + mascara


def recurso(tipo, nome, dados):
    cab = struct.pack("<IIHHHHIHHII", len(dados), 32, 0xFFFF, tipo, 0xFFFF, nome, 0, 0x1030, 0, 0, 0)
    return cab + dados + bytes(-len(dados) % 4)


tamanhos = [16, 24, 32, 48, 64, 256]
imagens = [desenha(n) for n in tamanhos]
dados = [png(i) if len(i) == 256 else bmp(i) for i in imagens]
entrada = lambda n, d: struct.pack("<BBBBHHI", n % 256, n % 256, 0, 0, 1, 32, len(d))
ico, pos = struct.pack("<HHH", 0, 1, len(dados)), 6 + 16 * len(dados)
for n, d in zip(tamanhos, dados):
    ico += entrada(n, d) + struct.pack("<I", pos)
    pos += len(d)
(AQUI / "icone.ico").write_bytes(ico + b"".join(dados))
res = struct.pack("<IIHHHHIHHII", 0, 32, 0xFFFF, 0, 0xFFFF, 0, 0, 0, 0, 0, 0)
grupo = struct.pack("<HHH", 0, 1, len(dados))
for i, (n, d) in enumerate(zip(tamanhos, dados), 1):
    res += recurso(3, i, d)
    grupo += entrada(n, d) + struct.pack("<H", i)
(AQUI / "icone.res").write_bytes(res + recurso(14, 1, grupo))
(ASSETS / "icone.png").write_bytes(dados[-1])
