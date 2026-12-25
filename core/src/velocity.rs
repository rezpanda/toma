//! De golpes a capas de velocity. El golpe más fuerte va a 127 y cada `rango / 126` dB menos baja un paso. Las zonas no se
//! solapan y siempre cubren de 1 a 127.

use crate::config::VelMode;

fn targets(levels: &[f64], range_db: f64) -> Vec<f64> {
    let max = levels.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    levels.iter().map(|l| (127.0 + (l - max) * 126.0 / range_db).clamp(1.0, 127.0)).collect()
}

/// Ajuste no decreciente por mínimos cuadrados (bloques que se juntan).
fn isotonic(y: &[f64]) -> Vec<f64> {
    let mut blocks: Vec<(f64, f64)> = Vec::new();
    for &v in y {
        blocks.push((v, 1.0));
        while blocks.len() > 1 {
            let (b, a) = (blocks[blocks.len() - 1], blocks[blocks.len() - 2]);
            if a.0 / a.1 <= b.0 / b.1 {
                break;
            }
            blocks.pop();
            let last = blocks.len() - 1;
            blocks[last] = (a.0 + b.0, a.1 + b.1);
        }
    }
    blocks.iter().flat_map(|&(s, c)| std::iter::repeat_n(s / c, c as usize)).collect()
}

fn subsample(order: &[usize], k: usize) -> Vec<usize> {
    if order.len() <= k {
        return order.to_vec();
    }
    let top = (order.len() - 1) as f64;
    (0..k).map(|i| order[if k == 1 { 0 } else { (i as f64 * top / (k - 1) as f64).round_ties_even() as usize }]).collect()
}

/// Como `subsample`, pero los de `must` entran siempre, cada uno en el sitio del más parecido.
fn subsample_with(order: &[usize], k: usize, must: &[bool]) -> Vec<usize> {
    let mut keep = subsample(order, k);
    let rank: std::collections::HashMap<usize, usize> = order.iter().enumerate().map(|(r, &i)| (i, r)).collect();
    for &i in order.iter().filter(|&&i| must[i]) {
        if !keep.contains(&i)
            && let Some(slot) = (0..keep.len()).filter(|&s| !must[keep[s]]).min_by_key(|&s| rank[&keep[s]].abs_diff(rank[&i]))
        {
            keep[slot] = i;
        }
    }
    keep.sort_by_key(|i| rank[i]);
    keep
}

/// Velocity de cada golpe (en el orden de `levels`); `None` si no cabe. Los de `must` se eligen antes que los demás.
pub fn assign(levels: &[f64], must: &[bool], mode: VelMode, range_db: f64, max_layers: usize) -> Vec<Option<u8>> {
    let n = levels.len();
    let mut out = vec![None; n];
    if n == 0 {
        return out;
    }
    let max_layers = max_layers.clamp(1, 127);
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| levels[a].total_cmp(&levels[b]));
    let tgt = targets(levels, range_db);
    match mode {
        VelMode::Rank => {
            let keep = subsample_with(&order, max_layers, must);
            let m = keep.len();
            for (k, &i) in keep.iter().enumerate() {
                out[i] = Some(if m == 1 { 127 } else { (1.0 + 126.0 * k as f64 / (m - 1) as f64).round_ties_even() as u8 });
            }
        }
        VelMode::Strict => {
            let mut best: std::collections::BTreeMap<u8, usize> = Default::default();
            for &i in &order {
                let v = tgt[i].round_ties_even();
                let closer = best.get(&(v as u8)).is_none_or(|&c: &usize| (must[i], (tgt[c] - v).abs()) > (must[c], (tgt[i] - v).abs()));
                if closer {
                    best.insert(v as u8, i);
                }
            }
            // dos metidos a mano en la misma velocity: el segundo, a la libre más cercana
            for &i in order.iter().filter(|&&i| must[i]) {
                if best.values().all(|&b| b != i) {
                    let v = tgt[i].round_ties_even() as i32;
                    let free = (1..=127u8).filter(|v| best.get(v).is_none_or(|&b| !must[b])).min_by_key(|&f| (f as i32 - v).abs());
                    if let Some(f) = free {
                        best.insert(f, i);
                    }
                }
            }
            let vs: Vec<u8> = best.keys().copied().collect();
            let forced: Vec<bool> = best.values().map(|&i| must[i]).collect();
            for k in subsample_with(&(0..vs.len()).collect::<Vec<_>>(), max_layers, &forced) {
                out[best[&vs[k]]] = Some(vs[k]);
            }
        }
        VelMode::Spread => {
            let keep = subsample_with(&order, max_layers, must);
            let m = keep.len();
            // v_k = z_k + k con z no decreciente  ⇔  v estrictamente creciente
            let y: Vec<f64> = keep.iter().enumerate().map(|(k, &i)| tgt[i] - k as f64).collect();
            for (k, (&i, z)) in keep.iter().zip(isotonic(&y)).enumerate() {
                out[i] = Some((z.round_ties_even().clamp(1.0, (128 - m) as f64) as usize + k) as u8);
            }
        }
    }
    out
}

