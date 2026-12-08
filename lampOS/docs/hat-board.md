# HAT board selection

Part 1 of #9865 prevents unintended reset and shutdown on HAT v2. It does
not add the v2 sound, fan or input mappings. The HAT version here is hardware,
not the old and new lamp runtimes.

Controls decides once before acquiring hand GPIO in `serve` or `probe`, or
physical `discover-head`. It writes one `hat_board` journal record with the
board, both signals, `final_for_run: true` and startup detection `elapsed_us`.
There is no environment override or hotplug retry. No reset source exists
before this decision. Missing or late USB enumeration leaves reset off for
that run; a later device appearance cannot arm it.

| Evidence at startup | Decision |
| --- | --- |
| Exact USB `2886:0019` (ReSpeaker Lite), or PL4 holds LOW under both biases, or PL4 holds HIGH under both biases | HAT v2; suppress the legacy hand bank |
| Complete USB scan finds `0d8c:0014` (C-Media), and PL4 follows its pull-down and pull-up | HAT v1; original configuration and events unchanged |
| Neither case is proven, a needed read fails, or the signals are incomplete/inconsistent | Unknown; keep v1 hand behavior except reset stays off |

Positive v2 evidence wins even when C-Media is also present. USB names, ALSA
card order, a GPIO chip merely existing and one floating read never prove v2.
The scan is bounded to 512 entries and 16 bytes per identity. An incomplete
scan cannot prove v1. PL4 is chip1 line 4, requested as an **input** for the
existing two-bias probe: pull-down and pull-up, 10 ms settling each. Equal
readings are reported as `wired_low` or `wired_high`; down LOW / up HIGH is
`floating`; the reverse is `inconsistent`; failed reads are `unavailable`.

On v2, both touch and legacy serving paths remove every legacy hand GPIO
before acquisition. This includes chip0 100 (reset), 99 (primary), and
37/96/97/98 (old head pads). No head probe runs on those lines. Old aliases in
a pins file cannot restore them. The reset/primary/head recognizers have no
such source, so a five-second pad hold cannot become a reset or shutdown.
The independent privacy route remains alive. Without a selected privacy
slide the existing health report says hand input is unavailable; part 4 has
not supplied replacement hand inputs yet. The existing product pins and
units are unchanged. The new active-low pads and buttons are part 4.

Physical v1 head discovery is refused on v2; `probe` opens no legacy hand
line there. Controls never drives 97. Line 344 is rejected before every GPIO open or
probe, on every board, including device aliases. Replay
and file-only discovery remain offline and do not detect the host board.
MPR calibration remains its existing I2C-only command. There is no amplifier
or fan write in this change.

The startup target is below 50 ms added detection time, including the 20 ms
probe settling. It adds no polling or debounce to ongoing hand input.
Actual GPIO/sysfs latency, physical v1 button/reset events and v2 pin
qualification still need an authorized lamp check. Host tests are not that
check. The v1 check must observe reset on an isolated bus with no reset
executor; it must not wipe an owner's data.

[Tiếng Việt](vi/hat-board.md). [Hardware pin map](https://github.com/autonomous-ai/lampOS/blob/4a4279679eaecbb48c74e9dc14021c168a344e68/robots/lamp/hardware/hat-v2/pinmap.md).

[Host verification](verification/hat-v2-reset-20261208/README.md).
