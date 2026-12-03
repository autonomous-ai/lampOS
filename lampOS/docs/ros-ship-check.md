# Shipping a ROS-style app to a real lamp: the check, by hand

What `scripts/ship-check.sh` of the app template must prove for an app with the `bus` grant (the example is `sdk/examples/ros-hello`), run once on the fake lamp to be sure each command exists and says what is written here. On a real lamp the build must have the ROS layer on (`LAMP_CONTROL_ROS=on`) and installed apps on (`LAMP_STORE_APPS=on`, else a push is refused); with it off, `ros` is refused `off` at the door and every step below that uses the layer fails with that one word.

Setup: `LAMPOS_HOME` a folder of your own, paired with the lamp, with the grants `skills`, `bus`, `light` (and `look` to see presence).

| step | command | expected |
|---|---|---|
| 0 hello | `lamp hello` | grants include `skills` and `bus`; stop with a clear word if either is missing |
| 1 check | `lamp app check sdk/examples/ros-hello` | `ok, an app (format 2)` (two warnings: README.md and tests/ are not packed) |
| 2 pack | `lamp app pack sdk/examples/ros-hello -o ros-hello.tar` | `ros-hello 1.0.0, N bytes, sha256 ... (unsigned)` |
| 3 push | `lamp app push ros-hello.tar` | `ros-hello 1.0.0 pushed, running` (`app.push` is 1 each 10 s and 20 an hour) |
| 4 list | `lamp app list` | `ros-hello  1.0.0  running` |
| 5 ros | `lamp ls`; `lamp call light/request '{"light":{"on":true,"colour":"warm","level":1},"for_ms":500}'`; `lamp hz room/presence --seconds 3` | topics and services are the allow-list's only (no `voice/heard`, no `memory/*`); the call answers `sent: true` (or `sent: false` with why, as when the lamp is private); the flat `{"colour","level"}` fails with `light is {on, colour, level}`; the rate is about 1 a second on a lamp (the layer repeats the few state topics) |
| 6 latency | `python sdk/python/examples/ros_latency.py --runs 10` | a table of connect, first_msg, gap_max, service, readback (ms); `--speak` only if the lamp may talk |
| 7 update | change `"version"` to `1.0.1` in a copy, then `lamp app push COPY` | `1.0.1 pushed, replacing the one before, running`; `lamp app list` says 1.0.1 |
| 8 remove | `lamp app remove ros-hello`; `lamp app list` | `ros-hello removed`; the list is empty of it |
| 9 no-grant | a copy whose `app.json` names a grant this pairing lacks (e.g. `camera`): `lamp app push COPY` | refused `no_grant`; and, for the layer itself, the same with a pairing that lacks `bus` and a manifest that names it |

What the app does is not the check (it nods when someone comes back and says one goodbye after a long sitting); that is `sdk/examples/ros-hello/tests`. To see it work on the lamp, walk away from the desk for a minute and come back, or `lamp echo body/gesture` while someone does.

Run on `lamp fake --ros` for this page: steps 0 to 5, 7 and 8 gave the lines above (`lamp hz` said `no new messages`: the fake does not repeat presence), step 6 gave its table, step 9 was not run (the fake takes the manifest's grants as the pairing's: `lamp app check` accepted `camera` for it). Steps on a real lamp: not yet run.
