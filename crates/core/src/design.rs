//! The design itself: from a prepared street graph to a buildable network.

use crate::config::{pon_class, splitter_loss_db, Config, CABLE_SIZES};
use crate::graph::{Edge, Prepared, UnionFind};
use crate::plan::*;
use crate::site::{Building, CLASS_NAMES, KIND_BUSINESS, KIND_HOUSE, N_CLASSES};
use std::collections::HashMap;

#[derive(Debug)]
pub struct DesignError(pub String);
impl std::fmt::Display for DesignError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for DesignError {}

/// Dwellings (or business connections) in a building.
pub fn homes_in(b: &Building, cfg: &Config) -> u32 {
    if b.kind == KIND_BUSINESS {
        return 1;
    }
    if b.flats > 0 {
        return b.flats as u32;
    }
    if b.kind == KIND_HOUSE {
        return 1;
    }
    let d = &cfg.demand;
    if b.levels == 0 && b.area as f64 >= d.large_untagged_m2 {
        return 1;
    }
    let levels = if b.levels > 0 {
        b.levels as f64
    } else {
        d.default_levels
    };
    if (b.area as f64) < d.single_home_m2 && levels <= 3.0 {
        return 1;
    }
    ((b.area as f64 * levels * d.net_ratio / d.m2_per_home).round() as u32).max(1)
}

/// Mehlhorn's 2-approximation of the minimum Steiner tree, followed by a
/// spanning-tree clean-up and pruning of dead ends. Returns edge indices.
fn steiner(p: &Prepared, terminals: &[u32], w: &dyn Fn(&Edge) -> f64) -> Vec<u32> {
    let (d, owner, via) = p.dijkstra(terminals, w);
    let mut bridges: Vec<(f64, u32)> = p
        .edges
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            let (oa, ob) = (owner[e.a as usize], owner[e.b as usize]);
            oa != u32::MAX && ob != u32::MAX && oa != ob
        })
        .map(|(i, e)| (d[e.a as usize] + w(e) + d[e.b as usize], i as u32))
        .collect();
    bridges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut used = vec![false; p.edges.len()];
    let mut dsu = UnionFind::new(terminals.len());
    let mut joined = 1;
    for (_, i) in bridges {
        let e = p.edges[i as usize];
        if !dsu.union(owner[e.a as usize], owner[e.b as usize]) {
            continue;
        }
        used[i as usize] = true;
        for mut x in [e.a, e.b] {
            // walk back to the terminal that owns this node
            while via[x as usize] != u32::MAX && !used[via[x as usize] as usize] {
                let ei = via[x as usize];
                used[ei as usize] = true;
                let pe = p.edges[ei as usize];
                x = if pe.a == x { pe.b } else { pe.a };
            }
        }
        joined += 1;
        if joined == terminals.len() {
            break;
        }
    }
    // the union of shortest paths can contain cycles: keep its spanning tree
    let mut cand: Vec<u32> = (0..p.edges.len() as u32)
        .filter(|&i| used[i as usize])
        .collect();
    cand.sort_by(|&a, &b| {
        w(&p.edges[a as usize])
            .total_cmp(&w(&p.edges[b as usize]))
            .then(a.cmp(&b))
    });
    let mut dsu = UnionFind::new(p.n_nodes());
    let mut tree: Vec<u32> = cand
        .into_iter()
        .filter(|&i| dsu.union(p.edges[i as usize].a, p.edges[i as usize].b))
        .collect();
    // and cut branches that end nowhere
    let mut is_term = vec![false; p.n_nodes()];
    for &t in terminals {
        is_term[t as usize] = true;
    }
    let mut deg = vec![0u32; p.n_nodes()];
    let mut inc: HashMap<u32, Vec<u32>> = HashMap::new();
    for &i in &tree {
        let e = p.edges[i as usize];
        for n in [e.a, e.b] {
            deg[n as usize] += 1;
            inc.entry(n).or_default().push(i);
        }
    }
    let mut alive = vec![false; p.edges.len()];
    for &i in &tree {
        alive[i as usize] = true;
    }
    let mut stack: Vec<u32> = inc
        .keys()
        .copied()
        .filter(|&n| deg[n as usize] == 1 && !is_term[n as usize])
        .collect();
    while let Some(n) = stack.pop() {
        let Some(&i) = inc[&n].iter().find(|&&i| alive[i as usize]) else {
            continue;
        };
        alive[i as usize] = false;
        let e = p.edges[i as usize];
        let o = if e.a == n { e.b } else { e.a };
        deg[n as usize] = 0;
        deg[o as usize] -= 1;
        if deg[o as usize] == 1 && !is_term[o as usize] {
            stack.push(o);
        }
    }
    tree.retain(|&i| alive[i as usize]);
    tree
}

