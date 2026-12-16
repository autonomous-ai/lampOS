# syntax=docker/dockerfile:1.7
# The virtual lamp in a container (sim-2, 30 Nov): the lamp's four parts, built in release, plus Node and the try-it page,
# so a team on a Mac or a Linux laptop runs ONE command and has a lamp, its 3D page and a door for its own program.
#   build (from the repository root):  docker build -f os/tools/virtual-lamp/Dockerfile -t lampos-virtual .
#   run:                               os/tools/virtual-lamp-docker.sh   (it sets the ports, the folder and the user)
# The first build is 20 to 25 minutes (lamp-control pulls in the voice crate). The cargo layer sees only what cargo compiles (the workspace files, crates/ and the few
# folders the crates embed), and the cargo registry and target are cache mounts, so a change to the page, the scripts, the docs or the SDK does not touch it, and a change to
# one crate rebuilds that crate and what depends on it. Multi-arch (linux/amd64, linux/arm64): build each natively, never under QEMU.
ARG RUST_VERSION=1.96.0
ARG NODE_VERSION=24.22.2

FROM node:${NODE_VERSION}-bookworm-slim AS node

# The SDK with its one dependency (ws), installed once here so the runtime image needs no npm.
FROM node:${NODE_VERSION}-bookworm-slim AS sdk
WORKDIR /sdk
COPY os/tools/sim-control/package.json ./
RUN npm install --omit=dev --omit=optional --no-audit --no-fund
COPY os/tools/sim-control/ ./

# The MuJoCo body's lamp model (`--body mujoco`, tools/mujoco): built from the CAD once here, with the build-only packages (trimesh, scipy ...) left behind.
FROM debian:bookworm-slim AS mujoco-model
RUN apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends python3 python3-venv ca-certificates \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY os/tools/mujoco/ ./os/tools/mujoco/
COPY os/docs/lamp.model.json ./os/docs/lamp.model.json
COPY robots/lamp/hardware/cad/glb/lamp.glb ./robots/lamp/hardware/cad/glb/lamp.glb
RUN python3 -m venv /venv-build \
 && /venv-build/bin/pip install --no-cache-dir -r os/tools/mujoco/requirements-build.txt \
 && /venv-build/bin/python os/tools/mujoco/lamp/build_assets.py --out /model

# OpenClaw, the lamp's own agent, as lamp-update leaves it (crates/update/src/openclaw_install.rs): Node 24.22.2 and the package tree of its shipped lockfile
# (openclaw and the SearXNG plugin at 2026.11.2, `npm ci --ignore-scripts`), under the product's own folder names. The package step is finished once here.
FROM node:${NODE_VERSION}-bookworm-slim AS openclaw
WORKDIR /var/lib/pai-openclaw/npm
COPY os/crates/update/openclaw/package.json os/crates/update/openclaw/package-lock.json ./
RUN npm ci --ignore-scripts --no-audit --no-fund \
 && HOME=/tmp OPENCLAW_STATE_DIR=/tmp/openclaw-state ./node_modules/.bin/openclaw --version

FROM rust:${RUST_VERSION}-bookworm AS sources
RUN apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends clang libclang-dev libasound2-dev pkg-config ca-certificates \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /src/os
# What cargo reads, and nothing else: the workspace files, the vendored and patched crates, the crates, and the folders the crates embed with include_str!
# (deploy/, skills/ and sdk/product/ for lamp-update, docs/lamp.model.json, docs/skill-format.md, the Python SDK's sources and README, the reach map and sound code of the twin).
# The page, the scripts, the other docs and the rest of the SDK are copied in later layers, so changing them leaves this one alone. A file a crate embeds that is not
# listed here is a build error ("couldn't read ..."): add it here.
COPY os/Cargo.toml os/Cargo.lock os/rust-toolchain.toml ./
COPY os/.cargo ./.cargo
COPY os/vendor ./vendor
COPY os/third_party ./third_party
COPY os/deploy ./deploy
COPY skills /src/skills
COPY os/docs/lamp.model.json os/docs/skill-format.md os/docs/rules.md ./docs/
COPY os/crates ./crates
# lamp-policy includes its checked-in local weights (include_bytes!).
COPY models/policy/local-weights.json /src/models/policy/local-weights.json
# The developer kit's bridge (sdk/bridge, a workspace member), and what its build.rs puts into it: the Mirror page, and the lamp's Python library for the
# programs deployed to the lamp (without the library a deploy is refused).
COPY sdk/bridge /src/sdk/bridge
COPY sdk/apps/mirror/dist /src/sdk/apps/mirror/dist
COPY sdk/python/pyproject.toml /src/sdk/python/pyproject.toml
COPY sdk/python/src/pai /src/sdk/python/src/pai
COPY sdk/python/vendor/websockets /src/sdk/python/vendor/websockets
# lamp-update's lib includes sdk/product/lifecycle.rs (include!), so the folder is read by every build that links lamp-update.
COPY sdk/product /src/sdk/product

