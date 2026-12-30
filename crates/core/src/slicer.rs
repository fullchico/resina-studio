use crate::{ctb, hollow::Hollow, mesh::{bounds, Tri}, Result};
use rayon::prelude::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Trechos preenchidos do plano `z`, por linha de varredura `y = y0 + (j + 0.5) * dy`.
/// Usa winding number: cascas sobrepostas (modelo + suportes) viram uma união.
pub fn spans<'a>(tris: impl Iterator<Item = &'a Tri>, z: f32, y0: f32, dy: f32, rows: usize, mut f: impl FnMut(usize, f32, f32)) {
    let mut hits: Vec<(u32, f32, i32)> = vec![];
    for t in tris {
        let up = t.map(|v| v[2] > z);
        if up[0] == up[1] && up[1] == up[2] { continue; }
        let (mut p, mut q) = ([0f32; 2], [0f32; 2]);
        for i in 0..3 {
            let j = (i + 1) % 3;
            if up[i] == up[j] { continue; }
            // Interpola sempre do vértice de baixo: arestas vizinhas dão o mesmo ponto.
            let (a, b) = if up[j] { (t[i], t[j]) } else { (t[j], t[i]) };
            let k = (z - a[2]) / (b[2] - a[2]);
            let c = [a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1])];
            if up[j] { p = c } else { q = c }
        }
        let (a, b) = ((p[1] - y0) / dy - 0.5, (q[1] - y0) / dy - 0.5);
        if a == b { continue; }
        let lo = a.min(b).ceil().max(0.0) as usize;
        let hi = (a.max(b).ceil().max(0.0) as usize).min(rows);
        for r in lo..hi {
            let x = p[0] + (r as f32 - a) / (b - a) * (q[0] - p[0]);
            hits.push((r as u32, x, if b > a { 1 } else { -1 }));
        }
    }
    hits.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let (mut w, mut row, mut start) = (0, u32::MAX, 0f32);
    for (r, x, s) in hits {
        if r != row { w = 0; row = r; }
        if w == 0 { start = x; }
        w += s;
        if w == 0 && x > start { f(r as usize, start, x); }
    }
}

