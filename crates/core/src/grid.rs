use crate::{mesh::{bounds, Tri, V3}, slicer::{spans, Buckets}};
use rayon::prelude::*;

/// Grade regular 3D; o índice corre em x, depois y, depois z.
#[derive(Clone)]
pub struct Grid<T> { pub n: [usize; 3], pub p: f32, pub o: V3, pub d: Vec<T> }

impl<T: Copy + Send + Sync> Grid<T> {
    pub fn like<U>(&self, d: Vec<U>) -> Grid<U> { Grid { n: self.n, p: self.p, o: self.o, d } }
    pub fn idx(&self, x: usize, y: usize, z: usize) -> usize { (z * self.n[1] + y) * self.n[0] + x }
    pub fn xyz(&self, i: usize) -> [usize; 3] { [i % self.n[0], i / self.n[0] % self.n[1], i / (self.n[0] * self.n[1])] }
    pub fn center(&self, i: usize) -> V3 { let c = self.xyz(i); std::array::from_fn(|k| self.o[k] + (c[k] as f32 + 0.5) * self.p) }
    pub fn cell(&self, v: V3) -> Option<usize> {
        let c: [f32; 3] = std::array::from_fn(|k| ((v[k] - self.o[k]) / self.p).floor());
        (0..3).all(|k| c[k] >= 0.0 && (c[k] as usize) < self.n[k]).then(|| self.idx(c[0] as usize, c[1] as usize, c[2] as usize))
    }
    /// Vizinhos por face (a grade tem borda, então quem chama não sai dela no miolo).
    pub fn near(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let c = self.xyz(i);
        let st = [1, self.n[0], self.n[0] * self.n[1]];
        (0..3).flat_map(move |k| [(c[k] > 0).then(|| i - st[k]), (c[k] + 1 < self.n[k]).then(|| i + st[k])]).flatten()
    }
}

/// Preenche a grade amostrando o centro de cada voxel. `z = 0` da malha deve ser a mesa.
pub fn voxelize(tris: &[Tri], p: f32) -> Grid<bool> {
    let b = bounds(tris);
    let o = b.min.map(|v| v - 2.0 * p);
    let n = b.size().map(|s| (s / p).ceil() as usize + 4);
    let moved: Vec<Tri> = tris.iter().map(|t| t.map(|v| [v[0], v[1], v[2] - o[2]])).collect();
    let k = Buckets::new(&moved, p);
    let mut d = vec![false; n[0] * n[1] * n[2]];
    d.par_chunks_mut(n[0] * n[1]).enumerate().for_each(|(l, s)| {
        let Some(ix) = k.layers.get(l) else { return };
        spans(ix.iter().map(|&i| &moved[i as usize]), k.z(l), o[1], p, n[1], |r, a, b| {
            let (i, j) = (((a - o[0]) / p - 0.5).ceil().max(0.0) as usize, (((b - o[0]) / p - 0.5).ceil().max(0.0) as usize).min(n[0]));
            if i < j { s[r * n[0] + i..r * n[0] + j].fill(true); }
        });
    });
    Grid { n, p, o, d }
}

/// Marca como vazio todo voxel tocado pela superfície: frestas mais finas que a
/// grade também contam como lado de fora na hora de garantir a parede.
pub fn carve_surface(g: &mut Grid<bool>, tris: &[Tri]) {
    for t in tris {
        let e = |a: V3, b: V3| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
        let m = ((e(t[0], t[1]).max(e(t[1], t[2])).max(e(t[2], t[0])) / (g.p * 0.5)).ceil() as usize).max(1);
        for i in 0..=m { for j in 0..=m - i {
            let (u, v) = (i as f32 / m as f32, j as f32 / m as f32);
            let c = std::array::from_fn(|k| t[0][k] * (1.0 - u - v) + t[1][k] * u + t[2][k] * v);
            if let Some(x) = g.cell(c) { g.d[x] = false; }
        } }
    }
}

const FAR: f32 = 1e10;
fn edt_line(f: &mut [f32], v: &mut Vec<usize>, z: &mut Vec<f32>, out: &mut Vec<f32>) {
    let n = f.len();
    v.clear(); z.clear(); out.clear();
    for q in 0..n {
        if f[q] >= FAR { continue; }
        let s = loop {
            let Some(&r) = v.last() else { break f32::NEG_INFINITY };
            let s = ((f[q] + (q * q) as f32) - (f[r] + (r * r) as f32)) / (2.0 * (q - r) as f32);
            if s <= *z.last().unwrap() { v.pop(); z.pop(); } else { break s; }
        };
        v.push(q); z.push(s);
    }
    if v.is_empty() { return; }
    let mut k = 0;
    for q in 0..n {
        while k + 1 < v.len() && z[k + 1] < q as f32 { k += 1; }
        let d = q as f32 - v[k] as f32;
        out.push(d * d + f[v[k]]);
    }
    f.copy_from_slice(out);
}

