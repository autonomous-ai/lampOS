# Kit changelog: which version has what

`lm --version` says yours. The [start page](README.md#1-set-up)'s install line is the version to use.

| You want | First published kit |
|---|---|
| `lm sim --background` and `lm sim stop` | not released yet (0.1.61) |
| `lm echo --count`; `lm login` with no one to type | not released yet (0.1.60) |
| `lm ros2` (the lamp in ROS 2) | not released yet (0.1.59) |
| `lm mcp` (the lamp as tools for an agent) | not released yet (0.1.58) |
| `lm app`, `lm login`, `lm logout` | 0.1.56 |
| `lm info`, `lamp.api`, every topic and service in `lm sim` | 0.1.54 |
| `lm hello`, `start.sh` | 0.1.53 |
| `lm echo --seconds`, `lm mirror` on `lm sim` | 0.1.50 |
| `say` for think fast and think slow | 0.1.48 |
| `lm deploy` takes the library along to an older lamp | 0.1.46 |

## 0.1.61 · not released yet

- `lm sim --background` and `lm sim stop`, on a fixed port.
- The simulated lamp takes `light/command` and is at rest for `lm doctor`.

## 0.1.60 · not released yet

- `lm echo --count N` ends after N messages.
- `lm login` with no one to type the email or the code says what to give, with no traceback.

## 0.1.59 · not released yet

- `lm ros2`: the lamp's topics and services in ROS 2, on this computer only unless `--lan`.

## 0.1.58 · not released yet

- `lm mcp`: the lamp as MCP tools, looking only unless allowed.

## 0.1.57 · 8 December 2026

- `lm info` and the coverage tool name the fields a message has.

## 0.1.56 · 8 December 2026

- `lm app`, `lm login` and `lm logout`: your app to the Store (made as 0.1.55, which was not published).
- The catalog keeps its backticks.

## 0.1.54 · 7 December 2026

- A generated catalog of every topic and service: `lm info NAME`, `lamp.api`.
- `lm sim` has every topic and answers every service.

## 0.1.53 · 7 December 2026

- `lm hello` finds your lamp on the network and nods it; `start.sh` gets there from nothing.

## 0.1.50 and 0.1.51 · 3 December 2026

- Mirror comes with the kit, so `lm mirror` shows `lm sim` in 3D; `lm echo --seconds`.

## 0.1.46 to 0.1.49 · 3 December 2026

- `lm deploy` takes the library along to a lamp whose library is older (0.1.46).
- Think fast and think slow say the answer only with `say`; the lamp as a plain argument (0.1.48).
- `lm sim` holds moves to the lamp's reach and runs a deployed program with the library alone (0.1.49).

Earlier: see the repository's history.
