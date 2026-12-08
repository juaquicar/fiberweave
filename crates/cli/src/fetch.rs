//! Getting a town out of OpenStreetMap: Nominatim to find it, Overpass to
//! download its streets and buildings. Responses are cached on disk.

use fiberweave_core::Site;
use std::path::PathBuf;
use std::time::Duration;

const UA: &str = concat!(
    "fiberweave/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/juaquicar/fiberweave)"
);
const OVERPASS: [&str; 3] = [
    "https://overpass-api.de/api/interpreter",
    "https://overpass.private.coffee/api/interpreter",
    "https://overpass.kumi.systems/api/interpreter",
];
/// Beyond this the design is a city, not a town; ask for a bbox instead.
const MAX_AREA_KM2: f64 = 900.0;

fn cache_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    base.join("fiberweave")
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout(Duration::from_secs(240))
        .user_agent(UA)
        .build()
}

fn overpass(prefix: &str, body: &str, quiet: bool) -> Result<String, String> {
    let query = format!("[out:json][timeout:180];{prefix}({body});out geom qt;");
    let cache = cache_dir().join(format!("{:016x}.json", fnv(&query)));
    if let Ok(hit) = std::fs::read_to_string(&cache) {
        return Ok(hit);
    }
    let agent = agent();
    let mut last = String::from("no Overpass server answered");
    for round in 0..4u64 {
        for url in OVERPASS {
            if !quiet {
                eprintln!(
                    "  downloading streets and buildings from {} ...",
                    url.split('/').nth(2).unwrap_or(url)
                );
            }
            match agent.post(url).send_form(&[("data", &query)]) {
                Ok(r) => match r.into_string() {
                    // busy mirrors answer 200 with an HTML error page
                    Ok(text)
                        if text.trim_start().starts_with('{') && text.contains("\"elements\"") =>
                    {
                        if std::fs::create_dir_all(cache_dir()).is_ok() {
                            let _ = std::fs::write(&cache, &text);
                        }
                        return Ok(text);
                    }
                    Ok(_) => last = format!("{url} is busy"),
                    Err(e) => last = format!("{url}: {e}"),
                },
                Err(e) => last = format!("{url}: {e}"),
            }
        }
        // the public servers ration their slots: wait a little longer each time
        if round < 3 {
            std::thread::sleep(Duration::from_secs(6 << round));
        }
    }
    Err(format!(
        "could not download the map data ({last}). Try again in a minute."
    ))
}

fn filters(area: &str) -> String {
    format!("way[highway]{area};way[building]{area};relation[building]{area};")
}

pub fn site_for_bbox(b: [f64; 4], name: &str, verbose: bool) -> Result<Site, String> {
    let [w, s, e, n] = b;
    if !(w < e && s < n) {
        return Err("--bbox must be west,south,east,north".into());
    }
    let km2 = (e - w) * 111.3 * ((s + n) / 2.0).to_radians().cos() * (n - s) * 111.3;
    if km2 > MAX_AREA_KM2 {
        return Err(format!(
            "that rectangle covers {km2:.0} km²; keep it under {MAX_AREA_KM2:.0} km²"
        ));
    }
    let json = overpass("", &filters(&format!("({s},{w},{n},{e})")), !verbose)?;
    Site::from_overpass(&json, name).map_err(|e| e.to_string())
}

pub fn site_for_place(place: &str, verbose: bool) -> Result<Site, String> {
    let url = "https://nominatim.openstreetmap.org/search";
    let text = agent()
        .get(url)
        .query("q", place)
        .query("format", "jsonv2")
        .query("accept-language", "en")
        .query("limit", "5")
        .call()
        .map_err(|e| format!("could not look up '{place}': {e}"))?
        .into_string()
        .map_err(|e| format!("could not look up '{place}': {e}"))?;
    let found: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("could not look up '{place}': {e}"))?;
    let list = found
        .as_array()
        .filter(|l| !l.is_empty())
        .ok_or_else(|| format!("OpenStreetMap does not know a place called '{place}'"))?;
    // prefer an administrative boundary: it gives the town its real outline
    let hit = list
        .iter()
        .find(|r| r["osm_type"] == "relation" && r["category"] == "boundary")
        .unwrap_or(&list[0]);
    let name = hit["display_name"].as_str().unwrap_or(place);
    let short: Vec<&str> = name.split(", ").collect();
    let name = if short.len() > 2 {
        format!("{}, {}", short[0], short[short.len() - 1])
    } else {
        name.to_string()
    };
    if verbose {
        eprintln!("  found {name}");
    }
    let bb: Vec<f64> = hit["boundingbox"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()?.parse().ok()).collect())
        .unwrap_or_default();
    if bb.len() != 4 {
        return Err(format!("OpenStreetMap has no extent for '{place}'"));
    }
    let (s, n, w, e) = (bb[0], bb[1], bb[2], bb[3]);
    let km2 = (e - w) * 111.3 * ((s + n) / 2.0).to_radians().cos() * (n - s) * 111.3;
    if km2 > MAX_AREA_KM2 {
        return Err(format!("{name} spans {km2:.0} km², which is more than a town. Pick a district, or use --bbox W,S,E,N"));
    }
    let json = if hit["osm_type"] == "relation" {
        let id = 3_600_000_000u64 + hit["osm_id"].as_u64().unwrap_or(0);
        overpass(&format!("area({id})->.a;"), &filters("(area.a)"), !verbose)?
    } else {
        // a place node: pad small extents so a hamlet is not cut in half
        let pad = (0.012 - (n - s) / 2.0).max(0.0);
        overpass(
            "",
            &filters(&format!(
                "({},{},{},{})",
                s - pad,
                w - pad,
                n + pad,
                e + pad
            )),
            !verbose,
        )?
    };
    Site::from_overpass(&json, &name).map_err(|e| e.to_string())
}
