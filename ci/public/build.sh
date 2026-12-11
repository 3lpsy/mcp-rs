#!/bin/sh
set -eu
cargo build --release --locked -p mcp-server -p mcp-packaged-server-check "$@"
cargo build --locked --profile wasm-release --target wasm32-unknown-unknown -p mcp-webui-app
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/files/vendor"
wasm-bindgen --target web --no-typescript --out-name management --out-dir "$stage/files" \
    target/wasm32-unknown-unknown/wasm-release/mcp-webui-app.wasm
cp webui/app/index.html webui/app/bootstrap.js webui/app/assets/management.css "$stage/files/"
# The fetch names no default registry; this public build names the public one.
npm_config_registry=https://registry.npmjs.org/ RUM_SDK_CACHE="$stage/cache" \
    sh webui/logging/fetch-rum-sdk.sh webui/logging/rum-sdk.toml "$stage/files/vendor"
rm -rf "$stage/cache"
cargo run --locked --release -p mcp-packaged-server-check --example package-management -- \
    "$stage" target/release/mcp-server target/public/mcp-server
