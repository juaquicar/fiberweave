//! Design a town from a site file and print what the network looks like.
//!
//!     cargo run -p fiberweave-core --example basic

use fiberweave_core::{design, Config, Prepared, Site};

fn main() {
    let site = Site::from_json(include_str!("../../../examples/hallstatt.site.json")).unwrap();
    // The street graph is built once; designs on top of it take milliseconds.
    let town = Prepared::new(site);

    let plan = design(&town, &Config::default()).unwrap();
    let s = &plan.stats;
    println!(
        "{}: {} homes over {:.1} km of route",
        plan.name,
        s.homes,
        s.route_m / 1000.0
    );
    println!(
        "{} cabinets, {} boxes, {} PON ports",
        s.cabinets, s.boxes, s.pon_ports
    );
    println!(
        "worst home loses {:.1} dB, {:.1} dB inside the budget",
        s.loss_max_db, s.worst_margin_db
    );

    // Same town, but splitting the light 1:256. Now it does not reach.
    let greedy = Config {
        split_l1: 16,
        split_l2: 16,
        ..Config::default()
    };
    let plan = design(&town, &greedy).unwrap();
    println!(
        "with 1:256 split: {} of {} homes get too little light",
        plan.stats.homes_weak, plan.stats.homes
    );
}
