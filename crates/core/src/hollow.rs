use crate::{grid::*, islands::loose, mesh::{cross, dot, norm, sub, Tri, V3}, Result};
use std::{cmp::Reverse, collections::{BinaryHeap, HashMap}};

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Params { pub wall: f32, pub hole: f32 }
impl Default for Params { fn default() -> Self { Params { wall: 2.0, hole: 3.5 } } }

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Hole { pub center: V3, pub axis: V3, pub radius: f32 }
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Pillar { pub base: V3, pub top: f32, pub radius: f32 }
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Drain { pub pose: String, pub trapped_ml: f32 }
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Report { pub before_ml: f32, pub after_ml: f32, pub cavity_ml: f32, pub min_wall: f32, pub holes: Vec<Hole>, pub pillars: Vec<Pillar>, pub drain: Vec<Drain> }

/// Vazio interno: cavidade menos pilares, mais furos. Vale para fatiar e para simular.
pub struct Hollow { cavity: Grid<f32>, wall: f32, pub report: Report }

const DEPTH: f32 = 2.0; // quanto o furo entra além da parede
const OUT: f32 = 0.3; // quanto passa do fundo

fn hole_sdf(h: &Hole, wall: f32, v: V3) -> f32 {
    let d = sub(v, h.center);
    let t = dot(d, h.axis);
    let r = (dot(d, d) - t * t).max(0.0).sqrt();
    (h.radius - r).min(OUT - t).min(t + wall + DEPTH)
}
fn pillar_sdf(p: &Pillar, v: V3) -> f32 {
    let r = ((v[0] - p.base[0]).powi(2) + (v[1] - p.base[1]).powi(2)).sqrt();
    (p.radius - r).min(v[2] - p.base[2]).min(p.top - v[2])
}

struct Shape<'a> { cavity: &'a Grid<f32>, holes: &'a [Hole], pillars: &'a [Pillar], wall: f32 }
fn sample(g: &Grid<f32>, v: V3) -> f32 {
    let q: V3 = std::array::from_fn(|k| (v[k] - g.o[k]) / g.p - 0.5);
    if (0..3).any(|k| q[k] < 0.0 || q[k] >= (g.n[k] - 1) as f32) { return -1.0; }
    let (c, f) = (q.map(|x| x as usize), q.map(f32::fract));
    let mut s = 0.0;
    for i in 0..8usize {
        let w: f32 = (0..3).map(|k| if i >> k & 1 == 1 { f[k] } else { 1.0 - f[k] }).product();
        s += w * g.d[g.idx(c[0] + (i & 1), c[1] + (i >> 1 & 1), c[2] + (i >> 2))];
    }
    s
}
impl Shape<'_> {
    fn at(&self, v: V3) -> f32 {
        let mut s = sample(self.cavity, v);
        for p in self.pillars { s = s.min(-pillar_sdf(p, v)); }
        for h in self.holes { s = s.max(hole_sdf(h, self.wall, v)); }
        s
    }
}

impl Hollow {
    /// Positivo dentro do vazio, em mm. Furos e pilares são analíticos: a borda sai
    /// nítida, sem o degrau da grade.
    pub fn void_at(&self, v: V3) -> f32 {
        Shape { cavity: &self.cavity, holes: &self.report.holes, pillars: &self.report.pillars, wall: self.wall }.at(v)
    }
    pub fn surface(&self) -> Vec<Tri> {
        let g = self.cavity.like((0..self.cavity.d.len()).map(|i| self.void_at(self.cavity.center(i))).collect());
        surface(&g)
    }
}

/// Maior face plana voltada para baixo: (normal, posição ao longo dela).
fn flat_bottom(body: &[Tri]) -> Option<(V3, f32)> {
    let mut by: HashMap<[i32; 3], (f32, V3)> = HashMap::new();
    let face = |t: &Tri| { let c = cross(sub(t[1], t[0]), sub(t[2], t[0])); (norm(c), dot(c, c).sqrt() / 2.0) };
    for t in body {
        let (n, a) = face(t);
        if n[2] > -0.3 { continue; }
        let e = by.entry(n.map(|x| (x * 50.0).round() as i32)).or_default();
        e.0 += a;
        for k in 0..3 { e.1[k] += n[k] * a; }
    }
    let n = norm(by.values().max_by(|a, b| a.0.total_cmp(&b.0))?.1);
    let mut plane: HashMap<i32, (f32, f32)> = HashMap::new();
    for t in body {
        let (m, a) = face(t);
        if dot(m, n) < 0.995 { continue; }
        let h = (dot(t[0], n) + dot(t[1], n) + dot(t[2], n)) / 3.0;
        let e = plane.entry((h * 10.0).round() as i32).or_default();
        e.0 += a; e.1 += a * h;
    }
    let (a, s) = *plane.values().max_by(|a, b| a.0.total_cmp(&b.0))?;
    (a >= 50.0).then(|| (n, s / a))
}

