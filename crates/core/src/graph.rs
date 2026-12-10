//! The civil graph, every place cable can run, with every building attached.
//!
//! Cable never runs down the middle of a road. Underground, it goes in a duct
//! under the pavement on either side, with trenches across the carriageway
//! where it has to change sides, or through a duct that already exists. On
//! facades, it is clipped along the front walls of the buildings and hung
//! across the gaps between them, falling back to the pavement ducts where
//! there is no wall to follow.
//!
//! For broad studies there is a third, simpler model: the cable follows the
//! street centre lines as a road map draws them.
//!
//! This is the expensive half of a design, so it is computed once per site
//! and deployment and reused while the user moves the central office or
//! changes the optics.

use crate::config::Deploy;
use crate::geo::{dist, project, Proj};
use crate::site::{
    class_takes_drops, Site, CLASS_AERIAL, CLASS_CROSSING, CLASS_DUCT, CLASS_FACADE, CLASS_PATH,
    CLASS_SERVICE, CLASS_STREET, CLASS_TRACK,
};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub a: u32,
    pub b: u32,
    pub len: f32,
    pub class: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct Attached {
    /// Index into `Site::buildings`.
    pub building: u32,
    /// Street node where the drop leaves the street.
    pub node: u32,
    /// Distance from that node to the building, in metres.
    pub lateral: f32,
}

pub struct Prepared {
    pub site: Site,
    pub proj: Proj,
    /// How the cable is laid; part of the graph, not of the design.
    pub deploy: Deploy,
    /// Node positions in metres.
    pub xy: Vec<[f64; 2]>,
    pub edges: Vec<Edge>,
    adj_start: Vec<u32>,
    adj: Vec<(u32, u32)>,
    /// Buildings reachable from the main street network.
    pub attached: Vec<Attached>,
    /// Buildings too far from any street, or on a disconnected fragment.
    pub unreachable: u32,
}

/// Buildings further than this from every street are left out.
const MAX_SNAP_M: f64 = 240.0;
const CELL_M: f64 = 80.0;
/// Longest stretch of street without a chance to cross it.
const CROSS_EVERY_M: f64 = 40.0;
/// Distance from the centre line to the pavement trench, for major roads,
/// streets and service roads, when no building stands closer.
const HALF_WIDTH_M: [f64; 3] = [7.0, 4.5, 3.0];
/// The trench never comes closer than this to the centre line...
const MIN_OFFSET_M: f64 = 1.0;
/// ...nor to a wall.
const WALL_CLEARANCE_M: f64 = 0.8;
/// An existing duct is joined to the new pavement ducts within this distance.
const DUCT_LINK_M: f64 = 40.0;
/// Facades this close are joined along the wall, further ones through the air.
const FACADE_TOUCH_M: f64 = 4.0;
const FACADE_SPAN_M: f64 = 30.0;
/// A facade more than this from any street is a back or courtyard wall.
const FACADE_STREET_M: f64 = 60.0;
/// How far a facade looks for a pavement duct to drop into.
const RISER_M: f64 = 25.0;

pub(crate) struct UnionFind(Vec<u32>);
impl UnionFind {
    pub(crate) fn new(n: usize) -> Self {
        UnionFind((0..n as u32).collect())
    }
    pub(crate) fn find(&mut self, mut x: u32) -> u32 {
        while self.0[x as usize] != x {
            self.0[x as usize] = self.0[self.0[x as usize] as usize];
            x = self.0[x as usize];
        }
        x
    }
    pub(crate) fn union(&mut self, a: u32, b: u32) -> bool {
        let (a, b) = (self.find(a), self.find(b));
        if a == b {
            return false;
        }
        self.0[a as usize] = b;
        true
    }
}

