use crate::Result;
use std::{collections::HashMap, path::Path};

pub type V3 = [f32; 3];
pub type Tri = [V3; 3];

pub fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn norm(a: V3) -> V3 {
    let l = dot(a, a).sqrt().max(1e-20);
    [a[0] / l, a[1] / l, a[2] / l]
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Bounds { pub min: V3, pub max: V3 }
impl Bounds {
    pub fn size(&self) -> V3 { sub(self.max, self.min) }
}

pub fn bounds(tris: &[Tri]) -> Bounds {
    let mut b = Bounds { min: [f32::MAX; 3], max: [f32::MIN; 3] };
    for v in tris.iter().flatten() {
        for k in 0..3 {
            b.min[k] = b.min[k].min(v[k]);
            b.max[k] = b.max[k].max(v[k]);
        }
    }
    b
}

/// Volume com sinal, em mm³. Cascas sobrepostas contam mais de uma vez.
pub fn volume(tris: &[Tri]) -> f64 {
    tris.iter().map(|t| dot(t[0], cross(t[1], t[2])) as f64 / 6.0).sum()
}

pub fn load_stl(path: &Path) -> Result<Vec<Tri>> {
    let d = std::fs::read(path).map_err(|e| format!("Não consegui ler {}: {e}", path.display()))?;
    let tris = parse_stl(&d)?;
    if tris.is_empty() { return Err("O STL não tem triângulos.".into()); }
    if tris.iter().flatten().flatten().any(|v| !v.is_finite()) {
        return Err("O STL tem coordenadas inválidas.".into());
    }
    Ok(tris)
}

pub fn parse_stl(d: &[u8]) -> Result<Vec<Tri>> {
    if d.len() >= 84 {
        let n = u32::from_le_bytes(d[80..84].try_into().unwrap()) as usize;
        if n.checked_mul(50).and_then(|x| x.checked_add(84)) == Some(d.len()) {
            let f = |o: usize| f32::from_le_bytes(d[o..o + 4].try_into().unwrap());
            return Ok((0..n).map(|i| {
                let o = 84 + i * 50 + 12;
                std::array::from_fn(|v| std::array::from_fn(|k| f(o + v * 12 + k * 4)))
            }).collect());
        }
    }
    let s = std::str::from_utf8(d).map_err(|_| "Arquivo não é um STL válido (binário truncado?).".to_string())?;
    let mut vs: Vec<V3> = vec![];
    for l in s.lines() {
        if let Some(r) = l.trim().strip_prefix("vertex") {
            let c: Vec<f32> = r.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            if c.len() != 3 { return Err("Vértice inválido no STL ASCII.".into()); }
            vs.push([c[0], c[1], c[2]]);
        }
    }
    if vs.is_empty() || vs.len() % 3 != 0 { return Err("Arquivo não é um STL válido.".into()); }
    Ok(vs.chunks(3).map(|c| [c[0], c[1], c[2]]).collect())
}

/// Centraliza em X/Y e apoia em Z = 0.
pub fn center_on_plate(tris: &mut [Tri]) {
    let b = bounds(tris);
    let o = [(b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0, b.min[2]];
    for v in tris.iter_mut().flatten() { *v = sub(*v, o); }
}

/// Reordena os triângulos: primeiro o modelo (maior componente), depois os suportes.
/// Devolve (triângulos do modelo, número de componentes).
pub fn split_body(tris: &mut Vec<Tri>) -> (usize, usize) {
    fn find(p: &mut [u32], mut i: u32) -> u32 {
        while p[i as usize] != i {
            p[i as usize] = p[p[i as usize] as usize];
            i = p[i as usize];
        }
        i
    }
    let mut ids: HashMap<[u32; 3], u32> = HashMap::with_capacity(tris.len() / 2);
    let mut parent: Vec<u32> = vec![];
    let mut first = Vec::with_capacity(tris.len());
    for t in tris.iter() {
        let v = t.map(|p| *ids.entry(p.map(|c| (c + 0.0).to_bits())).or_insert_with(|| {
            parent.push(parent.len() as u32);
            parent.len() as u32 - 1
        }));
        let a = find(&mut parent, v[0]);
        for &o in &v[1..] {
            let b = find(&mut parent, o);
            parent[b as usize] = a;
        }
        first.push(v[0]);
    }
    let mut count: HashMap<u32, usize> = HashMap::new();
    let root: Vec<u32> = first.iter().map(|&v| find(&mut parent, v)).collect();
    for &r in &root { *count.entry(r).or_default() += 1; }
    let main = *count.iter().max_by_key(|(r, n)| (**n, **r)).unwrap().0;
    let (mut body, mut rest) = (vec![], vec![]);
    for (t, r) in tris.iter().zip(root) {
        if r == main { body.push(*t) } else { rest.push(*t) }
    }
    let n = body.len();
    body.append(&mut rest);
    *tris = body;
    (n, count.len())
}

/// Arestas sem par: buracos ou faces viradas. Muitas delas estragam o preenchimento.
pub fn open_edges(tris: &[Tri]) -> usize {
    let mut e: HashMap<([u32; 3], [u32; 3]), i32> = HashMap::with_capacity(tris.len() * 3 / 2);
    for t in tris {
        let k = t.map(|p| p.map(|c| (c + 0.0).to_bits()));
        for i in 0..3 {
            let (a, b) = (k[i], k[(i + 1) % 3]);
            if a < b { *e.entry((a, b)).or_default() += 1 } else if b < a { *e.entry((b, a)).or_default() -= 1 }
        }
    }
    e.values().filter(|v| **v != 0).count()
}

/// Caixa fechada, usada em testes.
pub fn cuboid(a: V3, b: V3) -> Vec<Tri> {
    let p = |i: usize| [if i & 1 > 0 { b[0] } else { a[0] }, if i & 2 > 0 { b[1] } else { a[1] }, if i & 4 > 0 { b[2] } else { a[2] }];
    [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]]
        .iter().flat_map(|q| [[p(q[0]), p(q[1]), p(q[2])], [p(q[0]), p(q[2]), p(q[3])]]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separa_suportes_e_acusa_malha_aberta() {
        let mut t = cuboid([5.0; 3], [6.0; 3]);
        t.extend(cuboid([0.0; 3], [2.0; 3]));
        t.push([[9.0; 3], [9.0, 9.0, 10.0], [9.0, 10.0, 9.0]]);
        assert_eq!(open_edges(&t[..24]), 0);
        assert_eq!(open_edges(&t), 3);
        assert_eq!(split_body(&mut t), (12, 3));
        assert!((volume(&cuboid([0.0; 3], [2.0; 3])) - 8.0).abs() < 1e-4);
    }
    #[test]
    fn stl_invalido_da_erro() {
        assert!(parse_stl(b"solid x\nendsolid").is_err());
        assert!(parse_stl(&[0; 90]).is_err());
    }
}
