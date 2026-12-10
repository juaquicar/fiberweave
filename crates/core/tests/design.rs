use fiberweave_core::{design, splitter_loss_db, Config, Deploy, Plan, Prepared, Site};

const HAMLET: &str = include_str!("../data/hamlet.json");

fn hamlet(cfg: &Config) -> Plan {
    design(&Prepared::new(Site::from_json(HAMLET).unwrap()), cfg).unwrap()
}

#[test]
fn every_home_is_served_within_budget() {
    let plan = hamlet(&Config {
        max_route_cost_per_home: 0.0,
        ..Config::default()
    });
    let s = &plan.stats;
    assert_eq!(s.homes_excluded, 0);
    assert_eq!(s.homes, s.homes_ok);
    assert_eq!(s.homes, plan.homes.units.iter().sum::<u32>());
    assert_eq!(s.homes, plan.boxes.homes.iter().sum::<u32>());
    assert_eq!(s.homes, plan.cabinets.homes.iter().sum::<u32>());
    assert!(s.loss_max_db < 28.0 && s.loss_min_db > 13.0);
}

#[test]
fn the_tree_is_rooted_at_the_central_office() {
    let plan = hamlet(&Config::default());
    let t = &plan.tree;
    assert_eq!(t.parent[0], -1);
    for v in 1..t.parent.len() {
        let p = t.parent[v];
        assert!(p >= 0 && (p as usize) < v, "parents come before children");
        assert!(t.depth[v] > t.depth[p as usize]);
    }
    assert!((t.lon[0] - plan.co.lon).abs() < 1e-6 && (t.lat[0] - plan.co.lat).abs() < 1e-6);
}

#[test]
fn capacities_are_respected() {
    let cfg = Config::default();
    let plan = hamlet(&cfg);
    assert!(plan
        .boxes
        .homes
        .iter()
        .all(|&h| h >= 1 && h <= cfg.split_l2));
    assert!(plan
        .cabinets
        .boxes
        .iter()
        .all(|&b| b >= 1 && b <= cfg.split_l1 * cfg.cabinet_splitters));
    for (boxes, splitters) in plan.cabinets.boxes.iter().zip(&plan.cabinets.splitters) {
        assert_eq!(*splitters, boxes.div_ceil(cfg.split_l1));
    }
    assert_eq!(
        plan.stats.pon_ports,
        plan.cabinets.splitters.iter().sum::<u32>()
    );
    // the 16-flat block gets two dedicated boxes
    assert_eq!(plan.boxes.mdu.iter().filter(|&&m| m == 1).count(), 2);
    assert!(plan
        .homes
        .drop_m
        .iter()
        .all(|&d| d as f64 <= cfg.max_drop_m + 1.0));
}

#[test]
fn loss_is_the_sum_of_its_parts() {
    let cfg = Config::default();
    let plan = hamlet(&cfg);
    let (h, o) = (&plan.homes, &plan.optics);
    for i in 0..h.lon.len() {
        let expect = splitter_loss_db(8) * 2.0
            + o.connectors as f64 * o.connector_db
            + h.splices[i] as f64 * o.splice_db
            + h.len_m[i] as f64 / 1000.0 * o.pon.att_up;
        assert!(
            (h.loss_up[i] as f64 - expect).abs() < 0.02,
            "home {i}: {} vs {expect}",
            h.loss_up[i]
        );
        assert!((h.rx_dbm[i] as f64 - (o.pon.olt_tx_min - h.loss_down[i] as f64)).abs() < 0.02);
        assert!(h.loss_down[i] <= h.loss_up[i]);
    }
}

#[test]
fn too_much_splitting_leaves_homes_in_the_dark() {
    let plan = hamlet(&Config {
        split_l1: 32,
        split_l2: 16,
        ..Config::default()
    });
    assert_eq!(plan.stats.homes_ok, 0);
    assert!(plan.stats.homes_weak > 0);
    // a stronger class of optics brings some of them back
    let better = hamlet(&Config {
        split_l1: 16,
        split_l2: 16,
        pon: "xgs-e1".into(),
        ..Config::default()
    });
    assert_eq!(better.stats.homes_weak, 0);
}

