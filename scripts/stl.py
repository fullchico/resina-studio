#!/usr/bin/env python3
"""Operações em STL binário. Também serve de biblioteca para outros scripts.

  stl.py info    a.stl
  stl.py escalar a.stl saida.stl 0.75
  stl.py girar   a.stl saida.stl z 90
  stl.py juntar  saida.stl a.stl b.stl ...
  stl.py separar a.stl pasta/ [volume_minimo_ml]

Precisa de numpy; info e separar também usam scipy.
"""
import sys
from pathlib import Path

import numpy as np

TIPO = np.dtype([("n", "<f4", 3), ("v", "<f4", (3, 3)), ("a", "<u2")])


def ler(caminho):
    """Triângulos em mm, no formato (n, 3, 3)."""
    dados = Path(caminho).read_bytes()
    n = int.from_bytes(dados[80:84], "little")
    if len(dados) < 84 or len(dados) != 84 + 50 * n:
        raise SystemExit(f"{caminho}: não é um STL binário íntegro.")
    return np.frombuffer(dados, TIPO, n, 84)["v"].astype(float)


def gravar(caminho, tris):
    caminho = Path(caminho)
    if caminho.exists():
        raise SystemExit(f"{caminho} já existe. Escolha outro nome.")
    d = np.zeros(len(tris), TIPO)
    d["v"] = tris
    n = np.cross(tris[:, 1] - tris[:, 0], tris[:, 2] - tris[:, 0])
    d["n"] = n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-20)
    caminho.write_bytes(bytes(80) + len(d).to_bytes(4, "little") + d.tobytes())


def volume(tris):
    """Volume em ml. Cascas sobrepostas contam duas vezes."""
    return float(np.einsum("ij,ij->", tris[:, 0], np.cross(tris[:, 1], tris[:, 2])) / 6000)


def _indices(tris):
    _, i = np.unique(tris.reshape(-1, 3) + 0.0, axis=0, return_inverse=True)
    return i.reshape(-1, 3)


def arestas_abertas(tris):
    i = _indices(tris)
    e = np.concatenate([i[:, [0, 1]], i[:, [1, 2]], i[:, [2, 0]]])
    e = e[e[:, 0] != e[:, 1]]
    sinal = np.where(e[:, 0] < e[:, 1], 1, -1)
    _, k = np.unique(np.sort(e, axis=1), axis=0, return_inverse=True)
    return int(np.count_nonzero(np.bincount(k.ravel(), sinal)))


def componentes(tris):
    """Número da peça de cada triângulo; peças são cascas que não se tocam."""
    from scipy.sparse import coo_matrix
    from scipy.sparse.csgraph import connected_components

    i = _indices(tris)
    n = i.max() + 1
    a, b = np.r_[i[:, 0], i[:, 1]], np.r_[i[:, 1], i[:, 2]]
    return connected_components(coo_matrix((np.ones(len(a)), (a, b)), (n, n)), directed=False)[1][i[:, 0]]


def girar(tris, eixo, graus):
    a, b = [k for k in range(3) if k != "xyz".index(eixo)]
    if eixo == "y":
        a, b = b, a
    c, s = np.cos(np.radians(graus)), np.sin(np.radians(graus))
    r = tris.copy()
    r[..., a], r[..., b] = c * tris[..., a] - s * tris[..., b], s * tris[..., a] + c * tris[..., b]
    return r


def main(a):
    match a:
        case ["info", x]:
            t = ler(x)
            v = t.reshape(-1, 3)
            print(f"{len(t)} triângulos, {componentes(t).max() + 1} peças, {' x '.join(f'{m:.1f}' for m in np.ptp(v, axis=0))} mm, {volume(t):.2f} ml, {arestas_abertas(t)} arestas abertas")
        case ["escalar", x, y, k]:
            gravar(y, ler(x) * float(k))
        case ["girar", x, y, ("x" | "y" | "z") as eixo, g]:
            gravar(y, girar(ler(x), eixo, float(g)))
        case ["juntar", y, *xs] if xs:
            gravar(y, np.concatenate([ler(x) for x in xs]))
        case ["separar", x, pasta, *resto] if len(resto) < 2:
            t, minimo = ler(x), float(resto[0]) if resto else 0.0
            c = componentes(t)
            pecas = np.split(t[np.argsort(c, kind="stable")], np.cumsum(np.bincount(c))[:-1])
            pecas = sorted((p for p in pecas if abs(volume(p)) >= minimo), key=lambda p: -abs(volume(p)))
            Path(pasta).mkdir(parents=True, exist_ok=True)
            for k, p in enumerate(pecas, 1):
                gravar(Path(pasta) / f"{Path(x).stem}_{k}.stl", p)
            print(f"{len(pecas)} peças gravadas em {pasta}")
        case _:
            raise SystemExit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