/// Uniform grid of segments (or points, as zero-length segments).
struct Grid {
    cell: f64,
    map: HashMap<(i32, i32), Vec<u32>>,
}
impl Grid {
    fn new(cell: f64) -> Grid {
        Grid {
            cell,
            map: HashMap::new(),
        }
    }
    fn key(&self, v: f64) -> i32 {
        (v / self.cell).floor() as i32
    }
    fn insert(&mut self, id: u32, p: [f64; 2], q: [f64; 2]) {
        for cx in self.key(p[0].min(q[0]))..=self.key(p[0].max(q[0])) {
            for cy in self.key(p[1].min(q[1]))..=self.key(p[1].max(q[1])) {
                self.map.entry((cx, cy)).or_default().push(id);
            }
        }
    }
    /// Every id stored in a cell within `r` of `p` (may repeat).
    fn near(&self, p: [f64; 2], r: f64) -> impl Iterator<Item = u32> + '_ {
        let (x0, x1, y0, y1) = (
            self.key(p[0] - r),
            self.key(p[0] + r),
            self.key(p[1] - r),
            self.key(p[1] + r),
        );
        (x0..=x1)
            .flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
            .filter_map(|k| self.map.get(&k))
            .flatten()
            .copied()
    }
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: [f64; 2], b: [f64; 2], k: f64) -> [f64; 2] {
    [a[0] + b[0] * k, a[1] + b[1] * k]
}
fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn unit(a: [f64; 2]) -> [f64; 2] {
    let l = (a[0] * a[0] + a[1] * a[1]).sqrt().max(1e-9);
    [a[0] / l, a[1] / l]
}
fn left(d: [f64; 2]) -> [f64; 2] {
    [-d[1], d[0]]
}

/// Where the pavement on the left of `d1` meets the pavement on the right of
/// `d2`, both leaving the junction `v`.
fn corner(v: [f64; 2], d1: [f64; 2], w1: f64, d2: [f64; 2], w2: f64) -> [f64; 2] {
    let p1 = add(v, left(d1), w1);
    let p2 = add(v, left(d2), -w2);
    let c = cross(d1, d2);
    let x = if c.abs() < 0.15 {
        [(p1[0] + p2[0]) / 2.0, (p1[1] + p2[1]) / 2.0]
    } else {
        add(p1, d1, cross(sub(p2, p1), d2) / c)
    };
    let cap = 3.0 * w1.max(w2);
    let r = dist(x, v);
    if r > cap {
        add(v, unit(sub(x, v)), cap)
    } else {
        x
    }
}

enum Snap {
    /// A building's drop: (building index, lateral distance).
    Building(u32, f64),
    /// An extra edge from an existing node to the split point.
    Link(u32, u8),
}

/// The geometry that cable can follow, before buildings are attached.
struct Ways {
    xy: Vec<[f64; 2]>,
    segs: Vec<(u32, u32, u8)>,
    seen: HashMap<(u32, u32), ()>,
}
impl Ways {
    fn node(&mut self, p: [f64; 2]) -> u32 {
        self.xy.push(p);
        self.xy.len() as u32 - 1
    }
    fn seg(&mut self, a: u32, b: u32, class: u8) -> Option<u32> {
        if a == b || self.seen.insert((a.min(b), a.max(b)), ()).is_some() {
            return None;
        }
        self.segs.push((a, b, class));
        Some(self.segs.len() as u32 - 1)
    }
}

impl Prepared {
    /// Prepare a site for the default deployment, on facades.
    pub fn new(site: Site) -> Prepared {
        Prepared::with_deploy(site, Deploy::default())
    }

