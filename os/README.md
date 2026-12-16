# PhysicalAI operating system

`os/` is the Rust workspace for PhysicalAI’s operating system. Its services
handle voice, vision, motion and lighting. They share observations and requests
over the [bus](docs/bus.md). The workspace also includes the skill runtime,
simulator and deployment tools.

To build an app or skill for a robot, start with the [developer guide](../sdk/README.md).

## Repository layout

| Root folder | What you’ll find there |
| --- | --- |
| [`models/`](../models/) | Model files and [training tools](../models/training/). |
| [`os/`](./) | The Rust workspace, runtime services, deployment tools and production tests. |
| [`robots/`](../robots/) | Robot descriptions, hardware guides and the [lamp image builder](../robots/lamp/imager/). |
| [`sdk/`](../sdk/README.md) | Developer tools, client libraries, [examples](../sdk/examples/) and the [skill creator](../sdk/skill-creator/). |
| [`skills/`](../skills/) | Skills bundled with the operating system. |
| [`team/`](../team/) | [Project goals](../team/goals/Goals.md) and [builder roles](../team/builders/). |

Inside `os/`, [`Cargo.toml`](Cargo.toml) lists the workspace members.
Start in [`crates/`](crates/) for Rust code or [`deploy/`](deploy/) for service
units and settings. Build and test tools live in [`tools/`](tools/) and test
data in [`fixtures/`](fixtures/). The [documentation](docs/) includes the
[installation guide](docs/install.md) and architecture notes.
The [script helper](crates/tasks/script-helper/README.md) supports skills the robot writes. New projects start with
the developer kit in [`sdk/`](../sdk/README.md) at the repository root.

Each robot has two files in `robots/<id>/`.

- `robot.toml` declares the parts, devices and limits the programs use.
- `ROBOT.md` tells the brain what kind of robot it controls and how it behaves.

Read the [architecture](docs/architecture.md) to follow a signal from
sensing to action. The [brain guide](docs/brain.md) explains how the
robot makes decisions. The [joining guide](docs/joining.md) covers
the team’s review and release process.

<a id="build-and-check"></a>

## Build and test

Install Rust with rustup. For native builds on Debian or Ubuntu, install
`build-essential`, `pkg-config`, `clang`, `libclang-dev` and `libasound2-dev`.
From the repository root, enter the workspace so rustup uses its
[pinned toolchain](rust-toolchain.toml).

```sh
cd os
cargo build --workspace --locked
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

To build and test one package, run these commands from `os/`.

```sh
cargo build --locked -p pai-body
cargo test --locked -p pai-body --lib
```

Run portable tests on macOS. Verify device behavior on Linux ARM64 hardware.

The Linux Clippy workflow explicitly runs `cargo +1.96.0 fmt --all --check`
before Clippy. Installing rustfmt or passing the ARM64 tests alone does not
establish that Linux formatting was checked.

## Current components

Cargo packages and programs under `os/crates/` generally use `pai-`.
For example, `cargo build -p pai-voice` produces `target/debug/pai-voice`.
The `pai-update` package still builds `lamp-update`.

| Package | Responsibility |
| --- | --- |
| [`pai-turn-owner`](crates/turn-owner/) | Tracks which turn owns an output and when that permission expires or is cancelled. |
| [`pai-ipc`](crates/ipc/) | Exchanges Unix datagrams between services and measures control latency. |
| [`pai-audio`](crates/audio/) | Processes sound in 10 ms blocks, cancels echo and manages ALSA capture and playback. |
| [`pai-ring`](crates/ring/) | Encodes frames for the light ring and checks brightness and ownership before SPI writes. |
| [`pai-camera`](crates/camera/) | Captures V4L2 frames and controls access to the latest frame. |
| [`pai-body`](crates/body/) | Applies calibration and motion limits to the lamp’s five servos. |
| [`pai-environment`](crates/environment/) | Tracks the latest sensor values and indicates which readings are fresh. |
| [`pai-sound-fixtures`](crates/sound-fixtures/) | Builds repeatable desk recordings from cached voices and noise mixes. |
| [`pai-gemini`](crates/gemini/) | Exchanges audio and events with Gemini Live over a WebSocket. |
| [`pai-voice`](crates/voice/) | Coordinates listening, replies, playback and interruptions. |
| [`pai-observer`](crates/observer/) | Records room audio on a Mac and checks microphone access and speaker playback. |
| [`pai-voice-eval`](crates/voice-eval/) | Runs [conversation evaluations](docs/voice-eval.md) and records each attempt. |
| [`pai-station`](crates/station/) | Uses the [station matrices](crates/station/production/), self-test results and operator answers to produce a [production test verdict](docs/production-testing.md). |
| [`pai-peek`](crates/peek/) | Shows the owner a local [timeline](docs/peek.md) of words heard and spoken. |

See the [directed runtime](docs/live-runtime.md),
[conversation/ring ownership](docs/ring-choreography.md),
[input admission](docs/input-admission.md),
[room observer](docs/room-observer.md), [motor contract](docs/motor-runtime.md),
[environmental snapshots](docs/environment-snapshots.md), and
[native component qualification](docs/component-qualification.md) for
frozen-source checks and measurements. Component tests do not establish
end-to-end conversation, acoustic latency,
addressee accuracy, physical privacy controls or motor safety.

## Reusable qualification tools

Run these commands from `os/`.

```sh
cargo run -p pai-sound-fixtures -- render .cache/acoustic .cache/render-first.json
cargo run -p pai-sound-fixtures -- verify .cache/acoustic
cargo run --release -p pai-ipc --bin pai-ipc-probe -- --samples 1000
cargo run --release -p pai-audio -- bench-aec 6000
cargo run -p pai-voice-eval -- fake-run --out NEW_RUN_DIRECTORY
```

Keep `.cache/acoustic/` when cleaning build output. Rendering uses installed Mac
voices and reuses verified audio; it does not require cloud TTS or an LLM.
Use a new report path for every render. The IPC probe measures control roundtrip
between processes with a separate saturated bulk queue. The audio benchmark
measures synthetic DSP processing and signal integrity. The voice-eval fake run
simulates the directed turn policy against declared stimuli. None of these is an
acoustic speech-to-answer measurement or a completed live Lamp test.
