const POINTS: usize = 64;
const MAX_SCORE: f32 = 0.2;

type Pt = (f32, f32);

fn arc(c: Pt, r: f32, from: f32, to: f32, n: usize) -> Vec<Pt> {
    (0..=n)
        .map(|i| {
            let t = (from + (to - from) * i as f32 / n as f32).to_radians();
            (c.0 + r * t.cos(), c.1 + r * t.sin())
        })
        .collect()
}

fn line(a: Pt, b: Pt, n: usize) -> Vec<Pt> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
        })
        .collect()
}

fn templates() -> Vec<(char, Vec<Pt>)> {
    let mut t = Vec::new();
    for (lead, top) in [(true, -0.2), (false, -0.2), (true, 0.0)] {
        let mut m = Vec::new();
        if lead {
            m.extend(line((0.0, -0.6), (0.0, 1.0), 10));
            m.extend(line((0.0, 1.0), (0.0, top), 6));
        } else {
            m.extend(line((0.0, 1.0), (0.0, top), 10));
        }
        for x in [0.0, 0.5] {
            m.extend(arc((x + 0.25, top), 0.25, 180.0, 360.0, 12));
            m.extend(line((x + 0.5, top), (x + 0.5, 1.0), 8));
            if x == 0.0 {
                m.extend(line((0.5, 1.0), (0.5, top), 8));
            }
        }
        t.push(('m', m));
    }
    for width in [0.6, 1.0, 1.4] {
        let mut v = line((0.0, -1.0), (width / 2.0, 1.0), 12);
        v.extend(line((width / 2.0, 1.0), (width, -1.0), 12));
        t.push(('v', v));
    }
    t.into_iter().map(|(c, p)| (c, normalize(&p))).collect()
}

fn length(p: &[Pt]) -> f32 {
    p.windows(2)
        .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
        .sum()
}

fn resample(p: &[Pt]) -> Vec<Pt> {
    let step = length(p) / (POINTS - 1) as f32;
    let mut out = vec![p[0]];
    let mut acc = 0.0;
    let mut prev = p[0];
    let mut i = 1;
    while i < p.len() {
        let cur = p[i];
        let d = (cur.0 - prev.0).hypot(cur.1 - prev.1);
        if acc + d >= step && d > 0.0 {
            let t = (step - acc) / d;
            let q = (prev.0 + t * (cur.0 - prev.0), prev.1 + t * (cur.1 - prev.1));
            out.push(q);
            prev = q;
            acc = 0.0;
        } else {
            acc += d;
            prev = cur;
            i += 1;
        }
    }
    while out.len() < POINTS {
        out.push(*p.last().unwrap());
    }
    out.truncate(POINTS);
    out
}

fn normalize(p: &[Pt]) -> Vec<Pt> {
    let p = resample(p);
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in &p {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let size = (x1 - x0).max(y1 - y0).max(f32::EPSILON);
    let (cx, cy) = (
        p.iter().map(|q| q.0).sum::<f32>() / POINTS as f32,
        p.iter().map(|q| q.1).sum::<f32>() / POINTS as f32,
    );
    p.iter()
        .map(|&(x, y)| ((x - cx) / size, (y - cy) / size))
        .collect()
}

fn distance(a: &[Pt], b: &[Pt]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(p, q)| (p.0 - q.0).hypot(p.1 - q.1))
        .sum::<f32>()
        / POINTS as f32
}

/// Lower scores are closer matches.
pub fn recognize(stroke: &[Pt]) -> Option<(char, f32)> {
    if stroke.len() < 2 || length(stroke) <= 0.0 {
        return None;
    }
    let s = normalize(stroke);
    templates()
        .into_iter()
        .map(|(c, t)| (c, distance(&s, &t)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

pub fn letter(stroke: &[Pt]) -> Option<char> {
    recognize(stroke)
        .filter(|&(_, score)| score < MAX_SCORE)
        .map(|(c, _)| c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jitter(p: &[Pt], seed: u32, scale: (f32, f32), amount: f32) -> Vec<Pt> {
        let mut s = seed;
        let mut rnd = || {
            s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (s >> 16) as f32 / 32768.0 - 1.0
        };
        p.iter()
            .map(|&(x, y)| {
                (
                    100.0 + x * 40.0 * scale.0 + rnd() * amount,
                    200.0 + y * 40.0 * scale.1 + rnd() * amount,
                )
            })
            .collect()
    }

    #[test]
    fn letters_survive_noise_and_squash() {
        for (c, t) in templates() {
            for seed in 0..20 {
                for scale in [(1.0, 1.0), (1.3, 0.8), (0.8, 1.2)] {
                    let stroke = jitter(&t, seed, scale, 2.0);
                    let (got, score) = recognize(&stroke).unwrap();
                    assert_eq!(got, c, "seed {seed} scale {scale:?}");
                    assert!(score < MAX_SCORE, "{c}: {score}");
                }
            }
        }
    }

    #[test]
    fn lines_and_dots_are_rejected() {
        let line = line((0.0, 0.0), (100.0, 0.0), 20);
        assert!(recognize(&line).is_none_or(|(_, s)| s >= MAX_SCORE));
        let zigzag: Vec<Pt> = (0..40)
            .map(|i| (i as f32 * 5.0, if i % 2 == 0 { 0.0 } else { 30.0 }))
            .collect();
        assert!(recognize(&zigzag).is_none_or(|(_, s)| s >= MAX_SCORE));
    }
}
