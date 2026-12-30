//! Página HTML única: a tela do app com os dados da mesa embutidos.
use crate::{mesh::Tri, render, session::{layer_image, project, Ready, Session}, Result};
use rayon::prelude::*;
use serde_json::json;
use std::{collections::HashMap, io::Write};

pub fn base64(d: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(d.len() * 4 / 3 + 4);
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { s.push(if i > c.len() { '=' } else { T[(n >> (18 - 6 * i) & 63) as usize] as char }); }
    }
    s
}

/// Vértices únicos em 16 bits (passo de ~1 µm) e índices em diferenças, tudo comprimido com zlib.
/// Formato: triângulos u32, vértices u32, mínimo 3 f32, passo f32, posições u16, índices varint.
fn pack(t: &[Tri]) -> Result<String> {
    let b = crate::mesh::bounds(t);
    let step = b.size().into_iter().fold(0.0, f32::max).max(1e-6) / 65535.0;
    let (mut ids, mut pos, mut idx) = (HashMap::with_capacity(t.len()), vec![], Vec::with_capacity(t.len() * 4));
    let mut last = 0i64;
    for v in t.iter().flatten() {
        let q: [u16; 3] = std::array::from_fn(|k| ((v[k] - b.min[k]) / step).round() as u16);
        let n = ids.len() as i64;
        let i = *ids.entry(q).or_insert_with(|| { pos.extend(q.iter().flat_map(|c| c.to_le_bytes())); n });
        let d = i - last;
        last = i;
        let mut z = ((d << 1) ^ (d >> 63)) as u64;
        while z > 127 { idx.push(z as u8 | 128); z >>= 7; }
        idx.push(z as u8);
    }
    let mut e = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
    let head: Vec<u8> = [t.len() as u32, ids.len() as u32].iter().flat_map(|v| v.to_le_bytes()).chain(b.min.iter().chain([&step]).flat_map(|v| v.to_le_bytes())).collect();
    for part in [&head, &pos, &idx] { e.write_all(part).map_err(|e| e.to_string())?; }
    Ok(base64(&e.finish().map_err(|e| e.to_string())?))
}

pub fn build(s: &Session, r: &[Ready]) -> Result<Vec<u8>> {
    let file = project().join("dist/pagina.html");
    let html = std::fs::read_to_string(&file).map_err(|_| format!("Falta {}. Rode `pnpm build` no projeto.", file.display()))?;
    let (a, b) = html.split_once("<!--DADOS-->").ok_or("dist/pagina.html está desatualizado. Rode `pnpm build`.")?;
    let meshes = r.par_iter().map(|r| Ok(json!({ "mesh": pack(&r.tris)?, "cavity": r.hollow.as_ref().map(|h| pack(&h.surface())).transpose()? }))).collect::<Result<Vec<_>>>()?;
    let top = s.models.iter().map(|m| m.size[2]).fold(0.0, f32::max);
    let n = ((top / s.settings.layer).round() as usize).max(1);
    let count = n.min(160);
    let picks: Vec<usize> = (0..count).map(|i| (i + 1) * n / count - 1).collect();
    // Só um punhado por vez: cada camada inteira ocupa 4 MB.
    let layers = picks.iter().map(|&l| { let (w, h, d) = layer_image(r, s.settings.layer, l)?; Ok(json!([l, base64(&render::png(w, h, png::ColorType::Grayscale, &d)?)])) }).collect::<Result<Vec<_>>>()?;
    let mut screen = s.screen();
    // Caminhos do disco não vão para um arquivo que pode ser compartilhado.
    for m in screen["models"].as_array_mut().into_iter().flatten() { m["path"] = "".into(); }
    let data = json!({ "session": screen, "meshes": meshes, "layers": layers }).to_string().replace('<', "\\u003c");
    Ok([a, "<script type=\"application/json\" id=\"dados\">", &data, "</script>", b].concat().into_bytes())
}
