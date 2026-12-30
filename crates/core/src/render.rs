//! Imagens do modelo e das camadas, para o Claude enxergar e para a tela da impressora.
use crate::{hollow::Hollow, mesh::{cross, dot, norm, sub, Tri, V3}, slicer::Item, Result};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct View {
    /// Graus em volta da peça e acima da mesa (negativo olha por baixo).
    pub azimuth: f32, pub elevation: f32,
    /// Esconde o que passa deste X e desta altura, em mm.
    pub cut: Option<f32>, pub top: Option<f32>,
    pub supports: bool,
}
impl Default for View { fn default() -> Self { View { azimuth: -51.0, elevation: 24.0, cut: None, top: None, supports: true } } }

pub struct Part<'a> { pub tris: &'a [Tri], pub angle: f32, pub offset: [f32; 2], pub hollow: Option<&'a Hollow>, pub cavity: bool }

pub fn render(parts: &[Part], v: &View, w: u32, h: u32) -> Vec<[u8; 3]> {
    let (sa, ca) = v.azimuth.to_radians().sin_cos();
    let (se, ce) = v.elevation.to_radians().sin_cos();
    let eye = [ce * ca, ce * sa, se];
    let (r, u) = ([-sa, ca, 0.0], [-se * ca, -se * sa, ce]);
    let light = norm(std::array::from_fn(|k| eye[k] + 0.6 * u[k] - 0.5 * r[k]));
    let world = |p: &Part, q: V3| { let (s, c) = p.angle.to_radians().sin_cos(); [c * q[0] - s * q[1] + p.offset[0], s * q[0] + c * q[1] + p.offset[1], q[2]] };
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for p in parts { for q in p.tris.iter().flatten() {
        let q = world(p, *q);
        let (x, y) = (dot(q, r), dot(q, u));
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    } }
    let k = (w as f32 / (b[2] - b[0]).max(1e-3)).min(h as f32 / (b[3] - b[1]).max(1e-3)) * 0.92;
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let mut img = vec![[24u8, 28, 32]; (w * h) as usize];
    let mut zb = vec![f32::MIN; img.len()];
    for p in parts { for t in p.tris {
        let q = t.map(|x| world(p, x));
        let s = q.map(|x| [(dot(x, r) - cx) * k + w as f32 / 2.0, h as f32 / 2.0 - (dot(x, u) - cy) * k, dot(x, eye)]);
        let a = (s[1][0] - s[0][0]) * (s[2][1] - s[0][1]) - (s[1][1] - s[0][1]) * (s[2][0] - s[0][0]);
        if a.abs() < 1e-9 { continue; }
        let n = norm(cross(sub(q[1], q[0]), sub(q[2], q[0])));
        let front = dot(n, eye) > 0.0;
        let l = 0.3 + 0.7 * (if front { 1.0 } else { -1.0 } * dot(n, light)).max(0.0);
        // Laranja: resina cortada. Creme: parede da cavidade.
        let color = (if p.cavity { [243.0, 234.0, 217.0] } else if front { [176.0, 197.0, 206.0] } else { [226.0, 120.0, 58.0] }).map(|c: f32| (c * l) as u8);
        let range = |i: usize, m: u32| { let c = s.map(|q| q[i]); (c[0].min(c[1]).min(c[2]).floor().max(0.0) as u32, (c[0].max(c[1]).max(c[2]).ceil().max(0.0) as u32).min(m - 1)) };
        let ((x0, x1), (y0, y1)) = (range(0, w), range(1, h));
        for y in y0..=y1 { for x in x0..=x1 {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let e = |i: usize, j: usize| ((s[j][0] - s[i][0]) * (py - s[i][1]) - (s[j][1] - s[i][1]) * (px - s[i][0])) / a;
            let f = [e(1, 2), e(2, 0), e(0, 1)];
            if f.iter().any(|v| *v < 0.0) { continue; }
            let mix = |m: &[V3; 3], c: usize| f[0] * m[0][c] + f[1] * m[1][c] + f[2] * m[2][c];
            let (z, i) = (mix(&s, 2), (y * w + x) as usize);
            if z <= zb[i] || v.cut.is_some_and(|c| mix(&q, 0) > c) || v.top.is_some_and(|c| mix(&q, 2) > c) { continue; }
            if let (Some(hw), false) = (p.hollow, p.cavity) { if hw.void_at(std::array::from_fn(|c| mix(t, c))) > 0.0 { continue; } }
            zb[i] = z;
            img[i] = color;
        } }
    } }
    img
}

pub fn thumbnail(items: &[Item], w: u32, h: u32) -> Vec<[u8; 3]> {
    let p: Vec<Part> = items.iter().map(|i| Part { tris: i.tris, angle: i.angle, offset: i.offset, hollow: i.hollow, cavity: false }).collect();
    render(&p, &View::default(), w, h)
}

pub fn png(w: u32, h: u32, color: png::ColorType, d: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(color);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().and_then(|mut w| w.write_image_data(d)).map_err(|e| e.to_string())?;
    Ok(out)
}
