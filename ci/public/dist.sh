#!/bin/sh
# Packages the static server the public Dockerfile builds as
# target/dist/mcp-rs-<label>-x86_64-linux-musl.tar.gz; CONTAINER_ENGINE picks docker or podman.
set -eu
label=${1:?usage: ci/public/dist.sh <label, such as v1.2.3>}
case $label in *[!A-Za-z0-9._-]*) echo "invalid label: $label" >&2; exit 2 ;; esac
name=mcp-rs-$label-x86_64-linux-musl
stage=target/dist/$name
rm -rf "$stage" "$stage.tar.gz"
mkdir -p "$stage"
"${CONTAINER_ENGINE:-docker}" build --file ci/public/docker/Dockerfile --target dist \
  --output "type=local,dest=$stage" .
cp LICENSE "$stage/"
tar -czf "$stage.tar.gz" -C target/dist "$name"
rm -rf "$stage"