    pub fn with_deploy(site: Site, deploy: Deploy) -> Prepared {
        let (lon0, lat0) = site
            .roads
            .first()
            .map_or((0.0, 0.0), |r| (r.pts[0][0], r.pts[0][1]));
        let proj = Proj::new(lon0, lat0);
        let key = |p: [f64; 2]| ((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64);

        // 1. centre lines, vertices merged by coordinate, long streets cut
        //    so they can be crossed at least every CROSS_EVERY_M
        let mut ids: HashMap<(i64, i64), u32> = HashMap::new();
        let mut cxy: Vec<[f64; 2]> = Vec::new();
        let mut csegs: Vec<(u32, u32, u8)> = Vec::new();
        for r in &site.roads {
            let mut prev: Option<u32> = None;
            for p in &r.pts {
                let id = *ids.entry(key(*p)).or_insert_with(|| {
                    cxy.push(proj.fwd(p[0], p[1]));
                    cxy.len() as u32 - 1
                });
                if let Some(a) = prev {
                    if a != id {
                        let (pa, pb) = (cxy[a as usize], cxy[id as usize]);
                        let pieces = if r.class <= CLASS_SERVICE && deploy != Deploy::Street {
                            (dist(pa, pb) / CROSS_EVERY_M).ceil().max(1.0) as u32
                        } else {
                            1
                        };
                        let mut last = a;
                        for k in 1..pieces {
                            let t = k as f64 / pieces as f64;
                            cxy.push([pa[0] + t * (pb[0] - pa[0]), pa[1] + t * (pb[1] - pa[1])]);
                            let m = cxy.len() as u32 - 1;
                            csegs.push((last, m, r.class));
                            last = m;
                        }
                        csegs.push((last, id, r.class));
                    }
                }
                prev = Some(id);
            }
        }
        let mut streets = Grid::new(CELL_M);
        for (i, &(a, b, class)) in csegs.iter().enumerate() {
            if class != CLASS_DUCT {
                streets.insert(i as u32, cxy[a as usize], cxy[b as usize]);
            }
        }
        // nearest point of any street centre line within `r`: (distance, point)
        let street_near = |p: [f64; 2], r: f64| -> (f64, [f64; 2]) {
            let mut best = (f64::INFINITY, p);
            for s in streets.near(p, r) {
                let (a, b, _) = csegs[s as usize];
                let (pa, pb) = (cxy[a as usize], cxy[b as usize]);
                let (t, d) = project(p, pa, pb);
                if d <= r && d < best.0 {
                    best = (
                        d,
                        [pa[0] + t * (pb[0] - pa[0]), pa[1] + t * (pb[1] - pa[1])],
                    );
                }
            }
            best
        };
        let street_dist = |p: [f64; 2], r: f64| street_near(p, r).0;

        // 2. walls, to keep the pavement trench off them
        let rings: Vec<Vec<[f64; 2]>> = site
            .buildings
            .iter()
            .map(|b| b.outline.iter().map(|p| proj.fwd(p[0], p[1])).collect())
            .collect();
        let mut walls: Vec<([f64; 2], [f64; 2], f64)> = Vec::new();
        for (b, ring) in site.buildings.iter().zip(&rings) {
            if ring.len() >= 3 {
                for i in 0..ring.len() {
                    walls.push((ring[i], ring[(i + 1) % ring.len()], 0.0));
                }
            } else {
                let c = proj.fwd(b.lon, b.lat);
                walls.push((c, c, (b.area.max(0.0) as f64).sqrt() / 2.0));
            }
        }
        let mut wall_grid = Grid::new(30.0);
        for (i, w) in walls.iter().enumerate() {
            wall_grid.insert(i as u32, w.0, w.1);
        }

        // 3. pavement width on each side of every street piece
        let side_width = |a: [f64; 2], b: [f64; 2], class: u8| -> (f64, f64) {
            let full = HALF_WIDTH_M[class as usize];
            let (m, d) = ([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], unit(sub(b, a)));
            let half = dist(a, b) / 2.0;
            let (mut wl, mut wr) = (full, full);
            for wi in wall_grid.near(m, full + WALL_CLEARANCE_M + 2.0) {
                let (p, q, r) = walls[wi as usize];
                let (t, _) = project(m, p, q);
                let c = [p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])];
                let rel = sub(c, m);
                if dot(rel, d).abs() > half + 1.0 {
                    continue;
                }
                let across = dot(rel, left(d));
                let room = across.abs() - r - WALL_CLEARANCE_M;
                if across >= 0.0 {
                    wl = wl.min(room);
                } else {
                    wr = wr.min(room);
                }
            }
            (wl.max(MIN_OFFSET_M), wr.max(MIN_OFFSET_M))
        };

