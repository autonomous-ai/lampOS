# syntax=docker/dockerfile:1.7
# The virtual lamp in a container (sim-2, 30 Nov): the lamp's four parts, built in release, plus Node and the try-it page,
# so a team on a Mac or a Linux laptop runs ONE command and has a lamp, its 3D page and a door for its own program.
#   build (from the repository root):  docker build -f lampOS/tools/virtual-lamp/Dockerfile -t lampos-virtual .
#   run:                               lampOS/tools/virtual-lamp-docker.sh   (it sets the ports, the folder and the user)
# The first build is 20 to 25 minutes (lamp-control pulls in the voice crate); the cargo registry and target are cache
# mounts, so a rebuild after a change is minutes. Multi-arch (linux/amd64, linux/arm64): build each natively, never under QEMU.
ARG RUST_VERSION=1.96.0
ARG NODE_VERSION=24

FROM node:${NODE_VERSION}-bookworm-slim AS node

# The SDK with its one dependency (ws), installed once here so the runtime image needs no npm.
FROM node:${NODE_VERSION}-bookworm-slim AS sdk
WORKDIR /sdk
COPY lampOS/sdk/js/ ./
RUN npm install --omit=dev --omit=optional --no-audit --no-fund

FROM rust:${RUST_VERSION}-bookworm AS builder
RUN apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends clang libclang-dev libasound2-dev pkg-config ca-certificates \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY lampOS/ ./lampOS/
ARG JOBS=4
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/lampOS/target \
    cd lampOS \
 && CARGO_BUILD_JOBS="$JOBS" cargo build --release --locked -p lamp-sim -p lamp-body -p lamp-control -p lamp-skills -p lamp-voice -p lamp-controls \
 && mkdir -p /out \
 && for part in lamp-sim lamp-body lamp-control lamp-skills lamp-voice lamp-controls; do install -m 0755 "target/release/$part" /out/; done

FROM debian:bookworm-slim
# libasound2: lamp-sim links it; no sound device is opened unless the lamp is asked to.
RUN apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends libasound2 ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --uid 1000 --create-home --shell /bin/bash lamp \
 && mkdir -p /home/lamp/.config/lampos
# lamp-voice's start asks /usr/bin/systemctl whether the lamp's legacy services (hal, os-server, led-*) still own the device, and refuses
# without one. A container has no systemd and none of those units: this stand-in answers `is-active` as an absent unit does (exit 3) and
# nothing else, so the guard passes for the one reason it can be true here.
RUN printf '%s\n' '#!/bin/sh' '# stand-in systemctl for the lamp container: no systemd here, so no unit is active' \
      'case "$1" in is-active) exit 3 ;; *) echo "systemctl: no systemd in this container" >&2; exit 1 ;; esac' > /usr/bin/systemctl \
 && chmod 0755 /usr/bin/systemctl
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=builder /out/ /usr/local/bin/
# The SDK and the try-it page; the rigged CAD sits where the page looks for it, so no Git LFS is needed on the laptop.
COPY --from=sdk /sdk /opt/lampos/lampOS/sdk/js
COPY robots/lamp/hardware/cad/glb/lamp.glb /opt/lampos/robots/lamp/hardware/cad/glb/lamp.glb
COPY lampOS/tools/virtual-lamp/entrypoint.sh /usr/local/bin/lamp-container
COPY lampOS/tools/virtual-lamp/pair-host.mjs /opt/lampos/lampOS/tools/virtual-lamp/pair-host.mjs
RUN chmod 0755 /usr/local/bin/lamp-container
USER lamp
# HOME is the lamp's folder root and the keys store's (`lamp-sim keys set relay` writes ~/.config/lampos/voice-keys.toml: mount a folder of yours there).
ENV LAMPOS_CONTAINER=1 HOME=/home/lamp
# The door (the SDK, lamp-mcp, OpenClaw) and the page. Publish them on 127.0.0.1 only: -p 127.0.0.1:7731:7731.
EXPOSE 7731 8737
ENTRYPOINT ["/usr/local/bin/lamp-container"]
