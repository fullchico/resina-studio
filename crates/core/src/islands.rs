use crate::{mesh::{bounds, Tri}, slicer::{spans, Buckets}};
use rayon::prelude::*;

/// Região que começa a imprimir sem nada embaixo.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Island { pub pos: [f32; 3], pub area: f32 }

/// Compara uma camada com a anterior e devolve (x, y, pixels) das regiões soltas.
pub fn loose(cur: &[bool], prev: &[bool], w: usize, min: usize) -> Vec<(usize, usize, usize)> {
    let h = cur.len() / w;
    let mut seen = vec![false; cur.len()];
    let (mut out, mut st) = (vec![], vec![]);
    let under = |i: usize| {
        let (x, y) = (i % w, i / w);
        prev[i] || x > 0 && prev[i - 1] || x + 1 < w && prev[i + 1] || y > 0 && prev[i - w] || y + 1 < h && prev[i + w]
    };
    for i in 0..cur.len() {
        if !cur[i] || seen[i] { continue; }
        let (mut held, mut n, mut sx, mut sy) = (false, 0, 0, 0);
        let mut cells = vec![];
        seen[i] = true; st.push(i);
        while let Some(j) = st.pop() {
            let (x, y) = (j % w, j / w);
            held |= under(j);
            n += 1; sx += x; sy += y;
            if cells.len() < 4096 { cells.push(j); }
            for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) { for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                let k = yy * w + xx;
                if cur[k] && !seen[k] { seen[k] = true; st.push(k); }
            } }
        }
        if held || n < min { continue; }
        // Usa um pixel da própria região: o centro de uma forma em U cairia fora dela.
        let c = cells.iter().min_by_key(|&&j| (j % w * n).abs_diff(sx) + (j / w * n).abs_diff(sy)).unwrap();
        out.push((c % w, c / w, n));
    }
    out
}

pub fn find(tris: &[Tri], p: f32) -> Vec<Island> {
    let b = bounds(tris);
    let (x0, y0) = (b.min[0] - p, b.min[1] - p);
    let (w, h) = ((b.size()[0] / p) as usize + 3, (b.size()[1] / p) as usize + 3);
    let k = Buckets::new(tris, p);
    let fill = |l: usize| {
        let mut m = vec![false; w * h];
        spans(k.layers[l].iter().map(|&i| &tris[i as usize]), k.z(l), y0, p, h, |r, a, b| {
            let (i, j) = (((a - x0) / p - 0.5).ceil().max(0.0) as usize, (((b - x0) / p - 0.5).ceil().max(0.0) as usize).min(w));
            if i < j { m[r * w + i..r * w + j].fill(true); }
        });
        m
    };
    let n = k.layers.len();
    let mut out: Vec<Island> = (1..n).collect::<Vec<_>>().par_chunks(16).flat_map_iter(|c| {
        let mut prev = fill(c[0] - 1);
        let mut out = vec![];
        for &l in c {
            let cur = fill(l);
            out.extend(loose(&cur, &prev, w, 4).into_iter().map(|(x, y, n)| Island { pos: [x0 + (x as f32 + 0.5) * p, y0 + (y as f32 + 0.5) * p, k.z(l)], area: n as f32 * p * p }));
            prev = cur;
        }
        out
    }).collect();
    out.sort_by(|a, b| b.area.total_cmp(&a.area));
    out
}

#[cfg(test)]
mod tests {
    use crate::mesh::cuboid;
    #[test]
    fn acha_so_o_bloco_solto() {
        let mut t = cuboid([0.0; 3], [5.0; 3]);
        assert!(super::find(&t, 0.1).is_empty());
        t.extend(cuboid([8.0, 0.0, 3.0], [10.0, 2.0, 5.0]));
        let v = super::find(&t, 0.1);
        assert_eq!(v.len(), 1);
        assert!((v[0].area - 4.0).abs() < 0.3 && (v[0].pos[2] - 3.05).abs() < 0.1);
    }
}
