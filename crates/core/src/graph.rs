//! Street graph with every building attached to it.
//!
//! This is the expensive, configuration-independent half of a design, so it
//! is computed once per site and reused while the user moves the central
//! office or changes the optics.

use crate::geo::{dist, project, Proj};
use crate::site::Site;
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

impl Prepared {
    pub fn new(site: Site) -> Prepared {
        let (lon0, lat0) = site
            .roads
            .first()
            .map_or((0.0, 0.0), |r| (r.pts[0][0], r.pts[0][1]));
        let proj = Proj::new(lon0, lat0);

        // 1. street vertices, merged by coordinate
        let mut ids: HashMap<(i64, i64), u32> = HashMap::new();
        let mut xy: Vec<[f64; 2]> = Vec::new();
        let mut segs: Vec<(u32, u32, u8)> = Vec::new();
        for r in &site.roads {
            let mut prev = None;
            for p in &r.pts {
                let key = ((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64);
                let id = *ids.entry(key).or_insert_with(|| {
                    xy.push(proj.fwd(p[0], p[1]));
                    xy.len() as u32 - 1
                });
                if let Some(a) = prev {
                    if a != id {
                        segs.push((a, id, r.class));
                    }
                }
                prev = Some(id);
            }
        }

        // 2. spatial index of segments
        let cell = |v: f64| (v / CELL_M).floor() as i32;
        let mut grid: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, &(a, b, _)) in segs.iter().enumerate() {
            let (p, q) = (xy[a as usize], xy[b as usize]);
            for cx in cell(p[0].min(q[0]))..=cell(p[0].max(q[0])) {
                for cy in cell(p[1].min(q[1]))..=cell(p[1].max(q[1])) {
                    grid.entry((cx, cy)).or_default().push(i as u32);
                }
            }
        }

        // 3. nearest segment for every building. Tracks and footpaths are
        //    slightly penalised so a house prefers the street it faces.
        let reach = (MAX_SNAP_M / CELL_M).ceil() as i32;
        let mut snaps: Vec<(u32, f64, u32, f64)> = Vec::new(); // seg, t, building, distance
        let mut unreachable = 0u32;
        for (bi, b) in site.buildings.iter().enumerate() {
            let p = proj.fwd(b.lon, b.lat);
            let (cx, cy) = (cell(p[0]), cell(p[1]));
            let mut best: Option<(f64, u32, f64, f64)> = None;
            for r in 0..=reach {
                for gx in cx - r..=cx + r {
                    for gy in cy - r..=cy + r {
                        if (gx - cx).abs().max((gy - cy).abs()) != r {
                            continue;
                        }
                        let Some(list) = grid.get(&(gx, gy)) else {
                            continue;
                        };
                        for &s in list {
                            let (a, bb, class) = segs[s as usize];
                            let (t, d) = project(p, xy[a as usize], xy[bb as usize]);
                            let score = d * if class >= 3 { 1.4 } else { 1.0 }
                                + if class >= 3 { 6.0 } else { 0.0 };
                            if d <= MAX_SNAP_M && best.is_none_or(|b| score < b.0) {
                                best = Some((score, s, t, d));
                            }
                        }
                    }
                }
                // everything not yet visited is at least r cells away
                if let Some(b) = best {
                    if b.0 <= r as f64 * CELL_M {
                        break;
                    }
                }
            }
            match best {
                Some((_, s, t, d)) => snaps.push((s, t, bi as u32, d)),
                None => unreachable += 1,
            }
        }

        // 4. split segments at the snap points
        snaps.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut edges: Vec<Edge> = Vec::with_capacity(segs.len() + snaps.len());
        let mut attached: Vec<Attached> = Vec::with_capacity(snaps.len());
        let mut k = 0;
        for (si, &(a, b, class)) in segs.iter().enumerate() {
            let (pa, pb) = (xy[a as usize], xy[b as usize]);
            let len = dist(pa, pb);
            let mut last = a;
            let mut last_t = 0.0;
            while k < snaps.len() && snaps[k].0 == si as u32 {
                let (_, t, bi, d) = snaps[k];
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
                attached.push(Attached {
                    building: bi,
                    node,
                    lateral: d as f32,
                });
            }
            edges.push(Edge {
                a: last,
                b,
                len: ((1.0 - last_t) * len) as f32,
                class,
            });
        }

        // 5. keep the connected component that holds the most buildings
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

        // 6. adjacency in CSR form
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