/// Distância exata (mm) de cada voxel até o mais próximo em que `target` vale.
pub fn distance(g: &Grid<bool>, target: bool) -> Grid<f32> {
    let [nx, ny, nz] = g.n;
    let mut d: Vec<f32> = g.d.par_iter().map(|&v| if v == target { 0.0 } else { FAR }).collect();
    let buf = || (vec![], vec![], vec![], vec![0f32; 0]);
    d.par_chunks_mut(nx * ny).for_each_init(buf, |(v, z, o, t), s| {
        for r in s.chunks_mut(nx) { edt_line(r, v, z, o); }
        for x in 0..nx {
            t.clear(); t.extend((0..ny).map(|y| s[y * nx + x]));
            edt_line(t, v, z, o);
            for y in 0..ny { s[y * nx + x] = t[y]; }
        }
    });
    let planes: Vec<Vec<f32>> = (0..ny).into_par_iter().map_init(buf, |(v, z, o, _), y| {
        let mut p = vec![0f32; nx * nz];
        for x in 0..nx {
            let c = &mut p[x * nz..][..nz];
            for (k, e) in c.iter_mut().enumerate() { *e = d[(k * ny + y) * nx + x]; }
            edt_line(c, v, z, o);
        }
        p
    }).collect();
    d.par_chunks_mut(nx * ny).enumerate().for_each(|(k, s)| for y in 0..ny { for x in 0..nx { s[y * nx + x] = planes[y][x * nz + k].sqrt() * g.p; } });
    g.like(d)
}

/// Suavização binomial (sigma ~ 1 voxel).
pub fn smooth(g: &Grid<f32>) -> Grid<f32> {
    let mut a = g.d.clone();
    for (k, st) in [1, g.n[0], g.n[0] * g.n[1]].into_iter().enumerate() {
        let src = a;
        a = (0..src.len()).into_par_iter().map(|i| {
            let c = match k { 0 => i % g.n[0], 1 => i / g.n[0] % g.n[1], _ => i / st };
            if c < 2 || c + 2 >= g.n[k] { return src[i]; }
            (src[i - 2 * st] + src[i + 2 * st] + 4.0 * (src[i - st] + src[i + st]) + 6.0 * src[i]) / 16.0
        }).collect();
    }
    g.like(a)
}

/// Rótulos por componente (0 = fora) e tamanhos.
pub fn label(g: &Grid<bool>) -> (Vec<u32>, Vec<usize>) {
    let mut l = vec![0u32; g.d.len()];
    let mut size = vec![0];
    let mut st = vec![];
    for i in 0..l.len() {
        if !g.d[i] || l[i] != 0 { continue; }
        let id = size.len() as u32;
        size.push(0);
        l[i] = id; st.push(i);
        while let Some(j) = st.pop() {
            size[id as usize] += 1;
            for k in g.near(j) { if g.d[k] && l[k] == 0 { l[k] = id; st.push(k); } }
        }
    }
    (l, size)
}

/// Superfície do nível zero (surface nets), com o lado positivo para dentro.
pub fn surface(g: &Grid<f32>) -> Vec<Tri> {
    let [nx, ny, nz] = g.n;
    let vert = |x: usize, y: usize, z: usize| -> V3 {
        let (mut s, mut n) = ([0f32; 3], 0f32);
        let val = |c: usize| g.d[g.idx(x + (c & 1), y + (c >> 1 & 1), z + (c >> 2))];
        for a in 0..8usize { for k in 0..3 {
            let b = a | 1 << k;
            if b == a { continue; }
            let (va, vb) = (val(a), val(b));
            if (va > 0.0) == (vb > 0.0) { continue; }
            let t = va / (va - vb);
            for (q, e) in s.iter_mut().enumerate() { *e += (a >> q & 1) as f32 + if q == k { t } else { 0.0 }; }
            n += 1.0;
        } }
        let c = [x, y, z];
        std::array::from_fn(|q| g.o[q] + (c[q] as f32 + 0.5 + s[q] / n.max(1.0)) * g.p)
    };
    (1..nz - 1).into_par_iter().flat_map_iter(|z| {
        let mut out = vec![];
        for y in 1..ny - 1 { for x in 1..nx - 1 {
            let a = g.d[g.idx(x, y, z)] > 0.0;
            for k in 0..3 {
                let mut c = [x, y, z]; c[k] += 1;
                if (g.d[g.idx(c[0], c[1], c[2])] > 0.0) == a { continue; }
                let (u, v) = ((k + 1) % 3, (k + 2) % 3);
                let q: [V3; 4] = [(1, 1), (0, 1), (0, 0), (1, 0)].map(|(i, j)| { let mut c = [x, y, z]; c[u] -= i; c[v] -= j; vert(c[0], c[1], c[2]) });
                let t = [[q[0], q[2], q[1]], [q[0], q[3], q[2]]];
                out.extend(if a { t.map(|t| [t[0], t[2], t[1]]) } else { t });
            }
        } }
        out
    }).collect()
}
