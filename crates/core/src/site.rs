//! A *site* is the raw material of a design: streets and buildings.
//! It can be built from an Overpass API response or loaded from the compact
//! site file format, which is what the bundled examples use.

use crate::geo::{ring_area_centroid, Proj};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Street classes, ordered from most to least expensive to build along.
pub const CLASS_MAJOR: u8 = 0;
pub const CLASS_STREET: u8 = 1;
pub const CLASS_SERVICE: u8 = 2;
pub const CLASS_PATH: u8 = 3;
pub const CLASS_TRACK: u8 = 4;
pub const N_CLASSES: usize = 5;
pub const CLASS_NAMES: [&str; N_CLASSES] =
    ["major road", "street", "service road", "footpath", "track"];

pub const KIND_RESIDENTIAL: u8 = 0;
pub const KIND_HOUSE: u8 = 1;
pub const KIND_BUSINESS: u8 = 2;

#[derive(Clone, Debug)]
pub struct Road {
    pub class: u8,
    /// lon, lat
    pub pts: Vec<[f64; 2]>,
}

#[derive(Clone, Debug)]
pub struct Building {
    pub lon: f64,
    pub lat: f64,
    /// Footprint in m².
    pub area: f32,
    /// 0 = not tagged.
    pub levels: u8,
    /// 0 = not tagged.
    pub flats: u16,
    pub kind: u8,
}

#[derive(Clone, Debug, Default)]
pub struct Site {
    pub name: String,
    pub roads: Vec<Road>,
    pub buildings: Vec<Building>,
}

#[derive(Debug)]
pub struct SiteError(pub String);
impl std::fmt::Display for SiteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for SiteError {}

fn road_class(highway: &str) -> Option<u8> {
    Some(match highway {
        "primary" | "secondary" | "tertiary" | "primary_link" | "secondary_link"
        | "tertiary_link" => CLASS_MAJOR,
        "residential" | "unclassified" | "living_street" | "pedestrian" | "road" | "busway" => {
            CLASS_STREET
        }
        "service" => CLASS_SERVICE,
        "footway" | "path" | "steps" | "cycleway" | "corridor" => CLASS_PATH,
        "track" => CLASS_TRACK,
        // motorways, trunks, construction, raceways...: nobody lays access fibre there
        _ => return None,
    })
}

fn building_kind(tag: &str, tags: &HashMap<String, String>) -> Option<u8> {
    Some(match tag {
        "shed" | "garage" | "garages" | "barn" | "farm_auxiliary" | "ruins" | "greenhouse"
        | "roof" | "hut" | "carport" | "construction" | "service" | "transformer_tower"
        | "kiosk" | "cowshed" | "sty" | "stable" | "toilets" | "bunker" | "container" | "silo"
        | "storage_tank" | "collapsed" | "abandoned" | "no" | "tent" | "grandstand" | "bridge"
        | "slurry_tank" | "digester" | "water_tower" | "chapel" | "shrine" | "wayside_shrine"
        | "pavilion" | "stadium" => return None,
        "house" | "detached" | "bungalow" | "semidetached_house" | "farm" | "cabin"
        | "static_caravan" | "villa" => KIND_HOUSE,
        "industrial" | "retail" | "commercial" | "office" | "warehouse" | "public" | "school"
        | "church" | "hospital" | "hotel" | "supermarket" | "civic" | "university"
        | "kindergarten" | "college" | "government" | "train_station" | "sports_hall"
        | "sports_centre" | "fire_station" | "cathedral" | "mosque" | "temple" | "synagogue"
        | "manufacture" | "transportation" | "parking" | "museum" | "monastery" | "convent"
        | "religious" => KIND_BUSINESS,
        _ => {
            let commercial = tags.contains_key("shop")
                || tags.contains_key("office")
                || tags.contains_key("tourism");
            if commercial || tags.get("amenity").is_some_and(|a| a != "parking") {
                KIND_BUSINESS
            } else {
                KIND_RESIDENTIAL
            }
        }
    })
}

