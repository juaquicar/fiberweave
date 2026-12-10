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
/// Civil infrastructure that is already there (a duct, a pole line): cable can
/// be pulled through it for a fraction of what a new trench costs. OpenStreetMap
/// knows nothing about it; it comes from an operator's own inventory.
pub const CLASS_DUCT: u8 = 5;
/// A new trench across the carriageway, from one pavement to the other.
pub const CLASS_CROSSING: u8 = 6;
/// Cable clipped along the front wall of a building.
pub const CLASS_FACADE: u8 = 7;
/// Cable hung in the air between two facades, usually across a street.
pub const CLASS_AERIAL: u8 = 8;
pub const N_CLASSES: usize = 9;
/// What building along each class means. Streets are never dug along their
/// centre line: the first three classes are a new duct under the pavement
/// beside a road of that kind.
pub const CLASS_NAMES: [&str; N_CLASSES] = [
    "new duct beside a major road",
    "new duct beside a street",
    "new duct beside a service road",
    "footpath",
    "track",
    "existing duct",
    "road crossing",
    "facade",
    "aerial crossing",
];
/// Classes a building can hang its drop from.
pub fn class_takes_drops(class: u8) -> bool {
    class <= CLASS_DUCT
}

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
    /// Outer ring of the footprint as lon, lat, without repeating the first
    /// point. Empty when only the position is known.
    pub outline: Vec<[f64; 2]>,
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
                let mut biggest: (f64, Option<&Vec<[f64; 2]>>) = (0.0, None);
                for r in rings.iter().filter(|r| r.len() >= 3) {
                    let (a, c) = ring_area_centroid(r);
                    let w = a.max(1.0);
                    area += a;
                    cx += c[0] * w;
                    cy += c[1] * w;
                    n += w;
                    if a > biggest.0 {
                        biggest = (a, Some(r));
                    }
                }
                if n == 0.0 || area < 20.0 {
                    continue;
                }
                let c = proj.inv([cx / n, cy / n]);
                let outline = biggest.1.map(|r| outline_of(r, &proj)).unwrap_or_default();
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
                    outline,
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
            fiberweave_site: 2,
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
            f.bn.push(b.outline.len() as u32);
            let (mut px, mut py) = (i(b.lon, lon0), i(b.lat, lat0));
            for p in &b.outline {
                let (x, y) = (i(p[0], lon0), i(p[1], lat0));
                f.bp.push(x - px);
                f.bp.push(y - py);
                (px, py) = (x, y);
            }
        }
        serde_json::to_string(&f).expect("site serialises")
    }

    pub fn from_json(json: &str) -> Result<Site, SiteError> {
        let f: SiteFile = serde_json::from_str(json)
            .map_err(|e| SiteError(format!("not a fiberweave site file: {e}")))?;
        if !(1..=2).contains(&f.fiberweave_site) {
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
        let mut k = 0;
        for i in 0..f.b.len() / 6 {
            let b = &f.b[i * 6..i * 6 + 6];
            let n = f.bn.get(i).copied().unwrap_or(0) as usize;
            if k + 2 * n > f.bp.len() {
                return Err(SiteError("truncated site file".into()));
            }
            let (mut x, mut y) = (b[0], b[1]);
            let mut outline = Vec::with_capacity(n);
            for _ in 0..n {
                x += f.bp[k];
                y += f.bp[k + 1];
                k += 2;
                outline.push([d(x, f.lon0), d(y, f.lat0)]);
            }
            site.buildings.push(Building {
                lon: d(b[0], f.lon0),
                lat: d(b[1], f.lat0),
                area: b[2] as f32,
                levels: b[3] as u8,
                flats: b[4] as u16,
                kind: b[5] as u8,
                outline,
            });
        }
        Ok(site)
    }

    /// Build a site from a GeoJSON `FeatureCollection` in WGS84, for data that
    /// does not come from OpenStreetMap (a cadastre, an operator's inventory).
    ///
    /// Lines are places where cable can run. Their `class` property is one of
    /// `major`, `street`, `service`, `path`, `track` or `duct` (or its number,
    /// 0 to 5); an OpenStreetMap `highway` value is understood too, and
    /// `"existing": true` is the same as `duct`. Lines without any of them are
    /// streets.
    ///
    /// Points and polygons are buildings. `homes` is the number of connections
    /// to provide and is taken as given, so zero leaves the building out.
    /// Without it the usual estimate applies, from `levels`, `kind`
    /// (`residential`, `house` or `business`) and the footprint (`area` in m²
    /// for points); a bare point is one home.
    pub fn from_geojson(json: &str, name: &str) -> Result<Site, SiteError> {
        let fc: FeatureCollection =
            serde_json::from_str(json).map_err(|e| SiteError(format!("malformed GeoJSON: {e}")))?;
        let mut site = Site {
            name: fc
                .name
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| name.to_string()),
            ..Default::default()
        };
        let pt = |v: &serde_json::Value| -> Option<[f64; 2]> {
            let (x, y) = (v.get(0)?.as_f64()?, v.get(1)?.as_f64()?);
            (x.abs() <= 180.0 && y.abs() <= 90.0).then_some([x, y])
        };
        let line = |v: &serde_json::Value| -> Vec<[f64; 2]> {
            v.as_array()
                .map(|a| a.iter().filter_map(pt).collect())
                .unwrap_or_default()
        };
        let none = serde_json::Map::new();
        for f in &fc.features {
            let (Some(g), props) = (&f.geometry, f.properties.as_ref().unwrap_or(&none)) else {
                continue;
            };
            let num = |k: &str| {
                props.get(k).and_then(|v| {
                    v.as_f64()
                        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                })
            };
            let text = |k: &str| props.get(k).and_then(|v| v.as_str()).unwrap_or("");
            match g.kind.as_str() {
                "LineString" | "MultiLineString" => {
                    let existing = props.get("existing").and_then(|v| v.as_bool()) == Some(true);
                    let class = if existing {
                        CLASS_DUCT
                    } else if let Some(n) = props.get("class").and_then(|v| v.as_u64()) {
                        (n as u8).min(N_CLASSES as u8 - 1)
                    } else {
                        match text("class") {
                            "major" => CLASS_MAJOR,
                            "street" => CLASS_STREET,
                            "service" => CLASS_SERVICE,
                            "path" => CLASS_PATH,
                            "track" => CLASS_TRACK,
                            "duct" => CLASS_DUCT,
                            _ => road_class(text("highway")).unwrap_or(CLASS_STREET),
                        }
                    };
                    let parts = if g.kind == "LineString" {
                        vec![line(&g.coordinates)]
                    } else {
                        g.coordinates
                            .as_array()
                            .map(|a| a.iter().map(line).collect())
                            .unwrap_or_default()
                    };
                    for pts in parts {
                        let pts: Vec<[f64; 2]> = pts.iter().map(|p| [q(p[0]), q(p[1])]).collect();
                        if pts.len() >= 2 {
                            site.roads.push(Road { class, pts });
                        }
                    }
                }
                "Point" | "Polygon" | "MultiPolygon" => {
                    let rings: Vec<Vec<[f64; 2]>> = match g.kind.as_str() {
                        "Point" => vec![pt(&g.coordinates).into_iter().collect()],
                        // outer rings only: a courtyard does not move the door
                        "Polygon" => g.coordinates.get(0).map(line).into_iter().collect(),
                        _ => g
                            .coordinates
                            .as_array()
                            .map(|a| a.iter().filter_map(|p| p.get(0)).map(line).collect())
                            .unwrap_or_default(),
                    };
                    let Some(first) = rings.iter().find_map(|r| r.first().copied()) else {
                        continue;
                    };
                    let proj = Proj::new(first[0], first[1]);
                    let (mut area, mut cx, mut cy, mut n) = (0.0, 0.0, 0.0, 0.0);
                    let mut outline: (f64, Vec<[f64; 2]>) = (0.0, Vec::new());
                    for r in &rings {
                        let m: Vec<[f64; 2]> = r.iter().map(|p| proj.fwd(p[0], p[1])).collect();
                        let (a, c) = ring_area_centroid(&m);
                        let w = a.max(1.0);
                        area += a;
                        cx += c[0] * w;
                        cy += c[1] * w;
                        n += w;
                        if m.len() >= 3 && a > outline.0 {
                            outline = (a, outline_of(&m, &proj));
                        }
                    }
                    if n == 0.0 {
                        continue;
                    }
                    let c = proj.inv([cx / n, cy / n]);
                    let homes = num("homes");
                    if homes.is_some_and(|h| h < 0.5) {
                        continue;
                    }
                    let point = g.kind == "Point";
                    let area = num("area").unwrap_or(area).max(0.0);
                    let kind = match text("kind") {
                        "business" => KIND_BUSINESS,
                        "house" => KIND_HOUSE,
                        "residential" => KIND_RESIDENTIAL,
                        // a point with nothing else known about it is one front door
                        _ if point && area == 0.0 => KIND_HOUSE,
                        _ => KIND_RESIDENTIAL,
                    };
                    site.buildings.push(Building {
                        lon: q(c[0]),
                        lat: q(c[1]),
                        area: area as f32,
                        levels: num("levels").map_or(0, |v| v.clamp(0.0, 200.0).round() as u8),
                        flats: homes.map_or(0, |v| v.clamp(0.0, 5000.0).round() as u16),
                        kind,
                        outline: outline.1,
                    });
                }
                _ => {}
            }
        }
        if site.roads.is_empty() {
            return Err(SiteError(
                "the GeoJSON has no lines for cable to follow".into(),
            ));
        }
        if site.buildings.is_empty() {
            return Err(SiteError("the GeoJSON has no buildings to connect".into()));
        }
        Ok(site)
    }

    /// Accepts any of the three formats, sniffing the text.
    pub fn from_any(json: &str, name: &str) -> Result<Site, SiteError> {
        if json
            .trim_start()
            .get(..20)
            .is_some_and(|h| h.contains("fiberweave_site"))
        {
            Site::from_json(json)
        } else if json.contains("\"FeatureCollection\"") {
            Site::from_geojson(json, name)
        } else {
            Site::from_overpass(json, name)
        }
    }
}

#[derive(Deserialize)]
struct FeatureCollection {
    #[serde(default)]
    name: Option<String>,
    features: Vec<Feature>,
}
#[derive(Deserialize)]
struct Feature {
    geometry: Option<Geometry>,
    #[serde(default)]
    properties: Option<serde_json::Map<String, serde_json::Value>>,
}
#[derive(Deserialize)]
struct Geometry {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    coordinates: serde_json::Value,
}

/// A projected ring back to lon/lat, quantised, without the closing point or
/// repeated vertices.
fn outline_of(ring: &[[f64; 2]], proj: &Proj) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(ring.len());
    for p in ring {
        let ll = proj.inv(*p);
        let ll = [q(ll[0]), q(ll[1])];
        if out.last() != Some(&ll) {
            out.push(ll);
        }
    }
    if out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    if out.len() < 3 {
        out.clear();
    }
    out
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
    /// points in each building outline (version 2)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bn: Vec<u32>,
    /// outline lon/lat pairs in 1e-6°, delta-encoded starting from the
    /// building's own position
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bp: Vec<i32>,
}
