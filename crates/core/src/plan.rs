//! The result of a design, laid out as flat arrays so that it serialises
//! small and a browser can draw it without reshaping.

use crate::config::PonClass;
use serde::Serialize;

pub const STATUS_OK: u8 = 0;
/// Too much loss: the signal arrives below what the receiver can read.
pub const STATUS_WEAK: u8 = 1;
/// Too little loss: the receiver would be overloaded.
pub const STATUS_HOT: u8 = 2;
pub const STATUS_NAMES: [&str; 3] = ["ok", "too weak", "too strong"];

/// Identifies a design exported as GeoJSON (the `fiberweave` member of the
/// FeatureCollection). Bump the version when a consumer would have to change.
pub const DESIGN_FORMAT: &str = "fiberweave-design";
pub const DESIGN_VERSION: u32 = 2;

/// How cable is held on a route segment of each class: `duct` (in a pipe
/// underground, new or existing), `facade` (clipped to a wall) or `aerial`
/// (hung across a gap). This is what an inventory records as the cable's
/// placement.
pub fn placement(class: u8) -> &'static str {
    use crate::site::{CLASS_AERIAL, CLASS_FACADE};
    match class {
        CLASS_FACADE => "facade",
        CLASS_AERIAL => "aerial",
        _ => "duct",
    }
}
pub const PLACEMENTS: [&str; 3] = ["duct", "facade", "aerial"];

#[derive(Serialize, Debug, Clone)]
pub struct Plan {
    pub name: String,
    /// `duct` or `facade`: how the design lays its cable.
    pub deploy: &'static str,
    /// west, south, east, north
    pub bbox: [f64; 4],
    pub co: Co,
    pub optics: Optics,
    pub tree: Tree,
    pub boxes: Boxes,
    pub cabinets: Cabinets,
    pub homes: Homes,
    /// Buildings left out because reaching them costs more than the limit.
    pub excluded: Excluded,
    pub stats: Stats,
    pub bom: Vec<BomLine>,
}

#[derive(Serialize, Debug, Clone)]
pub struct Co {
    pub lon: f64,
    pub lat: f64,
    /// True when the position was chosen by the designer.
    pub auto: bool,
}

#[derive(Serialize, Debug, Clone)]
pub struct Optics {
    pub pon: PonClass,
    pub split_l1: u32,
    pub split_l2: u32,
    pub l1_db: f64,
    pub l2_db: f64,
    pub connectors: u32,
    pub connector_db: f64,
    pub splice_db: f64,
    pub margin_db: f64,
}

/// The civil route, rooted at the central office (node 0). Every other node
/// owns the segment that joins it to `parent`.
#[derive(Serialize, Debug, Clone, Default)]
pub struct Tree {
    pub lon: Vec<f64>,
    pub lat: Vec<f64>,
    pub parent: Vec<i32>,
    /// Metres of route from the central office.
    pub depth: Vec<f32>,
    pub class: Vec<u8>,
    /// Fibres in use on the segment, by network tier.
    pub feeder: Vec<u32>,
    pub distribution: Vec<u32>,
    pub drops: Vec<u32>,
    pub closure: Vec<u8>,
}

#[derive(Serialize, Debug, Clone, Default)]
pub struct Boxes {
    pub node: Vec<u32>,
    pub homes: Vec<u32>,
    pub cabinet: Vec<u32>,
    /// 1 when the box sits inside a multi-dwelling building.
    pub mdu: Vec<u8>,
}

#[derive(Serialize, Debug, Clone, Default)]
pub struct Cabinets {
    pub node: Vec<u32>,
    pub boxes: Vec<u32>,
    pub splitters: Vec<u32>,
    pub homes: Vec<u32>,
}

/// One entry per building and box pair (a large building can use several boxes).
#[derive(Serialize, Debug, Clone, Default)]
pub struct Homes {
    pub lon: Vec<f64>,
    pub lat: Vec<f64>,
    pub units: Vec<u32>,
    pub kind: Vec<u8>,
    /// Tree node where the drop leaves the street.
    pub node: Vec<u32>,
    #[serde(rename = "box")]
    pub box_: Vec<u32>,
    pub drop_m: Vec<f32>,
    /// Fibre length from the OLT.
    pub len_m: Vec<f32>,
    pub splices: Vec<u32>,
    /// Path loss upstream and downstream, dB, margin not included.
    pub loss_up: Vec<f32>,
    pub loss_down: Vec<f32>,
    /// Worst-case optical power at the ONT, dBm.
    pub rx_dbm: Vec<f32>,
    pub status: Vec<u8>,
}

#[derive(Serialize, Debug, Clone, Default)]
pub struct Excluded {
    pub lon: Vec<f64>,
    pub lat: Vec<f64>,
    pub units: Vec<u32>,
}

#[derive(Serialize, Debug, Clone)]
pub struct BomLine {
    pub group: &'static str,
    pub item: String,
    pub qty: f64,
    pub unit: &'static str,
    pub unit_cost: f64,
    pub total: f64,
}

