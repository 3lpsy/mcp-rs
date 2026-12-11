# syntax=docker/dockerfile:1
ARG RUST_VERSION=1.99.1
ARG BUILD_IMAGE=docker.io/library/rust:${RUST_VERSION}-alpine3.24
ARG RUNTIME_IMAGE=docker.io/library/alpine:3.24.3

FROM ${BUILD_IMAGE} AS toolchain
RUN apk add --no-cache ca-certificates tzdata just tar curl
RUN rustc --version | grep -q '^rustc 1.99.1 ' \
    && rustup component add rustfmt clippy --toolchain 1.99.1 \
    && rustup target add wasm32-unknown-unknown --toolchain 1.99.1 \
    && cargo install --locked wasm-bindgen-cli --version 0.2.125

FROM toolchain AS builder
WORKDIR /source
COPY Cargo.toml Cargo.lock rust-toolchain.toml clippy.toml justfile ./
COPY crates ./crates
COPY webui ./webui
COPY tests ./tests
COPY ci/public ./ci/public
RUN just public-check && just public-build
RUN mkdir -p /out/bin /out/check \
    && cp target/public/mcp-server /out/bin/ \
    && cp target/release/mcp-packaged-server-check /out/check/

FROM scratch AS dist
COPY --from=builder /out/bin/ /

FROM ${RUNTIME_IMAGE} AS runtime
ARG VERSION=dev
ARG REVISION=unknown
RUN apk add --no-cache ca-certificates tzdata && mkdir -p /var/empty
COPY --from=builder /out/bin/ /usr/local/bin/
LABEL org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.revision="${REVISION}"
ENV PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
WORKDIR /var/empty
EXPOSE 8000
USER 777:777
ENTRYPOINT ["/usr/local/bin/mcp-server"]

FROM runtime AS runtime-check
USER root
RUN apk add --no-cache just && mkdir -m 0700 /tmp/mcp-check && chown 777:777 /tmp/mcp-check
COPY --from=builder /out/check/mcp-packaged-server-check /tmp/mcp-packaged-server-check
COPY ci/public/runtime-check.json /tmp/runtime-check.json
COPY justfile /source/justfile
WORKDIR /source
USER 777:777
RUN just public-runtime-check /tmp/mcp-packaged-server-check /tmp/runtime-check.json

FROM runtime AS final
COPY --from=runtime-check /tmp/mcp-check/results.json /usr/share/mcp-runtime-verified
