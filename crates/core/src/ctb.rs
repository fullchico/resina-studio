//! Leitura e escrita de CTB. Escrevemos v2 e v3, que a Mars 2 Pro costuma ler;
//! v4/v5 só são lidos, para conversão.
use crate::{slicer::{Printer, Settings}, Result};
use rayon::prelude::*;

pub const MAGIC_V3: u32 = 0x12FD_0086;
pub const MAGIC_V4: u32 = 0x12FD_0106;

pub fn crypt(seed: u32, layer: u32, data: &mut [u8]) {
    if seed == 0 { return; }
    let init = seed.wrapping_mul(0x2d83_cdac).wrapping_add(0xd8a8_3423);
    let mut key = layer.wrapping_mul(0x1e15_30cd).wrapping_add(0xec3d_47cd).wrapping_mul(init);
    for c in data.chunks_mut(4) {
        for (b, k) in c.iter_mut().zip(key.to_le_bytes()) { *b ^= k; }
        key = key.wrapping_add(init);
    }
}

pub fn rle_encode(img: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    let mut i = 0;
    while i < img.len() {
        let c = img[i] >> 1;
        let mut j = i + 1;
        while j < img.len() && img[j] >> 1 == c { j += 1; }
        let n = (j - i) as u32;
        if n == 1 { out.push(c); } else {
            out.push(c | 0x80);
            let b = n.to_be_bytes();
            match n {
                0..=0x7f => out.push(b[3]),
                0x80..=0x3fff => out.extend([b[2] | 0x80, b[3]]),
                0x4000..=0x1f_ffff => out.extend([b[1] | 0xc0, b[2], b[3]]),
                _ => out.extend([b[0] | 0xe0, b[1], b[2], b[3]]),
            }
        }
        i = j;
    }
    out
}

pub fn rle_decode(d: &[u8], pixels: usize) -> Result<Vec<u8>> {
    let bad = || "Camada corrompida no CTB.".to_string();
    let mut out = Vec::with_capacity(pixels);
    let mut it = d.iter().copied();
    while let Some(c) = it.next() {
        let mut n = 1u32;
        if c & 0x80 != 0 {
            let s = it.next().ok_or_else(bad)?;
            let (v, extra) = match s { 0..=0x7f => (s, 0), 0x80..=0xbf => (s & 0x3f, 1), 0xc0..=0xdf => (s & 0x1f, 2), _ => (s & 0x0f, 3) };
            n = v as u32;
            for _ in 0..extra { n = n << 8 | it.next().ok_or_else(bad)? as u32; }
        }
        let v = c & 0x7f;
        if out.len() + n as usize > pixels { return Err(bad()); }
        out.resize(out.len() + n as usize, if v == 0 { 0 } else { v << 1 | 1 });
    }
    if out.len() != pixels { return Err(bad()); }
    Ok(out)
}

fn thumb_encode(px: &[[u8; 3]]) -> Vec<u8> {
    let c: Vec<u16> = px.iter().map(|p| (p[0] as u16 >> 3) << 11 | (p[1] as u16 >> 3) << 6 | p[2] as u16 >> 3).collect();
    let mut out: Vec<u16> = vec![];
    let mut i = 0;
    while i < c.len() {
        let mut j = i + 1;
        while j < c.len() && c[j] == c[i] && j - i < 0xfff { j += 1; }
        if j - i >= 3 { out.extend([c[i] | 0x20, (j - i - 1) as u16 | 0x3000]); } else { out.extend(&c[i..j]); }
        i = j;
    }
    out.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn thumb_decode(d: &[u8], n: usize) -> Option<Vec<[u8; 3]>> {
    let mut it = d.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let mut out = vec![];
    while let Some(c) = it.next() {
        let k = if c & 0x20 != 0 { (it.next()? & 0xfff) as usize + 1 } else { 1 };
        if out.len() + k > n { return None; }
        out.resize(out.len() + k, [(c >> 11 << 3) as u8, ((c >> 6 & 31) << 3) as u8, ((c & 31) << 3) as u8]);
    }
    (out.len() == n).then_some(out)
}

pub type Thumb = (u32, u32, Vec<[u8; 3]>);
/// `layers`: RLE já cifrado com `key`.
pub struct File<'a, L: AsRef<[u8]>> {
    pub printer: &'a Printer, pub settings: &'a Settings, pub version: u32, pub key: u32, pub ml: f32, pub seconds: u32,
    pub layers: &'a [L], pub big: Thumb, pub small: Thumb,
}

struct W(Vec<u8>);
impl W {
    fn u(&mut self, v: &[u32]) { for x in v { self.0.extend(x.to_le_bytes()); } }
    fn f(&mut self, v: &[f32]) { for x in v { self.0.extend(x.to_le_bytes()); } }
    fn at(&self) -> u32 { self.0.len() as u32 }
}

