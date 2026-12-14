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

`fiberweave` does a first complete design in **a fraction of a second**. It is a
single Rust engine that runs as a command-line tool and, compiled to
WebAssembly, inside a web page. Because it is that fast, the design stops being
a document and becomes something you can play with:

- **Drag the central office** and the whole network redesigns under your cursor, 40 times a second.
- **Click any home** and follow its light back to the central office, decibel by decibel.
- **Split the light too many ways** and watch the far end of town go dark.
- **Cut a cable** and see exactly who loses service.

The cable goes where a crew would put it, never down the middle of the road.
**On facades** (`--deploy facade`, the default, as most access networks are
built) it is clipped along the front walls of the buildings and hung across
the gaps and streets between them, falling back to a pavement duct only where
there is no wall to follow. **Underground** (`--deploy duct`) it runs in new
ducts under the pavement on either side of the street, crosses the carriageway
in short trenches, and takes any duct you already own.

For broad studies, many towns at once or an order of magnitude before any
engineering, `--deploy street` keeps the simplest model: the cable follows the
street centre lines as a road map draws them. It is quicker and a little
cheaper, and it is what the first versions of fiberweave did.

## Try it

**In the browser**, with nothing to install: <https://juaquicar.github.io/fiberweave/demo/>.
Type any town; the streets and buildings are downloaded from OpenStreetMap
straight to your browser and the design is computed on your machine.

**On the command line:**

```console
$ fiberweave plan "Santa Fe, Granada, Spain"

  fiberweave Santa Fe, Spain
  4,774 buildings · 7,843 homes passed · 156 left out (too costly to reach)

  CENTRAL OFFICE  37.18928, -3.72047  (best spot found)
  ROUTE           75.0 km  9.6 m per home
  CABINETS        23  128 PON ports · split 1:8 × 1:8
  BOXES           1,014  97 % of ports used
  CABLE           14.0 km feeder · 46.0 km distribution  940 km of fibre in total

  OPTICAL BUDGET  GPON B+ · 13–28 dB window · 1 dB margin
     22 dB ██████████████████████ 2,660
     23 dB ██████████████████████████████████ 4,197
     24 dB ██████ 645
     25 dB ███ 341
    ✓ 7,843 homes in budget
    worst home: 26.0 dB over 8.2 km of fibre, -23.6 dBm at the ONT

  COST            €1.73 M to pass 7,843 homes  €221 per home passed
                  €2.38 M with 40 % take-up  €757 per home connected

  designed in 305 ms

  report  plans/santa-fe/report.html
  GIS     plans/santa-fe/network.geojson
  data    plans/santa-fe/plan.json
```

`report.html` is the interactive map as a single self-contained file.
`network.geojson` opens in QGIS with every route segment, cabinet, box and home
as a feature. Every route segment carries its `class` (new duct beside a road,
footpath, track, existing duct, road crossing, facade, aerial crossing) and
every cable, box and closure its `placement`: `duct`, `facade` or `aerial`. `plan.json` is the full design for your own tooling.

### Take it to your inventory: aGIS

The GeoJSON export is self-describing: next to the features it carries a
`fiberweave` member with the format (`fiberweave-design`, version 2), the PON
class, both split ratios, the central office, the statistics, the bill of
materials and every fibre connection of the network. GIS software ignores it;
a tool that imports the design does not need a second file.

The member also says how the cable is laid (`deploy`: `duct` or `facade`).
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
each box traces back to its OLT port. Each cable is recorded with its
*situación* (Canalizado, Fachada or Aéreo, from its `placement`), each box and
closure as in a manhole (Arqueta) or on a facade (Fachada), and each cabinet on
a pedestal. Splits up to 1:16 per level are accepted, and a design of up to
4,000 pieces of equipment and cables with up to 256 PON ports: for a larger
town, design it in parts with `--bbox`.

An inventory records a cable as a line that never crosses itself, and the
export keeps to that: where a route doubles back for a few metres (a pavement
meeting a crossing, the corner of a facade), the cable line goes straight on,
and `length_m` still gives the length of the route. `crates/core/tests/inventory.rs`
holds the export to what the import needs: simple cable lines, every connection
between ends that exist and stand in the same place, every splice inside a
closure, cabinet or box.

aGIS also runs the same engine in its own map, where *Tendido* chooses between
underground and facade and the Catastro footprints give the facades to follow.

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
fiberweave plan "Santa Fe, Granada, Spain" --deploy duct           # underground instead of on the facades
fiberweave plan "Santa Fe, Granada, Spain" --deploy street         # along the centre lines, for a broad study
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

