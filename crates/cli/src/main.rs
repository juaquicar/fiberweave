//! fiberweave: type a town, get a fibre network.

mod fetch;
mod term;

use fiberweave_core::{design, Config, Deploy, Prepared, Site};
use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "\
fiberweave - type a town, get a fibre network

USAGE
  fiberweave plan <place>            design the FTTH network of a town from OpenStreetMap
  fiberweave plan --site <file>      design from a saved site or Overpass file (works offline)
  fiberweave fetch <place> -o <file> download a town and save it as a site file
  fiberweave config                  print the default configuration as TOML

OPTIONS
  --bbox W,S,E,N       design this rectangle instead of a whole administrative area
  --co LAT,LON         put the central office here (default: the best spot is found)
  --deploy MODE        facade (default): along the front walls of the buildings;
                       duct: underground, under the pavements and through existing ducts;
                       street: simply along the street centre lines, for broad studies
  --pon CLASS          gpon-b+ (default), gpon-c+, xgs-n1, xgs-n2, xgs-e1
  --split AxB          splitter cascade, cabinet x box (default 8x8)
  --take-rate F        share of homes that subscribe, 0..1 (default 0.4)
  --max-cost N         skip branches costing more than N per home in civil works (0 = connect everyone)
  --config FILE        TOML file overriding any default (see `fiberweave config`)
  --out DIR            where to write the plan (default plans/<place>)
  --json               print the summary as JSON instead of the terminal report
  --strict             exit with status 2 if any home falls outside the optical budget
  --no-color           plain output

EXAMPLES
  fiberweave plan \"Lanjarón, Spain\"
  fiberweave plan \"Hallstatt\" --pon xgs-n1 --split 4x16
  fiberweave plan \"Santa Fe, Granada, Spain\" --deploy duct
  fiberweave plan --site examples/lanjaron.site.json --co 36.9186,-3.4812
";

struct Args {
    cmd: String,
    place: Option<String>,
    site: Option<PathBuf>,
    bbox: Option<[f64; 4]>,
    out: Option<PathBuf>,
    config: Option<PathBuf>,
    co: Option<[f64; 2]>,
    deploy: Option<Deploy>,
    pon: Option<String>,
    split: Option<(u32, u32)>,
    take_rate: Option<f64>,
    max_cost: Option<f64>,
    json: bool,
    strict: bool,
    color: bool,
}

fn floats<const N: usize>(s: &str, what: &str) -> Result<[f64; N], String> {
    let v: Vec<f64> = s
        .split(',')
        .map(|x| x.trim().parse::<f64>())
        .collect::<Result<_, _>>()
        .map_err(|_| format!("{what}: expected {N} numbers separated by commas"))?;
    v.try_into()
        .map_err(|_| format!("{what}: expected {N} numbers separated by commas"))
}

