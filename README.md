<h1 align="center">fiberweave</h1>

<p align="center"><b>Type a town. Get a fibre network.</b><br>
Automatic FTTH design from OpenStreetMap, down to the optical power every single home receives.</p>

<p align="center">
  <a href="https://juaquicar.github.io/fiberweave/demo/"><b>▶ Live designer</b></a> ·
  <a href="https://juaquicar.github.io/fiberweave/">Project page</a> ·
  <a href="https://youtu.be/lNWauvGUkGE">2-minute video</a> (<a href="https://youtu.be/W8Y-wbVugyg">español</a>) ·
  <a href="https://github.com/juaquicar/fiberweave/releases">Download</a>
</p>

<p align="center">
  <a href="https://github.com/juaquicar/fiberweave/actions/workflows/ci.yml"><img src="https://github.com/juaquicar/fiberweave/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-ffc53d" alt="AGPL-3.0"></a>
  <img src="https://img.shields.io/badge/rust-stable-35e0ff" alt="Rust">
  <img src="https://img.shields.io/badge/runs%20in-your%20browser-6dffc0" alt="WebAssembly">
</p>

<p align="center"><img src="docs/img/weave.gif" alt="A fibre network growing out of the central office of Santa Fe, Spain" width="860"></p>

Planning a fibre-to-the-home network for a town takes an engineer days: where to
dig, where to put the splitters, how many fibres in each cable, and whether the
light that leaves the central office still arrives at the last house with enough
power to be read.

`fiberweave` does a first complete design in **about 50 milliseconds**. It is a
single Rust engine that runs as a command-line tool and, compiled to
WebAssembly, inside a web page. Because it is that fast, the design stops being
a document and becomes something you can play with:

- **Drag the central office** and the whole network redesigns under your cursor, 40 times a second.
- **Click any home** and follow its light back to the central office, decibel by decibel.
- **Split the light too many ways** and watch the far end of town go dark.
- **Cut a cable** and see exactly who loses service.

## Try it

**In the browser**, with nothing to install: <https://juaquicar.github.io/fiberweave/demo/>.
Type any town; the streets and buildings are downloaded from OpenStreetMap
straight to your browser and the design is computed on your machine.

**On the command line:**

```console
$ fiberweave plan "Santa Fe, Granada, Spain"

  fiberweave Santa Fe, Spain
  4,779 buildings · 7,866 homes passed · 141 left out (too costly to reach)

  CENTRAL OFFICE  37.18997, -3.71782  (best spot found)
  ROUTE           60.6 km  7.7 m per home
  CABINETS        23  129 PON ports · split 1:8 × 1:8
  BOXES           1,020  96 % of ports used
  CABLE           12.1 km feeder · 43.1 km distribution  806 km of fibre in total

  OPTICAL BUDGET  GPON B+ · 13–28 dB window · 1 dB margin
     22 dB █████████████████████████████████ 3,624
     23 dB ██████████████████████████████████ 3,805
     24 dB ████ 381
     25 dB █ 56
    ✓ 7,866 homes in budget
    worst home: 25.4 dB over 6.7 km of fibre, -23.2 dBm at the ONT

  COST            €2.72 M to pass 7,866 homes  €346 per home passed
                  €3.36 M with 40 % take-up  €1,069 per home connected

  designed in 49 ms

  report  plans/santa-fe/report.html
  GIS     plans/santa-fe/network.geojson
  data    plans/santa-fe/plan.json
```

`report.html` is the interactive map as a single self-contained file.
`network.geojson` opens in QGIS with every route segment, cabinet, box and home
as a feature. `plan.json` is the full design for your own tooling.

### Take it to your inventory: aGIS

The GeoJSON export is self-describing: next to the features it carries a
`fiberweave` member with the format (`fiberweave-design`, version 2), the PON
class, both split ratios, the central office, the statistics, the bill of
materials and every fibre connection of the network. GIS software ignores it;
a tool that imports the design does not need a second file.

The connections make the design a real GPON, not just a drawing. Each cable
copy's fibres are numbered, and `connections` lists every join as `{at, a, b}`:
an OLT PON port to its feeder fibre, a fibre spliced to the next one inside a
closure, cabinet or box, a fibre into a splitter input, a splitter output into
a distribution fibre, and patch cords where two pieces of equipment share a
site. Follow them from any box and you reach its cabinet splitter output and
its OLT port; boxes say which (`pon_port`, `cabinet_splitter`,
`cabinet_output`) and homes which box port feeds them (`box_port`).