#[derive(Clone, Copy)]
struct Pending {
    /// attached-building index for boxes, box index for cabinets
    id: u32,
    units: u32,
    /// metres along the tree from where the item sits to the current node
    run: f32,
}

struct BoxRec {
    node: u32,
    mdu: bool,
    served: Vec<(u32, u32, f32)>, // attached idx, units, drop length
    cabinet: u32,
}
struct CabRec {
    node: u32,
    boxes: Vec<u32>,
}

/// Capacitated bottom-up grouping on a rooted tree. Items travel towards the
/// root; a group is closed as soon as it is full, or when carrying its
/// members one more edge would exceed `limit`.
#[allow(clippy::too_many_arguments)]
fn cluster(
    order: &[u32],
    parent: &[i32],
    up_len: &[f32],
    mut seed: Vec<Vec<Pending>>,
    cap: u32,
    limit: f32,
    extra: &dyn Fn(u32) -> f32,
    mut close: impl FnMut(u32, Vec<Pending>),
) {
    for &v in order.iter().rev() {
        let mut pend = std::mem::take(&mut seed[v as usize]);
        if pend.is_empty() {
            continue;
        }
        let root = parent[v as usize] < 0;
        let step = if root {
            f32::INFINITY
        } else {
            up_len[v as usize]
        };
        let mut total: u32 = pend.iter().map(|p| p.units).sum();
        pend.sort_by(|a, b| {
            (b.run + extra(b.id))
                .total_cmp(&(a.run + extra(a.id)))
                .then(a.id.cmp(&b.id))
        });
        while total >= cap {
            let mut group = Vec::new();
            let mut room = cap;
            while room > 0 {
                let first = &mut pend[0];
                let take = first.units.min(room);
                group.push(Pending {
                    units: take,
                    ..*first
                });
                room -= take;
                first.units -= take;
                if first.units == 0 {
                    pend.remove(0);
                }
            }
            total -= cap;
            close(v, group);
        }
        if total > 0 && (root || pend.iter().any(|p| p.run + extra(p.id) + step > limit)) {
            close(v, std::mem::take(&mut pend));
        }
        if !pend.is_empty() {
            let up = &mut seed[parent[v as usize] as usize];
            up.extend(pend.into_iter().map(|p| Pending {
                run: p.run + step,
                ..p
            }));
        }
    }
}

