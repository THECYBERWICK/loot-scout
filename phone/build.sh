#!/bin/sh
# Builds the rules for the server and stamps the app's files, so phones notice a new version.
set -e
cd "$(dirname "$0")"
(cd core && cargo build --quiet --release --target wasm32-unknown-unknown)
cp core/target/wasm32-unknown-unknown/release/scout_core.wasm src/core.wasm
if [ -f public/sw.js ]; then
  stamp=$(cd public && find . -type f ! -name sw.js | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -c1-12)
  sed -i "s/^const VERSION = .*/const VERSION = \"$stamp\";/" public/sw.js
fi
