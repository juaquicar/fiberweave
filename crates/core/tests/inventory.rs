//! What an inventory needs from the export to take the design in whole, with
//! its connections. These are the rules aGIS applies when it imports a
//! `network.geojson`: a cable that breaks one is left out, and every box
//! behind it loses its circuit.

use std::collections::HashMap;

use fiberweave_core::{design, Config, Deploy, Prepared, Site};
use serde_json::Value;

fn export(site: &str, deploy: Deploy) -> Value {
    let site = Site::from_any(site, "").unwrap();
    let cfg = Config {
        deploy,
        max_route_cost_per_home: 0.0,
        ..Config::default()
    };
    let plan = design(&Prepared::with_deploy(site, deploy), &cfg).unwrap();
    serde_json::from_str(&plan.to_geojson()).unwrap()
}

type P = [i64; 2];

fn point(c: &Value) -> P {
    let v = |i: usize| (c[i].as_f64().unwrap() * 1e6).round() as i64;
    [v(0), v(1)]
}

fn turn(a: P, b: P, c: P) -> i128 {
    (b[0] - a[0]) as i128 * (c[1] - a[1]) as i128 - (b[1] - a[1]) as i128 * (c[0] - a[0]) as i128
}

fn on(a: P, b: P, c: P) -> bool {
    turn(a, b, c) == 0
        && c[0] >= a[0].min(b[0])
        && c[0] <= a[0].max(b[0])
        && c[1] >= a[1].min(b[1])
        && c[1] <= a[1].max(b[1])
}

/// Segments a-b and c-d have a point in common.
fn touch(a: P, b: P, c: P, d: P) -> bool {
    let (o1, o2, o3, o4) = (turn(a, b, c), turn(a, b, d), turn(c, d, a), turn(c, d, b));
    ((o1 > 0) != (o2 > 0) && o1 != 0 && o2 != 0 && (o3 > 0) != (o4 > 0) && o3 != 0 && o4 != 0)
        || on(a, b, c)
        || on(a, b, d)
        || on(c, d, a)
        || on(c, d, b)
}

/// The OGC rule: the line meets itself nowhere, except that consecutive
/// segments share their vertex.
fn is_simple(p: &[P]) -> bool {
    for i in 0..p.len() - 1 {
        if p[i] == p[i + 1] {
            return false;
        }
        for j in i + 1..p.len() - 1 {
            let clash = if j == i + 1 {
                on(p[i], p[i + 1], p[j + 1]) || on(p[j], p[j + 1], p[i])
            } else {
                touch(p[i], p[i + 1], p[j], p[j + 1])
            };
            if clash {
                return false;
            }
        }
    }
    true
}

fn check(v: &Value) {
    let features = v["features"].as_array().unwrap();
    let layer = |name: &'static str| {
        features
            .iter()
            .filter(move |f| f["properties"]["layer"] == name)
    };
    // where each piece of equipment stands, by (layer, id)
    let mut place: HashMap<(String, u64), P> = HashMap::new();
    for name in ["central_office", "cabinet", "box", "closure"] {
        for f in layer(name) {
            let id = f["properties"]["id"].as_u64().unwrap_or(0);
            let twice = place.insert((name.to_string(), id), point(&f["geometry"]["coordinates"]));
            assert!(twice.is_none(), "two {name} with id {id}");
        }
    }
    // cables: simple lines of two or more points, with a fibre count
    let mut ends: HashMap<u64, (P, P, u64, u64)> = HashMap::new();
    for f in layer("cable") {
        let p = &f["properties"];
        let line: Vec<P> = f["geometry"]["coordinates"]
            .as_array()
            .unwrap()
            .iter()
            .map(point)
            .collect();
        assert!(line.len() >= 2);
        assert!(
            is_simple(&line),
            "cable {} crosses itself: {line:?}",
            p["id"]
        );
        let (size, copies) = (p["fibres"].as_u64().unwrap(), p["cables"].as_u64().unwrap());
        assert!(size >= 1 && copies >= 1);
        let twice = ends.insert(
            p["id"].as_u64().unwrap(),
            (line[0], line[line.len() - 1], size, copies),
        );
        assert!(twice.is_none());
    }
    assert!(!ends.is_empty());
    // connections: every end exists, and stands where its equipment does
    let l1 = v["fiberweave"]["split_l1"].as_u64().unwrap();
    let l2 = v["fiberweave"]["split_l2"].as_u64().unwrap();
    let pon_ports = layer("central_office").next().unwrap()["properties"]["pon_ports"]
        .as_u64()
        .unwrap();
    let splitters: HashMap<u64, u64> = layer("cabinet")
        .map(|f| {
            let p = &f["properties"];
            (p["id"].as_u64().unwrap(), p["splitters"].as_u64().unwrap())
        })
        .collect();
    let at = |e: &Value| {
        (
            e["layer"].as_str().unwrap().to_string(),
            e["id"].as_u64().unwrap(),
        )
    };
    let conns = v["fiberweave"]["connections"].as_array().unwrap();
    assert!(!conns.is_empty());
    for c in conns {
        let mut where_: Vec<P> = Vec::new();
        let mut fibres = 0;
        for e in [&c["a"], &c["b"]] {
            match e["type"].as_str().unwrap() {
                "fibre" => {
                    let (start, end, size, copies) = ends[&e["cable"].as_u64().unwrap()];
                    let (copy, fibre) = (e["copy"].as_u64().unwrap(), e["fibre"].as_u64().unwrap());
                    assert!(
                        (1..=copies).contains(&copy) && (1..=size).contains(&fibre),
                        "{e}"
                    );
                    where_.push(if e["end"] == "start" { start } else { end });
                    fibres += 1;
                }
                kind => {
                    let eq = at(&e["at"]);
                    let n = e["splitter"].as_u64().unwrap_or(1);
                    match (kind, eq.0.as_str()) {
                        ("olt_port", "central_office") => {
                            assert!(
                                (1..=pon_ports).contains(&e["port"].as_u64().unwrap()),
                                "{e}"
                            )
                        }
                        ("splitter_in", "cabinet") => {
                            assert!((1..=splitters[&eq.1]).contains(&n), "{e}")
                        }
                        ("splitter_out", "cabinet") => {
                            assert!((1..=splitters[&eq.1]).contains(&n), "{e}");
                            assert!((1..=l1).contains(&e["output"].as_u64().unwrap()), "{e}");
                        }
                        ("splitter_in", "box") => assert_eq!(n, 1),
                        ("splitter_out", "box") => {
                            assert!((1..=l2).contains(&e["output"].as_u64().unwrap()))
                        }
                        _ => panic!("unexpected end {e}"),
                    }
                    where_.push(place[&eq]);
                }
            }
        }
        // a splice needs the closure, cabinet or box that holds it
        if fibres == 2 {
            let host = at(&c["at"]);
            assert!(
                place.contains_key(&host),
                "splice with nothing to hold it: {c}"
            );
            where_.push(place[&host]);
        }
        assert!(where_.iter().all(|&p| p == where_[0]), "ends apart: {c}");
    }
}

#[test]
fn an_inventory_can_take_the_export_whole() {
    for site in [
        include_str!("../../../examples/hallstatt.site.json"),
        include_str!("../../../examples/palmanova.site.json"),
    ] {
        for deploy in [Deploy::Facade, Deploy::Duct, Deploy::Street] {
            check(&export(site, deploy));
        }
    }
}
