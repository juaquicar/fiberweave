//! Every engineering assumption lives here, with defaults that describe a
//! conventional two-stage GPON build. All of it can be overridden.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// How the cable is laid: `facade` (the default: along the front walls of
    /// the buildings, with pavement ducts where there is no wall), `duct`
    /// (underground, under the pavements and through existing ducts) or `street`
    /// (simply along the street centre lines, for broad studies).
    pub deploy: Deploy,
    /// Central office position as [lon, lat]. Chosen automatically when absent.
    pub co: Option<[f64; 2]>,
    /// PON class: gpon-b+, gpon-c+, xgs-n1, xgs-n2 or xgs-e1.
    pub pon: String,
    /// First splitter stage (street cabinet), 1:N.
    pub split_l1: u32,
    /// Second splitter stage (distribution box), 1:N. Also the ports per box.
    pub split_l2: u32,
    /// First-stage splitters that fit in one street cabinet.
    pub cabinet_splitters: u32,
    /// Longest drop cable from a box to a home, in metres.
    pub max_drop_m: f64,
    /// Longest run from a cabinet to its boxes, in metres.
    pub max_distribution_m: f64,
    /// Branches whose civil works cost more than this per home reached are
    /// left out of the design. 0 disables the limit.
    pub max_route_cost_per_home: f64,
    /// Spare fibres added to every cable, as a fraction.
    pub spare: f64,
    /// Share of homes passed that become customers.
    pub take_rate: f64,
    pub demand: Demand,
    pub loss: Loss,
    pub cost: Costs,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Deploy {
    /// Underground: new ducts under the pavements, crossings under the road,
    /// and the operator's existing ducts.
    #[serde(alias = "underground", alias = "canalizado")]
    Duct,
    /// Clipped along facades and hung across the gaps between them. The usual
    /// way to reach homes in a town, and the default.
    #[default]
    #[serde(alias = "fachada", alias = "aerial")]
    Facade,
    /// Along the street centre lines, as a road map draws them: the simplest
    /// model, for broad studies where the side of the street does not matter.
    #[serde(alias = "viales", alias = "centreline", alias = "centerline")]
    Street,
}

