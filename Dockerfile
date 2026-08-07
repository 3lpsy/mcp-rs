# syntax=docker/dockerfile:1
# One image, every server binary. `mcp-launcher` is the entrypoint: set
# MCP_BIN=mcp-<name> to pick the server, or override the entrypoint with
# /usr/local/bin/mcp-<name> directly.
# CRATES_REGISTRY is an OPTIONAL sparse-index mirror (e.g. a caching/cooldown
# proxy for crates.io); unset = fetch straight from crates.io.
ARG RUST_VERSION=1.95
ARG CHEF_IMAGE=docker.io/lukemathwalker/cargo-chef:latest-rust-${RUST_VERSION}-bookworm
ARG RUNTIME_IMAGE=gcr.io/distroless/cc-debian12:nonroot

FROM ${CHEF_IMAGE} AS chef
WORKDIR /app
ARG CRATES_REGISTRY=""
# Written as a file, and only when set: an empty replace-with is a cargo error.
RUN if [ -n "${CRATES_REGISTRY}" ]; then \
      mkdir -p "${CARGO_HOME:-/usr/local/cargo}" && \
      printf '[source.crates-io]\nreplace-with = "mirror"\n\n[source.mirror]\nregistry = "%s"\n' \
        "${CRATES_REGISTRY}" > "${CARGO_HOME:-/usr/local/cargo}/config.toml" && \
      echo "mcp-rs: crates mirror -> ${CRATES_REGISTRY}"; \
    fi

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
# Dependency layer, cached across source-only changes (cargo-chef).
RUN cargo chef cook --release --locked --recipe-path recipe.json
COPY . .
RUN cargo build --release --locked --workspace \
 && mkdir -p /out \
 && for b in mcp-launcher mcp-filesystem mcp-k8s mcp-litellm mcp-memory \
             mcp-prometheus mcp-searxng mcp-time; do \
      cp "target/release/${b}" /out/ && test -x "/out/${b}" \
        || { echo "error: /out/${b} is not an executable file" >&2; exit 1; }; \
    done

FROM ${RUNTIME_IMAGE}
COPY --from=builder /out/ /usr/local/bin/
ENV MCP_HOST=0.0.0.0 \
    MCP_PORT=8000 \
    RUST_LOG=info
EXPOSE 8000
USER nonroot
ENTRYPOINT ["/usr/local/bin/mcp-launcher"]
