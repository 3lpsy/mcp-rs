# mcp-rs task runner. The first segment of every name says what runs: cargo-* Cargo, fc-* forge-ci,
# fc-fj-* the Forgejo API, git-* git, docker-<prefix>-* that recipe in its container, public-* public
# interfaces only (no forge-ci, nothing internal).
set positional-arguments

# The shared fc-*, git-* and docker-* recipes forge-ci renders from .forgejo/ci.toml. Optional,
# because the public mirror drops .forgejo/ and public recipes must still parse there.
import? '.forgejo/forge-ci.just'

default:
    @just --list

[group('cargo')]
cargo-fmt:
    cargo fmt --all

[group('cargo')]
cargo-fmt-check:
    cargo fmt --all --check

# Native targets of every member; cargo-ui-check lints the web UI crates for wasm.
[group('cargo')]
cargo-clippy *args:
    just _cargo clippy --workspace --all-targets --locked --keep-going "$@" -- -D warnings

# Every host test of every member; the browser journeys are ignored here and run in cargo-e2e.
[group('cargo')]
cargo-test *args:
    just _cargo test --workspace --locked --no-fail-fast "$@"

[group('cargo')]
cargo-build *args:
    just _cargo build --locked --workspace "$@"

# Clippy for every web UI crate and its shared wire/client crates as the browser compiles them.
[group('cargo')]
cargo-ui-check:
    just _cargo clippy --locked --target wasm32-unknown-unknown -p mcp-wire-meta -p mcp-wire -p mcp-apiclient $(sed -n 's/^name = "\(mcp-webui-[a-z-]*\)"/-p \1/p' webui/*/Cargo.toml) -- -D warnings

# The web UI binary as the bundle build compiles it; `just fc-build web` packages the bundle.
[group('cargo')]
cargo-ui-build:
    just _cargo build --locked --profile wasm-release --target wasm32-unknown-unknown -p mcp-webui-app

# Fast incremental web bundle into dist-preview/ for local previews and screenshot captures.
[group('cargo')]
cargo-ui-build-preview:
    just _cargo build --locked --profile wasm-preview --target wasm32-unknown-unknown -p mcp-webui-app
    bash ci/webui/build.sh --preview

# The release server. `just fc-build servers` or `just public-build` appends the web bundle.
[group('cargo')]
cargo-build-release:
    just _cargo build --locked --release -p mcp-server

# Needs chromedriver, Chromium and a built bundle in dist/management (or MCP_BROWSER_WEB_ROOT).
# The browser journeys, for example `just cargo-e2e journeys::`.
[group('cargo')]
cargo-e2e *args:
    just _cargo test --locked -p mcp-e2e --lib -- --ignored "$@"

# The gate to pass before pushing.
[group('cargo')]
cargo-check: cargo-fmt-check cargo-clippy cargo-ui-check cargo-test

# Run the server, for example `just cargo-run --config config.toml`.
[group('cargo')]
cargo-run *args:
    just _cargo run --locked -p mcp-server -- "$@"

# Moves [workspace.package] version by one part (major, minor or patch) and syncs Cargo.lock.
_version-bump part:
    #!/usr/bin/env bash
    set -euo pipefail
    part=$1
    cur="$(sed -n '/^\[workspace.package\]/,/^\[/p' Cargo.toml | grep -m1 '^version' | sed -E 's/.*"([^"]+)".*/\1/')"
    if [[ ! "$cur" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]]; then
      echo "error: [workspace.package] version '$cur' is not a plain X.Y.Z" >&2
      exit 1
    fi
    major="${BASH_REMATCH[1]}"; minor="${BASH_REMATCH[2]}"; patch="${BASH_REMATCH[3]}"
    case "$part" in
      major) major=$((major + 1)); minor=0; patch=0 ;;
      minor) minor=$((minor + 1)); patch=0 ;;
      patch) patch=$((patch + 1)) ;;
      *) echo "error: unknown bump part '$part'" >&2; exit 1 ;;
    esac
    new="${major}.${minor}.${patch}"
    # Rewrite only the first version line inside [workspace.package].
    awk -v new="$new" '
      /^\[/ { inpkg = ($0 == "[workspace.package]") }
      inpkg && /^version[[:space:]]*=/ && !done { sub(/"[^"]*"/, "\"" new "\""); done = 1 }
      { print }
    ' Cargo.toml > Cargo.toml.tmp && mv Cargo.toml.tmp Cargo.toml
    # A stale lock fails --locked builds, so sync member versions without the network.
    just _cargo update --workspace --offline
    echo "[workspace.package] version: ${cur} -> ${new} (Cargo.lock synced)"
    echo "Next: commit it in a pull request to master; merging master into release publishes the version."

# Bump the patch version.
[group('cargo')]
cargo-version-bump-bugfix: (_version-bump "patch")

# Bump the minor version and reset patch.
[group('cargo')]
cargo-version-bump-minor: (_version-bump "minor")

# Bump the major version and reset minor and patch.
[group('cargo')]
cargo-version-bump-major: (_version-bump "major")

[group('docker-cargo')]
docker-cargo-build *args:
    just _docker cargo-build "$@"

# Public builds use upstream Cargo and only files under ci/public/.
_engine +args:
    #!/bin/sh
    set -eu
    engine=${CONTAINER_ENGINE:-$(command -v podman >/dev/null 2>&1 && echo podman || echo docker)}
    command -v "$engine" >/dev/null 2>&1 || { echo "Container engine not found: $engine" >&2; exit 2; }
    exec "$engine" "$@"

[group('public')]
public-build *args:
    sh ci/public/build.sh "$@"

[group('public')]
public-test *args:
    sh ci/public/test.sh "$@"

[group('public')]
public-check:
    sh ci/public/check.sh

# The static server as target/dist/mcp-rs-LABEL-x86_64-linux-musl.tar.gz, built in the public image.
[group('public')]
public-dist label:
    sh ci/public/dist.sh "$1"

[group('public')]
public-runtime-check binary request:
    "$1" --request "$2"

[group('public')]
public-toolchain-build:
    just _engine build --file ci/public/docker/Dockerfile --target toolchain -t "${PUBLIC_TOOLCHAIN_IMAGE:-mcp-rs-toolchain:public}" .

[group('public')]
public-image-build:
    just _engine build --file ci/public/docker/Dockerfile -t "${CONTAINER_IMAGE:-mcp-rs:dev}" .

[group('public')]
public-image-run config_dir data_dir:
    just _engine run --rm -v "$(realpath "$1"):/etc/mcp:ro" -v "$(realpath "$2"):/data:rw" -p 127.0.0.1:8000:8000 "${CONTAINER_IMAGE:-mcp-rs:dev}"