fn r1(v: f64) -> f32 {
    ((v * 10.0).round() / 10.0) as f32
}
fn r2(v: f64) -> f32 {
    ((v * 100.0).round() / 100.0) as f32
}
fn r6(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

pub fn design(p: &Prepared, cfg: &Config) -> Result<Plan, DesignError> {
    if cfg.deploy != p.deploy {
        return Err(DesignError(format!(
            "the town was prepared for {} deployment, not {}",
            p.deploy.id(),
            cfg.deploy.id()
        )));
    }
    let pon = pon_class(&cfg.pon)
        .ok_or_else(|| DesignError(format!("unknown PON class '{}'", cfg.pon)))?;
    if !(2..=64).contains(&cfg.split_l1) || !(2..=64).contains(&cfg.split_l2) {
        return Err(DesignError(
            "splitter ratios must be between 1:2 and 1:64".into(),
        ));
    }
    let ports = cfg.split_l2;
    let cab_cap = cfg.split_l1 * cfg.cabinet_splitters.max(1);

    // ---- demand
    let units: Vec<u32> = p
        .attached
        .iter()
        .map(|a| homes_in(&p.site.buildings[a.building as usize], cfg))
        .collect();
    let total_homes: u32 = units.iter().sum();
    if total_homes == 0 {
        return Err(DesignError(
            "no homes to connect: no building here is close to a street".into(),
        ));
    }
    let mut node_units: HashMap<u32, u32> = HashMap::new();
    for (a, &u) in p.attached.iter().zip(&units) {
        *node_units.entry(a.node).or_default() += u;
    }
    let mut terminals: Vec<u32> = node_units.keys().copied().collect();
    terminals.sort_unstable();

    // ---- central office
    let by_len = |e: &Edge| e.len as f64;
    let (co_node, co_auto) = match cfg.co {
        Some([lon, lat]) => {
            let (d, _, _) = p.dijkstra(&terminals[..1], by_len);
            let reach = (0..p.n_nodes() as u32).filter(|&n| d[n as usize].is_finite());
            (p.nearest(lon, lat, reach).expect("graph has nodes"), false)
        }
        None => {
            // weighted 1-median over a sample of street nodes
            let (mut sx, mut sy) = (0.0, 0.0);
            for (&n, &u) in &node_units {
                sx += p.xy[n as usize][0] * u as f64;
                sy += p.xy[n as usize][1] * u as f64;
            }
            let c = p
                .proj
                .inv([sx / total_homes as f64, sy / total_homes as f64]);
            let mut cands: Vec<u32> = terminals
                .iter()
                .copied()
                .step_by((terminals.len() / 40).max(1))
                .collect();
            cands.push(p.nearest(c[0], c[1], terminals.iter().copied()).unwrap());
            let mut best = (f64::INFINITY, cands[0]);
            for &cand in &cands {
                let (d, _, _) = p.dijkstra(&[cand], by_len);
                let cost: f64 = terminals
                    .iter()
                    .map(|&t| d[t as usize] * node_units[&t] as f64)
                    .sum();
                if cost < best.0 {
                    best = (cost, cand);
                }
            }
            (best.1, true)
        }
    };
    if !terminals.contains(&co_node) {
        terminals.push(co_node);
        terminals.sort_unstable();
    }

    // ---- civil route: the cheapest tree that reaches every home
    let rate = cfg.cost.route_per_m;
    let by_cost = move |e: &Edge| e.len as f64 * rate[e.class as usize].max(0.01);
    let tree_edges = steiner(p, &terminals, &by_cost);

    // ---- root it at the central office
    let mut tadj: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
    for &i in &tree_edges {
        let e = p.edges[i as usize];
        tadj.entry(e.a).or_default().push((e.b, i));
        tadj.entry(e.b).or_default().push((e.a, i));
    }
    let mut tid: HashMap<u32, u32> = HashMap::new();
    let mut gnode: Vec<u32> = vec![co_node];
    let mut parent: Vec<i32> = vec![-1];
    let mut up_len: Vec<f32> = vec![0.0];
    let mut class: Vec<u8> = vec![0];
    let mut depth: Vec<f32> = vec![0.0];
    tid.insert(co_node, 0);
    let mut head = 0;
    while head < gnode.len() {
        let g = gnode[head];
        if let Some(list) = tadj.get(&g) {
            let mut list = list.clone();
            list.sort_unstable();
            for (o, ei) in list {
                if tid.contains_key(&o) {
                    continue;
                }
                let e = p.edges[ei as usize];
                tid.insert(o, gnode.len() as u32);
                gnode.push(o);
                parent.push(head as i32);
                up_len.push(e.len);
                class.push(e.class);
                depth.push(depth[head] + e.len);
            }
        }
        head += 1;
    }
    // ---- economics: drop branches that cost too much per home they reach
    let mut own = vec![0u32; gnode.len()];
    for (a, &u) in p.attached.iter().zip(&units) {
        if let Some(&t) = tid.get(&a.node) {
            own[t as usize] += u;
        }
    }
    let mut excluded = Excluded::default();
    if cfg.max_route_cost_per_home > 0.0 {
        let n0 = gnode.len();
        let mut sub_cost = vec![0.0f64; n0];
        let mut sub_homes = own.clone();
        let mut keep = vec![true; n0];
        for v in (1..n0).rev() {
            let branch = sub_cost[v] + up_len[v] as f64 * rate[class[v] as usize];
            if sub_homes[v] == 0 || branch / sub_homes[v] as f64 > cfg.max_route_cost_per_home {
                keep[v] = false;
            } else {
                let pa = parent[v] as usize;
                sub_cost[pa] += branch;
                sub_homes[pa] += sub_homes[v];
            }
        }
        let mut remap = vec![u32::MAX; n0];
        let mut next = 0u32;
        for v in 0..n0 {
            keep[v] = keep[v] && (v == 0 || keep[parent[v] as usize]);
            if keep[v] {
                remap[v] = next;
                next += 1;
            }
        }
        if (next as usize) < n0 {
            for (a, &u) in p.attached.iter().zip(&units) {
                if u > 0 && tid.get(&a.node).is_some_and(|&t| !keep[t as usize]) {
                    let b = &p.site.buildings[a.building as usize];
                    excluded.lon.push(b.lon);
                    excluded.lat.push(b.lat);
                    excluded.units.push(u);
                }
            }
            let mut i = 0;
            gnode.retain(|_| {
                i += 1;
                keep[i - 1]
            });
            macro_rules! compact { ($($v:ident),*) => { $( let mut i = 0; $v.retain(|_| { i += 1; keep[i - 1] }); )* } }
            compact!(up_len, class, depth);
            parent = (0..n0)
                .filter(|&v| keep[v])
                .map(|v| {
                    if v == 0 {
                        -1
                    } else {
                        remap[parent[v] as usize] as i32
                    }
                })
                .collect();
            tid.retain(|_, t| keep[*t as usize]);
            for t in tid.values_mut() {
                *t = remap[*t as usize];
            }
        }
    }
    let homes_excluded: u32 = excluded.units.iter().sum();
    if homes_excluded == total_homes {
        return Err(DesignError(
            "every home was excluded by the cost limit".into(),
        ));
    }
    let n = gnode.len();
    let order: Vec<u32> = (0..n as u32).collect(); // BFS order: parents before children

    // ---- distribution boxes
    let mut boxes: Vec<BoxRec> = Vec::new();
    let mut seed: Vec<Vec<Pending>> = vec![Vec::new(); n];
    for (ai, (a, &u)) in p.attached.iter().zip(&units).enumerate() {
        if u == 0 {
            continue;
        }
        let Some(&t) = tid.get(&a.node) else { continue };
        // a building with enough homes gets its own boxes on the riser
        for _ in 0..u / ports {
            boxes.push(BoxRec {
                node: t,
                mdu: true,
                served: vec![(ai as u32, ports, a.lateral)],
                cabinet: 0,
            });
        }
        if u % ports > 0 {
            seed[t as usize].push(Pending {
                id: ai as u32,
                units: u % ports,
                run: 0.0,
            });
        }
    }
    let lateral = |ai: u32| p.attached[ai as usize].lateral;
    cluster(
        &order,
        &parent,
        &up_len,
        seed,
        ports,
        cfg.max_drop_m as f32,
        &lateral,
        |v, group| {
            boxes.push(BoxRec {
                node: v,
                mdu: false,
                served: group
                    .iter()
                    .map(|g| (g.id, g.units, g.run + p.attached[g.id as usize].lateral))
                    .collect(),
                cabinet: 0,
            });
        },
    );
    boxes.sort_by_key(|b| (b.node, !b.mdu));

    // ---- street cabinets (first splitter stage)
    let mut cabs: Vec<CabRec> = Vec::new();
    let mut seed: Vec<Vec<Pending>> = vec![Vec::new(); n];
    for (bi, b) in boxes.iter().enumerate() {
        seed[b.node as usize].push(Pending {
            id: bi as u32,
            units: 1,
            run: 0.0,
        });
    }
    cluster(
        &order,
        &parent,
        &up_len,
        seed,
        cab_cap,
        cfg.max_distribution_m as f32,
        &|_| 0.0,
        |v, group| {
            cabs.push(CabRec {
                node: v,
                boxes: group.iter().map(|g| g.id).collect(),
            });
        },
    );
    cabs.sort_by_key(|c| c.node);
    for (ci, c) in cabs.iter().enumerate() {
        for &b in &c.boxes {
            boxes[b as usize].cabinet = ci as u32;
        }
    }

    // ---- fibres on every route segment (indexed by the child node)
    let mut feeder = vec![0u32; n];
    let mut distrib = vec![0u32; n];
    let mut drops = vec![0u32; n];
    let mut pon_ports = 0u32;
    let mut cab_split = Vec::with_capacity(cabs.len());
    for c in &cabs {
        let s = (c.boxes.len() as u32).div_ceil(cfg.split_l1);
        cab_split.push(s);
        pon_ports += s;
        let mut v = c.node as usize;
        while parent[v] >= 0 {
            feeder[v] += s;
            v = parent[v] as usize;
        }
    }
    for b in &boxes {
        let stop = cabs[b.cabinet as usize].node as usize;
        let mut v = b.node as usize;
        while v != stop {
            distrib[v] += 1;
            v = parent[v] as usize;
        }
        for &(ai, u, _) in &b.served {
            let mut v = tid[&p.attached[ai as usize].node] as usize;
            while v != b.node as usize {
                drops[v] += u;
                v = parent[v] as usize;
            }
        }
    }

    // ---- splice closures: wherever a cable branches
    let mut cable_kids = vec![0u32; n];
    let mut kid_max = vec![0u32; n];
    let mut kid_sum = vec![0u32; n];
    for v in 1..n {
        let f = feeder[v] + distrib[v];
        if f > 0 {
            let pa = parent[v] as usize;
            cable_kids[pa] += 1;
            kid_sum[pa] += f;
            kid_max[pa] = kid_max[pa].max(f);
        }
    }
    let closure: Vec<bool> = (0..n).map(|v| cable_kids[v] >= 2).collect();
    // At a closure the largest cable carries straight on; only the fibres
    // that leave on a smaller branch are cut and spliced.
    let mut through = vec![u32::MAX; n];
    for v in 1..n {
        let pa = parent[v] as usize;
        if closure[pa] && feeder[v] + distrib[v] == kid_max[pa] && through[pa] == u32::MAX {
            through[pa] = v as u32;
        }
    }
    let mut branch_splices_above = vec![0u32; n];
    for v in 1..n {
        let pa = parent[v] as usize;
        let cut = closure[pa] && feeder[v] + distrib[v] > 0 && through[pa] != v as u32;
        branch_splices_above[v] = branch_splices_above[pa] + cut as u32;
    }

    // ---- optical budget of every home
    let l1_db = splitter_loss_db(cfg.split_l1);
    let l2_db = splitter_loss_db(cfg.split_l2);
    let fixed_db = l1_db + l2_db + cfg.loss.connectors as f64 * cfg.loss.connector_db;
    let mut homes = Homes::default();
    let (mut n_ok, mut n_weak, mut n_hot) = (0u32, 0u32, 0u32);
    let (mut loss_sum, mut loss_max, mut loss_min, mut len_max) =
        (0.0f64, f64::MIN, f64::MAX, 0.0f64);
    let mut drop_total_m = 0.0f64;
    let mut box_homes = vec![0u32; boxes.len()];
    let mut cab_homes = vec![0u32; cabs.len()];
    for (bi, b) in boxes.iter().enumerate() {
        let trunk_m = depth[b.node as usize] as f64;
        for &(ai, u, drop_m) in &b.served {
            let a = &p.attached[ai as usize];
            let bld = &p.site.buildings[a.building as usize];
            let len_m = trunk_m + drop_m as f64;
            let splices = branch_splices_above[b.node as usize]
                + (trunk_m / cfg.loss.reel_m.max(100.0)) as u32
                + cfg.loss.fixed_splices;
            let common = fixed_db + splices as f64 * cfg.loss.splice_db;
            let up = common + len_m / 1000.0 * pon.att_up;
            let down = common + len_m / 1000.0 * pon.att_down;
            let status = if up + cfg.loss.margin_db > pon.budget_max {
                n_weak += u;
                STATUS_WEAK
            } else if down < pon.budget_min {
                n_hot += u;
                STATUS_HOT
            } else {
                n_ok += u;
                STATUS_OK
            };
            loss_sum += up * u as f64;
            loss_max = loss_max.max(up);
            loss_min = loss_min.min(up);
            len_max = len_max.max(len_m);
            drop_total_m += drop_m as f64 * u as f64;
            box_homes[bi] += u;
            cab_homes[b.cabinet as usize] += u;
            homes.lon.push(bld.lon);
            homes.lat.push(bld.lat);
            homes.units.push(u);
            homes.kind.push(bld.kind);
            homes.node.push(tid[&a.node]);
            homes.box_.push(bi as u32);
            homes.drop_m.push(r1(drop_m as f64));
            homes.len_m.push(r1(len_m));
            homes.splices.push(splices);
            homes.loss_up.push(r2(up));
            homes.loss_down.push(r2(down));
            homes.rx_dbm.push(r2(pon.olt_tx_min - down));
            homes.status.push(status);
        }
    }
    let served_homes = n_ok + n_weak + n_hot;

    // ---- cables
    let size_for = |fibres: u32| -> (usize, u32) {
        let need = (fibres as f64 * (1.0 + cfg.spare)).ceil() as u32;
        match CABLE_SIZES.iter().position(|&s| s >= need) {
            Some(i) => (i, 1),
            None => (
                CABLE_SIZES.len() - 1,
                need.div_ceil(*CABLE_SIZES.last().unwrap()),
            ),
        }
    };
    let mut route_m = [0.0f64; N_CLASSES];
    let mut feeder_m = [0.0f64; 6];
    let mut distrib_m = [0.0f64; 6];
    let (mut fibre_km, mut reel_splices) = (0.0f64, 0.0f64);
    for v in 1..n {
        let l = up_len[v] as f64;
        route_m[class[v] as usize] += l;
        for (count, acc) in [(feeder[v], &mut feeder_m), (distrib[v], &mut distrib_m)] {
            if count > 0 {
                let (i, cables) = size_for(count);
                acc[i] += l * cables as f64;
                fibre_km += l * count as f64 / 1000.0;
                reel_splices += l / cfg.loss.reel_m.max(100.0) * count as f64;
            }
        }
        fibre_km += l * drops[v] as f64 / 1000.0;
    }
    for (a, &u) in p.attached.iter().zip(&units) {
        if tid.contains_key(&a.node) {
            fibre_km += a.lateral as f64 * u as f64 / 1000.0;
        }
    }
    let n_closures = closure.iter().filter(|&&c| c).count() as u32;
    let branch_splices: u32 = (0..n)
        .filter(|&v| closure[v])
        .map(|v| kid_sum[v] - kid_max[v])
        .sum();
    let cabinet_splices: u32 = cab_split.iter().map(|s| s * (1 + cfg.split_l1)).sum();
    let splices_total =
        branch_splices as f64 + cabinet_splices as f64 + boxes.len() as f64 + reel_splices.round();

    // ---- bill of materials
    let c = &cfg.cost;
    let mut bom: Vec<BomLine> = Vec::new();
    let mut add =
        |group: &'static str, item: String, qty: f64, unit: &'static str, unit_cost: f64| {
            if qty > 0.0 {
                bom.push(BomLine {
                    group,
                    item,
                    qty: (qty * 10.0).round() / 10.0,
                    unit,
                    unit_cost,
                    total: (qty * unit_cost).round(),
                });
            }
        };
    for (i, name) in CLASS_NAMES.iter().enumerate() {
        let mut item = name.to_string();
        item[..1].make_ascii_uppercase();
        add("civil", item, route_m[i], "m", c.route_per_m[i]);
    }
    for (i, size) in CABLE_SIZES.iter().enumerate() {
        add(
            "cable",
            format!("Feeder cable, {size} fibres"),
            feeder_m[i],
            "m",
            c.cable_per_m[i] + c.cable_install_per_m,
        );
    }
    for (i, size) in CABLE_SIZES.iter().enumerate() {
        add(
            "cable",
            format!("Distribution cable, {size} fibres"),
            distrib_m[i],
            "m",
            c.cable_per_m[i] + c.cable_install_per_m,
        );
    }
    add(
        "passive",
        format!("Street cabinet ({} splitter slots)", cfg.cabinet_splitters),
        cabs.len() as f64,
        "pc",
        c.cabinet,
    );
    add(
        "passive",
        format!("Splitter 1:{} (first stage)", cfg.split_l1),
        pon_ports as f64,
        "pc",
        c.splitter_l1,
    );
    add(
        "passive",
        format!("Distribution box with 1:{} splitter", cfg.split_l2),
        boxes.len() as f64,
        "pc",
        c.distribution_box,
    );
    add(
        "passive",
        "Splice closure".into(),
        n_closures as f64,
        "pc",
        c.closure,
    );
    add(
        "passive",
        "Fusion splice".into(),
        splices_total,
        "pc",
        c.splice,
    );
    let cards = pon_ports.div_ceil(c.olt_card_ports.max(1));
    add(
        "active",
        "OLT chassis".into(),
        cards.div_ceil(8).max(1) as f64,
        "pc",
        c.olt_chassis,
    );
    add(
        "active",
        format!("OLT line card, {} PON ports", c.olt_card_ports),
        cards as f64,
        "pc",
        c.olt_card,
    );
    add(
        "active",
        format!("{} OLT optic", pon.label),
        pon_ports as f64,
        "pc",
        c.pon_optic,
    );
    let passed_cost: f64 = bom.iter().map(|l| l.total).sum();
    let connected = (served_homes as f64 * cfg.take_rate).round();
    let mut add =
        |group: &'static str, item: String, qty: f64, unit: &'static str, unit_cost: f64| {
            if qty > 0.0 {
                bom.push(BomLine {
                    group,
                    item,
                    qty: (qty * 10.0).round() / 10.0,
                    unit,
                    unit_cost,
                    total: (qty * unit_cost).round(),
                });
            }
        };
    add(
        "customer",
        "Drop cable".into(),
        drop_total_m * cfg.take_rate,
        "m",
        c.drop_per_m,
    );
    add("customer", "ONT".into(), connected, "pc", c.ont);
    add(
        "customer",
        "Home installation".into(),
        connected,
        "pc",
        c.home_install,
    );
    let total_cost: f64 = bom.iter().map(|l| l.total).sum();

    // ---- assemble
    let mut bbox = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut tree = Tree::default();
    for v in 0..n {
        let ll = p.lonlat(gnode[v]);
        bbox = [
            bbox[0].min(ll[0]),
            bbox[1].min(ll[1]),
            bbox[2].max(ll[0]),
            bbox[3].max(ll[1]),
        ];
        tree.lon.push(r6(ll[0]));
        tree.lat.push(r6(ll[1]));
        tree.parent.push(parent[v]);
        tree.depth.push(r1(depth[v] as f64));
        tree.class.push(class[v]);
        tree.feeder.push(feeder[v]);
        tree.distribution.push(distrib[v]);
        tree.drops.push(drops[v]);
        tree.closure.push(closure[v] as u8);
    }
    let co = p.lonlat(co_node);
    let route_total: f64 = route_m.iter().sum();
    Ok(Plan {
        name: p.site.name.clone(),
        deploy: cfg.deploy.id(),
        bbox: bbox.map(r6),
        co: Co {
            lon: r6(co[0]),
            lat: r6(co[1]),
            auto: co_auto,
        },
        optics: Optics {
            pon,
            split_l1: cfg.split_l1,
            split_l2: cfg.split_l2,
            l1_db,
            l2_db,
            connectors: cfg.loss.connectors,
            connector_db: cfg.loss.connector_db,
            splice_db: cfg.loss.splice_db,
            margin_db: cfg.loss.margin_db,
        },
        tree,
        boxes: Boxes {
            node: boxes.iter().map(|b| b.node).collect(),
            homes: box_homes,
            cabinet: boxes.iter().map(|b| b.cabinet).collect(),
            mdu: boxes.iter().map(|b| b.mdu as u8).collect(),
        },
        cabinets: Cabinets {
            node: cabs.iter().map(|c| c.node).collect(),
            boxes: cabs.iter().map(|c| c.boxes.len() as u32).collect(),
            splitters: cab_split,
            homes: cab_homes,
        },
        homes,
        excluded,
        stats: Stats {
            buildings: p.attached.len() as u32,
            buildings_unreachable: p.unreachable,
            homes: served_homes,
            homes_excluded,
            homes_ok: n_ok,
            homes_weak: n_weak,
            homes_hot: n_hot,
            boxes: boxes.len() as u32,
            box_fill: served_homes as f64 / (boxes.len() as f64 * ports as f64).max(1.0),
            cabinets: cabs.len() as u32,
            pon_ports,
            closures: n_closures,
            route_m: route_total.round(),
            feeder_cable_m: feeder_m.iter().sum::<f64>().round(),
            distribution_cable_m: distrib_m.iter().sum::<f64>().round(),
            drop_cable_m: drop_total_m.round(),
            fibre_km: (fibre_km * 10.0).round() / 10.0,
            longest_path_m: len_max.round(),
            loss_mean_db: r2(loss_sum / served_homes.max(1) as f64),
            loss_max_db: r2(loss_max),
            loss_min_db: r2(loss_min),
            worst_margin_db: r2(pon.budget_max - loss_max),
            take_rate: cfg.take_rate,
            homes_connected: connected as u32,
            currency: c.currency.clone(),
            cost_passed: passed_cost,
            cost_total: total_cost,
            cost_per_home_passed: (passed_cost / served_homes.max(1) as f64).round(),
            cost_per_home_connected: (total_cost / connected.max(1.0)).round(),
            route_m_per_home: r1(route_total / served_homes.max(1) as f64),
        },
        bom,
    })
}
