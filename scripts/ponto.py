#!/usr/bin/env python3
"""Converte um ponto da tela ou de `resina checar_apoio` para o `extra=`/`livre=` de suportes.py.

  ponto.py entrada.stl suportado.stl x,y,z [altura=6] [mesa=x,y,giro]

`entrada` é o STL dado a suportes.py; `suportado`, o que está na mesa. `altura` é a mesma
usada em suportes.py. Pontos de `checar_apoio` não levam `mesa`; os marcados no 3D levam a
posição e o giro do modelo, que `resina estado` mostra. Precisa de numpy.
"""
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).parent))
from stl import ler


def converter(entrada, suportado, p, altura=6.0, mesa=(0, 0, 0)):
    """O motor centraliza o STL na mesa; aqui desfazemos giro, posição, centro e altura."""
    x, y, g = p[0] - mesa[0], p[1] - mesa[1], np.radians(mesa[2])
    x, y = np.cos(g) * x + np.sin(g) * y, np.cos(g) * y - np.sin(g) * x
    lo, hi = suportado.min((0, 1)), suportado.max((0, 1))
    return np.array([x + (lo[0] + hi[0]) / 2, y + (lo[1] + hi[1]) / 2, p[2] + lo[2] - altura + entrada[..., 2].min()])


def main(a):
    if len(a) < 3:
        raise SystemExit(__doc__)
    op = dict(x.split("=", 1) for x in a[3:])
    tres = lambda s: [float(v) for v in s.split(",")]
    p = converter(ler(a[0]), ler(a[1]), tres(a[2]), float(op.get("altura", 6)), tres(op.get("mesa", "0,0,0")))
    print(",".join(f"{v:.2f}" for v in p))


if __name__ == "__main__":
    main(sys.argv[1:])