pub fn write<L: AsRef<[u8]>>(f: &File<L>) -> Result<Vec<u8>> {
    if !(2..=3).contains(&f.version) { return Err("Só gravo CTB versão 2 ou 3.".into()); }
    let (s, n) = (f.settings, f.layers.len());
    let total: usize = f.layers.iter().map(|l| l.as_ref().len() + 120).sum();
    if total > 0xF000_0000 { return Err("Arquivo grande demais para CTB.".into()); }
    let z = |i: usize| (i + 1) as f32 * s.layer;
    let bottom = |i: usize| i < s.bottom_layers as usize;
    let mut w = W(Vec::with_capacity(total + 500_000));
    w.0.resize(112, 0);
    let mut thumb = |t: &Thumb| {
        let at = w.at();
        let d = thumb_encode(&t.2);
        w.u(&[t.0, t.1, at + 32, d.len() as u32, 0, 0, 0, 0]);
        w.0.extend(d);
        at
    };
    let (big, small) = (thumb(&f.big), thumb(&f.small));
    let params = w.at();
    w.f(&[s.lift, s.bottom_lift_speed, s.lift, s.lift_speed, s.retract_speed, f.ml, f.ml * s.density, 0.0, s.light_off(true), s.light_off(false)]);
    w.u(&[s.bottom_layers, 0, 0, 0, 0]);
    let info = w.at();
    w.f(&[0.0; 7]);
    w.u(&[info + 76, f.printer.name.len() as u32, 0x0f, 0, 8, 0x0106_0300, 0, 0, 0, 0, 0, 0]);
    w.0.extend(f.printer.name.as_bytes());
    let table = w.at();
    w.0.resize(w.0.len() + 36 * n, 0);
    let head = if f.version == 3 { 84 } else { 36 };
    for (i, l) in f.layers.iter().enumerate() {
        let l = l.as_ref();
        let addr = w.at() + if f.version == 3 { 84 } else { 0 };
        let mut d = W(vec![]);
        d.f(&[z(i), if bottom(i) { s.bottom_exposure } else { s.exposure }, s.light_off(bottom(i))]);
        d.u(&[addr, l.len() as u32, 0, head, 0, 0]);
        if f.version == 3 {
            w.0.extend(&d.0);
            w.u(&[l.len() as u32 + 84]);
            w.f(&[s.lift, if bottom(i) { s.bottom_lift_speed } else { s.lift_speed }, 0.0, 0.0, s.retract_speed, 0.0, 0.0, 0.0, 0.0, 0.0, 255.0]);
        }
        w.0.extend(l);
        let o = table as usize + 36 * i;
        w.0[o..o + 36].copy_from_slice(&d.0);
    }
    let p = f.printer;
    let mut h = W(vec![]);
    h.u(&[MAGIC_V3, f.version]);
    h.f(&p.size);
    h.u(&[0, 0]);
    h.f(&[z(n.max(1) - 1), s.layer, s.exposure, s.bottom_exposure, s.light_off(false)]);
    h.u(&[s.bottom_layers, p.res[0], p.res[1], big, table, n as u32, small, f.seconds, 1, params, 60, 1, 0x00ff_00ff, f.key, info, 76]);
    w.0[..112].copy_from_slice(&h.0);
    Ok(w.0)
}

pub struct Parsed { pub version: u32, pub key: u32, pub printer: Printer, pub settings: Settings, pub ml: f32, pub seconds: u32, pub layers: Vec<Vec<u8>>, pub thumb: Option<Thumb> }

pub fn read(d: &[u8]) -> Result<Parsed> {
    let bad = || "CTB inválido ou truncado.".to_string();
    let get = |o: usize, n: usize| d.get(o..o.checked_add(n)?);
    let u = |o: usize| get(o, 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).ok_or_else(bad);
    let f = |o: usize| u(o).map(f32::from_bits);
    let magic = u(0)?;
    if magic != MAGIC_V3 && magic != MAGIC_V4 { return Err("Formato não suportado: só leio CTB v2 a v5 sem criptografia total.".into()); }
    let (version, n, table, pp) = (u(4)?, u(68)? as usize, u(64)? as usize, u(84)? as usize);
    if n == 0 || get(table, n.checked_mul(36).ok_or_else(bad)?).is_none() { return Err(bad()); }
    let mut layers = Vec::with_capacity(n);
    for i in 0..n {
        let o = table + 36 * i;
        let at = u(o + 12)? as u64 + ((u(o + 20)? as u64) << 32);
        layers.push(get(at as usize, u(o + 16)? as usize).ok_or_else(bad)?.to_vec());
    }
    let info = u(104)? as usize;
    // Até a v3 a espera vem somada ao tempo do motor; aqui separamos de novo.
    let motor = (f(pp + 8)? / f(pp + 12)? + f(pp + 8)? / f(pp + 16)?) * 60.0;
    let rest = if version >= 4 && info > 0 { f(info + 52)? } else { (f(44)? - motor).clamp(0.0, 30.0) };
    let name = (|| std::str::from_utf8(get(u(info + 28).ok()? as usize, u(info + 32).ok()?.min(64) as usize)?).ok().map(str::to_owned))().unwrap_or_default();
    let settings = Settings { layer: f(32)?, exposure: f(36)?, bottom_exposure: f(40)?, bottom_layers: u(48)?, lift: f(pp + 8)?, lift_speed: f(pp + 12)?,
        bottom_lift_speed: f(pp + 4)?, retract_speed: f(pp + 16)?, rest, density: if f(pp + 20)? > 0.0 { f(pp + 24)? / f(pp + 20)? } else { 1.1 } };
    let t = u(60)? as usize;
    let thumb = (|| {
        let (w, h) = (u(t).ok()?, u(t + 4).ok()?);
        if w == 0 || h == 0 || w > 2000 || h > 2000 { return None; }
        Some((w, h, thumb_decode(get(u(t + 8).ok()? as usize, u(t + 12).ok()? as usize)?, (w * h) as usize)?))
    })();
    Ok(Parsed { version, key: u(100)?, printer: Printer { name, res: [u(52)?, u(56)?], size: [f(8)?, f(12)?, f(16)?] }, settings, ml: f(pp + 20)?, seconds: u(76)?, layers, thumb })
}

