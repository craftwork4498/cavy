#!/usr/bin/env bash
# Run by trunk after each build, from crates/cavy-web. Adds to the site:
#   engine-<hash>.wasm  the Typst compiler, loaded by worker.js
#   share/index.html    the same app, for share links on a static host
set -euo pipefail
out=${TRUNK_STAGING_DIR:?run by trunk}

# Always optimised: an unoptimised Typst is too slow and large to use, and
# cargo only rebuilds it when it changes.
# Its own target directory avoids waiting for other cargo commands.
target=../../target/engine
cargo build --quiet -p cavy-worker --profile wasm-release --target wasm32-unknown-unknown --target-dir "$target"
engine=$target/wasm32-unknown-unknown/wasm-release/cavy_worker.wasm

hash=$(sha256sum "$engine" | cut -c1-16)
cp "$engine" "$out/engine-$hash.wasm"

# The page needs the name, and the size to show progress: browsers don't
# reveal the unpacked size of a compressed download.
sed -i "s|name=\"cavy-engine\" content=\"[^\"]*\"|name=\"cavy-engine\" content=\"engine-$hash.wasm $(stat -c %s "$engine")\"|" "$out/index.html"
grep -q "engine-$hash.wasm" "$out/index.html"

mkdir -p "$out/share"
sed 's|<head>|<head><base href="../" />|' "$out/index.html" > "$out/share/index.html"
grep -q '<base href="../" />' "$out/share/index.html"
