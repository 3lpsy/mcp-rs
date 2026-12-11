# Container image

`just public-image-build` builds this Dockerfile from the repository root.
The Rust build stage runs the root public check/build recipes.
A runtime check exercises the eight unlinked backends on the unified server as UID/GID 777 before the final image is selected.
The final image carries the static mcp-server executable, CA roots and timezone data.
The `dist` stage holds only that executable; `ci/public/dist.sh` exports it.