/// `body` é o modelo; `supports`, o resto da malha.
pub fn hollow(body: &[Tri], supports: &[Tri], prm: Params) -> Result<Hollow> {
    if !(1.0..=6.0).contains(&prm.wall) { return Err("A parede deve ficar entre 1 e 6 mm.".into()); }
    if !(2.0..=8.0).contains(&prm.hole) { return Err("O furo deve ficar entre 2 e 8 mm.".into()); }
    const P: f32 = 0.25;
    let solid = voxelize(body, P);
    if solid.d.len() > 200_000_000 { return Err("Modelo grande demais para escavar.".into()); }
    let ml = |n: usize| n as f32 * P * P * P / 1000.0;
    let mut safe = solid.clone();
    carve_surface(&mut safe, body);
    let depth = distance(&safe, false);
    // Núcleo 1 mm além da parede e depois dilatado: cavidade arredondada, sem fendas.
    let core = depth.like(depth.d.iter().map(|&d| d > prm.wall + 1.0).collect::<Vec<bool>>());
    let (lab, size) = label(&core);
    let best = (1..size.len()).max_by_key(|&i| size[i]).ok_or("O modelo é fino demais para escavar com essa parede.")?;
    let core = core.like(lab.iter().map(|&l| l as usize == best).collect::<Vec<bool>>());
    let r = distance(&core, true);
    let mut f = smooth(&r.like(r.d.iter().map(|&d| 1.0 - d).collect()));
    for (v, d) in f.d.iter_mut().zip(&depth.d) { if *d < prm.wall - 0.1 { *v = v.min(-0.2); } }
    let cav: Vec<usize> = (0..f.d.len()).filter(|&i| f.d[i] > 0.0).collect();
    if ml(cav.len()) < 0.5 { return Err("A cavidade ficaria pequena demais (menos de 0,5 ml): não compensa escavar.".into()); }
    let min_wall = cav.iter().map(|&i| depth.d[i]).fold(f32::MAX, f32::min);

    let (n, h) = flat_bottom(body).ok_or("Não achei um fundo plano para pôr os furos.")?;
    let holes = place_holes(&f, &cav, supports.iter(), n, h, prm)?;

    // Tetos da cavidade que nasceriam soltos ganham pilar.
    let mut pillars: Vec<Pillar> = vec![];
    let [w, hh, nz] = f.n;
    for _ in 0..3 {
        let s = Shape { cavity: &f, holes: &holes, pillars: &pillars, wall: prm.wall };
        let filled: Vec<bool> = (0..f.d.len()).map(|i| solid.d[i] && s.at(f.center(i)) <= 0.0).collect();
        let mut add = vec![];
        for z in 1..nz {
            let (a, b) = ((z - 1) * w * hh, z * w * hh);
            let at = |m: &[bool]| loose(&m[b..b + w * hh], &m[a..b], w, 4);
            let old = at(&solid.d);
            for (x, y, _) in at(&filled) {
                if old.iter().any(|o| o.0.abs_diff(x) < 4 && o.1.abs_diff(y) < 4) { continue; }
                let Some(floor) = (0..z).rev().find(|&k| filled[(k * hh + y) * w + x]) else { continue };
                let c = f.center(f.idx(x, y, floor));
                add.push(Pillar { base: [c[0], c[1], c[2] - 1.2], top: f.center(f.idx(x, y, z))[2] + 1.2, radius: 1.0 });
            }
        }
        if add.is_empty() { break; }
        pillars.extend(add);
    }

    let s = Shape { cavity: &f, holes: &holes, pillars: &pillars, wall: prm.wall };
    let field = f.like((0..f.d.len()).map(|i| s.at(f.center(i))).collect::<Vec<f32>>());
    let before = solid.d.iter().filter(|v| **v).count();
    let after = (0..field.d.len()).filter(|&i| solid.d[i] && field.d[i] <= 0.0).count();
    let up = [0.0, 0.0, 1.0];
    let drain = [("Pendurada na impressora", up), ("Virada, suportes para baixo", [0.0, 0.0, -1.0]), ("Em pé, fundo na mesa", n)]
        .map(|(p, g)| Drain { pose: p.into(), trapped_ml: ml(trapped(&field, n, h, g)) }).to_vec();
    let report = Report { before_ml: ml(before), after_ml: ml(after), cavity_ml: ml(field.d.iter().filter(|v| **v > 0.0).count()), min_wall, holes, pillars, drain };
    Ok(Hollow { cavity: f, wall: prm.wall, report })
}