# The smaller robot shares the twin's sources, not its always-on lamp hardware.
# Build these two drivers only here, never into the product or published image.
FROM sources AS robot-build
COPY os/tools/virtual-lamp/robot/robot-parts.rs crates/robot-file/src/bin/robot-parts.rs
COPY os/tools/virtual-lamp/robot/robot-voice.rs crates/sim/src/bin/robot-voice.rs
ARG JOBS=2
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked -j "$JOBS" \
      -p pai-robot-file -p pai-sim -p pai-health -p pai-ears -p pai-skills \
      --bin robot-parts --bin robot-voice --bin pai-health --bin pai-ears --bin pai-skills \
 && mkdir /out && cp target/debug/robot-parts target/debug/robot-voice target/debug/pai-health \
      target/debug/pai-ears target/debug/pai-skills /out/

FROM node AS robot-test
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends libasound2 systemd \
 && mkdir -p /etc/pai/parts /robot && chown node /etc/pai/parts /robot && chmod 700 /robot
COPY --from=robot-build /out/ /usr/local/bin/
COPY skills/ /opt/skills/
COPY os/deploy/product/ /opt/product/
COPY os/tools/virtual-lamp/think-standin.mjs /opt/
COPY os/tools/virtual-lamp/robot/voice-ears/ /etc/pai/
COPY os/tools/virtual-lamp/robot/robot.mjs /opt/
WORKDIR /robot
USER node
ENTRYPOINT ["node", "/opt/robot.mjs"]

