#!/bin/sh
set -eu
exec cargo test --workspace --locked --no-fail-fast "$@"
