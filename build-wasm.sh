#!/usr/bin/env sh
# Build the WASM release and stage a local copy of the site in dist/.
# Preview it with:  python3 -m http.server --directory dist 8080
set -eu

cd "$(dirname "$0")"

if [ -f "$HOME/.cargo/env" ]; then
    . "$HOME/.cargo/env"
fi

cargo build --locked --target wasm32-unknown-unknown --release

mkdir -p dist
cp index.html mq_js_bundle.js dist/
cp target/wasm32-unknown-unknown/release/star-crusher.wasm dist/

echo "OK: site staged in dist/"
echo "Preview: python3 -m http.server --directory dist 8080, then open http://localhost:8080"
