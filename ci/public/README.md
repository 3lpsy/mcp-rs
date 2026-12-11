# Public builds

These scripts use only public inputs: the upstream Rust toolchain, crates.io and public base
images. Run them from the repository root, directly or through the `public-*` recipes.

| Script | Recipe | Builds |
| --- | --- | --- |
| `build.sh` | `just public-build` | The self-contained server in `target/public/mcp-server` and the CI-only packaged check in `target/release/` |
| `test.sh` | `just public-test` | Runs the unit and black-box server tests |
| `check.sh` | `just public-check` | Formatting, Clippy with `-D warnings`, then the tests |
| `dist.sh LABEL` | `just public-dist LABEL` | `target/dist/mcp-rs-LABEL-x86_64-linux-musl.tar.gz`: the standalone server from the image build |
| `docker/Dockerfile` | `just public-image-build` | The Alpine image with the unified server; its build runs `check.sh`, `build.sh` and the packaged runtime check |

`CONTAINER_ENGINE` selects Docker or Podman; `CONTAINER_IMAGE` names the image tag.
`public-toolchain-build` builds the Dockerfile's toolchain stage alone, tagged by
`PUBLIC_TOOLCHAIN_IMAGE`. `runtime-check.json` is the request the image's runtime check runs.

`.github/workflows/build.yml` runs these on GitHub. Pushes to `main` and pull requests build
the image and the archive. A `v*` tag pushes the image to `ghcr.io/<owner>/mcp-rs` as
`X.Y.Z`, `X.Y` and `latest`, and attaches the archive and `SHA256SUMS` to the GitHub release.
Nothing is signed.

Building the standalone executable requires the wasm32-unknown-unknown target, wasm-bindgen CLI 0.2.125 GNU tar and curl. The Docker toolchain installs them. `webui/logging/fetch-rum-sdk.sh` fetches the browser monitoring package from the public npm registry and checks it and its two original assets against `webui/logging/rum-sdk.toml`.