/// Índice dos triângulos que cruzam cada camada.
pub struct Buckets { pub lh: f32, pub layers: Vec<Vec<u32>> }
impl Buckets {
    pub fn new(tris: &[Tri], lh: f32) -> Self {
        let n = (bounds(tris).max[2] / lh).round().max(1.0) as usize;
        let mut layers = vec![vec![]; n];
        for (i, t) in tris.iter().enumerate() {
            let (a, b) = (t[0][2].min(t[1][2]).min(t[2][2]), t[0][2].max(t[1][2]).max(t[2][2]));
            let lo = (a / lh - 0.51).floor().max(0.0) as usize;
            let hi = ((b / lh - 0.49).ceil().max(0.0) as usize + 1).min(n);
            for l in lo..hi { layers[l].push(i as u32); }
        }
        Buckets { lh, layers }
    }
    pub fn z(&self, l: usize) -> f32 { (l as f32 + 0.5) * self.lh + 1e-5 }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Printer { pub name: String, pub res: [u32; 2], pub size: [f32; 3] }
impl Printer {
    pub fn mars_2_pro() -> Self {
        Printer { name: "ELEGOO MARS 2 Pro".into(), res: [1620, 2560], size: [82.62, 130.56, 160.0] }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    pub layer: f32, pub exposure: f32, pub bottom_exposure: f32, pub bottom_layers: u32,
    pub lift: f32, pub lift_speed: f32, pub bottom_lift_speed: f32, pub retract_speed: f32,
    pub rest: f32, pub density: f32,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { layer: 0.05, exposure: 2.5, bottom_exposure: 35.0, bottom_layers: 5, lift: 5.0, lift_speed: 80.0,
            bottom_lift_speed: 60.0, retract_speed: 210.0, rest: 0.5, density: 1.1 }
    }
}
impl Settings {
    pub fn check(&self) -> Result<()> {
        let ok = |v: f32, a: f32, b: f32| v.is_finite() && v >= a && v <= b;
        if !ok(self.layer, 0.01, 0.2) { return Err("Altura de camada deve ficar entre 0,01 e 0,2 mm.".into()); }
        if !ok(self.exposure, 0.1, 120.0) || !ok(self.bottom_exposure, 0.1, 300.0) { return Err("Tempo de exposição fora do limite.".into()); }
        if self.bottom_layers > 50 { return Err("Camadas de base demais (máximo 50).".into()); }
        if !ok(self.lift, 1.0, 20.0) || [self.lift_speed, self.bottom_lift_speed, self.retract_speed].iter().any(|v| !ok(*v, 5.0, 400.0)) {
            return Err("Elevação ou velocidade fora do limite.".into());
        }
        if !ok(self.rest, 0.0, 30.0) || !ok(self.density, 0.5, 3.0) { return Err("Espera ou densidade fora do limite.".into()); }
        Ok(())
    }
    /// Nos CTB v2/v3 a espera com luz apagada inclui o tempo do motor.
    pub fn light_off(&self, bottom: bool) -> f32 {
        let up = if bottom { self.bottom_lift_speed } else { self.lift_speed };
        ((self.lift / up + self.lift / self.retract_speed) * 60.0 + self.rest).mul_add(10.0, 0.0).round() / 10.0
    }
    pub fn seconds(&self, layers: usize) -> u32 {
        let b = (self.bottom_layers as usize).min(layers);
        (b as f32 * (self.bottom_exposure + self.light_off(true)) + (layers - b) as f32 * (self.exposure + self.light_off(false))) as u32
    }
}

/// Luz fraca não cura a resina, então a borda começa em 143 em vez de quase zero.
/// É a curva medida nos arquivos do Chitubox; a cobertura crua afinaria as pontas dos suportes.
const EDGE: f32 = 143.0;
fn light(cover: f32) -> u8 { if cover < 1.0 / 255.0 { 0 } else { (EDGE + (255.0 - EDGE) * cover.min(1.0)).round() as u8 } }
fn cover(v: u8) -> f64 { ((v as f64 - EDGE as f64) / (255.0 - EDGE as f64)).max(0.0) }

/// Um modelo posicionado: gira em Z e desloca a partir do centro da mesa.
pub struct Item<'a> { pub tris: &'a [Tri], pub hollow: Option<&'a Hollow>, pub angle: f32, pub offset: [f32; 2] }

pub struct Job<'a> { items: Vec<(Vec<Tri>, Buckets, &'a Item<'a>)>, pub layers: usize, printer: &'a Printer, lh: f32 }

