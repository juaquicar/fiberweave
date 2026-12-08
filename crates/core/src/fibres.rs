//! The fibre plan: which fibre of which cable carries every PON circuit, and
//! every splice and splitter port that joins them.
//!
//! The design counts fibres per street segment, which is enough to size the
//! cables and the budget. An inventory needs more: OLT port 3 goes out on
//! fibre 7 of the feeder cable, is spliced to fibre 2 of the next one inside a
//! closure, and ends on the input of splitter 1 in cabinet 4. This module
//! numbers the fibres so that each branch takes a contiguous block, in the same
//! order everywhere (depth first from the central office), and lists every join.

use std::collections::HashMap;

use serde::Serialize;

use crate::plan::{Cable, Plan};

/// A piece of equipment of the design, as exported: the layer and its `id`.
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct At {
    pub layer: &'static str,
    pub id: u32,
}

/// One side of a connection. Ports, splitters, copies and fibres count from 1.
/// A port names the equipment it belongs to: the two sides of a patch cord can
/// be in different equipment standing in the same place.
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum End {
    /// A PON port of the OLT.
    OltPort { at: At, port: u32 },
    /// The input of a splitter.
    SplitterIn { at: At, splitter: u32 },
    /// One output of a splitter.
    SplitterOut { at: At, splitter: u32, output: u32 },
    /// A fibre of a cable (`copy` is which of the parallel cables of a run),
    /// at its `start` (the end towards the central office) or its `end`.
    Fibre {
        cable: u32,
        copy: u32,
        fibre: u32,
        end: &'static str,
    },
}

/// Two ends joined: a splice when both are fibres (`at` is the closure,
/// cabinet or box that holds it), a port connection or a patch cord otherwise
/// (`at` is the equipment of the port it ends on).
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Connection {
    pub at: At,
    pub a: End,
    pub b: End,
}

/// Where one PON circuit runs, from the OLT port to the box.
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Feed {
    pub pon_port: u32,
    pub cabinet: u32,
    pub cabinet_splitter: u32,
    pub cabinet_output: u32,
}

#[derive(Debug, Clone, Default)]
pub struct FibrePlan {
    pub connections: Vec<Connection>,
    /// Exported id of the closure at each tree node that has one.
    pub closure_id: HashMap<u32, u32>,
    /// Fibre-to-fibre splices inside each closure, cabinet and box.
    pub closure_splices: Vec<u32>,
    pub cabinet_splices: Vec<u32>,
    pub box_splices: Vec<u32>,
    /// The circuit that feeds each box.
    pub box_feed: Vec<Feed>,
    /// First output of its box's splitter for each entry of `Plan::homes`.
    pub home_port: Vec<u32>,
}

struct Demand {
    terminal: usize,
    origin: usize,
    /// The port at each end of the circuit.
    start: End,
    finish: End,
}

fn equipment(e: End) -> At {
    match e {
        End::OltPort { at, .. } | End::SplitterIn { at, .. } | End::SplitterOut { at, .. } => at,
        End::Fibre { .. } => At {
            layer: "route_node",
            id: u32::MAX,
        },
    }
}

impl Plan {
    /// The fibre plan of the cables `Plan::cables` returns.
    pub fn fibre_plan(&self) -> FibrePlan {
        self.fibre_plan_for(&self.cables())
    }