/// Zonas contiguas (de, a) para velocities ordenadas y distintas.
pub fn zones(vs: &[u8]) -> Vec<(u8, u8)> {
    let mid = |a: u8, b: u8| ((a as u16 + b as u16) / 2) as u8;
    (0..vs.len())
        .map(|k| {
            let lo = if k == 0 { 1 } else { mid(vs[k - 1], vs[k]) + 1 };
            let hi = if k + 1 == vs.len() { 127 } else { mid(vs[k], vs[k + 1]) };
            (lo, hi)
        })
        .collect()
}

/// Ganancia (dB) que lleva cada sample en cada velocity para que el nivel siga una línea entre golpes: en la velocity de un
/// golpe, 0; por debajo del más flojo, la misma cuesta que el reparto (`range_db` entre 127 y 1). `points`: velocity y nivel de
/// cada capa, en orden; `zones`, las suyas.
pub fn between(points: &[(u8, f64)], zones: &[(u8, u8)], range_db: f64) -> [f32; 128] {
    let mut out = [0.0; 128];
    let Some((&first, &last)) = points.first().zip(points.last()) else { return out };
    let level = |v: u8| {
        if v <= first.0 {
            return first.1 - (first.0 - v) as f64 * range_db / 126.0;
        }
        match points.iter().position(|p| p.0 >= v) {
            Some(k) => {
                let (a, b) = (points[k - 1], points[k]);
                a.1 + (b.1 - a.1) * (v - a.0) as f64 / (b.0 - a.0) as f64
            }
            None => last.1,
        }
    };
    for (p, z) in points.iter().zip(zones) {
        for v in z.0..=z.1 {
            out[v as usize] = (level(v) - p.1) as f32;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_gives_distinct_rising_velocities_and_covers_everything() {
        let levels: Vec<f64> = (0..300).map(|i| -((i * 7919 % 300) as f64) / 10.0).collect();
        for mode in [VelMode::Spread, VelMode::Strict, VelMode::Rank] {
            let v = assign(&levels, &[false; 300], mode, 36.0, 64);
            let mut kept: Vec<(f64, u8)> = levels.iter().zip(&v).filter_map(|(&l, v)| v.map(|v| (l, v))).collect();
            kept.sort_by(|a, b| a.0.total_cmp(&b.0));
            assert!(kept.len() <= 64 && kept.windows(2).all(|w| w[0].1 < w[1].1), "{mode:?}");
            let z = zones(&kept.iter().map(|k| k.1).collect::<Vec<_>>());
            assert_eq!((z[0].0, z[z.len() - 1].1), (1, 127));
            assert!(z.windows(2).all(|w| w[0].1 + 1 == w[1].0 && w[0].0 <= w[0].1));
        }
    }

    #[test]
    fn what_is_put_in_by_hand_always_fits() {
        let levels: Vec<f64> = (0..300).map(|i| -((i * 7919 % 300) as f64) / 60.0).collect();
        let must: Vec<bool> = (0..300).map(|i| i % 37 == 5).collect();
        for mode in [VelMode::Spread, VelMode::Strict, VelMode::Rank] {
            let v = assign(&levels, &must, mode, 36.0, 40);
            assert!(must.iter().zip(&v).all(|(m, v)| !m || v.is_some()), "{mode:?}");
            let mut vs: Vec<u8> = v.iter().flatten().copied().collect();
            assert!(vs.len() <= 40);
            vs.sort();
            assert!(vs.windows(2).all(|w| w[0] < w[1]), "{mode:?}");
        }
    }

    #[test]
    fn interpolation_is_a_rising_line_through_the_hits() {
        let points = [(40, -20.0), (80, -10.0), (127, 0.0)];
        let z = zones(&[40, 80, 127]);
        let g = between(&points, &z, 36.0);
        let heard = |v: u8| g[v as usize] as f64 + points[z.iter().position(|z| (z.0..=z.1).contains(&v)).unwrap()].1;
        for (v, level) in points {
            assert!((heard(v) - level).abs() < 1e-6, "en un golpe suena el golpe");
        }
        let curve: Vec<f64> = (1..=127).map(heard).collect();
        assert!(curve.windows(2).all(|w| w[1] > w[0] && w[1] - w[0] < 0.4), "sube siempre y sin saltos");
        assert!((heard(60) + 15.0).abs() < 1e-5 && (heard(1) + 20.0 + 39.0 * 36.0 / 126.0).abs() < 1e-5);
    }

    #[test]
    fn spread_keeps_every_hit_near_its_level() {
        let v = assign(&[0.0, -0.2, -0.4, -18.0, -36.0], &[false; 5], VelMode::Spread, 36.0, 64);
        assert!(v.iter().all(Option::is_some));
        assert_eq!(v[0], Some(127));
        assert!(v[3].unwrap().abs_diff(64) <= 2 && v[4].unwrap() <= 3);
        assert_eq!(zones(&[10, 20]), [(1, 15), (16, 127)]);
    }
}