#[test]
fn the_cost_limit_leaves_out_the_far_farmhouse() {
    let all = hamlet(&Config {
        max_route_cost_per_home: 0.0,
        ..Config::default()
    });
    let cheap = hamlet(&Config {
        max_route_cost_per_home: 2500.0,
        ..Config::default()
    });
    assert_eq!(cheap.stats.homes_excluded, 1);
    assert_eq!(cheap.excluded.units, vec![1]);
    assert_eq!(all.stats.homes, cheap.stats.homes + 1);
    assert!(all.stats.route_m > cheap.stats.route_m + 1000.0);
    assert!(cheap.stats.cost_per_home_passed < all.stats.cost_per_home_passed);
}

#[test]
fn the_central_office_goes_where_it_is_told() {
    let cfg = Config {
        co: Some([-3.5, 37.0]),
        ..Config::default()
    };
    let plan = hamlet(&cfg);
    assert!(!plan.co.auto);
    assert!((plan.co.lon + 3.5).abs() < 2e-4 && (plan.co.lat - 37.0).abs() < 2e-4);
    let auto = hamlet(&Config::default());
    assert!(auto.co.auto);
    // the automatic choice sits inside the grid, not on its corner
    assert!(auto.co.lon > -3.4995 && auto.co.lat > 37.0003);
}

#[test]
fn designs_are_deterministic_and_survive_the_site_round_trip() {
    let site = Site::from_json(HAMLET).unwrap();
    let again = Site::from_json(&site.to_json()).unwrap();
    let a =
        serde_json::to_string(&design(&Prepared::new(site), &Config::default()).unwrap()).unwrap();
    let b =
        serde_json::to_string(&design(&Prepared::new(again), &Config::default()).unwrap()).unwrap();
    assert_eq!(a, b);
}

#[test]
fn overpass_responses_are_understood() {
    let json = r#"{"elements":[
      {"type":"way","id":1,"tags":{"highway":"residential"},"geometry":[{"lat":40.0,"lon":-3.0},{"lat":40.0,"lon":-2.998}]},
      {"type":"way","id":2,"tags":{"highway":"motorway"},"geometry":[{"lat":40.001,"lon":-3.0},{"lat":40.001,"lon":-2.998}]},
      {"type":"way","id":3,"tags":{"building":"yes","building:levels":"3"},"geometry":[{"lat":40.0001,"lon":-2.9995},{"lat":40.0001,"lon":-2.9993},{"lat":40.0003,"lon":-2.9993},{"lat":40.0003,"lon":-2.9995},{"lat":40.0001,"lon":-2.9995}]},
      {"type":"way","id":4,"tags":{"building":"shed"},"geometry":[{"lat":40.0001,"lon":-2.9990},{"lat":40.0001,"lon":-2.9989},{"lat":40.0002,"lon":-2.9989},{"lat":40.0001,"lon":-2.9990}]},
      {"type":"relation","id":5,"tags":{"building":"apartments","building:flats":"12"},"members":[
        {"type":"way","role":"outer","geometry":[{"lat":40.0001,"lon":-2.9985},{"lat":40.0001,"lon":-2.9982},{"lat":40.0003,"lon":-2.9982},{"lat":40.0003,"lon":-2.9985},{"lat":40.0001,"lon":-2.9985}]}]}
    ]}"#;
    let site = Site::from_overpass(json, "Test").unwrap();
    assert_eq!(site.roads.len(), 1, "the motorway is ignored");
    assert_eq!(site.buildings.len(), 2, "the shed is ignored");
    assert_eq!(site.buildings[1].flats, 12);
    let plan = design(&Prepared::new(site), &Config::default()).unwrap();
    // 12 tagged flats, plus 378 m² x 3 levels x 0.75 / 120 m² per home = 7
    assert_eq!(plan.stats.homes, 12 + 7);
}

#[test]
fn busy_overpass_mirrors_are_reported_clearly() {
    let err = Site::from_overpass("<html>rate limited</html>", "x").unwrap_err();
    assert!(err.to_string().contains("did not return JSON"));
}

#[test]
fn geojson_export_is_valid() {
    let plan = hamlet(&Config::default());
    let v: serde_json::Value = serde_json::from_str(&plan.to_geojson()).unwrap();
    let f = v["features"].as_array().unwrap();
    let count = |layer: &str| {
        f.iter()
            .filter(|x| x["properties"]["layer"] == layer)
            .count()
    };
    assert_eq!(count("central_office"), 1);
    assert_eq!(count("box"), plan.boxes.node.len());
    assert_eq!(count("home"), plan.homes.lon.len());
    assert_eq!(count("route"), plan.tree.lon.len() - 1);
}