        // 4. the pavements: every street end gets a corner node per sector
        //    between consecutive streets, and each street piece becomes two
        //    trenches joining those corners
        let mut ways = Ways {
            xy: Vec::new(),
            segs: Vec::new(),
            seen: HashMap::new(),
        };
        let paved: Vec<u32> = (0..csegs.len() as u32)
            .filter(|&i| deploy != Deploy::Street && csegs[i as usize].2 <= CLASS_SERVICE)
            .collect();
        let widths: Vec<(f64, f64)> = paved
            .iter()
            .map(|&i| {
                let (a, b, c) = csegs[i as usize];
                side_width(cxy[a as usize], cxy[b as usize], c)
            })
            .collect();
        // half-edges at each centre vertex: (angle, index into `paved`, leaves from `a`)
        let mut fan: Vec<Vec<(f64, u32, bool)>> = vec![Vec::new(); cxy.len()];
        for (k, &i) in paved.iter().enumerate() {
            let (a, b, _) = csegs[i as usize];
            let d = sub(cxy[b as usize], cxy[a as usize]);
            fan[a as usize].push((d[1].atan2(d[0]), k as u32, true));
            fan[b as usize].push(((-d[1]).atan2(-d[0]), k as u32, false));
        }
        // (left, right) pavement node of each half-edge, [from a, from b]
        let mut side: Vec<[(u32, u32); 2]> = vec![[(0, 0); 2]; paved.len()];
        let he = |k: u32, from_a: bool| -> ([f64; 2], f64, f64) {
            let (a, b, _) = csegs[paved[k as usize] as usize];
            let (wl, wr) = widths[k as usize];
            if from_a {
                (unit(sub(cxy[b as usize], cxy[a as usize])), wl, wr)
            } else {
                (unit(sub(cxy[a as usize], cxy[b as usize])), wr, wl)
            }
        };
        for (v, list) in fan.iter_mut().enumerate() {
            if list.is_empty() {
                continue;
            }
            list.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
            let c = cxy[v];
            if list.len() == 1 {
                let (_, k, fa) = list[0];
                let (d, wl, wr) = he(k, fa);
                let l = ways.node(add(c, left(d), wl));
                let r = ways.node(add(c, left(d), -wr));
                side[k as usize][!fa as usize] = (l, r);
                continue;
            }
            for j in 0..list.len() {
                let (_, k1, f1) = list[j];
                let (_, k2, f2) = list[(j + 1) % list.len()];
                let (d1, wl1, _) = he(k1, f1);
                let (d2, _, wr2) = he(k2, f2);
                let n = ways.node(corner(c, d1, wl1, d2, wr2));
                side[k1 as usize][!f1 as usize].0 = n;
                side[k2 as usize][!f2 as usize].1 = n;
            }
        }
        for (k, &i) in paved.iter().enumerate() {
            let class = csegs[i as usize].2;
            let [(la, ra), (lb, rb)] = side[k];
            ways.seg(la, rb, class);
            ways.seg(ra, lb, class);
        }
        // crossings: across every street piece at both of its ends
        for s in &side {
            for &(l, r) in s {
                ways.seg(l, r, CLASS_CROSSING);
            }
        }

        // 5. footpaths, tracks and existing ducts keep their own line; where
        //    they meet a street they join the pavement they arrive on
        let mut plain: HashMap<u32, u32> = HashMap::new();
        let mut duct_nodes: Vec<u32> = Vec::new();
        for &(a, b, class) in &csegs {
            if class <= CLASS_SERVICE && deploy != Deploy::Street {
                continue;
            }
            let mut end = |v: u32, ways: &mut Ways| -> u32 {
                if let Some(&n) = plain.get(&v) {
                    return n;
                }
                let n = ways.node(cxy[v as usize]);
                plain.insert(v, n);
                if class == CLASS_DUCT {
                    duct_nodes.push(n);
                }
                n
            };
            let (na, nb) = (end(a, &mut ways), end(b, &mut ways));
            ways.seg(na, nb, class);
            for (v, n, o) in [(a, na, b), (b, nb, a)] {
                let list = &fan[v as usize];
                if list.is_empty() {
                    continue;
                }
                let dv = sub(cxy[o as usize], cxy[v as usize]);
                let ang = dv[1].atan2(dv[0]);
                // the sector that contains this direction
                let j = list
                    .iter()
                    .rposition(|x| x.0 <= ang)
                    .unwrap_or(list.len() - 1);
                let (_, k, fa) = list[j];
                let (l, r) = side[k as usize][!fa as usize];
                let to = if list.len() == 1 {
                    let (d, _, _) = he(k, fa);
                    if cross(d, dv) >= 0.0 {
                        l
                    } else {
                        r
                    }
                } else {
                    l
                };
                // a path carries on as itself; a duct needs a new one to the pavement
                let link = if class == CLASS_DUCT {
                    CLASS_STREET
                } else {
                    class
                };
                ways.seg(n, to, link);
            }
        }

