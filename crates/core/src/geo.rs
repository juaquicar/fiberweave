//! Local metric projection and small planar geometry helpers.

/// Equirectangular projection around a reference point. Good to well under
/// 0.1 % over the extent of a town, which is all a network design needs.
#[derive(Clone, Copy, Debug)]
pub struct Proj {
    pub lon0: f64,
    pub lat0: f64,
    kx: f64,
    ky: f64,
}

impl Proj {
    pub fn new(lon0: f64, lat0: f64) -> Self {
        const R: f64 = 6_371_008.8;
        let ky = R.to_radians();
        Proj {
            lon0,
            lat0,
            kx: ky * lat0.to_radians().cos(),
            ky,
        }
    }
    pub fn fwd(&self, lon: f64, lat: f64) -> [f64; 2] {
        [(lon - self.lon0) * self.kx, (lat - self.lat0) * self.ky]
    }
    pub fn inv(&self, p: [f64; 2]) -> [f64; 2] {
        [self.lon0 + p[0] / self.kx, self.lat0 + p[1] / self.ky]
    }
}

pub fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Closest point to `p` on segment `a`-`b`: (parameter in 0..=1, distance).
pub fn project(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> (f64, f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 <= 1e-12 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    };
    (t, dist(p, [a[0] + t * dx, a[1] + t * dy]))
}

/// Signed area and centroid of a ring (shoelace). Degenerate rings fall back
/// to the vertex mean with zero area.
pub fn ring_area_centroid(r: &[[f64; 2]]) -> (f64, [f64; 2]) {
    let n = r.len();
    if n == 0 {
        return (0.0, [0.0, 0.0]);
    }
    let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let (p, q) = (r[i], r[(i + 1) % n]);
        let c = p[0] * q[1] - q[0] * p[1];
        a += c;
        cx += (p[0] + q[0]) * c;
        cy += (p[1] + q[1]) * c;
    }
    if a.abs() < 1e-6 {
        let m = r.iter().fold([0.0, 0.0], |m, p| [m[0] + p[0], m[1] + p[1]]);
        return (0.0, [m[0] / n as f64, m[1] / n as f64]);
    }
    (a.abs() / 2.0, [cx / (3.0 * a), cy / (3.0 * a)])
}

