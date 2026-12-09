# #9998 ROW: one line held past the detector's 120 s bound

For PR #10009 on lamp-dbda: one line of about 130 s, then calls. The voice keeps listening and answers them.

## The track

`python3 -I make_long_line.py` writes `long-line-9998.wav` beside it: 16 kHz mono, 16-bit, 130 s. Run it on a Mac (it uses `say` and `afconvert`). Three synthetic voices read different passages, offset by 0.4 s and mixed, so that one speaks while another pauses.

The script refuses the clip, exiting 1, if any run of 10 ms frames quieter than −45 dBFS lasts over 100 ms. On the builder Mac the longest such run was 20 ms (SHA-256 `88abaff4…`). `say` differs between macOS versions, so the quiet check is the acceptance test, not the hash.

## The run (Thu 05:00–05:45, #8309; fallback 14:00–14:30)

**Render the track** on the desk Mac, in this folder:

```sh
python3 -I make_long_line.py
```

The script makes exactly these three `say` calls, then converts each to 16 kHz mono with `afconvert -f WAVE -d LEI16@16000 -c 1`. It mixes them with offsets of 0, 0.4 and 0.8 s at half gain, and keeps the first 130 s:

```sh
T='the river runs past the old mill and the farmers bring their grain to the market every morning while the children walk along the bank counting boats and the baker opens his shop and the bells ring '
P="$(python3 -c "import sys; print((sys.argv[1]*40))" "$T")"
say -v Samantha -r 190 -o Samantha.aiff "${P:0}"
say -v Daniel   -r 190 -o Daniel.aiff   "${P:37}"
say -v Karen    -r 190 -o Karen.aiff    "${P:74}"
```

`make_long_line.py` is the reference: it prints `longest_quiet_ms` and the WAV's SHA-256, and exits 1 if the longest quiet run is over 100 ms. The builder Mac's render gave `longest_quiet_ms 20`, SHA-256 `88abaff41cbe48cb3e274c1fc133425c0a3747c13a8a142b21b1e8cb4577f764`. Another macOS's `say` may give another hash; the quiet check is the acceptance test.

**The three calls**, from bank v2 (#9422 c7539630137: A0–A19 are the synthetic called-question corpus). File SHA-256, each as listed in the bank's `SHA256SUMS` (`3f86e3f3…`):

| Call | File SHA-256 |
|---|---|
| A0 | `a8de410ea27a83c05288e9c20633012f1c8f720628277cd725774df1aa809290` |
| A7 | `05901b62b808624663fa052b0bbe18a6f5d5b58856d9597449e66f137ebb3724` |
| A14 | `a8757ebaf197008dd3286527888af5d84315489a0c87a709f4b2f09e0d3f9c60` |

**Play volume:** the desk Mac's output volume set to **70** (`osascript -e 'set volume output volume 70'`) for the track and the calls alike. That's the level of the 9–10 Dec #9697 run (`mac_output_volume=70` in all 6 receipts). That night played the #9697 playlist, not bank v2, so 70 is that run's setting, not a measured bank v2 level.

**Steps:**
1. Stage PR #10009's ARM build at its CI-green head with the helper's temporary-service procedure. Note `NRestarts`, and that the voice is resting and permitted with `room/presence` nobody and fresh.
2. Play `long-line-9998.wav`.
3. 2 s after it ends, play A0. Then A7 30 s later, and A14 30 s after that.
4. Restore the product build, with no drop-in left and `voice/mute` false. Read counts only. FREE.

## The bar

- `NRestarts` unchanged, with no `status=1` exit in the window.
- `a line was held open 120 s, the detector's bound` once in the journal, with one `input_too_long` record.
- Each of the three calls `input_admitted` and answered (`turn_finished`).
- The voice resting and permitted at the end.

If the journal shows no `input_too_long` and the line ended before 120 s, the run didn't reach the bound. That says nothing about the fix, and the run is repeated with a denser track.