        // 6. facades
        let mut snaps: Vec<(u32, f64, Snap)> = Vec::new();
        let mut on_facade = vec![false; site.buildings.len()];
        let mut risers: Vec<(u32, [f64; 2])> = Vec::new();
        if deploy == Deploy::Facade {
            let mut wall_node: HashMap<(i64, i64), u32> = HashMap::new();
            let mut front: Vec<(u32, u32)> = Vec::new(); // node, building
            for (bi, (b, ring)) in site.buildings.iter().zip(&rings).enumerate() {
                if ring.len() < 3 {
                    continue;
                }
                let dc = street_dist(proj.fwd(b.lon, b.lat), FACADE_STREET_M + 40.0);
                let mut best: Option<(f64, u32)> = None;
                let mut nodes_here: Vec<(u32, f64)> = Vec::new();
                // outward normal of an edge is on its right for an
                // anticlockwise ring
                let ccw = {
                    let mut a = 0.0;
                    for i in 0..ring.len() {
                        a += cross(ring[i], ring[(i + 1) % ring.len()]);
                    }
                    a > 0.0
                };
                for i in 0..ring.len() {
                    let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
                    let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
                    let (dm, sp) = street_near(m, FACADE_STREET_M);
                    if !(dm.is_finite() && dm + 0.5 < dc) || dist(p, q) < 0.3 {
                        continue;
                    }
                    // a front wall looks onto the street: it runs along it
                    // and the street is on its outer side
                    let e = unit(sub(q, p));
                    let out = if ccw { left(e).map(|v| -v) } else { left(e) };
                    if dm > 0.5 && dot(unit(sub(sp, m)), out) < 0.6 {
                        continue;
                    }
                    let (op, oq) = (b.outline[i], b.outline[(i + 1) % ring.len()]);
                    let mut wn = |o: [f64; 2], xy: [f64; 2], ways: &mut Ways| {
                        *wall_node.entry(key(o)).or_insert_with(|| ways.node(xy))
                    };
                    let (na, nb) = (wn(op, p, &mut ways), wn(oq, q, &mut ways));
                    nodes_here.push((na, street_dist(p, FACADE_STREET_M)));
                    nodes_here.push((nb, street_dist(q, FACADE_STREET_M)));
                    let s = match ways.seg(na, nb, CLASS_FACADE) {
                        Some(s) => s,
                        None => continue,
                    };
                    if best.is_none_or(|x| dm < x.0) {
                        best = Some((dm, s));
                    }
                }
                let Some((_, s)) = best else { continue };
                on_facade[bi] = true;
                let c = proj.fwd(b.lon, b.lat);
                let (sa, sb, _) = ways.segs[s as usize];
                let m = {
                    let (p, q) = (ways.xy[sa as usize], ways.xy[sb as usize]);
                    [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]
                };
                snaps.push((s, 0.5, Snap::Building(bi as u32, dist(c, m).min(15.0))));
                for &(n, _) in &nodes_here {
                    front.push((n, bi as u32));
                }
                if let Some(&(n, _)) = nodes_here.iter().min_by(|x, y| x.1.total_cmp(&y.1)) {
                    risers.push((n, ways.xy[n as usize]));
                }
            }
            // facade to facade: along the wall when they almost touch,
            // through the air across a gap or a street
            front.sort_unstable();
            front.dedup_by_key(|f| f.0);
            let mut fg = Grid::new(FACADE_SPAN_M);
            for (i, &(n, _)) in front.iter().enumerate() {
                fg.insert(i as u32, ways.xy[n as usize], ways.xy[n as usize]);
            }
            let mut links: Vec<(u32, u32, u8)> = Vec::new();
            for &(n, b) in &front {
                let p = ways.xy[n as usize];
                let mut cand: Vec<(f64, u32, u32)> = fg
                    .near(p, FACADE_SPAN_M)
                    .map(|j| front[j as usize])
                    .filter(|&(m, _)| m != n)
                    .map(|(m, ob)| (dist(p, ways.xy[m as usize]), m, ob))
                    // a step in its own front is bridged along the wall
                    .filter(|c| {
                        c.0 <= if c.2 == b {
                            FACADE_TOUCH_M
                        } else {
                            FACADE_SPAN_M
                        }
                    })
                    .collect();
                cand.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
                cand.dedup_by_key(|c| c.1);
                let mut owners: Vec<u32> = Vec::new();
                for (d, m, ob) in cand {
                    if owners.contains(&ob) {
                        continue;
                    }
                    owners.push(ob);
                    let class = if d <= FACADE_TOUCH_M {
                        CLASS_FACADE
                    } else {
                        CLASS_AERIAL
                    };
                    links.push((n, m, class));
                    if owners.len() == 2 {
                        break;
                    }
                }
            }
            for (a, b, c) in links {
                ways.seg(a, b, c);
            }
        }