/// A polyline with its loops cut out: the same start and end, and no point
/// where it touches or crosses itself.
///
/// A route can double back for a few metres where a pavement, a crossing and
/// a facade meet, and the cable that follows it then crosses over itself. An
/// inventory records a cable as a simple line (aGIS rejects one that is not),
/// and nobody lays the loop anyway: where the line meets itself, it goes
/// straight on. Works on coordinates snapped to 1e-6°, with exact arithmetic,
/// so the answer does not depend on rounding.
pub fn simple_line(line: &[[f64; 2]]) -> Vec<[f64; 2]> {
    type P = [i64; 2];
    let snap = |c: &[f64; 2]| [(c[0] * 1e6).round() as i64, (c[1] * 1e6).round() as i64];
    let turn = |a: P, b: P, c: P| -> i128 {
        (b[0] - a[0]) as i128 * (c[1] - a[1]) as i128
            - (b[1] - a[1]) as i128 * (c[0] - a[0]) as i128
    };
    // `c` is on the segment a-b, given that the three are in line
    let within = |a: P, b: P, c: P| {
        c[0] >= a[0].min(b[0])
            && c[0] <= a[0].max(b[0])
            && c[1] >= a[1].min(b[1])
            && c[1] <= a[1].max(b[1])
    };
    // where segments a-b and c-d meet, if they do
    let meet = |a: P, b: P, c: P, d: P| -> Option<P> {
        let (o1, o2, o3, o4) = (turn(a, b, c), turn(a, b, d), turn(c, d, a), turn(c, d, b));
        if (o1 > 0) != (o2 > 0) && o1 != 0 && o2 != 0 && (o3 > 0) != (o4 > 0) && o3 != 0 && o4 != 0
        {
            let t = o3 as f64 / (o3 - o4) as f64;
            return Some([
                a[0] + (t * (b[0] - a[0]) as f64).round() as i64,
                a[1] + (t * (b[1] - a[1]) as f64).round() as i64,
            ]);
        }
        if o2 == 0 && within(a, b, d) {
            Some(d)
        } else if o1 == 0 && within(a, b, c) {
            Some(c)
        } else if o3 == 0 && within(c, d, a) {
            Some(a)
        } else if o4 == 0 && within(c, d, b) {
            Some(b)
        } else {
            None
        }
    };
    let mut p: Vec<P> = line.iter().map(snap).collect();
    p.dedup();
    'again: loop {
        let n = p.len();
        for i in 0..n.saturating_sub(2) {
            for j in (i + 1..n - 1).rev() {
                let (a, b, c, d) = (p[i], p[i + 1], p[j], p[j + 1]);
                let x = if j == i + 1 {
                    // consecutive segments share b: they only clash when the
                    // second folds back along the first
                    let back = (a[0] - b[0]) as i128 * (d[0] - b[0]) as i128
                        + (a[1] - b[1]) as i128 * (d[1] - b[1]) as i128;
                    (turn(a, b, d) == 0 && back > 0).then_some(d)
                } else {
                    // a line that ends where it starts is a ring, not a clash
                    meet(a, b, c, d).filter(|&x| !(i == 0 && j == n - 2 && a == d && x == a))
                };
                if let Some(x) = x {
                    let tail = p.split_off(j + 1);
                    p.truncate(i + 1);
                    p.push(x);
                    p.extend(tail);
                    p.dedup();
                    continue 'again;
                }
            }
        }
        break;
    }
    if p.len() < 2 {
        return line.to_vec();
    }
    p.iter()
        .map(|q| [q[0] as f64 / 1e6, q[1] as f64 / 1e6])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::simple_line;

    #[test]
    fn a_simple_line_is_left_alone() {
        let l = [[0.0, 0.0], [0.001, 0.0], [0.001, 0.001], [0.002, 0.001]];
        assert_eq!(simple_line(&l), l);
    }

    #[test]
    fn a_loop_is_cut_where_the_line_crosses_itself() {
        // out along the x axis, round a square and back across the first leg
        let l = [
            [0.0, 0.0],
            [0.004, 0.0],
            [0.004, 0.002],
            [0.002, 0.002],
            [0.002, -0.002],
        ];
        assert_eq!(simple_line(&l), [[0.0, 0.0], [0.002, 0.0], [0.002, -0.002]]);
    }

    #[test]
    fn a_spur_walked_out_and_back_is_dropped() {
        let l = [[0.0, 0.0], [0.002, 0.0], [0.001, 0.0], [0.001, 0.003]];
        assert_eq!(simple_line(&l), [[0.0, 0.0], [0.001, 0.0], [0.001, 0.003]]);
        let l = [
            [0.0, 0.0],
            [0.002, 0.0],
            [0.002, 0.001],
            [0.002, 0.0],
            [0.003, 0.0],
        ];
        assert_eq!(simple_line(&l), [[0.0, 0.0], [0.002, 0.0], [0.003, 0.0]]);
    }

    #[test]
    fn a_line_that_touches_itself_goes_straight_on() {
        // comes back to a vertex it already passed
        let l = [
            [0.0, 0.0],
            [0.001, 0.0],
            [0.002, 0.001],
            [0.001, 0.002],
            [0.001, 0.0],
            [0.001, -0.001],
        ];
        assert_eq!(simple_line(&l), [[0.0, 0.0], [0.001, 0.0], [0.001, -0.001]]);
    }

    #[test]
    fn the_ends_stay_where_they_are() {
        let l = [[0.0, 0.0], [0.003, 0.003], [0.003, 0.0], [0.0, 0.003]];
        let s = simple_line(&l);
        assert_eq!((s[0], s[s.len() - 1]), (l[0], l[3]));
        assert_eq!(s.len(), 3);
        // a ring is not a clash, and a line of one segment has nothing to cut
        let ring = [[0.0, 0.0], [0.001, 0.0], [0.001, 0.001], [0.0, 0.0]];
        assert_eq!(simple_line(&ring), ring);
        assert_eq!(simple_line(&l[..2]), &l[..2]);
    }
}
