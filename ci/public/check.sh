#!/bin/sh
set -eu
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked --keep-going -- -D warnings
exec sh ci/public/test.sh