impl<'a> Job<'a> {
    pub fn new(items: &'a [Item<'a>], printer: &'a Printer, lh: f32) -> Result<Self> {
        if items.is_empty() { return Err("A mesa está vazia.".into()); }
        let mut out: Vec<(Vec<Tri>, Buckets, &Item)> = vec![];
        for it in items {
            let (s, c) = it.angle.to_radians().sin_cos();
            let o = [printer.size[0] / 2.0 + it.offset[0], printer.size[1] / 2.0 + it.offset[1]];
            let tris: Vec<Tri> = it.tris.iter().map(|t| t.map(|v| [c * v[0] - s * v[1] + o[0], s * v[0] + c * v[1] + o[1], v[2]])).collect();
            let b = bounds(&tris);
            if b.min[2] < -0.01 || (0..3).any(|k| b.min[k] < -0.01 || b.max[k] > printer.size[k] + 0.01) {
                return Err("Há um modelo fora da área de impressão.".into());
            }
            for (o, _, _) in &out {
                let p = bounds(o);
                if (0..2).all(|k| b.min[k] < p.max[k] && p.min[k] < b.max[k]) { return Err("Há modelos sobrepostos na mesa.".into()); }
            }
            let k = Buckets::new(&tris, lh);
            out.push((tris, k, it));
        }
        let layers = out.iter().map(|i| i.1.layers.len()).max().unwrap();
        Ok(Job { items: out, layers, printer, lh })
    }

    /// Imagem de 8 bits da camada, com suavização por cobertura de área.
    pub fn layer(&self, l: usize) -> Vec<u8> {
        const SUB: usize = 4;
        let [w, h] = self.printer.res.map(|v| v as usize);
        let (px, py) = (self.printer.size[0] / w as f32, self.printer.size[1] / h as f32);
        let mut img = vec![0u8; w * h];
        for (tris, b, it) in &self.items {
            if l >= b.layers.len() { continue; }
            let z = b.z(l);
            let mut acc = vec![0f32; w * h];
            spans(b.layers[l].iter().map(|&i| &tris[i as usize]), z, 0.0, py / SUB as f32, h * SUB, |r, a, b| {
                let row = &mut acc[r / SUB * w..][..w];
                let (a, b) = ((a / px).max(0.0), (b / px).min(w as f32));
                if b <= a { return; }
                let (i, j) = (a as usize, (b as usize).min(w - 1));
                if i == j { row[i] += b - a; return; }
                row[i] += (i + 1) as f32 - a;
                for v in &mut row[i + 1..j] { *v += 1.0; }
                row[j] += b - j as f32;
            });
            let (s, c) = it.angle.to_radians().sin_cos();
            let o = [self.printer.size[0] / 2.0 + it.offset[0], self.printer.size[1] / 2.0 + it.offset[1]];
            for (i, v) in acc.iter().enumerate().filter(|(_, v)| **v > 0.0) {
                let mut cov = (v / SUB as f32).min(1.0);
                if let Some(hw) = it.hollow {
                    let (x, y) = ((i % w) as f32 * px + px / 2.0 - o[0], (i / w) as f32 * py + py / 2.0 - o[1]);
                    cov *= 1.0 - (hw.void_at([c * x + s * y, -s * x + c * y, z]) / px + 0.5).clamp(0.0, 1.0);
                }
                img[i] = img[i].max(light(cov));
            }
        }
        img
    }

    pub fn export(&self, s: &Settings, version: u32, thumb: impl Fn(u32, u32) -> Vec<[u8; 3]>, progress: impl Fn(usize, usize) + Sync) -> Result<(Vec<u8>, Summary)> {
        s.check()?;
        let key = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u32).unwrap_or(1)) | 1;
        let done = AtomicUsize::new(0);
        let enc: Vec<(Vec<u8>, f64)> = (0..self.layers).into_par_iter().map(|l| {
            let img = self.layer(l);
            let sum: f64 = img.iter().map(|&v| cover(v)).sum();
            let mut r = ctb::rle_encode(&img);
            ctb::crypt(key, l as u32, &mut r);
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if n % 20 == 0 || n == self.layers { progress(n, self.layers); }
            (r, sum)
        }).collect();
        let area = (self.printer.size[0] / self.printer.res[0] as f32 * self.printer.size[1] / self.printer.res[1] as f32) as f64;
        let ml = (enc.iter().map(|e| e.1).sum::<f64>() * area * self.lh as f64 / 1000.0) as f32;
        let sum = Summary { layers: self.layers, ml, grams: ml * s.density, seconds: s.seconds(self.layers) };
        let data: Vec<Vec<u8>> = enc.into_iter().map(|e| e.0).collect();
        let bytes = ctb::write(&ctb::File { printer: self.printer, settings: s, version, key, ml, seconds: sum.seconds, layers: &data,
            big: (400, 300, thumb(400, 300)), small: (200, 125, thumb(200, 125)) })?;
        Ok((bytes, sum))
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Summary { pub layers: usize, pub ml: f32, pub grams: f32, pub seconds: u32 }
