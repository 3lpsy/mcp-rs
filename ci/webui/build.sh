#!/usr/bin/env bash
# Packages the compiled management web UI into dist-preview/ (--preview) for local previews and
# screenshot captures. Run from anywhere; needs the wasm-bindgen CLI at the version Cargo.lock pins.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

if [[ $# -eq 1 && "$1" == "--preview" ]]; then
    profile="wasm-preview"
    out_dir="dist-preview"
else
    echo "usage: ci/webui/build.sh --preview" >&2
    exit 1
fi

want="$(awk '/^name = "wasm-bindgen"$/{found=1} found && /^version = /{gsub(/[",]/,"",$3);print $3;exit}' Cargo.lock)"
have="$(wasm-bindgen --version | awk '{print $2}')"
[[ -n "$want" && "$have" == "$want" ]] || { echo "wasm-bindgen CLI must match Cargo.lock ($want); found $have" >&2; exit 1; }

mkdir -p "$out_dir"
# Staged beside the destination, so publishing is renames on one filesystem.
staging="$(mktemp -d "$PWD/$out_dir/.webui.XXXXXX")"
trap 'rm -rf -- "$staging"' EXIT

# index.html loads /manage/assets/{management.css,bootstrap.js}; keep that path layout under
# dist-preview/ so a plain static SPA server rooted at dist-preview/ serves every asset.
mkdir -p "$staging/manage/assets"
wasm-bindgen --target web --no-typescript --out-dir "$staging/manage/assets" --out-name management \
    "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/${profile}/mcp-webui-app.wasm"
cp webui/app/index.html "$staging/index.html"
cp webui/app/bootstrap.js webui/app/assets/management.css "$staging/manage/assets/"

bash ci/webui/publish.sh "$staging" "$PWD/$out_dir"