impl Parsed {
    pub fn image(&self, i: usize) -> Result<Vec<u8>> {
        let mut l = self.layers[i].clone();
        crypt(self.key, i as u32, &mut l);
        rle_decode(&l, self.printer.res[0] as usize * self.printer.res[1] as usize)
    }
    /// Decodifica todas as camadas e devolve o volume em ml.
    pub fn verify(&self) -> Result<f32> {
        let s = (0..self.layers.len()).into_par_iter().map(|i| Ok(self.image(i)?.iter().map(|&v| v as u64).sum::<u64>() as f64)).collect::<Result<Vec<_>>>()?;
        let a = self.printer.size[0] as f64 / self.printer.res[0] as f64 * self.printer.size[1] as f64 / self.printer.res[1] as f64;
        Ok((s.iter().sum::<f64>() / 255.0 * a * self.settings.layer as f64 / 1000.0) as f32)
    }
    fn thumb(&self, w: u32, h: u32) -> Thumb {
        let mut out = vec![[12u8, 14, 18]; (w * h) as usize];
        if let Some((tw, th, px)) = &self.thumb {
            let k = (*tw as f32 / w as f32).max(*th as f32 / h as f32);
            for y in 0..h { for x in 0..w {
                let sx = (x as f32 + 0.5 - w as f32 / 2.0) * k + *tw as f32 / 2.0;
                let sy = (y as f32 + 0.5 - h as f32 / 2.0) * k + *th as f32 / 2.0;
                if sx >= 0.0 && sy >= 0.0 && sx < *tw as f32 && sy < *th as f32 { out[(y * w + x) as usize] = px[(sy as u32 * tw + sx as u32) as usize]; }
            } }
        }
        (w, h, out)
    }
}

/// Reescreve um CTB em v2/v3 sem tocar nos dados das camadas.
pub fn convert(d: &[u8], version: u32) -> Result<Vec<u8>> {
    let p = read(d)?;
    p.settings.check()?;
    p.verify()?;
    write(&File { printer: &p.printer, settings: &p.settings, version, key: p.key, ml: p.ml, seconds: p.settings.seconds(p.layers.len()), layers: &p.layers, big: p.thumb(400, 300), small: p.thumb(200, 125) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{mesh::{center_on_plate, cuboid}, slicer::{Item, Job}};

    #[test]
    fn rle_ida_e_volta() {
        let mut img = vec![0u8; 3_000_000];
        img[5] = 255; img[7..300].fill(255); img[500..40_000].fill(129);
        assert_eq!(rle_decode(&rle_encode(&img), img.len()).unwrap(), img);
        assert!(rle_decode(&rle_encode(&img), 10).is_err());
    }

    #[test]
    fn exporta_le_e_converte() {
        let mut t = cuboid([0.0; 3], [10.0, 20.0, 2.0]);
        center_on_plate(&mut t);
        let (p, s) = (Printer::mars_2_pro(), Settings::default());
        let items = [Item { tris: &t, hollow: None, angle: 30.0, offset: [5.0, -8.0] }];
        for v in [2, 3] {
            let (d, sum) = Job::new(&items, &p, s.layer).unwrap().export(&s, v, |w, h| vec![[1, 2, 3]; (w * h) as usize], |_, _| {}).unwrap();
            assert_eq!(sum.layers, 40);
            assert!((sum.ml - 0.4).abs() < 0.002, "{}", sum.ml);
            let c = read(&d).unwrap();
            assert_eq!((c.version, c.printer.res, c.settings.bottom_layers), (v, p.res, 5));
            assert!((c.verify().unwrap() - 0.4).abs() < 0.004);
            assert!((c.settings.rest - 0.5).abs() < 0.06);
            let again = read(&convert(&d, 5 - v).unwrap()).unwrap();
            assert_eq!(again.layers, c.layers);
            assert!(read(&d[..d.len() - 9]).is_err());
        }
        assert!(Job::new(&[Item { tris: &t, hollow: None, angle: 0.0, offset: [40.0, 0.0] }], &p, 0.05).is_err());
    }
}