[aGIS](https://www.stratosgs.com) reads it as is. In a TELCO project, open
*Diseño FTTH instantáneo* → **Importar desde fiberweave**, pick the
`network.geojson` the CLI wrote (or the file from the demo's
**GeoJSON · aGIS** button) and the design shows on the project map; *Llevar al
inventario* then adds the central office, cabinets, boxes, closures and cables
to the inventory as a proposal, with their splitters and fibre counts, and
registers every splice and port connection in the project's network graph, so
each box traces back to its OLT port. Splits up to 1:16 per level are accepted.

### Install

Pre-built binaries for Linux, macOS and Windows are on the
[releases page](https://github.com/juaquicar/fiberweave/releases). Or build it:

```sh
cargo install --git https://github.com/juaquicar/fiberweave fiberweave
```

### More examples

```sh
fiberweave plan "Hallstatt, Austria" --pon xgs-n1 --split 4x16   # XGS-PON with a different cascade
fiberweave plan "Palmanova, Italy" --co 45.9054,13.3099            # you choose the central office
fiberweave plan --bbox -3.75,37.17,-3.69,37.20                     # a rectangle instead of a town
fiberweave plan "Lanjarón, Spain" --max-cost 0                     # connect everyone, whatever it costs
fiberweave plan --site examples/hallstatt.site.json --strict       # offline; exit 2 if any home is out of budget
fiberweave config > mine.toml                                      # every assumption, ready to edit
fiberweave plan "Your town" --config mine.toml
```

`--strict` makes it usable in CI: a design change that leaves homes outside the
optical budget fails the build.

### Your own data

OpenStreetMap is the default, not a requirement. `--site` also takes a plain
GeoJSON `FeatureCollection` in WGS84, so a cadastre or an operator's inventory
can drive the design:

```sh
fiberweave plan --site my-district.geojson
```

- **Lines** are where cable can run. `"class"` is `major`, `street`, `service`,
  `path`, `track` or `duct`; an OpenStreetMap `"highway"` value works too.
- **A line with `"class": "duct"`** (or `"existing": true`) is infrastructure
  that is already there. Pulling cable through it costs 4 per metre instead of
  18 to 55 for a new trench, so the route follows it whenever that pays off.
- **Points and polygons** are buildings. `"homes"` is taken as given, so the
  count is yours and not an estimate; `"homes": 0` leaves a building out.

Lines join where they share a vertex, as in any routable network.

## What it decides for you

| | Step | How |
|---|---|---|
| 1 | **Who lives where** | Buildings from OpenStreetMap. Homes per building from `building:flats` when tagged, otherwise from footprint and storeys. Sheds, garages and ruins are ignored. |
| 2 | **Where the central office goes** | The street node that minimises the total fibre distance to every home (a weighted 1-median). Or wherever you put it. |
| 3 | **Where to dig** | A Steiner tree over the street graph: the cheapest set of streets that still reaches every home. Each street class has its own cost per metre. Mehlhorn's 2-approximation, so it stays fast on tens of thousands of nodes. |
| 4 | **What is not worth it** | A branch that costs more per home than your limit is left out. The lone farmhouse three kilometres up a track is shown in grey, not silently connected at any price. |
| 5 | **Where the splitters go** | Distribution boxes are placed bottom-up along the tree: a box closes when it is full or when the next home would need too long a drop. Buildings with enough homes get their own boxes. Cabinets group boxes the same way. |
| 6 | **How many fibres** | Fibres are counted on every segment and rounded up to real cable sizes (12 to 288), with spare. Splice closures appear wherever a cable branches. |
| 7 | **Whether the light arrives** | For every home: fibre attenuation, both splitters, connectors and splices, compared with the power window of the chosen PON class. |
| 8 | **What it costs** | A bill of materials from civil works to ONTs, with cost per home passed and per home connected. |

### The optical budget

A PON has no amplifiers. The laser in the central office launches a few
milliwatts, the splitters divide them, the glass absorbs a little every
kilometre, and what reaches the home must still be above the sensitivity of its
receiver. `fiberweave` computes this for each home individually:

```
loss = fibre length × attenuation
     + splitter (cabinet) + splitter (box)
     + connectors × 0.3 dB + splices × 0.1 dB
```

and checks it against the class window, keeping a margin in reserve:

| Class | Loss window | Wavelengths (up / down) |
|---|---|---|
| GPON B+ | 13 – 28 dB | 1310 / 1490 nm |
| GPON C+ | 17 – 32 dB | 1310 / 1490 nm |
| XGS-PON N1 | 14 – 29 dB | 1270 / 1577 nm |
| XGS-PON N2 | 16 – 31 dB | 1270 / 1577 nm |
| XGS-PON E1 | 18 – 33 dB | 1270 / 1577 nm |

Splitter losses are the usual worst-case figures for PLC devices (1:8 → 10.5 dB,
1:16 → 13.7 dB, 1:32 → 17.1 dB). Everything is in the configuration file.

## Measured

Four real towns, bundled in [`examples/`](examples) so the numbers can be
reproduced offline. Times are for building the street graph and designing the
network on one core of a laptop CPU, not counting the download.

| Town | Buildings | Homes | Route | Cabinets / boxes | Worst home | Per home passed | Time |
|---|---:|---:|---:|---:|---:|---:|---:|
| Hallstatt, Austria | 820 | 1,058 | 14.2 km | 3 / 142 | 23.7 dB | €552 | 24 ms |
| Lanjarón, Spain | 1,815 | 2,876 | 28.6 km | 10 / 401 | 24.5 dB | €362 | 63 ms |
| Palmanova, Italy | 1,815 | 3,676 | 44.9 km | 11 / 508 | 25.2 dB | €544 | 20 ms |
| Santa Fe, Spain | 4,779 | 7,866 | 60.6 km | 23 / 1,020 | 25.4 dB | €346 | 49 ms |

In the browser, a full redesign of Santa Fe while dragging the central office
takes about 25 ms including drawing it.

## As a library

The engine does no I/O and has two dependencies (`serde`, `serde_json`).

```rust
use fiberweave_core::{design, Config, Prepared, Site};

let site = Site::from_json(include_str!("examples/hallstatt.site.json")).unwrap();
// The street graph is built once; designs on top of it take milliseconds.
let town = Prepared::new(site);

let plan = design(&town, &Config::default()).unwrap();
println!("{} homes, worst loss {:.1} dB", plan.stats.homes, plan.stats.loss_max_db);

// Same town, splitting the light 1:256. Now it does not reach.
let greedy = Config { split_l1: 16, split_l2: 16, ..Config::default() };
assert!(design(&town, &greedy).unwrap().stats.homes_weak > 0);
```

Run it with `cargo run -p fiberweave-core --example basic`.

## What this is not

This is a first draft for an engineer, not a construction project.

- **From OpenStreetMap alone, it does not know what is already in the ground.**
  Every metre of route is costed as new civil works, which is the expensive
  case. Real projects reuse infrastructure wherever they can: give it your
  ducts as GeoJSON (see *Your own data*) and it will.
- **Home counts are estimates** wherever OpenStreetMap does not tag the number
  of flats. In Lanjarón the estimate (2,876 served plus 264 left out) is close
  to the census; in towns with large untagged buildings it can be well off.
  Bring your own address data for anything serious.
- **The route is a tree, and it is approximate.** There is no ring, no
  redundancy, and the Steiner tree is a 2-approximation, not the optimum.
- **Costs are placeholders.** The defaults are round European figures chosen so
  the totals are plausible. Yours are different; that is what the config is for.
- **Optical figures are class limits**, not a vendor datasheet. Check the
  optics you actually buy.
- **OpenStreetMap is only as good as its mappers.** A town with no buildings
  drawn produces no network.

## How the repository is laid out

```
crates/core   the design engine (no I/O, compiles to WebAssembly)
crates/cli    the fiberweave command: OpenStreetMap download, terminal report, exports
crates/wasm   C-ABI bindings for the browser, no generated glue
crates/cli/assets/app.html   the whole web app: one file, used by the demo and by report.html
examples/     four real towns as compact site files
docs/         the project page and the built demo (GitHub Pages)
tools/        build scripts for the demo, the page and the video
```

`tools/build_web.sh` rebuilds the browser demo into `docs/demo`.

## Data and credits

- Streets and buildings © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors (ODbL), through [Nominatim](https://nominatim.org) and the [Overpass API](https://overpass-api.de). Results are cached locally; please be gentle with the public servers.
- Basemap: [OpenFreeMap](https://openfreemap.org), © OpenMapTiles, data © OpenStreetMap contributors; rendered with [MapLibre GL JS](https://maplibre.org).
- Steiner tree approximation: K. Mehlhorn, *A faster approximation algorithm for the Steiner problem in graphs*, 1988.
- Power classes: ITU-T G.984.2 (GPON) and G.9807.1 (XGS-PON).

## License

[GNU AGPL-3.0-or-later](LICENSE) © 2026 Juanma Quijada. You can use, modify and
redistribute it; if you distribute it or run a modified version as a network
service, you must publish your source under the same license.
