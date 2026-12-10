# Light-ASD's encoders on lamp-npu: the sources of npu.md's figures (8 and 9 Dec, #9157, #9821)

npu.md's section "`asd_visual` and `asd_audio`" gives figures from the vision evals (a folder on the builder's Mac,
`lamp-vision-evals`), which a reader of this repository cannot open (#9821's HOLD, P3-7). The files here are those
sources, copied as they are or re-run from the saved data, so each figure can be checked. Nothing here is a picture,
a sound or a person's crop: numbers, two scripts and the lamp's own lines.

## Each figure and its file

| npu.md says | File here | Where in it |
|---|---|---|
| the held-out IS1009a and ES2004a read 75.4 and 75.1% of speaking seconds at 2.6 and 2.4% false (gated by heard lines), at the bar picked on validation | `heldout-per-second.txt` | `== all`, `sec gated bar 0.40`: 494 of 655 and 538 of 716 seconds caught, 67 of 2,535 and 79 of 3,334 false |
| against 69.3 and 68.4% for the earlier 2-meeting fine-tune | `heldout-per-second.txt` | `== pinned`, `sec gated bar 0.25` (its own validation bar): 454 of 655 and 490 of 716 |
| bar 0 catches about 81% at 4.1 and 4.4% false | `heldout-per-second.txt` | `== all`, `sec gated bar 0.00`: 527 of 655 (80.5%) at 105 of 2,535, and 585 of 716 (81.7%) at 148 of 3,334 |
| the pinned files on lamp-6baf's NPU, 9 Dec 05:05: features within cosine 0.9999998, the score within 0.0013, the visual run 299 ms at the median (354 ms p95), the audio run 2.1 ms | `vpm-run-pinned-20261209.txt` | `worst:` (vis cos 0.99999976, aud cos 0.99999988, score max 0.00123, 0 of 300 flipped at bar 0) and the two `timing loops 200` lines (run_us p50 298,918 and p95 354,430; audio p50 2,132) |
| 0 of 300 frames on the other side of bar 0 or of bar 0.4, the nearest scores 0.043 and 0.03 from them | `bar-check-pinned-20261209.txt` | both bars: 0 of 300; nearest ONNX score 0.043 and 0.030 (NPU 0.044 and 0.030) |
| as the earlier weights took (298 ms and 2.1 ms) | `vpm-run-first-fine-tune-20261208.txt` | the `timing loops 200` lines: run_us p50 297,903 and 2,132 |
| through this socket, 8 Dec, the AVA weights: 24 asks, all answered; bit for bit `vpm_run`'s; within cosine 0.9999998 of the ONNX; 281 ms and 2.1 ms on the NPU, 286 ms and 2.8 ms for the whole ask (p50) | `socket-ava-weights-20261208.txt` | `answers ok 24 of 24`; `vpm_vis_max` and `vpm_aud_max` 0 on every chunk; `worst` (onnx_vis 0.99999976); `npu ms p50` and `wall ms p50` |
| a look beside them: the table (6.9 / 11.0 / 13.1 ms alone, 120 of 120; 3.8 / 9.3 / 11.7 ms beside, 64 on the NPU and 176 `busy`; `asd_visual` 354 / 392 / 397 ms, 120 of 120; `asd_audio` 4.0 / 6.8 / 7.8 ms, 60 of 60) | `looks-beside-lat.py`, `looks-beside-run.sh` (how it ran) | **its output was not kept**: the script printed it and removed its folder on the lamp. The figures are as quoted in #9821's comment of 8 Dec 15:58 (Scholes), the only record; the busy looks' p95 of 7.4 ms (the script's last line) is in npu.md alone, written the same minute |
| `vpm_run`, 8 Dec: YuNet alone p95 3.0 ms, beside the visual encoder p95 367 ms and max 396 ms | `yunet-beside-visual-probe.sh` (how it ran) | **its output was not kept** either; quoted in the same comment |

## What ran

- **The held-out seconds:** `asd_sec_eval.py` of the vision evals (`tools/attention_climb/`), re-run on 11 Dec on the
  saved replays of 8 and 9 Dec. Each meeting's four people, each on their close-up camera, through the lamp's own
  replay (`lamp-eyes-replay --asd`), one read a second; the bars are those `asd_sec_bars.py` picked on the
  validation meetings only (`all` 0.4, `pinned` 0.25). The same figures are in the evals' `RESULTS.md` ("Results",
  the per-second gated column), as percentages only.
- **On the NPU, 8 and 9 Dec:** `vpm_run` on lamp-6baf from `/var/tmp`, the same 12 one-second chunks of AMI's
  IS1009a (6 talking, 6 silent), compared with the Mac's ONNX by `asd_npu_compare.py`; no service touched, the pack
  and outputs removed from the lamp after. `bar-check.py` reads the same raw outputs as `asd_npu_compare.py`, with
  bar 0.4 beside bar 0 and the nearest score to each.
- **Through the socket, 8 Dec 15:14:** a build of lamp-npu with both encoders by path, on its own sockets and bus in
  `/var/tmp`, the asker in `lamp-eyes.service`'s cgroup; the running units untouched.
- **A look beside them, 8 Dec 15:55:** the same, a look each 250 ms for 30 s alone, then 60 s with two visual asks
  and one audio ask each second (`looks-beside-lat.py`).

AMI is a public corpus. Recounting needs the vision evals' saved replays and raw outputs, which stay on that Mac.
