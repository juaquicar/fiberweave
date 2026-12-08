//! The terminal report.

use fiberweave_core::Plan;
use std::time::Duration;

pub struct Paint(pub bool);
impl Paint {
    fn wrap(&self, code: &str, s: &str) -> String {
        if self.0 {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    pub fn dim(&self, s: &str) -> String {
        self.wrap("2", s)
    }
    pub fn bold(&self, s: &str) -> String {
        self.wrap("1", s)
    }
    pub fn gold(&self, s: &str) -> String {
        self.wrap("38;5;220", s)
    }
    pub fn green(&self, s: &str) -> String {
        self.wrap("38;5;78", s)
    }
    pub fn red(&self, s: &str) -> String {
        self.wrap("38;5;203", s)
    }
    pub fn cyan(&self, s: &str) -> String {
        self.wrap("38;5;80", s)
    }
}

/// 12345.6 -> "12,346"
pub fn thousands(v: f64) -> String {
    let s = format!("{:.0}", v.abs());
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if v < 0.0 {
        format!("-{out}")
    } else {
        out
    }
}

fn money(v: f64, currency: &str) -> String {
    let sym = match currency {
        "EUR" => "€",
        "USD" => "$",
        "GBP" => "£",
        other => {
            return if v >= 1e6 {
                format!("{:.2} M {other}", v / 1e6)
            } else {
                format!("{} {other}", thousands(v))
            }
        }
    };
    if v >= 1e6 {
        format!("{sym}{:.2} M", v / 1e6)
    } else {
        format!("{sym}{}", thousands(v))
    }
}

fn km(m: f64) -> String {
    if m >= 1000.0 {
        format!("{:.1} km", m / 1000.0)
    } else {
        format!("{m:.0} m")
    }
}

pub fn report(plan: &Plan, color: bool, elapsed: Duration) {
    let p = Paint(color);
    let s = &plan.stats;
    let o = &plan.optics;
    let label = |t: &str| p.dim(&format!("{t:<16}"));
    println!();
    println!("  {} {}", p.gold("fiberweave"), p.bold(&plan.name));
    let mut head = format!(
        "{} buildings · {} homes passed",
        thousands(s.buildings as f64),
        thousands(s.homes as f64)
    );
    if s.homes_excluded > 0 {
        head += &format!(
            " · {} left out (too costly to reach)",
            thousands(s.homes_excluded as f64)
        );
    }
    println!("  {}", p.dim(&head));
    println!();
    println!(
        "  {}{:.5}, {:.5}{}",
        label("CENTRAL OFFICE"),
        plan.co.lat,
        plan.co.lon,
        p.dim(if plan.co.auto {
            "  (best spot found)"
        } else {
            "  (as requested)"
        })
    );
    println!(
        "  {}{}{}",
        label("ROUTE"),
        km(s.route_m),
        p.dim(&format!("  {} m per home", s.route_m_per_home))
    );
    println!(
        "  {}{}{}",
        label("CABINETS"),
        s.cabinets,
        p.dim(&format!(
            "  {} PON ports · split 1:{} × 1:{}",
            s.pon_ports, o.split_l1, o.split_l2
        ))
    );
    println!(
        "  {}{}{}",
        label("BOXES"),
        thousands(s.boxes as f64),
        p.dim(&format!("  {:.0} % of ports used", s.box_fill * 100.0))
    );
    println!(
        "  {}{} feeder · {} distribution{}",
        label("CABLE"),
        km(s.feeder_cable_m),
        km(s.distribution_cable_m),
        p.dim(&format!("  {} km of fibre in total", thousands(s.fibre_km)))
    );
    println!();
    println!(
        "  {}{} · {}–{} dB window · {} dB margin",
        label("OPTICAL BUDGET"),
        p.bold(o.pon.label),
        o.pon.budget_min,
        o.pon.budget_max,
        o.margin_db
    );

    // histogram of upstream path loss, one row per dB
    let h = &plan.homes;
    let (lo, hi) = (s.loss_min_db.floor() as i32, s.loss_max_db.floor() as i32);
    let mut bins = vec![0u32; (hi - lo + 1).max(1) as usize];
    for (l, u) in h.loss_up.iter().zip(&h.units) {
        bins[(l.floor() as i32 - lo).clamp(0, hi - lo) as usize] += u;
    }
    let step = (bins.len() as f64 / 12.0).ceil().max(1.0) as usize;
    let rows: Vec<(i32, u32)> = bins
        .chunks(step)
        .enumerate()
        .map(|(i, c)| (lo + (i * step) as i32, c.iter().sum()))
        .collect();
    let peak = rows.iter().map(|r| r.1).max().unwrap_or(1).max(1);
    let limit = o.pon.budget_max - o.margin_db;
    for (db, count) in rows {
        let width = ((count as f64 / peak as f64) * 34.0).ceil() as usize;
        let bar = "█".repeat(if count > 0 { width.max(1) } else { 0 });
        let over = db as f64 + step as f64 > limit && db as f64 >= limit.floor();
        let bar = if over { p.red(&bar) } else { p.cyan(&bar) };
        println!(
            "    {} {} {}",
            p.dim(&format!("{db:>3} dB")),
            bar,
            p.dim(&thousands(count as f64))
        );
    }
    let mut verdict = if s.homes_ok > 0 {
        p.green(&format!(
            "✓ {} homes in budget",
            thousands(s.homes_ok as f64)
        ))
    } else {
        String::new()
    };
    if s.homes_weak > 0 {
        verdict += &format!(
            "   {}",
            p.red(&format!("✗ {} too weak", thousands(s.homes_weak as f64)))
        );
    }
    if s.homes_hot > 0 {
        verdict += &format!(
            "   {}",
            p.red(&format!("✗ {} too strong", thousands(s.homes_hot as f64)))
        );
    }
    println!("    {verdict}");
    if let Some(w) = (0..h.loss_up.len()).max_by(|&a, &b| h.loss_up[a].total_cmp(&h.loss_up[b])) {
        println!(
            "    {}",
            p.dim(&format!(
                "worst home: {:.1} dB over {} of fibre, {:.1} dBm at the ONT",
                h.loss_up[w],
                km(h.len_m[w] as f64),
                h.rx_dbm[w]
            ))
        );
    }
    println!();
    println!(
        "  {}{} to pass {} homes{}",
        label("COST"),
        p.bold(&money(s.cost_passed, &s.currency)),
        thousands(s.homes as f64),
        p.dim(&format!(
            "  {} per home passed",
            money(s.cost_per_home_passed, &s.currency)
        ))
    );
    println!(
        "  {}{} with {:.0} % take-up{}",
        label(""),
        p.bold(&money(s.cost_total, &s.currency)),
        s.take_rate * 100.0,
        p.dim(&format!(
            "  {} per home connected",
            money(s.cost_per_home_connected, &s.currency)
        ))
    );
    println!();
    println!(
        "  {}",
        p.dim(&format!(
            "designed in {:.0} ms",
            elapsed.as_secs_f64() * 1000.0
        ))
    );
    println!();
}