FROM sources AS builder
# lamp-voice with `sim-paths`: take a look's still and the eyes' camera/image frame are under the lamp's own /run in its folder (LAMP_SIM_RUN_DIR, lamp-sim's
# eyes.rs): the voice runs as `lamp` here, which can't make /run/pai-voice. A product build never has it.
# Two rustc at a time fit Docker Desktop's default 6 GB (four ran out of memory); the launcher picks from the memory Docker has.
# The target folder is a build cache that outlives this layer, and cargo trusts file times: a source COPY'd with an older time than the cache's objects would be taken as
# built (a stale lamp-sim library under a new main). So a file whose CONTENT changed since the last build in this cache gets a new time, and no other: the sums of every
# input are kept in the cache (target/.src.sum), and only what differs from them is touched. With no sums yet (a cache from before, or a new one) everything is touched.
ARG JOBS=2
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/os/target \
    for m in $(awk '/^members *=/{f=1} f{print} f && /\]/{exit}' Cargo.toml | grep -o '"[^"]*"' | tr -d '"'); do \
      [ -f "$m/Cargo.toml" ] || { echo "the workspace member $m is not in this layer: add it to the COPY list above (the cargo layer holds only what cargo reads)" >&2; exit 1; }; \
    done \
 && find crates ../sdk deploy ../skills docs ../models vendor third_party .cargo -type f -print0 | xargs -0 sha256sum | LC_ALL=C sort > /tmp/src.sum \
 && if [ -f target/.src.sum ]; then \
      LC_ALL=C comm -13 target/.src.sum /tmp/src.sum | sed 's/^[0-9a-f]\{64\}  //' | tr '\n' '\0' | xargs -0 -r touch; \
    else \
      find crates ../sdk deploy ../skills docs ../models vendor third_party .cargo -type f -exec touch {} +; \
    fi \
 && CARGO_BUILD_JOBS="$JOBS" cargo build --release --locked -p pai-sim -p pai-body -p pai-control -p pai-skills -p pai-voice -p pai-controls -p pai-memory -p pai-tasks -p lamp-bridge -p pai-actions -p pai-schedule -p pai-expression --features pai-voice/sim-paths \
 && CARGO_BUILD_JOBS="$JOBS" cargo build --release --locked -p pai-cloud --example forwarder \
 && CARGO_BUILD_JOBS="$JOBS" cargo build --release --locked -p pai-phonon -p pai-same-voice -p pai-policy \
 && cp /tmp/src.sum target/.src.sum \
 && mkdir -p /out \
 && for part in pai-sim pai-body pai-control pai-skills pai-voice pai-controls pai-memory pai-tasks pai-actions pai-schedule pai-bridge pai-expression; do install -m 0755 "target/release/$part" /out/; done \
 && install -m 0755 target/release/examples/forwarder /out/lamp-forwarder \
 && install -m 0755 target/release/pai-phonon /out/pai-phonon \
 && install -m 0755 target/release/pai-same-voice /out/pai-same-voice \
 && install -m 0755 target/release/pai-policy /out/pai-policy \
 && strip /out/*

# TWO IMAGES (8 Dec): `lite`, the default, and `full` (--target full). Both start from `common`.
FROM debian:bookworm-slim AS common
LABEL ai.autonomous.sim.layout="pai"
# libasound2: lamp-sim links it; no sound device is opened unless the lamp is asked to.
# python3 and libosmesa6 are for `--body mujoco`: MuJoCo's head camera renders in software (OSMesa) here, no GPU needed.
RUN apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends libasound2 ca-certificates python3 python3-venv libosmesa6 tzdata \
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
# The rigged CAD sits where the page looks for it, so no Git LFS is needed on the laptop.
COPY robots/lamp/hardware/cad/glb/lamp.glb /opt/lampos/robots/lamp/hardware/cad/glb/lamp.glb
# The MuJoCo body (tools/mujoco: the world and the lamp model) with its python (the run set of packages only) and the model built above.
COPY os/tools/mujoco/requirements.txt /tmp/mujoco-requirements.txt
RUN python3 -m venv /opt/mujoco-venv && /opt/mujoco-venv/bin/pip install --no-cache-dir -r /tmp/mujoco-requirements.txt && rm /tmp/mujoco-requirements.txt
COPY os/tools/mujoco/ /opt/lampos/lampOS/tools/mujoco/
# The lamp's built-in skills (a lamp has every core skill installed in /var/lib/pai/skills); the entrypoint puts them in the lamp's skills folder.
COPY skills/ /opt/lampos/builtin-skills/
# The Python SDK (the `lamp` command), in a venv of its own. `full` adds lamp-mcp to it.
COPY os/crates/tasks/script-helper /tmp/lampos-sdk/python
RUN python3 -m venv /opt/lampmcp-venv && /opt/lampmcp-venv/bin/pip install --no-cache-dir /tmp/lampos-sdk/python && rm -rf /tmp/lampos-sdk
COPY --from=mujoco-model /model/ /opt/lampos/lampOS/tools/mujoco/lamp/build/
# The folders the lamp's agent writes (state, the forwarder's token, lamp-tasks' store), open to whichever user the container runs as: there is no `lampos`
# user here, one user runs it all.
RUN mkdir -p /var/lib/pai-openclaw/state /var/lib/pai-cloud /var/lib/pai-tasks \
 && chmod 0777 /var/lib/pai-openclaw /var/lib/pai-openclaw/state /var/lib/pai-cloud /var/lib/pai-tasks
# lamp-tasks insists on a Harness program (--harness, a regular root-owned executable nobody else can write) even with no Harness: this stub says nothing is signed in, so the
# lamp is its own target and OpenClaw is spoken to directly (docs/tasks.md, #6407).
RUN printf '%s\n' '#!/bin/sh' '# stand-in for Harness in the virtual lamp: nothing is installed or signed in' 'echo harness-stub' 'exit 0' > /usr/local/bin/harness \
 && chmod 0755 /usr/local/bin/harness
# The folders the lamp's own services keep their state in (/var/lib/pai/voice: the speech cache, the task news told, the history marks; consent, skills, light ...): on a lamp
# they are root's, in a container the services run as whichever user the launcher chose, and without them open to it each start logged "not kept: Permission denied" lines
# and kept nothing (the speech cache, 3 Dec; the task news told, sim-1). Open as the folders above are (one user runs it all here).
RUN mkdir -p /var/lib/pai/voice/tts-cache /var/lib/pai/consent && chmod 0777 /var/lib/pai /var/lib/pai/voice /var/lib/pai/voice/tts-cache /var/lib/pai/consent
# A skill's `run` step (docs/tasks.md, "No fence in the virtual lamp"): the SDK a script imports, where a lamp keeps it, and lamp-control's
# runtime folder, a link into the lamp's own folder as the others below.
COPY os/crates/tasks/script-helper/src/lampos /usr/local/lib/pai/sdk-python/lampos
COPY os/crates/tasks/script-helper/runtime/websockets /usr/local/lib/pai/sdk-python/websockets
# Unfenced virtual runs get the same file-only alias as the product fences.
RUN ln -s /tmp/lampos-run-control /run/pai-control \
 && mkdir /run/lampos-control \
 && ln -s /run/pai-control/control.sock /run/lampos-control/control.sock
# The lamp's own zone: its parts read /etc/localtime, never TZ, so the entrypoint points this link at the zone the launcher gave (quiet hours then
# follow your clock, as on a lamp that was set up).
RUN ln -sfn /tmp/lampos-localtime /etc/localtime
# The SDK and the try-it page come after every step that installs something (the venvs, OpenClaw), so a change to the page re-runs none of them.
COPY --from=sdk /sdk /opt/lampos/lampOS/tools/sim-control
COPY os/crates/sim/src/audio.mjs /opt/lampos/lampOS/crates/sim/src/audio.mjs
COPY os/tools/virtual-lamp/entrypoint.sh /usr/local/bin/lamp-container
COPY os/tools/virtual-lamp/pair.mjs /opt/lampos/lampOS/tools/virtual-lamp/pair.mjs
COPY os/tools/virtual-lamp/door-relay.mjs /opt/lampos/lampOS/tools/virtual-lamp/door-relay.mjs
COPY os/tools/virtual-lamp/who-standin.mjs /opt/lampos/lampOS/tools/virtual-lamp/who-standin.mjs
COPY os/tools/virtual-lamp/think-standin.mjs /opt/lampos/lampOS/tools/virtual-lamp/think-standin.mjs
# lamp-expression's catalogue, where its unit reads it.
COPY os/deploy/product/settings/expression.json /etc/pai/expression/expression.json
# The developer kit as on a lamp: this IMAGE's copy of the switch (lamp_msgs::kit reads root's file: lamp-tasks binds its think socket by it), and each part's
# socket under /run where a program written for a lamp looks, and the eyes' folder for camera/image's file (/run/pai-eyes-image, where the bridge takes the
# camera's frames from). The links lead to the folder the entrypoint makes; /run/pai-tasks is a real folder (lamp-tasks binds think.sock only in a private
# one: the launcher mounts it).
RUN install -d -m 0755 /etc/systemd/system/pai-control.service.d /run/pai-tasks \
 && printf '[Service]\nEnvironment=PAI_CONTROL=on\n' > /etc/systemd/system/pai-control.service.d/developer.conf \
 && chmod 0644 /etc/systemd/system/pai-control.service.d/developer.conf \
 && for part in say body actions skills schedule memory eyes eyes-image; do ln -s "/tmp/lampos-kit/lampos-$part" "/run/pai-$part"; done
RUN chmod 0755 /usr/local/bin/lamp-container
USER lamp
# HOME is the lamp's folder root and the keys store's (`lamp-sim keys set relay` writes ~/.config/lampos/voice-keys.toml: mount a folder of yours there).
ENV LAMPOS_CONTAINER=1 HOME=/home/lamp MUJOCO_GL=osmesa
# The door (the SDK, lamp-mcp, OpenClaw) and the page. Publish them on 127.0.0.1 only: -p 127.0.0.1:7731:7731.
EXPOSE 7731 8737
ENTRYPOINT ["/usr/local/bin/lamp-container"]

# `full`: lite plus the lamp's own agent, OpenClaw (it starts only on a lamp with a relay key), and lamp-mcp, its way to the lamp.
FROM common AS full
USER root
# OpenClaw under the product's paths (lamp-tasks and the gateway name them): the package tree, and Node where OpenClaw's PATH has it: the image's own node,
# the same version, not a second copy.
COPY --from=openclaw /var/lib/pai-openclaw /var/lib/pai-openclaw
COPY --from=openclaw /usr/local/include/node/node_version.h /var/lib/pai-openclaw/node/include/node/node_version.h
RUN mkdir -p /var/lib/pai-openclaw/node/bin /var/lib/pai-openclaw/state \
 && ln -s /usr/local/bin/node /var/lib/pai-openclaw/node/bin/node \
 && chmod 0777 /var/lib/pai-openclaw /var/lib/pai-openclaw/state
# Install the same kit, Mirror assets and MCP server as the native agent.
COPY sdk/python /tmp/lampos-sdk/python
COPY sdk/apps/mirror/dist /tmp/lampos-sdk/python/mirror-dist
COPY sdk/mcp /tmp/lampos-sdk/mcp
RUN /opt/lampmcp-venv/bin/pip install --no-cache-dir /tmp/lampos-sdk/python /tmp/lampos-sdk/mcp && rm -rf /tmp/lampos-sdk
USER lamp

# The default (a plain `docker build`), last so that it is: no agent.
FROM common AS lite
