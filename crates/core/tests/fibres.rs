//! The fibre plan must describe real circuits: from every box, following the
//! exported connections fibre by fibre, you reach the OLT port it claims, and no
//! fibre end or port is used twice.

use std::collections::{HashMap, HashSet};

use fiberweave_core::fibres::{At, End};
use fiberweave_core::{design, Config, Plan, Prepared, Site};

fn plan(site: &str, l1: u32, l2: u32) -> Plan {
    let site = Site::from_any(site, "").unwrap();
    let cfg = Config {
        split_l1: l1,
        split_l2: l2,
        max_route_cost_per_home: 0.0,
        ..Config::default()
    };
    design(&Prepared::new(site), &cfg).unwrap()
}

/// Every end is unique on its own: fibres are global, ports name their equipment.
fn key(e: End) -> String {
    format!("{e:?}")
}

fn check(plan: &Plan) {
    let cables = plan.cables();
    let fp = plan.fibre_plan_for(&cables);
    let mut other: HashMap<String, End> = HashMap::new();
    for c in &fp.connections {
        assert_ne!(
            c.at.layer, "route_node",
            "a join with no equipment to hold it: {c:?}"
        );
        for (x, y) in [(c.a, c.b), (c.b, c.a)] {
            let k = key(x);
            assert!(other.insert(k.clone(), y).is_none(), "used twice: {k}");
        }
        for e in [c.a, c.b] {
            if let End::Fibre {
                cable, copy, fibre, ..
            } = e
            {
                let cb = &cables[cable as usize];
                assert!(
                    copy >= 1 && copy <= cb.cables && fibre >= 1 && fibre <= cb.size,
                    "{e:?} beyond {cb:?}"
                );
            }
        }
    }
    // fibres in use per cable match what the design sized the cable for
    let mut used: HashMap<u32, HashSet<(u32, u32)>> = HashMap::new();
    for c in &fp.connections {
        for e in [c.a, c.b] {
            if let End::Fibre {
                cable, copy, fibre, ..
            } = e
            {
                used.entry(cable).or_default().insert((copy, fibre));
            }
        }
    }
    for (i, cb) in cables.iter().enumerate() {
        assert_eq!(
            used.get(&(i as u32)).map_or(0, |s| s.len()) as u32,
            cb.fibres,
            "cable {i}"
        );
    }

    // follow one circuit from the far end back to where it starts
    let walk = |from: End| -> End {
        let mut e = other[&key(from)];
        while let End::Fibre {
            cable,
            copy,
            fibre,
            end,
        } = e
        {
            let back = if end == "end" { "start" } else { "end" };
            let k = key(End::Fibre {
                cable,
                copy,
                fibre,
                end: back,
            });
            e = *other.get(&k).unwrap_or_else(|| panic!("loose fibre: {k}"));
        }
        e
    };
    let co = At {
        layer: "central_office",
        id: 0,
    };
    for b in 0..plan.boxes.node.len() {
        let feed = fp.box_feed[b];
        let cab = At {
            layer: "cabinet",
            id: feed.cabinet,
        };
        let e = walk(End::SplitterIn {
            at: At {
                layer: "box",
                id: b as u32,
            },
            splitter: 1,
        });
        assert_eq!(
            e,
            End::SplitterOut {
                at: cab,
                splitter: feed.cabinet_splitter,
                output: feed.cabinet_output
            },
            "box {b}"
        );
        let e = walk(End::SplitterIn {
            at: cab,
            splitter: feed.cabinet_splitter,
        });
        assert_eq!(
            e,
            End::OltPort {
                at: co,
                port: feed.pon_port
            }
        );
        assert!(feed.cabinet_output <= plan.optics.split_l1);
    }
    let ports: HashSet<u32> = fp.box_feed.iter().map(|f| f.pon_port).collect();
    assert_eq!(ports.len() as u32, plan.stats.pon_ports);
    // homes fit their box's splitter
    for (i, &b) in plan.homes.box_.iter().enumerate() {
        assert!(fp.home_port[i] >= 1, "home {i} of box {b}");
    }
}

#[test]
fn every_box_traces_back_to_its_olt_port() {
    for (site, l1, l2) in [
        (include_str!("../../../examples/hallstatt.site.json"), 8, 8),
        (include_str!("../../../examples/almensilla.site.json"), 8, 8),
        (
            include_str!("../../../examples/almensilla.site.json"),
            4,
            16,
        ),
        (include_str!("../../../examples/lanjaron.site.json"), 16, 4),
        (include_str!("../../../examples/palmanova.site.json"), 2, 16),
        (include_str!("../data/hamlet.json"), 8, 8),
    ] {
        let p = plan(site, l1, l2);
        check(&p);
    }
}

#[test]
fn the_export_carries_the_connections() {
    let p = plan(include_str!("../../../examples/hallstatt.site.json"), 8, 8);
    let v: serde_json::Value = serde_json::from_str(&p.to_geojson()).unwrap();
    assert_eq!(v["fiberweave"]["version"], 2);
    let conns = v["fiberweave"]["connections"].as_array().unwrap();
    assert!(!conns.is_empty());
    let olt = conns
        .iter()
        .find(|c| c["a"]["type"] == "olt_port" && c["b"]["type"] == "fibre")
        .unwrap();
    assert_eq!(olt["at"]["layer"], "central_office");
    assert_eq!(olt["a"]["at"]["layer"], "central_office");
    assert_eq!(olt["b"]["end"], "start");
    let splice = conns
        .iter()
        .find(|c| c["a"]["type"] == "fibre" && c["b"]["type"] == "fibre")
        .unwrap();
    assert!(["closure", "cabinet", "box"].contains(&splice["at"]["layer"].as_str().unwrap()));
    let closures: Vec<_> = v["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["properties"]["layer"] == "closure")
        .collect();
    assert!(closures
        .iter()
        .all(|f| f["properties"]["id"].is_u64() && f["properties"]["splices"].is_u64()));
    let home = v["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["properties"]["layer"] == "home")
        .unwrap();
    assert!(home["properties"]["box_port"].as_u64().unwrap() >= 1);
    assert!(home["properties"]["pon_port"].as_u64().unwrap() >= 1);
}