fn parse_args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let cmd = it.next().unwrap_or_default();
    let mut a = Args {
        cmd,
        place: None,
        site: None,
        bbox: None,
        out: None,
        config: None,
        co: None,
        deploy: None,
        pon: None,
        split: None,
        take_rate: None,
        max_cost: None,
        json: false,
        strict: false,
        color: std::env::var_os("NO_COLOR").is_none()
            && std::io::IsTerminal::is_terminal(&std::io::stdout()),
    };
    while let Some(arg) = it.next() {
        let mut val = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--site" | "--osm" => a.site = Some(val("--site")?.into()),
            "--bbox" => a.bbox = Some(floats(&val("--bbox")?, "--bbox")?),
            "--out" | "-o" => a.out = Some(val("--out")?.into()),
            "--config" => a.config = Some(val("--config")?.into()),
            "--co" => {
                let [lat, lon] = floats(&val("--co")?, "--co")?;
                a.co = Some([lon, lat]);
            }
            "--pon" => a.pon = Some(val("--pon")?),
            "--deploy" => {
                a.deploy = Some(match val("--deploy")?.to_ascii_lowercase().as_str() {
                    "duct" | "underground" => Deploy::Duct,
                    "facade" | "façade" => Deploy::Facade,
                    "street" | "centreline" | "centerline" => Deploy::Street,
                    _ => return Err("--deploy: expected duct, facade or street".into()),
                })
            }
            "--split" => {
                let v = val("--split")?;
                let (l1, l2) = v
                    .split_once(['x', 'X', '*'])
                    .ok_or("--split: expected something like 8x8")?;
                a.split = Some((
                    l1.trim()
                        .parse()
                        .map_err(|_| "--split: expected something like 8x8")?,
                    l2.trim()
                        .parse()
                        .map_err(|_| "--split: expected something like 8x8")?,
                ));
            }
            "--take-rate" => {
                a.take_rate = Some(
                    val("--take-rate")?
                        .parse()
                        .map_err(|_| "--take-rate: expected a number between 0 and 1")?,
                )
            }
            "--max-cost" => {
                a.max_cost = Some(
                    val("--max-cost")?
                        .parse()
                        .map_err(|_| "--max-cost: expected a number")?,
                )
            }
            "--json" => a.json = true,
            "--strict" => a.strict = true,
            "--no-color" => a.color = false,
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            s => {
                a.place = Some(match a.place.take() {
                    Some(p) => format!("{p} {s}"),
                    None => s.to_string(),
                })
            }
        }
    }
    Ok(a)
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.split(',').next().unwrap_or(s).chars() {
        let c = match c.to_ascii_lowercase() {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() {
        "plan".into()
    } else {
        out
    }
}

fn load_site(a: &Args) -> Result<Site, String> {
    if let Some(path) = &a.site {
        let json = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("site")
            .trim_end_matches(".site")
            .trim_end_matches(".osm");
        return Site::from_any(&json, name).map_err(|e| e.to_string());
    }
    if let Some(b) = a.bbox {
        let name = a
            .place
            .clone()
            .unwrap_or_else(|| format!("{:.4},{:.4}", (b[1] + b[3]) / 2.0, (b[0] + b[2]) / 2.0));
        return fetch::site_for_bbox(b, &name, !a.json);
    }
    match &a.place {
        Some(place) => fetch::site_for_place(place, !a.json),
        None => Err("which town? Try: fiberweave plan \"Lanjarón, Spain\"".into()),
    }
}

fn run() -> Result<ExitCode, String> {
    let a = parse_args()?;
    match a.cmd.as_str() {
        "plan" | "fetch" => {}
        "config" => {
            print!(
                "{}",
                toml::to_string_pretty(&Config::default()).map_err(|e| e.to_string())?
            );
            return Ok(ExitCode::SUCCESS);
        }
        "--version" | "-V" | "version" => {
            println!("fiberweave {}", env!("CARGO_PKG_VERSION"));
            return Ok(ExitCode::SUCCESS);
        }
        "" | "help" | "--help" | "-h" => {
            print!("{HELP}");
            return Ok(ExitCode::SUCCESS);
        }
        other => return Err(format!("unknown command '{other}'. Run fiberweave --help")),
    }
    let site = load_site(&a)?;
    if a.cmd == "fetch" {
        let out = a
            .out
            .clone()
            .unwrap_or_else(|| PathBuf::from(format!("{}.site.json", slug(&site.name))));
        std::fs::write(&out, site.to_json()).map_err(|e| format!("{}: {e}", out.display()))?;
        println!(
            "{}: {} streets, {} buildings",
            out.display(),
            site.roads.len(),
            site.buildings.len()
        );
        return Ok(ExitCode::SUCCESS);
    }

    let mut cfg = match &a.config {
        Some(path) => toml::from_str::<Config>(
            &std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?,
        )
        .map_err(|e| format!("{}: {e}", path.display()))?,
        None => Config::default(),
    };
    if a.co.is_some() {
        cfg.co = a.co;
    }
    if let Some(d) = a.deploy {
        cfg.deploy = d;
    }
    if let Some(p) = &a.pon {
        cfg.pon = p.clone();
    }
    if let Some((l1, l2)) = a.split {
        cfg.split_l1 = l1;
        cfg.split_l2 = l2;
    }
    if let Some(t) = a.take_rate {
        cfg.take_rate = t.clamp(0.01, 1.0);
    }
    if let Some(m) = a.max_cost {
        cfg.max_route_cost_per_home = m;
    }

    let started = std::time::Instant::now();
    let site_json = site.to_json();
    let prepared = Prepared::with_deploy(site, cfg.deploy);
    let plan = design(&prepared, &cfg).map_err(|e| e.to_string())?;
    let elapsed = started.elapsed();

    let dir = a
        .out
        .clone()
        .unwrap_or_else(|| PathBuf::from("plans").join(slug(&plan.name)));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let plan_json = serde_json::to_string(&plan).map_err(|e| e.to_string())?;
    let files = [
        (
            "report.html",
            include_str!("../assets/app.html").replacen(
                "/*__PLAN__*/null",
                &plan_json.replace("</", "<\\/"),
                1,
            ),
        ),
        ("plan.json", plan_json.clone()),
        ("network.geojson", plan.to_geojson()),
        ("site.json", site_json),
    ];
    for (name, body) in &files {
        std::fs::write(dir.join(name), body)
            .map_err(|e| format!("{}: {e}", dir.join(name).display()))?;
    }

    if a.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&plan.stats).map_err(|e| e.to_string())?
        );
    } else {
        term::report(&plan, a.color, elapsed);
        let p = term::Paint(a.color);
        println!(
            "  {}  {}",
            p.dim("report"),
            dir.join("report.html").display()
        );
        println!(
            "  {}  {}",
            p.dim("GIS   "),
            dir.join("network.geojson").display()
        );
        println!("  {}  {}", p.dim("data  "), dir.join("plan.json").display());
        println!();
    }
    let out_of_budget = plan.stats.homes_weak + plan.stats.homes_hot;
    Ok(if a.strict && out_of_budget > 0 {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("fiberweave: {e}");
            ExitCode::FAILURE
        }
    }
}