        // 7. spatial index of the segments a drop or a link can land on
        let n_ways = ways.segs.len();
        let mut grid = Grid::new(CELL_M);
        for (i, &(a, b, class)) in ways.segs.iter().enumerate() {
            if class_takes_drops(class) {
                grid.insert(i as u32, ways.xy[a as usize], ways.xy[b as usize]);
            }
        }
        let nearest_seg = |p: [f64; 2], r: f64, skip_ducts: bool| -> Option<(f64, u32, f64, f64)> {
            let mut best: Option<(f64, u32, f64, f64)> = None;
            for s in grid.near(p, r) {
                let (a, b, class) = ways.segs[s as usize];
                if skip_ducts && class == CLASS_DUCT {
                    continue;
                }
                let (t, d) = project(p, ways.xy[a as usize], ways.xy[b as usize]);
                // tracks and footpaths are slightly penalised so a house
                // prefers the street it faces
                let rough = class == CLASS_PATH || class == CLASS_TRACK;
                let score = d * if rough { 1.4 } else { 1.0 } + if rough { 6.0 } else { 0.0 };
                if d <= r && best.is_none_or(|b| (score, s) < (b.0, b.1)) {
                    best = Some((score, s, t, d));
                }
            }
            best
        };
        // existing ducts join the new ones
        for &n in &duct_nodes {
            if let Some((_, s, t, _)) = nearest_seg(ways.xy[n as usize], DUCT_LINK_M, true) {
                snaps.push((s, t, Snap::Link(n, CLASS_STREET)));
            }
        }
        // a facade network drops into the pavement duct where it needs to
        for &(n, p) in &risers {
            if let Some((_, s, t, _)) = nearest_seg(p, RISER_M, true) {
                snaps.push((s, t, Snap::Link(n, CLASS_FACADE)));
            }
        }

        // 8. every other building hangs from its nearest way
        let mut unreachable = 0u32;
        for (bi, b) in site.buildings.iter().enumerate() {
            if on_facade[bi] {
                continue;
            }
            match nearest_seg(proj.fwd(b.lon, b.lat), MAX_SNAP_M, false) {
                Some((_, s, t, d)) => snaps.push((s, t, Snap::Building(bi as u32, d))),
                None => unreachable += 1,
            }
        }

        // 9. split segments at the snap points
        snaps.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let Ways { mut xy, segs, .. } = ways;
        let mut edges: Vec<Edge> = Vec::with_capacity(n_ways + snaps.len());
        let mut attached: Vec<Attached> = Vec::with_capacity(site.buildings.len());
        let mut k = 0;
        for (si, &(a, b, class)) in segs.iter().enumerate() {
            let (pa, pb) = (xy[a as usize], xy[b as usize]);
            let len = dist(pa, pb);
            let mut last = a;
            let mut last_t = 0.0;
            while k < snaps.len() && snaps[k].0 == si as u32 {
                let (_, t, ref what) = snaps[k];
                k += 1;
                let node = if t * len < 2.0 {
                    a
                } else if (1.0 - t) * len < 2.0 {
                    b
                } else if last != a && (t - last_t) * len < 2.0 {
                    last
                } else {
                    xy.push([pa[0] + t * (pb[0] - pa[0]), pa[1] + t * (pb[1] - pa[1])]);
                    let n = xy.len() as u32 - 1;
                    edges.push(Edge {
                        a: last,
                        b: n,
                        len: ((t - last_t) * len) as f32,
                        class,
                    });
                    last = n;
                    last_t = t;
                    n
                };
                match *what {
                    Snap::Building(bi, d) => attached.push(Attached {
                        building: bi,
                        node,
                        lateral: d as f32,
                    }),
                    Snap::Link(from, c) => {
                        if from != node {
                            edges.push(Edge {
                                a: from,
                                b: node,
                                len: dist(xy[from as usize], xy[node as usize]) as f32,
                                class: c,
                            })
                        }
                    }
                }
            }
            edges.push(Edge {
                a: last,
                b,
                len: ((1.0 - last_t) * len) as f32,
                class,
            });
        }
        // a zero-length edge would let Dijkstra tie forever
        for e in &mut edges {
            e.len = e.len.max(0.01);
        }