- **Lines** are streets and ways. `"class"` is `major`, `street`, `service`,
  `path`, `track` or `duct`; an OpenStreetMap `"highway"` value works too. A
  street is a centre line: the new ducts go under its pavements, kept clear
  of the walls on each side, never along the line itself.
- **A line with `"class": "duct"`** (or `"existing": true`) is infrastructure
  that is already there. Pulling cable through it costs 4 per metre instead of
  18 to 55 for a new trench, so the route follows it whenever that pays off.
  It does not need to touch the streets: every vertex within 40 m of a
  pavement duct is joined to it.
- **Points and polygons** are buildings. `"homes"` is taken as given, so the
  count is yours and not an estimate; `"homes": 0` leaves a building out.
  Polygons are needed for `--deploy facade`: the footprint is the wall the
  cable follows. A point is reached from the pavement duct instead.

Streets and paths join where they share a vertex, as in any routable network.

## What it decides for you

| | Step | How |
|---|---|---|
| 1 | **Who lives where** | Buildings from OpenStreetMap. Homes per building from `building:flats` when tagged, otherwise from footprint and storeys. Sheds, garages and ruins are ignored. |
| 2 | **Where the central office goes** | The street node that minimises the total fibre distance to every home (a weighted 1-median). Or wherever you put it. |
| 3 | **Where the cable runs** | Never along the centre of a road. The streets become two pavement ducts each, offset from the centre line as far as the walls allow, joined at every corner, with trenches across the road at least every 40 m; existing ducts join them. For facade deployment, the street-facing walls of every footprint are added, linked along the wall where buildings touch and through the air across gaps and streets. Then a Steiner tree picks the cheapest set of these that still reaches every home, each kind with its own cost per metre (Mehlhorn's 2-approximation, so it stays fast on tens of thousands of nodes). |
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
reproduced offline. Times are for building the graph and designing the network,
including the search for the best central office, on one core of a laptop CPU,
not counting the download.

| Town | Buildings | Homes | Route | Cabinets / boxes | Worst home | Per home passed, underground | on facades | Time |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Hallstatt, Austria | 820 | 1,055 | 16.4 km | 3 / 141 | 24.0 dB | €688 | €444 | 40 ms |
| Lanjarón, Spain | 1,815 | 2,830 | 27.9 km | 9 / 392 | 24.1 dB | €409 | €257 | 100 ms |
| Palmanova, Italy | 1,815 | 3,660 | 50.3 km | 11 / 505 | 25.1 dB | €670 | €466 | 50 ms |
| Santa Fe, Spain | 4,778 | 7,841 | 75.0 km | 23 / 1,014 | 25.5 dB | €459 | €221 | 180 ms |

Figures are for underground deployment except the facade cost, so that both
models can be compared on the same network. Along the
centre lines (`--deploy street`) Santa Fe needs 60.6 km of route at €346 per
home passed, designed in about 90 ms. A facade design
takes up to twice as long. Once a town is loaded, redesigning it with the
central office fixed, which is what happens while you drag it, takes 12 ms for
Santa Fe underground and 21 ms on facades.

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

- **Street widths are guessed.** The pavement duct keeps clear of the walls
  OpenStreetMap knows about, but the kerb and the services already under the
  pavement are not in the map.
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

© 2026 Juanma Quijada.

fiberweave is **dual-licensed**:

* **Open source: [GNU AGPL-3.0-or-later](LICENSE), free of charge.** You may use,
  study, change and share it for any purpose, including commercial work. If you
  distribute it, or let people use a modified version over a network, you must
  offer them the complete source of your version under the same licence.
* **Commercial licence, on request.** If you want to build fiberweave into a
  proprietary product or a closed online service without publishing your
  source, you can buy a commercial licence from the copyright holder, Juan
  Manuel Quijada. Contact him through [GitHub](https://github.com/juaquicar).

The AGPL is a deliberate choice: fiberweave is mostly used as a network service,
and under a permissive licence anyone could turn it into a closed SaaS without
giving anything back. The AGPL keeps every improvement open; the commercial
licence covers those who cannot work under it.
See [Why fiberweave is AGPL](CONTRIBUTING.md#why-fiberweave-is-agpl) for
what this means in practice.

Contributions are welcome; [CONTRIBUTING.md](CONTRIBUTING.md) explains how,
including the licensing terms for contributions.