#[derive(Serialize, Debug, Clone)]
pub struct Stats {
    pub buildings: u32,
    pub buildings_unreachable: u32,
    pub homes: u32,
    /// Homes left out by the cost limit.
    pub homes_excluded: u32,
    pub homes_ok: u32,
    pub homes_weak: u32,
    pub homes_hot: u32,
    pub boxes: u32,
    pub box_fill: f64,
    pub cabinets: u32,
    pub pon_ports: u32,
    pub closures: u32,
    pub route_m: f64,
    pub feeder_cable_m: f64,
    pub distribution_cable_m: f64,
    pub drop_cable_m: f64,
    pub fibre_km: f64,
    pub longest_path_m: f64,
    pub loss_mean_db: f32,
    pub loss_max_db: f32,
    pub loss_min_db: f32,
    pub worst_margin_db: f32,
    pub take_rate: f64,
    pub homes_connected: u32,
    pub currency: String,
    pub cost_passed: f64,
    pub cost_total: f64,
    pub cost_per_home_passed: f64,
    pub cost_per_home_connected: f64,
    pub route_m_per_home: f32,
}

/// One run of cable between two places where it is opened: the central
/// office, a cabinet, a box or a splice closure.
#[derive(Debug, Clone, PartialEq)]
pub struct Cable {
    /// `"feeder"` or `"distribution"`.
    pub tier: &'static str,
    /// Fibres in use at the head of the run.
    pub fibres: u32,
    /// Fibre count of the cable to buy, and how many of them run in parallel.
    pub size: u32,
    pub cables: u32,
    pub length_m: f32,
    /// Tree nodes from the central-office end to the far end.
    pub nodes: Vec<u32>,
}

impl Cable {
    /// Metres of the run held each way, in the order of [`PLACEMENTS`].
    pub fn placement_m(&self, t: &Tree) -> [f32; 3] {
        let mut m = [0.0f32; 3];
        for w in self.nodes.windows(2) {
            let v = w[1] as usize;
            let i = PLACEMENTS
                .iter()
                .position(|&p| p == placement(t.class[v]))
                .unwrap_or(0);
            m[i] += t.depth[v] - t.depth[w[0] as usize];
        }
        m
    }
    /// The placement that holds most of the run.
    pub fn placement(&self, t: &Tree) -> &'static str {
        let m = self.placement_m(t);
        let i = (0..3).fold(0, |b, i| if m[i] > m[b] { i } else { b });
        PLACEMENTS[i]
    }
}

impl Plan {
    /// The cables to lay, as continuous runs. The tree stores fibre counts per
    /// street segment; an inventory wants one record per cable.
    pub fn cables(&self) -> Vec<Cable> {
        use crate::config::CABLE_SIZES;
        let t = &self.tree;
        let n = t.lon.len();
        let size_for = |need: u32| match CABLE_SIZES.iter().find(|&&s| s >= need) {
            Some(&s) => (s, 1),
            None => {
                let big = *CABLE_SIZES.last().unwrap();
                (big, need.div_ceil(big))
            }
        };
        let mut opened: Vec<bool> = t.closure.iter().map(|&c| c == 1).collect();
        opened[0] = true;
        for &c in &self.cabinets.node {
            opened[c as usize] = true;
        }
        let mut out = Vec::new();
        for (tier, count, at_boxes) in [
            ("feeder", &t.feeder, false),
            ("distribution", &t.distribution, true),
        ] {
            let mut stop = opened.clone();
            if at_boxes {
                for &b in &self.boxes.node {
                    stop[b as usize] = true;
                }
            }
            let mut kids: Vec<Vec<u32>> = vec![Vec::new(); n];
            for v in 1..n {
                if count[v] > 0 {
                    kids[t.parent[v] as usize].push(v as u32);
                }
            }
            for v in 1..n {
                let pa = t.parent[v] as usize;
                if count[v] == 0 {
                    continue;
                }
                let continues = !stop[pa]
                    && pa != 0
                    && kids[pa].len() == 1
                    && count[pa] > 0
                    && size_for(count[pa]) == size_for(count[v]);
                if continues {
                    continue;
                }
                let (size, cables) = size_for(count[v]);
                let mut nodes = vec![pa as u32, v as u32];
                let mut end = v;
                while !stop[end]
                    && kids[end].len() == 1
                    && size_for(count[kids[end][0] as usize]) == (size, cables)
                {
                    end = kids[end][0] as usize;
                    nodes.push(end as u32);
                }
                out.push(Cable {
                    tier,
                    fibres: count[v],
                    size,
                    cables,
                    length_m: t.depth[end] - t.depth[pa],
                    nodes,
                });
            }
        }
        out
    }

