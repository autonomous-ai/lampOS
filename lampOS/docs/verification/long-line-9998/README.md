# #9998 ROW: one line held past the detector's 120 s bound

For PR #10009 on lamp-dbda: one line of about 130 s, then calls. The voice keeps listening and answers them.

## The track

`python3 -I make_long_line.py` writes `long-line-9998.wav` beside it: 16 kHz mono, 16-bit, 130 s. Run it on a Mac (it uses `say` and `afconvert`). Three synthetic voices read different passages, offset by 0.4 s and mixed, so that one speaks while another pauses.

The script refuses the clip, exiting 1, if any run of 10 ms frames quieter than −45 dBFS lasts over 100 ms. On the builder Mac the longest such run was 20 ms (SHA-256 `88abaff4…`). `say` differs between macOS versions, so the quiet check is the acceptance test, not the hash.

## The run (Thu 14:00–14:30, #8309)

1. Stage the PR's ARM build with the helper's temporary-service procedure. Note `NRestarts`, and that the voice is resting and permitted.
2. Play `long-line-9998.wav` from the desk Mac at the bank's usual level.
3. 2 s after it ends, play one bank v2 call. Then two more, 30 s apart.
4. Restore the product build. Read counts only.

## The bar

- `NRestarts` unchanged, with no `status=1` exit in the window.
- `a line was held open 120 s, the detector's bound` once in the journal, with one `input_too_long` record.
- Each of the three calls `input_admitted` and answered (`turn_finished`).
- The voice resting and permitted at the end.

If the journal shows no `input_too_long` and the line ended before 120 s, the run didn't reach the bound. That says nothing about the fix, and the run is repeated with a denser track.