        // 10. keep the connected component that holds the most buildings
        let mut dsu = UnionFind::new(xy.len());
        for e in &edges {
            dsu.union(e.a, e.b);
        }
        let mut weight: HashMap<u32, u32> = HashMap::new();
        for a in &attached {
            *weight.entry(dsu.find(a.node)).or_default() += 1;
        }
        let main = weight
            .iter()
            .max_by_key(|(&root, &w)| (w, Reverse(root)))
            .map(|(&r, _)| r);
        let before = attached.len();
        attached.retain(|a| Some(dsu.find(a.node)) == main);
        unreachable += (before - attached.len()) as u32;
        attached.sort_by_key(|a| a.building);

        // 11. adjacency in CSR form
        let n = xy.len();
        let mut adj_start = vec![0u32; n + 1];
        for e in &edges {
            adj_start[e.a as usize + 1] += 1;
            adj_start[e.b as usize + 1] += 1;
        }
        for i in 0..n {
            adj_start[i + 1] += adj_start[i];
        }
        let mut fill = adj_start.clone();
        let mut adj = vec![(0u32, 0u32); edges.len() * 2];
        for (i, e) in edges.iter().enumerate() {
            adj[fill[e.a as usize] as usize] = (e.b, i as u32);
            fill[e.a as usize] += 1;
            adj[fill[e.b as usize] as usize] = (e.a, i as u32);
            fill[e.b as usize] += 1;
        }
        Prepared {
            site,
            proj,
            deploy,
            xy,
            edges,
            adj_start,
            adj,
            attached,
            unreachable,
        }
    }

    pub fn n_nodes(&self) -> usize {
        self.xy.len()
    }

    pub fn neighbours(&self, n: u32) -> &[(u32, u32)] {
        &self.adj[self.adj_start[n as usize] as usize..self.adj_start[n as usize + 1] as usize]
    }

    /// Multi-source Dijkstra. `weight` maps an edge to its cost; returns the
    /// cost, the index of the owning source and the edge used to reach each node.
    pub fn dijkstra(
        &self,
        sources: &[u32],
        weight: impl Fn(&Edge) -> f64,
    ) -> (Vec<f64>, Vec<u32>, Vec<u32>) {
        let n = self.n_nodes();
        let mut d = vec![f64::INFINITY; n];
        let mut owner = vec![u32::MAX; n];
        let mut via = vec![u32::MAX; n];
        let mut heap: BinaryHeap<(Reverse<u64>, u32)> = BinaryHeap::new();
        for (i, &s) in sources.iter().enumerate() {
            if d[s as usize] > 0.0 {
                d[s as usize] = 0.0;
                owner[s as usize] = i as u32;
                heap.push((Reverse(0), s));
            }
        }
        while let Some((Reverse(du), u)) = heap.pop() {
            if du > (d[u as usize] * 1000.0) as u64 {
                continue;
            }
            for &(v, e) in self.neighbours(u) {
                let nd = d[u as usize] + weight(&self.edges[e as usize]);
                if nd < d[v as usize] {
                    d[v as usize] = nd;
                    owner[v as usize] = owner[u as usize];
                    via[v as usize] = e;
                    heap.push((Reverse((nd * 1000.0) as u64), v));
                }
            }
        }
        (d, owner, via)
    }

    /// Nearest of `candidates` to a lon/lat position.
    pub fn nearest(
        &self,
        lon: f64,
        lat: f64,
        candidates: impl Iterator<Item = u32>,
    ) -> Option<u32> {
        let p = self.proj.fwd(lon, lat);
        candidates
            .min_by(|&a, &b| dist(p, self.xy[a as usize]).total_cmp(&dist(p, self.xy[b as usize])))
    }

    pub fn lonlat(&self, node: u32) -> [f64; 2] {
        self.proj.inv(self.xy[node as usize])
    }
}