    /// The network as GeoJSON, ready for QGIS or any GIS. Features carry a
    /// `layer` property: route, cable, closure, cabinet, box, home or
    /// central_office.
    pub fn to_geojson(&self) -> String {
        use serde_json::{json, Value};
        let t = &self.tree;
        let cables = self.cables();
        let fp = self.fibre_plan_for(&cables);
        let mut f: Vec<Value> = Vec::new();
        let pt = |lon: f64, lat: f64, props: Value| json!({"type": "Feature", "geometry": {"type": "Point", "coordinates": [lon, lat]}, "properties": props});
        f.push(pt(
            self.co.lon,
            self.co.lat,
            json!({"layer": "central_office", "pon_ports": self.stats.pon_ports}),
        ));
        for v in 1..t.lon.len() {
            let pa = t.parent[v] as usize;
            let tier = if t.feeder[v] > 0 {
                "feeder"
            } else if t.distribution[v] > 0 {
                "distribution"
            } else {
                "drop"
            };
            f.push(json!({"type": "Feature",
                "geometry": {"type": "LineString", "coordinates": [[t.lon[pa], t.lat[pa]], [t.lon[v], t.lat[v]]]},
                "properties": {"layer": "route", "tier": tier, "class": t.class[v],
                    "placement": placement(t.class[v]), "feeder_fibres": t.feeder[v],
                    "distribution_fibres": t.distribution[v], "drops": t.drops[v], "from_co_m": t.depth[v]}}));
        }
        for (i, c) in cables.iter().enumerate() {
            // an inventory records a cable as a line that never crosses itself
            let line = crate::geo::simple_line(
                &c.nodes
                    .iter()
                    .map(|&v| [t.lon[v as usize], t.lat[v as usize]])
                    .collect::<Vec<_>>(),
            );
            let m = c.placement_m(t);
            f.push(json!({"type": "Feature",
                "geometry": {"type": "LineString", "coordinates": line},
                "properties": {"layer": "cable", "id": i, "tier": c.tier, "fibres_used": c.fibres,
                    "fibres": c.size, "cables": c.cables, "length_m": c.length_m,
                    "placement": c.placement(t),
                    "placement_m": {"duct": m[0], "facade": m[1], "aerial": m[2]}}}));
        }
        for v in 1..t.lon.len() {
            if let Some(&id) = fp.closure_id.get(&(v as u32)) {
                f.push(pt(
                    t.lon[v],
                    t.lat[v],
                    json!({"layer": "closure", "id": id, "splices": fp.closure_splices[id as usize],
                        "placement": placement(t.class[v])}),
                ));
            }
        }
        for (i, &n) in self.cabinets.node.iter().enumerate() {
            let n = n as usize;
            f.push(pt(
                t.lon[n],
                t.lat[n],
                json!({"layer": "cabinet", "id": i, "boxes": self.cabinets.boxes[i],
                "splitters": self.cabinets.splitters[i], "homes": self.cabinets.homes[i],
                "splices": fp.cabinet_splices[i]}),
            ));
        }
        for (i, &n) in self.boxes.node.iter().enumerate() {
            let n = n as usize;
            f.push(pt(
                t.lon[n],
                t.lat[n],
                json!({"layer": "box", "id": i, "cabinet": self.boxes.cabinet[i],
                "placement": if n == 0 { "duct" } else { placement(t.class[n]) },
                "homes": self.boxes.homes[i], "mdu": self.boxes.mdu[i] == 1,
                "splices": fp.box_splices[i], "pon_port": fp.box_feed[i].pon_port,
                "cabinet_splitter": fp.box_feed[i].cabinet_splitter,
                "cabinet_output": fp.box_feed[i].cabinet_output}),
            ));
        }
        let h = &self.homes;
        for i in 0..h.lon.len() {
            f.push(pt(h.lon[i], h.lat[i], json!({"layer": "home", "homes": h.units[i], "box": h.box_[i], "drop_m": h.drop_m[i],
                "fibre_m": h.len_m[i], "loss_up_db": h.loss_up[i], "loss_down_db": h.loss_down[i], "rx_dbm": h.rx_dbm[i],
                "status": STATUS_NAMES[h.status[i] as usize],
                "box_port": fp.home_port[i], "pon_port": fp.box_feed[h.box_[i] as usize].pon_port})));
        }
        // The `fiberweave` member travels with the features so a tool that
        // imports the design (aGIS does) knows the rules it was built with
        // without a second file. GIS software ignores foreign members.
        json!({
            "type": "FeatureCollection",
            "name": self.name,
            "fiberweave": {
                "format": DESIGN_FORMAT,
                "version": DESIGN_VERSION,
                "name": self.name,
                "deploy": self.deploy,
                "pon": self.optics.pon.id,
                "split_l1": self.optics.split_l1,
                "split_l2": self.optics.split_l2,
                "co": self.co,
                "stats": self.stats,
                "bom": self.bom,
                "connections": fp.connections,
            },
            "features": f,
        })
        .to_string()
    }
}
