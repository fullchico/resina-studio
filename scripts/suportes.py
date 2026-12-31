#!/usr/bin/env python3
"""Cria suportes de resina para um STL sem suportes, já na posição de impressão.

  suportes.py modelo.stl saida.stl [altura=6] [ponta=0.4] [passo=2.4] [livre=x,y,z,r;...] [extra=x,y,z;...]

A peça sobe `altura` mm. `ponta` é o diâmetro do contato e `passo`, a distância entre
contatos nas áreas viradas para baixo. `livre` são esferas sem contato (lugar dos furos),
nas coordenadas do modelo de entrada; `extra` são contatos
obrigatórios, como os pontos que `resina checar_apoio` ainda acusar. Precisa de numpy e scipy.
"""
import sys
from pathlib import Path

import numpy as np
from scipy.ndimage import distance_transform_edt, label
from scipy.spatial import cKDTree

sys.path.insert(0, str(Path(__file__).parent))
from stl import gravar, ler

H = 0.2  # voxel, mm


def voxelizar(t):
    """Interior por winding number, com raios em X. Cascas sobrepostas viram união."""
    lo = np.floor(t.min((0, 1)) / H).astype(int) - 8
    lo[2] = 0
    n = np.ceil(t.max((0, 1)) / H).astype(int) + 8 - lo
    q = t / H - lo - 0.5 + np.array([0, 1.3e-4, 2.7e-4])
    yz = q[:, :, 1:]
    a, b, c = yz[:, 0], yz[:, 1], yz[:, 2]
    det = (b[:, 0] - a[:, 0]) * (c[:, 1] - a[:, 1]) - (b[:, 1] - a[:, 1]) * (c[:, 0] - a[:, 0])
    i0, i1 = np.ceil(yz.min(1)).astype(int), np.floor(yz.max(1)).astype(int)
    cont = np.maximum(i1 - i0 + 1, 0)
    k = np.flatnonzero((cont.prod(1) > 0) & (np.abs(det) > 1e-12))
    acc = np.zeros(n + [1, 0, 0], np.int16)
    for parte in np.array_split(k, max(1, int(cont[k].prod(1).sum() // 5e6))):
        m = cont[parte].prod(1)
        r = np.repeat(parte, m)
        s = np.arange(m.sum()) - np.repeat(np.cumsum(m) - m, m)
        y, z = i0[r, 0] + s // cont[r, 1], i0[r, 1] + s % cont[r, 1]
        w1 = ((y - a[r, 0]) * (c[r, 1] - a[r, 1]) - (z - a[r, 1]) * (c[r, 0] - a[r, 0])) / det[r]
        w2 = ((b[r, 0] - a[r, 0]) * (z - a[r, 1]) - (b[r, 1] - a[r, 1]) * (y - a[r, 0])) / det[r]
        d = (w1 >= 0) & (w2 >= 0) & (w1 + w2 <= 1)
        r, y, z, w1, w2 = r[d], y[d], z[d], w1[d], w2[d]
        x = np.ceil(q[r, 0, 0] * (1 - w1 - w2) + q[r, 1, 0] * w1 + q[r, 2, 0] * w2).astype(int)
        np.add.at(acc, (np.clip(x, 0, n[0]), y, z), np.where(det[r] > 0, -1, 1).astype(np.int16))
    return np.cumsum(acc, 0, dtype=np.int16)[:-1] > 0, lo


def tronco(p, q, r0, r1, lados=10):
    """Tronco de cone fechado entre dois pontos."""
    p, q = np.asarray(p, float), np.asarray(q, float)
    d = (q - p) / np.linalg.norm(q - p)
    u = np.cross(d, [1, 0, 0] if abs(d[0]) < 0.7 else [0, 1, 0])
    u /= np.linalg.norm(u)
    v = np.cross(d, u)
    a = np.arange(lados) * 2 * np.pi / lados
    c = np.cos(a)[:, None] * u + np.sin(a)[:, None] * v
    A, B = p + r0 * c, q + r1 * c
    A2, B2 = np.roll(A, -1, 0), np.roll(B, -1, 0)
    P, Q = np.broadcast_to(p, A.shape), np.broadcast_to(q, A.shape)
    return np.concatenate([np.stack(x, 1) for x in ((A, A2, B2), (A, B2, B), (P, A2, A), (Q, B, B2))])


def contatos(t, m, lo, passo, livre, extra):
    """Ilhas primeiro, depois as áreas viradas para baixo, com espaçamento mínimo."""
    pts = []
    for z in range(1, m.shape[2]):
        if not m[:, :, z].any():
            continue
        l, k = label(m[:, :, z], np.ones((3, 3)))
        ant = m[:, :, z - 1].copy()
        ant[1:] |= m[:-1, :, z - 1]; ant[:-1] |= m[1:, :, z - 1]
        ant[:, 1:] |= m[:, :-1, z - 1]; ant[:, :-1] |= m[:, 1:, z - 1]
        solto = np.ones(k + 1, bool)
        solto[np.unique(l[ant])] = False
        solto[0] = False
        for j in np.flatnonzero(solto):
            ij = np.argwhere(l == j)
            c = ij[np.linalg.norm(ij - ij.mean(0), axis=1).argmin()]
            pts.append([*(c + lo[:2] + 0.5) * H, (z + lo[2]) * H])
    ilhas = np.array(pts).reshape(-1, 3)
    n = np.cross(t[:, 1] - t[:, 0], t[:, 2] - t[:, 0])
    ar = np.linalg.norm(n, axis=1) / 2
    n /= np.maximum(2 * ar, 1e-12)[:, None]
    baixo = np.flatnonzero((n[:, 2] < -0.35) & (ar > 0))
    rng = np.random.default_rng(0)
    k = baixo[np.repeat(np.arange(len(baixo)), rng.poisson(ar[baixo] * 12))]
    r = np.sort(rng.random((len(k), 2)), 1)
    p = np.einsum("ij,ijk->ik", np.c_[r[:, 0], r[:, 1] - r[:, 0], 1 - r[:, 1]], t[k])
    # normal média da vizinhança: ignora a textura fina
    viz = cKDTree(p)
    nm = np.array([n[k[v]].mean(0) for v in viz.query_ball_point(p, 0.6)]) if len(p) else np.zeros((0, 3))
    base = t[..., 2].min()
    # áreas íngremes pedem menos contatos; o começo da peça pede mais
    pas = passo * np.interp(-nm[:, 2], [0.35, 0.6, 0.75, 0.95], [2.0, 1.6, 1.3, 1.0]) * np.where(p[:, 2] < base + 3, 0.7, 1)
    ord_ = np.argsort(p[:, 2] + rng.random(len(p)) * 0.6)
    P, N, T, usados = [], [], [], {}

    def longe(q, d):
        c = np.floor(q / 4).astype(int)
        for o in np.ndindex(3, 3, 3):
            for j in usados.get(tuple(c + o - 1), ()):
                if np.linalg.norm(P[j] - q) < d:
                    return False
        return True

    def por(q, nn, ilha):
        usados.setdefault(tuple(np.floor(q / 4).astype(int)), []).append(len(P))
        P.append(q); N.append(nn); T.append(ilha)

    fora = lambda q: any(np.linalg.norm(q - e[:3]) < e[3] for e in livre)
    for q in extra:
        por(np.asarray(q, float), np.array([0, 0, -1.0]), True)
    for q in ilhas:
        if longe(q, 0.5) and not fora(q):
            por(q, np.array([0, 0, -1.0]), True)
    for j in ord_:
        if longe(p[j], min(pas[j], 4) if nm[j, 2] < -0.35 else 99) and not fora(p[j]):
            por(p[j], nm[j], False)
    return P, N, T


def gerar(t, ponta=0.4, passo=2.4, livre=(), extra=()):
    m, lo = voxelizar(t)
    D = distance_transform_edt(~m).astype(np.float32) * H
    C = np.minimum.accumulate(D, 2)  # folga de uma coluna que desce até a mesa
    P, N, T = contatos(t, m, lo, passo, livre, extra)

    def amostra(g, q):
        i = np.floor(np.asarray(q) / H).astype(int) - lo
        ok = ((i[..., :2] >= 0) & (i[..., :2] < g.shape[:2])).all(-1)
        i = np.clip(i, 0, np.array(g.shape) - 1)
        return np.where(ok, g[i[..., 0], i[..., 1], i[..., 2]], 9.0)

    gx, gy = np.mgrid[-24:25, -24:25] * 0.75
    des = np.c_[gx.ravel(), gy.ravel()]
    dist = np.linalg.norm(des, axis=1)
    o = np.argsort(dist)
    des, dist = des[o][dist[o] < 18], dist[o][dist[o] < 18]
    col, topo, s, falhas, curtos = [], [], [], [], 0
    rt = ponta / 2
    fr = np.linspace(0, 1, 24)[1:]
    for c, n, ilha in sorted(zip(P, N, T), key=lambda x: -x[0][2]):
        achou = None
        tent = [(f, L, 0.4) for f in (0.7, 0.35, 0.0) for L in (1.6, 1.0)]
        if ilha:
            tent += [(f, L, 0.25) for f in (0.7, 0.0, 1.5) for L in (1.2, 0.7)]
        for f, L, re in tent:
            d = np.array([0, 0, -1.0]) + f * n
            d /= np.linalg.norm(d)
            p1 = c + d * L
            if p1[2] < 1.2 or amostra(D, p1) < re + 0.02:
                continue
            # 1) entra numa coluna que já existe
            cand = []
            if col:
                X = np.array(col); h = np.linalg.norm(X - p1[:2], axis=1)
                for j in np.argsort(h)[:12]:
                    zj = p1[2] - 1.1 * h[j]
                    if h[j] < 9 and 1.5 < zj <= topo[j]:
                        cand.append((h[j], j, np.array([*X[j], zj])))
            zs = p1[2] - 1.1 * dist
            J = np.c_[p1[:2] + des, zs]
            ok = (zs > 1.0) & (amostra(C, J) > 0.8)
            if col:
                ok &= cKDTree(X).query(J[:, :2])[0] > 1.7
            for j in np.flatnonzero(ok)[:60]:
                cand.append((dist[j] + 2.5, -1, J[j]))
            for custo, j, q in sorted(cand, key=lambda x: x[0]):
                if (amostra(D, p1 + (q - p1) * fr[:, None]) > re + 0.1).all():
                    achou = (p1, j, q, re); break
            if achou:
                break
            if achou:
                break
        d = np.array([0, 0, -1.0]) if not achou else (achou[0] - c) / np.linalg.norm(achou[0] - c)
        if not achou:
            # apoio curto na própria peça, só para o que nasceria no ar
            i = np.floor(c / H).astype(int) - lo
            z = i[2] - 2
            while z > 0 and not m[i[0], i[1], z]:
                z -= 1
            comp = c[2] - (z + 1) * H
            if (ilha or n[2] < -0.85) and z > 0 and 0.4 < comp < 25:
                pe = np.array([c[0], c[1], (z + 1) * H])
                e = min(1.0, comp / 3)
                s += [tronco(pe - [0, 0, 0.25], pe + [0, 0, e], 0.3, 0.35), tronco(pe + [0, 0, e], c - [0, 0, e], 0.35, 0.35), tronco(c - [0, 0, e], c + [0, 0, 0.2], 0.35, rt)]
                curtos += 1
            else:
                falhas.append((c, ilha))
            continue
        p1, j, q, re = achou
        s.append(tronco(p1, c - d * 0.2, re, rt))
        s.append(tronco(p1 - d * -0.15, p1 + d * -0.15, re, re))
        if np.linalg.norm(q - p1) > 0.05:
            u = (q - p1) / np.linalg.norm(q - p1)
            s.append(tronco(p1 - u * 0.15, q + u * 0.2, re, 0.45))
        if j < 0:
            col.append(q[:2]); topo.append(q[2] + 0.3)
    X = np.array(col)
    raio = lambda h: min(0.85, 0.5 + 0.005 * h)
    for (x, y), h in zip(col, topo):
        r = raio(h)
        s += [tronco([x, y, 0], [x, y, 0.6], 1.9, 1.7, 14), tronco([x, y, 0.5], [x, y, 1.8], 1.4, r), tronco([x, y, 1.6], [x, y, h], r, 0.45)]
    # travessas em X entre vizinhas: seguram as colunas altas
    trav = 0
    dv, viz = cKDTree(X).query(X, k=min(4, len(X)))
    pares = {tuple(sorted((a, int(b)))) for a in range(len(X)) for b, e in zip(viz[a, 1:], dv[a, 1:]) if e < 9}
    for a, b in sorted(pares):
        g = np.linalg.norm(X[a] - X[b])
        if g < 2 or (np.linalg.norm(X - (X[a] + X[b]) / 2, axis=1) < g / 2 - 0.05).any():
            continue
        z, lado = 2.5, 0
        while z + g < min(topo[a], topo[b]) - 0.5:
            u, v = (a, b) if lado == 0 else (b, a)
            A, Bq = np.array([*X[u], z]), np.array([*X[v], z + g])
            if (amostra(D, A + (Bq - A) * np.linspace(0, 1, 24)[:, None]) > 0.6).all():
                s.append(tronco(A, Bq, 0.32, 0.32, 8)); trav += 1
            z += max(g, 8); lado ^= 1
    return np.concatenate(s), dict(contatos=len(P), ilhas=sum(T), colunas=len(col), travessas=trav, na_peca=curtos, sem_apoio=falhas)


def main(a):
    if len(a) < 2:
        raise SystemExit(__doc__)
    op = dict(x.split("=", 1) for x in a[2:])
    t = ler(a[0])
    sobe = float(op.get("altura", 6)) - t[..., 2].min()
    t[..., 2] += sobe
    livre = [np.array([float(v) for v in e.split(",")]) + [0, 0, sobe, 0] for e in op.get("livre", "").split(";") if e]
    extra = [np.array([float(v) for v in e.split(",")]) + [0, 0, sobe] for e in op.get("extra", "").split(";") if e]
    s, r = gerar(t, float(op.get("ponta", 0.4)), float(op.get("passo", 2.4)), livre, extra)
    gravar(a[1], np.concatenate([t, s]))
    f = r.pop("sem_apoio")
    print(r, f"sem apoio: {len(f)}, sendo {sum(i for _, i in f)} ilhas")
    for c, i in sorted(f, key=lambda x: -x[1])[:15]:
        print("  ", c.round(1), "ilha" if i else "")


if __name__ == "__main__":
    main(sys.argv[1:])