/// Two rows of houses on parallel streets, joined by a cross street at each
/// end. `duct` marks the northern street as an existing duct.
fn two_streets(duct: bool) -> String {
    let mut f = vec![
        format!(
            r#"{{"type":"Feature","properties":{{"class":"street"}},"geometry":{{"type":"LineString","coordinates":[[-3.7000,37.1800],[-3.6950,37.1800]]}}}}"#
        ),
        format!(
            r#"{{"type":"Feature","properties":{{"class":"street","existing":{duct}}},"geometry":{{"type":"LineString","coordinates":[[-3.7000,37.1810],[-3.6950,37.1810]]}}}}"#
        ),
        r#"{"type":"Feature","properties":null,"geometry":{"type":"MultiLineString","coordinates":[[[-3.7000,37.1800],[-3.7000,37.1810]],[[-3.6950,37.1800],[-3.6950,37.1810]]]}}"#.to_string(),
    ];
    for i in 0..20 {
        let lon = -3.6998 + i as f64 * 0.00025;
        // a point with a known number of homes, as an operator's address layer has it
        f.push(format!(
            r#"{{"type":"Feature","properties":{{"homes":{}}},"geometry":{{"type":"Point","coordinates":[{lon},37.17995]}}}}"#,
            1 + i % 3
        ));
        // a footprint with nothing known about it
        f.push(format!(
            r#"{{"type":"Feature","properties":{{}},"geometry":{{"type":"Polygon","coordinates":[[[{lon},37.18105],[{},37.18105],[{},37.18112],[{lon},37.18112],[{lon},37.18105]]]}}}}"#,
            lon + 0.0001,
            lon + 0.0001
        ));
    }
    // homes: 0 means "do not connect this one"
    f.push(r#"{"type":"Feature","properties":{"homes":0},"geometry":{"type":"Point","coordinates":[-3.6975,37.18005]}}"#.to_string());
    format!(
        r#"{{"type":"FeatureCollection","name":"Two streets","features":[{}]}}"#,
        f.join(",")
    )
}

#[test]
fn geojson_sites_take_homes_as_given() {
    let site = Site::from_any(&two_streets(false), "ignored").unwrap();
    assert_eq!(site.name, "Two streets");
    assert_eq!(site.roads.len(), 4);
    assert_eq!(site.buildings.len(), 40);
    let given: u32 = (0..20).map(|i| 1 + i % 3).sum();
    let plan = design(&Prepared::new(site), &Config::default()).unwrap();
    // the 20 footprints are small and untagged: one home each
    assert_eq!(plan.stats.homes + plan.stats.homes_excluded, given + 20);
}

#[test]
fn an_existing_duct_is_cheaper_than_a_new_trench() {
    let cfg = Config::default();
    let run = |duct| {
        design(
            &Prepared::new(Site::from_geojson(&two_streets(duct), "x").unwrap()),
            &cfg,
        )
        .unwrap()
    };
    let (fresh, reuse) = (run(false), run(true));
    let civil = |p: &Plan, item: &str| {
        p.bom
            .iter()
            .filter(|l| l.group == "civil" && l.item.to_lowercase().contains(item))
            .map(|l| l.qty)
            .sum::<f64>()
    };
    assert_eq!(civil(&fresh, "existing duct"), 0.0);
    assert!(civil(&reuse, "existing duct") > 300.0, "the duct is used");
    assert!(reuse.stats.cost_total < fresh.stats.cost_total);
    assert_eq!(reuse.stats.homes, fresh.stats.homes);
}

#[test]
fn cables_cover_every_fibre_carrying_segment_exactly_once() {
    let plan = hamlet(&Config::default());
    let t = &plan.tree;
    for (tier, count) in [("feeder", &t.feeder), ("distribution", &t.distribution)] {
        let mut seen = vec![0u32; t.lon.len()];
        for c in plan.cables().iter().filter(|c| c.tier == tier) {
            assert!(c.size * c.cables >= c.fibres);
            for pair in c.nodes.windows(2) {
                assert_eq!(
                    t.parent[pair[1] as usize], pair[0] as i32,
                    "a cable follows the tree"
                );
                assert!(
                    count[pair[1] as usize] <= c.fibres,
                    "fibres only leave on the way out"
                );
                seen[pair[1] as usize] += 1;
            }
            let run = t.depth[*c.nodes.last().unwrap() as usize] - t.depth[c.nodes[0] as usize];
            assert!((run - c.length_m).abs() < 0.01);
        }
        for v in 1..t.lon.len() {
            assert_eq!(
                seen[v],
                (count[v] > 0) as u32,
                "segment {v} of the {tier} tier"
            );
        }
    }
}

#[test]
fn the_geojson_export_carries_the_rules_it_was_designed_with() {
    let site = Site::from_any(include_str!("../../../examples/hallstatt.site.json"), "").unwrap();
    let cfg = Config {
        split_l1: 4,
        split_l2: 16,
        ..Config::default()
    };
    let plan = design(&Prepared::new(site), &cfg).unwrap();
    let v: serde_json::Value = serde_json::from_str(&plan.to_geojson()).unwrap();
    let m = &v["fiberweave"];
    assert_eq!(m["format"], "fiberweave-design");
    assert_eq!(m["version"], 2);
    assert_eq!(m["pon"], "gpon-b+");
    assert_eq!(
        (m["split_l1"].as_u64(), m["split_l2"].as_u64()),
        (Some(4), Some(16))
    );
    assert_eq!(m["stats"]["homes"].as_u64(), Some(plan.stats.homes as u64));
    assert_eq!(m["co"]["lon"].as_f64(), Some(plan.co.lon));
    assert!(m["bom"].as_array().is_some_and(|b| !b.is_empty()));
    // still a plain FeatureCollection for any GIS
    assert_eq!(v["type"], "FeatureCollection");
    assert!(v["features"].as_array().is_some_and(|f| !f.is_empty()));
}

/// Distance in metres from a point to a street centre line of the site.
fn to_centre_line(site: &Site, lon: f64, lat: f64) -> f64 {
    let k = 111_320.0 * lat.to_radians().cos();
    let p = [lon * k, lat * 111_320.0];
    let mut best = f64::INFINITY;
    for r in site.roads.iter().filter(|r| r.class <= 2) {
        for w in r.pts.windows(2) {
            let (a, b) = (
                [w[0][0] * k, w[0][1] * 111_320.0],
                [w[1][0] * k, w[1][1] * 111_320.0],
            );
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = (dx * dx + dy * dy).max(1e-12);
            let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
            best =
                best.min(((p[0] - a[0] - t * dx).powi(2) + (p[1] - a[1] - t * dy).powi(2)).sqrt());
        }
    }
    best
}

#[test]
fn cable_never_runs_down_the_middle_of_the_road() {
    for deploy in [Deploy::Duct, Deploy::Facade] {
        let site = Site::from_geojson(&two_streets(false), "x").unwrap();
        let cfg = Config {
            deploy,
            max_route_cost_per_home: 0.0,
            ..Config::default()
        };
        let plan = design(&Prepared::with_deploy(site.clone(), deploy), &cfg).unwrap();
        let t = &plan.tree;
        let mut along = 0.0;
        for v in 1..t.lon.len() {
            // only a crossing goes over the centre line, and only across it
            if t.class[v] == 6 || t.class[v] == 8 {
                continue;
            }
            let pa = t.parent[v] as usize;
            let mid = ((t.lon[v] + t.lon[pa]) / 2.0, (t.lat[v] + t.lat[pa]) / 2.0);
            let d = to_centre_line(&site, mid.0, mid.1);
            assert!(
                d > 0.9,
                "{deploy:?}: segment {v} (class {}) is {d:.2} m from the centre line",
                t.class[v]
            );
            along += (t.depth[v] - t.depth[pa]) as f64;
        }
        assert!(along > 300.0);
        assert_eq!(plan.deploy, deploy.id());
        assert_eq!(plan.stats.homes, plan.stats.homes_ok);
    }
}

#[test]
fn a_facade_design_follows_the_walls() {
    let site = Site::from_geojson(&two_streets(false), "x").unwrap();
    let cfg = Config {
        deploy: Deploy::Facade,
        ..Config::default()
    };
    let facade = design(&Prepared::with_deploy(site.clone(), Deploy::Facade), &cfg).unwrap();
    let underground = Config {
        deploy: Deploy::Duct,
        ..Config::default()
    };
    let duct = design(&Prepared::with_deploy(site, Deploy::Duct), &underground).unwrap();
    let on = |p: &Plan, classes: &[u8]| -> f32 {
        let t = &p.tree;
        (1..t.lon.len())
            .filter(|&v| classes.contains(&t.class[v]))
            .map(|v| t.depth[v] - t.depth[t.parent[v] as usize])
            .sum()
    };
    assert!(
        on(&facade, &[7, 8]) > 100.0,
        "the row of footprints is cabled along its walls"
    );
    assert_eq!(
        on(&duct, &[7, 8]),
        0.0,
        "an underground design never uses a wall"
    );
    assert!(facade.stats.cost_passed < duct.stats.cost_passed);
    // every cable says how it is held, for the inventory
    let v: serde_json::Value = serde_json::from_str(&facade.to_geojson()).unwrap();
    assert_eq!(v["fiberweave"]["deploy"], "facade");
    let cables: Vec<&serde_json::Value> = v["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["properties"]["layer"] == "cable")
        .collect();
    assert!(!cables.is_empty());
    for c in &cables {
        let p = &c["properties"];
        assert!(["duct", "facade", "aerial"].contains(&p["placement"].as_str().unwrap()));
        let m = &p["placement_m"];
        let sum = m["duct"].as_f64().unwrap()
            + m["facade"].as_f64().unwrap()
            + m["aerial"].as_f64().unwrap();
        assert!((sum - p["length_m"].as_f64().unwrap()).abs() < 0.5);
    }
    assert!(cables
        .iter()
        .any(|c| c["properties"]["placement"] != "duct"));
}

#[test]
fn a_town_prepared_one_way_is_not_designed_the_other() {
    let site = Site::from_json(HAMLET).unwrap();
    let cfg = Config {
        deploy: Deploy::Duct,
        ..Config::default()
    };
    assert!(design(&Prepared::new(site), &cfg).is_err());
    assert_eq!(
        Config::default().deploy,
        Deploy::Facade,
        "facades are the default"
    );
}

#[test]
fn older_cost_lists_keep_the_new_defaults() {
    let cfg: Config =
        serde_json::from_str(r#"{"deploy":"fachada","cost":{"route_per_m":[50,40,30,25,18,4]}}"#)
            .unwrap();
    assert_eq!(cfg.deploy, Deploy::Facade);
    assert_eq!(cfg.cost.route_per_m[0], 50.0);
    assert_eq!(
        cfg.cost.route_per_m[6..],
        Config::default().cost.route_per_m[6..]
    );
}

#[test]
fn footprints_survive_the_site_file() {
    let site = Site::from_geojson(&two_streets(false), "x").unwrap();
    let again = Site::from_json(&site.to_json()).unwrap();
    let with: Vec<_> = site
        .buildings
        .iter()
        .filter(|b| !b.outline.is_empty())
        .collect();
    assert_eq!(with.len(), 20);
    for (a, b) in site.buildings.iter().zip(&again.buildings) {
        assert_eq!(a.outline, b.outline);
    }
    // a version 1 file, without outlines, still loads
    assert!(Site::from_json(HAMLET)
        .unwrap()
        .buildings
        .iter()
        .all(|b| b.outline.is_empty()));
}

#[test]
fn a_broad_study_follows_the_centre_lines() {
    let site = Site::from_geojson(&two_streets(false), "x").unwrap();
    let cfg = Config {
        deploy: Deploy::Street,
        max_route_cost_per_home: 0.0,
        ..Config::default()
    };
    let plan = design(&Prepared::with_deploy(site.clone(), Deploy::Street), &cfg).unwrap();
    let t = &plan.tree;
    for v in 1..t.lon.len() {
        assert!(
            t.class[v] <= 5,
            "no crossings, walls or spans in a broad study"
        );
        let pa = t.parent[v] as usize;
        if t.class[v] <= 2 {
            let mid = ((t.lon[v] + t.lon[pa]) / 2.0, (t.lat[v] + t.lat[pa]) / 2.0);
            assert!(to_centre_line(&site, mid.0, mid.1) < 0.5);
        }
    }
    assert_eq!(plan.deploy, "street");
    assert_eq!(plan.stats.homes, plan.stats.homes_ok);
    let duct = design(
        &Prepared::with_deploy(site, Deploy::Duct),
        &Config {
            deploy: Deploy::Duct,
            max_route_cost_per_home: 0.0,
            ..Config::default()
        },
    )
    .unwrap();
    assert!(
        plan.stats.route_m < duct.stats.route_m,
        "one line per street, not two pavements"
    );
}
