#!/usr/bin/env bash
# Build the browser demo into docs/demo: the WebAssembly module, the app page
# and the bundled example towns.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release -p fiberweave-wasm --target wasm32-unknown-unknown
mkdir -p docs/demo/sites
cp target/wasm32-unknown-unknown/release/fiberweave_wasm.wasm docs/demo/fiberweave.wasm
cp examples/*.site.json docs/demo/sites/
python3 - <<'PY'
import json, pathlib
examples = json.loads(pathlib.Path("examples/index.json").read_text())
page = pathlib.Path("crates/cli/assets/app.html").read_text()
assert "[/*__EXAMPLES__*/]" in page
out = page.replace("[/*__EXAMPLES__*/]", json.dumps(examples, ensure_ascii=False))
pathlib.Path("docs/demo/index.html").write_text(out)
print("docs/demo: %d example towns" % len(examples))
PY