    pub fn fibre_plan_for(&self, cables: &[Cable]) -> FibrePlan {
        let t = &self.tree;
        let n = t.lon.len();
        let l1 = self.optics.split_l1.max(1);

        // depth-first order from the central office: a branch is a contiguous block
        let mut kids: Vec<Vec<usize>> = vec![Vec::new(); n];
        for v in 1..n {
            if t.parent[v] >= 0 {
                kids[t.parent[v] as usize].push(v);
            }
        }
        let mut order = vec![usize::MAX; n];
        let mut stack = vec![0usize];
        let mut k = 0;
        while let Some(v) = stack.pop() {
            order[v] = k;
            k += 1;
            stack.extend(kids[v].iter().rev());
        }

        let mut fp = FibrePlan {
            closure_splices: Vec::new(),
            cabinet_splices: vec![0; self.cabinets.node.len()],
            box_splices: vec![0; self.boxes.node.len()],
            ..FibrePlan::default()
        };
        for v in 1..n {
            if t.closure[v] == 1 {
                fp.closure_id
                    .insert(v as u32, fp.closure_splices.len() as u32);
                fp.closure_splices.push(0);
            }
        }
        let mut cabinet_at: HashMap<usize, u32> = HashMap::new();
        for (i, &v) in self.cabinets.node.iter().enumerate() {
            cabinet_at.entry(v as usize).or_insert(i as u32);
        }
        let mut box_at: HashMap<usize, u32> = HashMap::new();
        for (i, &v) in self.boxes.node.iter().enumerate() {
            box_at.entry(v as usize).or_insert(i as u32);
        }
        let co = At {
            layer: "central_office",
            id: 0,
        };

        // ---- the circuits, in depth-first order of where they end
        let mut cabs: Vec<usize> = (0..self.cabinets.node.len()).collect();
        cabs.sort_by_key(|&c| (order[self.cabinets.node[c] as usize], c));
        let mut feeder = Vec::new();
        let mut port_of: Vec<Vec<u32>> = vec![Vec::new(); self.cabinets.node.len()];
        for &c in &cabs {
            let at = At {
                layer: "cabinet",
                id: c as u32,
            };
            for s in 1..=self.cabinets.splitters[c] {
                let port = feeder.len() as u32 + 1;
                port_of[c].push(port);
                feeder.push(Demand {
                    terminal: self.cabinets.node[c] as usize,
                    origin: 0,
                    start: End::OltPort { at: co, port },
                    finish: End::SplitterIn { at, splitter: s },
                });
            }
        }
        let mut boxes: Vec<usize> = (0..self.boxes.node.len()).collect();
        boxes.sort_by_key(|&b| (order[self.boxes.node[b] as usize], b));
        let mut used = vec![0u32; self.cabinets.node.len()];
        fp.box_feed = vec![
            Feed {
                pon_port: 0,
                cabinet: 0,
                cabinet_splitter: 0,
                cabinet_output: 0
            };
            self.boxes.node.len()
        ];
        let mut distribution = Vec::new();
        for &b in &boxes {
            let c = self.boxes.cabinet[b] as usize;
            let i = used[c];
            used[c] += 1;
            let (s, o) = (i / l1 + 1, i % l1 + 1);
            fp.box_feed[b] = Feed {
                pon_port: port_of[c].get(s as usize - 1).copied().unwrap_or(0),
                cabinet: c as u32,
                cabinet_splitter: s,
                cabinet_output: o,
            };
            distribution.push(Demand {
                terminal: self.boxes.node[b] as usize,
                origin: self.cabinets.node[c] as usize,
                start: End::SplitterOut {
                    at: At {
                        layer: "cabinet",
                        id: c as u32,
                    },
                    splitter: s,
                    output: o,
                },
                finish: End::SplitterIn {
                    at: At {
                        layer: "box",
                        id: b as u32,
                    },
                    splitter: 1,
                },
            });
        }

        // ---- where splices go: a closure if there is one, else the cabinet, else the box
        let splice_at = |v: usize| -> At {
            if let Some(&id) = fp.closure_id.get(&(v as u32)) {
                At {
                    layer: "closure",
                    id,
                }
            } else if let Some(&id) = cabinet_at.get(&v) {
                At {
                    layer: "cabinet",
                    id,
                }
            } else if let Some(&id) = box_at.get(&v) {
                At { layer: "box", id }
            } else {
                At {
                    layer: "route_node",
                    id: v as u32,
                }
            }
        };

        for (tier, demands) in [("feeder", &feeder), ("distribution", &distribution)] {
            let mut seg_cable = vec![u32::MAX; n];
            for (ci, c) in cables.iter().enumerate() {
                if c.tier == tier {
                    for &v in &c.nodes[1..] {
                        seg_cable[v as usize] = ci as u32;
                    }
                }
            }
            let mut taken = vec![0u32; cables.len()];
            let fibre = |ci: u32, pos: u32, end: &'static str| {
                let size = cables[ci as usize].size.max(1);
                End::Fibre {
                    cable: ci,
                    copy: pos / size + 1,
                    fibre: pos % size + 1,
                    end,
                }
            };
            for d in demands.iter() {
                // the cables from the far end back to the origin
                let mut path: Vec<u32> = Vec::new();
                let mut v = d.terminal;
                while v != d.origin && t.parent[v] >= 0 {
                    let ci = seg_cable[v];
                    if ci != u32::MAX && path.last() != Some(&ci) {
                        path.push(ci);
                    }
                    v = t.parent[v] as usize;
                }
                path.reverse();
                if path.is_empty() {
                    // both ends in the same place: a patch cord, no cable
                    fp.connections.push(Connection {
                        at: equipment(d.finish),
                        a: d.start,
                        b: d.finish,
                    });
                    continue;
                }
                let pos: Vec<u32> = path
                    .iter()
                    .map(|&ci| {
                        taken[ci as usize] += 1;
                        taken[ci as usize] - 1
                    })
                    .collect();
                fp.connections.push(Connection {
                    at: equipment(d.start),
                    a: d.start,
                    b: fibre(path[0], pos[0], "start"),
                });
                for i in 1..path.len() {
                    let node = *cables[path[i - 1] as usize].nodes.last().unwrap() as usize;
                    let at = splice_at(node);
                    match at.layer {
                        "closure" => fp.closure_splices[at.id as usize] += 1,
                        "cabinet" => fp.cabinet_splices[at.id as usize] += 1,
                        "box" => fp.box_splices[at.id as usize] += 1,
                        _ => {}
                    }
                    fp.connections.push(Connection {
                        at,
                        a: fibre(path[i - 1], pos[i - 1], "end"),
                        b: fibre(path[i], pos[i], "start"),
                    });
                }
                let last = path.len() - 1;
                fp.connections.push(Connection {
                    at: equipment(d.finish),
                    a: fibre(path[last], pos[last], "end"),
                    b: d.finish,
                });
            }
        }

        // ---- each home on the next free outputs of its box's splitter
        let mut next = vec![1u32; self.boxes.node.len()];
        fp.home_port = self
            .homes
            .box_
            .iter()
            .zip(&self.homes.units)
            .map(|(&b, &u)| {
                let p = next[b as usize];
                next[b as usize] += u.max(1);
                p
            })
            .collect();
        fp
    }
}
