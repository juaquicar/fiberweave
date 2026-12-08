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