impl Deploy {
    pub fn id(self) -> &'static str {
        match self {
            Deploy::Duct => "duct",
            Deploy::Facade => "facade",
            Deploy::Street => "street",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Demand {
    /// Gross floor area per dwelling when OSM does not say how many flats a building has.
    pub m2_per_home: f64,
    /// Share of the footprint that is actual dwelling floor.
    pub net_ratio: f64,
    /// Storeys assumed for buildings with no `building:levels` tag.
    pub default_levels: f64,
    /// A building this small is one dwelling regardless of its height.
    pub single_home_m2: f64,
    /// A building this large with no `building:levels` tag is taken for a
    /// warehouse, school or church: one connection, not a block of flats.
    pub large_untagged_m2: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Loss {
    pub connector_db: f64,
    /// Mated connector pairs between OLT and ONT.
    pub connectors: u32,
    pub splice_db: f64,
    /// Splices every path has regardless of route (cabinet and box).
    pub fixed_splices: u32,
    /// Cable drum length: one more splice every time it runs out.
    pub reel_m: f64,
    /// Engineering margin kept in reserve (ageing, repairs).
    pub margin_db: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Costs {
    pub currency: String,
    /// Civil works per metre for: a new duct under the pavement of a major
    /// road, of a street and of a service road; a footpath; a track; pulling
    /// cable through a duct that already exists; a trench across the road;
    /// clipping cable to a facade; and hanging it across a gap. A shorter
    /// list keeps the defaults for the rest.
    #[serde(deserialize_with = "route_costs")]
    pub route_per_m: [f64; N_ROUTE_CLASSES],
    /// Cable supply per metre for 12, 24, 48, 96, 144 and 288 fibres.
    pub cable_per_m: [f64; 6],
    pub cable_install_per_m: f64,
    pub drop_per_m: f64,
    pub distribution_box: f64,
    pub cabinet: f64,
    pub splitter_l1: f64,
    pub closure: f64,
    pub splice: f64,
    pub olt_chassis: f64,
    pub olt_card: f64,
    pub olt_card_ports: u32,
    pub pon_optic: f64,
    pub ont: f64,
    pub home_install: f64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            deploy: Deploy::Facade,
            co: None,
            pon: "gpon-b+".into(),
            split_l1: 8,
            split_l2: 8,
            cabinet_splitters: 6,
            max_drop_m: 150.0,
            max_distribution_m: 2500.0,
            max_route_cost_per_home: 2500.0,
            spare: 0.25,
            take_rate: 0.4,
            demand: Demand::default(),
            loss: Loss::default(),
            cost: Costs::default(),
        }
    }
}
impl Default for Demand {
    fn default() -> Self {
        Demand {
            m2_per_home: 120.0,
            net_ratio: 0.75,
            default_levels: 2.0,
            single_home_m2: 180.0,
            large_untagged_m2: 600.0,
        }
    }
}
impl Default for Loss {
    fn default() -> Self {
        Loss {
            connector_db: 0.3,
            connectors: 4,
            splice_db: 0.1,
            fixed_splices: 2,
            reel_m: 2000.0,
            margin_db: 1.0,
        }
    }
}
impl Default for Costs {
    fn default() -> Self {
        Costs {
            currency: "EUR".into(),
            route_per_m: ROUTE_COSTS,
            cable_per_m: [0.9, 1.1, 1.5, 2.2, 3.0, 5.0],
            cable_install_per_m: 1.5,
            drop_per_m: 1.2,
            distribution_box: 90.0,
            cabinet: 2500.0,
            splitter_l1: 35.0,
            closure: 180.0,
            splice: 8.0,
            olt_chassis: 4000.0,
            olt_card: 3500.0,
            olt_card_ports: 16,
            pon_optic: 250.0,
            ont: 45.0,
            home_install: 120.0,
        }
    }
}

pub const CABLE_SIZES: [u32; 6] = [12, 24, 48, 96, 144, 288];

const N_ROUTE_CLASSES: usize = crate::site::N_CLASSES;
const ROUTE_COSTS: [f64; N_ROUTE_CLASSES] = [55.0, 40.0, 30.0, 25.0, 18.0, 4.0, 95.0, 12.0, 25.0];

fn route_costs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[f64; N_ROUTE_CLASSES], D::Error> {
    let given = Vec::<f64>::deserialize(d)?;
    if given.len() > N_ROUTE_CLASSES {
        return Err(serde::de::Error::custom(format!(
            "route_per_m has {} values, at most {N_ROUTE_CLASSES} expected",
            given.len()
        )));
    }
    let mut out = ROUTE_COSTS;
    out[..given.len()].copy_from_slice(&given);
    Ok(out)
}

/// Optical interface figures for a PON class.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct PonClass {
    pub id: &'static str,
    pub label: &'static str,
    /// OLT launch power range, dBm.
    pub olt_tx_min: f64,
    pub olt_tx_max: f64,
    /// ONT receiver sensitivity and overload, dBm.
    pub ont_sens: f64,
    pub ont_overload: f64,
    /// Allowed path loss window, dB.
    pub budget_min: f64,
    pub budget_max: f64,
    /// Fibre attenuation upstream and downstream, dB/km.
    pub att_up: f64,
    pub att_down: f64,
    pub nm_up: u32,
    pub nm_down: u32,
}

pub const PON_CLASSES: [PonClass; 5] = [
    PonClass {
        id: "gpon-b+",
        label: "GPON B+",
        olt_tx_min: 1.5,
        olt_tx_max: 5.0,
        ont_sens: -27.0,
        ont_overload: -8.0,
        budget_min: 13.0,
        budget_max: 28.0,
        att_up: 0.35,
        att_down: 0.25,
        nm_up: 1310,
        nm_down: 1490,
    },
    PonClass {
        id: "gpon-c+",
        label: "GPON C+",
        olt_tx_min: 3.0,
        olt_tx_max: 7.0,
        ont_sens: -30.0,
        ont_overload: -8.0,
        budget_min: 17.0,
        budget_max: 32.0,
        att_up: 0.35,
        att_down: 0.25,
        nm_up: 1310,
        nm_down: 1490,
    },
    PonClass {
        id: "xgs-n1",
        label: "XGS-PON N1",
        olt_tx_min: 2.0,
        olt_tx_max: 5.0,
        ont_sens: -28.0,
        ont_overload: -9.0,
        budget_min: 14.0,
        budget_max: 29.0,
        att_up: 0.38,
        att_down: 0.23,
        nm_up: 1270,
        nm_down: 1577,
    },
    PonClass {
        id: "xgs-n2",
        label: "XGS-PON N2",
        olt_tx_min: 4.0,
        olt_tx_max: 7.0,
        ont_sens: -28.0,
        ont_overload: -9.0,
        budget_min: 16.0,
        budget_max: 31.0,
        att_up: 0.38,
        att_down: 0.23,
        nm_up: 1270,
        nm_down: 1577,
    },
    PonClass {
        id: "xgs-e1",
        label: "XGS-PON E1",
        olt_tx_min: 6.0,
        olt_tx_max: 9.0,
        ont_sens: -28.0,
        ont_overload: -9.0,
        budget_min: 18.0,
        budget_max: 33.0,
        att_up: 0.38,
        att_down: 0.23,
        nm_up: 1270,
        nm_down: 1577,
    },
];

pub fn pon_class(id: &str) -> Option<PonClass> {
    let id = id
        .to_ascii_lowercase()
        .replace(['_', ' '], "-")
        .replace("plus", "+");
    PON_CLASSES
        .iter()
        .copied()
        .find(|c| c.id == id || c.id.trim_end_matches('+') == id)
}

/// Insertion loss of a 1:N PLC splitter, dB (typical worst case, connectors excluded).
pub fn splitter_loss_db(ratio: u32) -> f64 {
    match ratio {
        0 | 1 => 0.0,
        2 => 3.8,
        4 => 7.3,
        8 => 10.5,
        16 => 13.7,
        32 => 17.1,
        64 => 20.5,
        n => 3.4 * (n as f64).log2() + 0.3,
    }
}