#[derive(Deserialize)]
struct LL {
    lat: f64,
    lon: f64,
}
#[derive(Deserialize)]
struct Member {
    #[serde(default)]
    role: String,
    #[serde(default)]
    geometry: Vec<Option<LL>>,
}
#[derive(Deserialize)]
struct Element {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    tags: HashMap<String, String>,
    #[serde(default)]
    geometry: Vec<Option<LL>>,
    #[serde(default)]
    members: Vec<Member>,
}
#[derive(Deserialize)]
struct Overpass {
    elements: Vec<Element>,
}

/// Coordinates are snapped to 1e-6° (about 0.1 m) so that shared street nodes
/// stay bit-identical through the site file round trip.
fn q(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

impl Site {
    /// Build a site from an Overpass API JSON response produced with `out geom`.
    pub fn from_overpass(json: &str, name: &str) -> Result<Site, SiteError> {
        let head = json.trim_start();
        if !head.starts_with('{') {
            return Err(SiteError(
                "the Overpass server did not return JSON (it is probably busy)".into(),
            ));
        }
        let osm: Overpass = serde_json::from_str(json)
            .map_err(|e| SiteError(format!("malformed Overpass response: {e}")))?;
        let mut site = Site {
            name: name.to_string(),
            ..Default::default()
        };
        let mut ref_ll: Option<(f64, f64)> = None;
        for el in &osm.elements {
            if let Some(Some(p)) = el.geometry.first() {
                ref_ll = Some((p.lon, p.lat));
                break;
            }
        }
        let Some((lon0, lat0)) = ref_ll else {
            return Err(SiteError("no streets or buildings in this area".into()));
        };
        let proj = Proj::new(lon0, lat0);
        for el in osm.elements {
            if let Some(hw) = el.tags.get("highway") {
                if el.kind != "way" || el.tags.get("area").is_some_and(|a| a == "yes") {
                    continue;
                }
                let Some(class) = road_class(hw) else {
                    continue;
                };
                let pts: Vec<[f64; 2]> = el
                    .geometry
                    .iter()
                    .flatten()
                    .map(|p| [q(p.lon), q(p.lat)])
                    .collect();
                if pts.len() >= 2 {
                    site.roads.push(Road { class, pts });
                }
            } else if let Some(b) = el.tags.get("building") {
                let Some(kind) = building_kind(b, &el.tags) else {
                    continue;
                };
                let rings: Vec<Vec<[f64; 2]>> = if el.kind == "relation" {
                    el.members
                        .iter()
                        .filter(|m| m.role != "inner")
                        .map(|m| {
                            m.geometry
                                .iter()
                                .flatten()
                                .map(|p| proj.fwd(p.lon, p.lat))
                                .collect()
                        })
                        .collect()
                } else {
                    vec![el
                        .geometry
                        .iter()
                        .flatten()
                        .map(|p| proj.fwd(p.lon, p.lat))
                        .collect()]
                };
                let (mut area, mut cx, mut cy, mut n) = (0.0, 0.0, 0.0, 0.0);
                for r in rings.iter().filter(|r| r.len() >= 3) {
                    let (a, c) = ring_area_centroid(r);
                    let w = a.max(1.0);
                    area += a;
                    cx += c[0] * w;
                    cy += c[1] * w;
                    n += w;
                }
                if n == 0.0 || area < 20.0 {
                    continue;
                }
                let c = proj.inv([cx / n, cy / n]);
                let num = |k: &str| {
                    el.tags
                        .get(k)
                        .and_then(|v| v.split([';', ',']).next()?.trim().parse::<f32>().ok())
                };
                site.buildings.push(Building {
                    lon: q(c[0]),
                    lat: q(c[1]),
                    area: area as f32,
                    levels: num("building:levels").map_or(0, |v| v.clamp(0.0, 200.0).round() as u8),
                    flats: num("building:flats").map_or(0, |v| v.clamp(0.0, 5000.0).round() as u16),
                    kind,
                });
            }
        }
        if site.roads.is_empty() {
            return Err(SiteError("no streets found in this area".into()));
        }
        if site.buildings.is_empty() {
            return Err(SiteError(
                "no buildings are mapped in this area on OpenStreetMap".into(),
            ));
        }
        Ok(site)
    }

    pub fn to_json(&self) -> String {
        let (lon0, lat0) = self
            .roads
            .first()
            .map_or((0.0, 0.0), |r| (r.pts[0][0], r.pts[0][1]));
        let i = |v: f64, o: f64| ((v - o) * 1e6).round() as i32;
        let mut f = SiteFile {
            fiberweave_site: 1,
            name: self.name.clone(),
            lon0,
            lat0,
            ..Default::default()
        };
        for r in &self.roads {
            f.rc.push(r.class);
            f.rn.push(r.pts.len() as u32);
            let (mut px, mut py) = (0, 0);
            for p in &r.pts {
                let (x, y) = (i(p[0], lon0), i(p[1], lat0));
                f.rp.push(x - px);
                f.rp.push(y - py);
                (px, py) = (x, y);
            }
        }
        for b in &self.buildings {
            f.b.extend([
                i(b.lon, lon0),
                i(b.lat, lat0),
                b.area.round() as i32,
                b.levels as i32,
                b.flats as i32,
                b.kind as i32,
            ]);
        }
        serde_json::to_string(&f).expect("site serialises")
    }

    pub fn from_json(json: &str) -> Result<Site, SiteError> {
        let f: SiteFile = serde_json::from_str(json)
            .map_err(|e| SiteError(format!("not a fiberweave site file: {e}")))?;
        if f.fiberweave_site != 1 {
            return Err(SiteError("unsupported site file version".into()));
        }
        let d = |v: i32, o: f64| q(o + v as f64 / 1e6);
        let mut site = Site {
            name: f.name,
            ..Default::default()
        };
        let mut k = 0;
        for (c, n) in f.rc.iter().zip(&f.rn) {
            let (mut x, mut y) = (0, 0);
            let mut pts = Vec::with_capacity(*n as usize);
            for _ in 0..*n {
                if k + 1 >= f.rp.len() {
                    return Err(SiteError("truncated site file".into()));
                }
                x += f.rp[k];
                y += f.rp[k + 1];
                k += 2;
                pts.push([d(x, f.lon0), d(y, f.lat0)]);
            }
            site.roads.push(Road {
                class: (*c).min(N_CLASSES as u8 - 1),
                pts,
            });
        }
        for i in 0..f.b.len() / 6 {
            let b = &f.b[i * 6..i * 6 + 6];
            site.buildings.push(Building {
                lon: d(b[0], f.lon0),
                lat: d(b[1], f.lat0),
                area: b[2] as f32,
                levels: b[3] as u8,
                flats: b[4] as u16,
                kind: b[5] as u8,
            });
        }
        Ok(site)
    }

    /// Accepts either format, sniffing the first bytes.
    pub fn from_any(json: &str, name: &str) -> Result<Site, SiteError> {
        if json
            .trim_start()
            .get(..20)
            .is_some_and(|h| h.contains("fiberweave_site"))
        {
            Site::from_json(json)
        } else {
            Site::from_overpass(json, name)
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
struct SiteFile {
    fiberweave_site: u32,
    name: String,
    lon0: f64,
    lat0: f64,
    /// road classes
    rc: Vec<u8>,
    /// points per road
    rn: Vec<u32>,
    /// delta-encoded lon/lat pairs in 1e-6°
    rp: Vec<i32>,
    /// six integers per building: lon, lat, area m², levels, flats, kind
    b: Vec<i32>,
}