fn place_holes<'a>(f: &Grid<f32>, cav: &[usize], supports: impl Iterator<Item = &'a Tri>, n: V3, h: f32, prm: Params) -> Result<Vec<Hole>> {
    let ex = if n[2] < -0.99 { [1.0, 0.0, 0.0] } else { norm(cross([0.0, 0.0, 1.0], n)) };
    let mut ey = cross(n, ex);
    if ey[2] < -1e-4 { ey = ey.map(|v| -v); }
    let r = prm.hole / 2.0;
    const C: f32 = 0.4;
    let key = |x: f32, y: f32| ((x / C).round() as i32, (y / C).round() as i32);
    let floor: std::collections::HashSet<_> = cav.iter().map(|&i| f.center(i)).filter(|c| dot(*c, n) > h - prm.wall - 0.8).map(|c| key(dot(c, ex), dot(c, ey))).collect();
    let mut tips: Vec<[f32; 2]> = supports.flatten().filter(|v| (dot(**v, n) - h).abs() < 0.6).map(|v| [dot(*v, ex), dot(*v, ey)]).collect();
    tips.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    tips.dedup_by(|a, b| (a[0] - b[0]).abs() < 0.05 && (a[1] - b[1]).abs() < 0.05);
    let ok: Vec<[f32; 2]> = floor.iter().map(|k| [k.0 as f32 * C, k.1 as f32 * C]).filter(|c| {
        (0..16).all(|i| { let a = i as f32 * std::f32::consts::TAU / 16.0; floor.contains(&key(c[0] + (r + 0.4) * a.cos(), c[1] + (r + 0.4) * a.sin())) })
            && tips.iter().all(|t| (t[0] - c[0]).hypot(t[1] - c[1]) > r + 0.65)
    }).collect();
    let mid = ok.iter().map(|c| c[0]).sum::<f32>() / ok.len().max(1) as f32;
    let far = |c: &[f32; 2]| 0.15 * (c[0] - mid).abs();
    let pick = |s: f32| ok.iter().min_by(|a, b| (s * a[1] + far(a)).total_cmp(&(s * b[1] + far(b))).then(a[0].total_cmp(&b[0])));
    let (Some(a), Some(b)) = (pick(1.0), pick(-1.0)) else { return Err("Não há espaço no fundo para os furos: tente um furo menor.".into()) };
    if (a[0] - b[0]).hypot(a[1] - b[1]) < prm.hole + 1.0 { return Err("Só coube um furo no fundo, e são precisos dois: tente um furo menor.".into()); }
    Ok([a, b].map(|c| Hole { center: std::array::from_fn(|k| c[0] * ex[k] + c[1] * ey[k] + h * n[k]), axis: n, radius: r }).to_vec())
}

/// Voxels de resina que não saem pelos furos com a gravidade em `g`.
/// Só geometria: não prevê viscosidade nem a película nas paredes.
fn trapped(field: &Grid<f32>, n: V3, h: f32, g: V3) -> usize {
    let height = |i: usize| -dot(field.center(i), g);
    let mut level = vec![f32::MAX; field.d.len()];
    let mut q = BinaryHeap::new();
    let ord = |v: f32| (v * 1000.0) as i64;
    let inside: Vec<usize> = (0..field.d.len()).filter(|&i| field.d[i] > 0.0).collect();
    for &i in &inside { if dot(field.center(i), n) > h - 0.3 { level[i] = height(i); q.push(Reverse((ord(level[i]), i))); } }
    while let Some(Reverse((l, i))) = q.pop() {
        if l > ord(level[i]) { continue; }
        for k in field.near(i) {
            if field.d[k] <= 0.0 { continue; }
            let m = level[i].max(height(k));
            if m < level[k] { level[k] = m; q.push(Reverse((ord(m), k))); }
        }
    }
    inside.iter().filter(|&&i| height(i) < level[i] - 0.3).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::cuboid;
    #[test]
    fn caixa_oca_escorre() {
        let t = cuboid([-15.0, -15.0, 0.0], [15.0, 15.0, 20.0]);
        let h = hollow(&t, &[], Params::default()).unwrap();
        let r = &h.report;
        assert!((r.before_ml - 18.0).abs() < 0.3, "{r:?}");
        assert!(r.min_wall >= 1.85 && r.cavity_ml > 9.0 && r.holes.len() == 2, "{r:?}");
        assert!(h.void_at([0.0, 0.0, 6.0]) > 0.0 && h.void_at([14.5, 0.0, 10.0]) < 0.0);
        assert!(h.void_at(r.holes[0].center) > 0.0);
        assert!(r.drain[2].trapped_ml < 0.05 && r.drain[0].trapped_ml > 1.0, "{r:?}");
        assert!(!h.surface().is_empty());
    }
    #[test]
    fn recusa_peca_fina() {
        assert!(hollow(&cuboid([0.0; 3], [20.0, 20.0, 3.0]), &[], Params::default()).is_err());
    }
}
