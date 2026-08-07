# mcp-rs task runner. Recipes grouped by prefix; `_` helpers up top.
# `just` (no args) lists the public recipes.

# Load the repo-root .env (if present) into every recipe; shell env wins over it.
set dotenv-load := true

# ── Variables ─────────────────────────────────────────────────────────────────

# Crates mirror: explicit knob wins, else derived from SERVICES_ROOT_DOMAIN.
# Empty = fetch from crates.io directly, so public clones build untouched.
services_root := env("SERVICES_ROOT_DOMAIN", "")
crates_index := env("CARGO_REGISTRIES_CHILLED_PROXY_INDEX", if services_root == "" { "" } else { "sparse+https://deps." + services_root + "/crates/index/" })
# Env-assignment prefix for cargo recipes; empty when no mirror is configured.
cargo_env := if crates_index == "" { "" } else { "CARGO_SOURCE_CRATES_IO_REPLACE_WITH=chilled-proxy CARGO_REGISTRIES_CHILLED_PROXY_INDEX=" + crates_index }

# podman if present, else docker. Both accept every flag used below.
engine := env("CONTAINER_ENGINE", `command -v podman >/dev/null 2>&1 && echo podman || echo docker`)

# ── Default ───────────────────────────────────────────────────────────────────

default:
	@just --list

# ── Helpers (`_` — deps of other recipes; hidden from `just --list`) ───────────

_version-bump part:
	#!/usr/bin/env bash
	set -euo pipefail
	part='{{part}}'
	# [workspace.package] version only (deps also have version= lines).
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
	# Sync the member versions in Cargo.lock; a stale lock fails every --locked CI step.
	cargo update --workspace --quiet
	echo "[workspace.package] version: ${cur} -> ${new} (Cargo.lock synced)"
	echo "Next: commit, then 'just ci-tagged-release'."

# ── Formatting / linting / tests ──────────────────────────────────────────────

fmt:
	cargo fmt --all

lint:
	{{cargo_env}} cargo clippy --workspace --all-targets --locked -- -D warnings

test:
	{{cargo_env}} cargo test --workspace --locked

# ── Build ─────────────────────────────────────────────────────────────────────

build:
	{{cargo_env}} cargo build --release --workspace --locked

# Build the (single) image locally: every server plus the MCP_BIN launcher.
image-build:
	{{engine}} build {{ if crates_index != "" { "--build-arg CRATES_REGISTRY=" + crates_index } else { "" } }} -t mcp-rs:dev .

# Smoke-run one server from the local image, e.g. `just image-run mcp-time`.
image-run bin:
	{{engine}} run --rm -e MCP_BIN={{bin}} -e MCP_API_KEYS=dev -p 8000:8000 mcp-rs:dev

# ── Release (ci-*) ────────────────────────────────────────────────────────────

# Push v<version> → docker.yml publishes mcp-rs:<version> + :<major>.<minor>
# to ghcr.io (:latest tracks main).
ci-tagged-release:
	#!/usr/bin/env bash
	set -euo pipefail
	# Bump the workspace version (version-bump-*) and commit before tagging.
	echo "Formatting..."
	cargo fmt --all
	version="$(sed -n '/^\[workspace.package\]/,/^\[/p' Cargo.toml | grep -m1 '^version' | sed -E 's/.*"([^"]+)".*/\1/')"
	tag="v${version}"
	# Tag must point at a clean, pushed commit — CI checks out the tagged ref. Cargo.lock
	# drift is exempt but does NOT ship: CI builds from the COMMITTED lock at the tag.
	if [ -n "$(git status --porcelain -- ':!Cargo.lock')" ]; then
	  echo "error: working tree dirty (besides Cargo.lock); commit or stash before tagging ${tag}" >&2
	  exit 1
	fi
	if git rev-parse -q --verify "refs/tags/${tag}" >/dev/null; then
	  echo "error: tag ${tag} already exists (bump the workspace version first)" >&2
	  exit 1
	fi
	git tag -a "${tag}" -m "Release ${tag}"
	git push origin "${tag}"
	echo "Pushed ${tag} -> CI builds & pushes mcp-rs:${version} (+ :${version%.*}) to ghcr.io"

# ── Version bump (version-bump-*) ─────────────────────────────────────────────
# Bump [workspace.package] in Cargo.toml, then cargo build (refresh lock) + commit + ci-tagged-release.

version-bump-bugfix: (_version-bump "patch")
version-bump-minor: (_version-bump "minor")
version-bump-major: (_version-bump "major")
