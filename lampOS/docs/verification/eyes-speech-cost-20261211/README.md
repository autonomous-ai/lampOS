# The eyes' speech detector, cheaper on the CPU: the figures (11 Dec 2026)

The gate and bursts of 4 that the eyes' own speech detector
(`LAMP_EYES_SPEECH_OWN`) always uses since #10240
(`crates/eyes/src/own_speech.rs`). These are the figures `eyes.md` ("Cheaper
on the CPU") and `switches.md`'s LAMP_EYES_SPEECH_OWN row give, each with its
counts. Offline, on a Mac, on the lamp's own microphone as lamp-6baf recorded
it. Every number is in `results.txt` here, the sources' rows copied as they
are.

They were measured on 11 Dec, when #10240 still had them behind two
switches, `LAMP_EYES_SPEECH_GATE` and `LAMP_EYES_SPEECH_BURST`, off unless
set. Those switches are gone; the gate and the bursts run the same code. In
`results.txt`, "off" and "savers off" mean every window read as it comes, as
lamp-eyes read them before #10240; "gate on" and "B=4" are what it does
now.

## Where from

The study is lamp-vision-evals `data/npu-silero-20261211/` (the vision
builder's, 11 Dec): its `scripts/gen_probs.py` made Silero's probabilities
with ONNX Runtime, as lamp-eyes reads the sound (the model and its context
started afresh after each stretch held for the lamp's own speech), and the
gated variants; `scripts/score_probs.py` and `scripts/score_batched.py` score
them with the attention rule in force (lamp-vision-evals
`data/attention-own-vad-20261209/scripts/cv_tune.py`, unchanged). The gate in
force is its variant `g50k20`: under -50 dBFS, the hold 20 windows, the state
kept across an unread window.

This branch's own detector was then run on the same four recordings by
`npu-silero-20261211/branch-check/branch_check.py`, through
`crates/eyes/examples/own_speech_wav.rs` (`own_speech::Feed`, tract), the
switches off and on, and its probabilities scored by the study's own scripts
(`branch-check/results.txt`, section 6 here). The example now reads as
lamp-eyes does, the gate and bursts of 4, unless told a bar or a level for
the quieter-talk check below. Its span list once merged or dropped a span
that a held block both opened and closed; that list fed none of these
figures (section 6's spans come from the 20 ms block runs, which hold
nothing), and the example now takes each span as the detector keeps it.

## The figures

Alone talk seconds caught / alone silent seconds read speaking / TV seconds
read speaking, the union with the voice's own parts and today's veto, as
`switches.md`'s LAMP_EYES_SPEECH_OWN row counts them.

| Figure | Counts | Section of `results.txt` |
|---|---|---|
| The gate leaves unread 21.7% of the windows read in the quiet room 20:45, 32.6% and 37.5% in the quiet runs of 10 Dec 22:30 and 11 Dec 05:47, 15.5% in the loud office 15:14 | 4571/21087, 7877/24141, 9080/24186, 3863/24907 (the study: 16264/24141, 15106/24186 and 21044/24907 read; the same) | 3, 6 |
| Quiet room 20:45, the gate on: unchanged | 193/221, 26/324, 12/183, as off | 1, 6 |
| Loud office 15:14, the gate on | 180/222, 60/323, 17/178, against 177/222, 56/323, 17/178 off | 1, 6 |
| Bursts of 4, the gate off: quiet, loud | 192/221, 24/324, 12/183; 176/222, 55/323, 17/178 | 2, 6 |
| Both on: quiet, loud | 192/221, 25/324, 12/183; 178/222, 59/323, 17/178 | 2, 6 |
| This branch reproduces the study | Every score above the same; its probabilities within 2.7e-5 of ONNX Runtime's (savers off) and 5.3e-6 (gate on), no window on the other side of 0.98 or 0.05, and the gate reads exactly the windows the study's did, on all four recordings | 6 |
| Bursts give the same probabilities | Bit for bit, the gate on, on all four recordings (94,321 windows) | 6 |
| A span opens later in bursts of 4 | 0 to 100 ms later, mean 41 to 51 ms by recording, over 231 spans (55, 61, 57, 58); the spans themselves the same | 6 |
| The model's own cost | About 0.68 M multiply-adds a window (Silero VAD v6's layers: the STFT 264 k, the encoder 284 k, the LSTM 131 k) | worked out from the model; not a measure |
| A window's cost on lamp-6baf, savers off | 2.93 to 3.90 ms a window by run, 3.44 ms over all (43 minute lines, 73,906 windows, 253,893 ms) | 5 |
| Bursts of 4 against one window each 32 ms, tract | 0.44, 0.43, 0.46 ms against 0.56, 0.63, 0.65 ms a window: 27% less (three runs of 400 windows, an arm64 Linux container on the Mac; not the lamp) | 4 |

The Mac's own model time does not fall in bursts (1.032 s against 1.043 s
for the quiet room's 849 s): its cores do not sleep between windows. What a
lamp saves is unmeasured.

## Quieter talk (#10240's review, 13 Dec)

Talk whose windows all stay under -50 dBFS never wakes the model. So the
same four recordings were turned down 0, 10, 20 and 30 dB (in memory) and
read with the gate at -50 dBFS and at -60, and with every window read at the
same level, by `crates/eyes/examples/own_speech_sweep.rs`; the two scored
recordings were also scored against their truth with the study's
`score_probs.py`. As recorded the talk's windows are at -18 dBFS RMS, about
a person at the lamp's microphone (`duplex-listening.md`: -18 dBFS on lamp
4ace, -33 on a0ae). Every number is in `quiet-talk.txt`.

| Figure | Counts | Section of `quiet-talk.txt` |
|---|---|---|
| Spans the gate missed against every window read, 0/10/20/30 dB down | 7 of 238, 5 of 243, 12 of 231, 11 of 188 (1.9%, 1.7%, 4.7%, 6.6% of their seconds) | 1 |
| Of those, with no window at or over -50 dBFS (never read) | 0, 0, 1 (1.4 s), 5 (24.2 s); at -60 dBFS none | 1 |
| Quiet room 20:45, alone talk caught by the eyes' spans alone, gated / every window, 0/10/20/30 dB down | 172/170, 171/172, 172/171, 170/169 of 221 | 2 |
| Loud office 15:14, the same | 176/177, 176/173, 155/169, 144/161 of 222 | 2 |
| A bar of -60 dBFS, loud office at 20 and 30 dB down; quiet room | 152 and 125; 172 and 167 | 2 |
| Windows the gate leaves unread at full level, -50 against -60 dBFS | 26.9% against 25.5% (25391 and 24053 of 94321) | 1 |

The missed spans with a window over the bar were read; the model's state,
kept across the unread windows before them, left them just under 0.98. A
lower bar does not win them back, so the bar stays -50 dBFS. The voice's
own parts in the union were not turned down.

## Files

| Source under lamp-vision-evals `data/` | SHA-256 (first 12) |
|---|---|
| `npu-silero-20261211/scores-variants.txt` | `bf028ffbbda8` |
| `npu-silero-20261211/scores-batched.txt` | `cd7e03c53adf` |
| `npu-silero-20261211/gen-1210.log`, `gen-1211.log`, `gen-loud.log` | `23363e258459`, `5f4c9878b152`, `1928419ad91b` |
| `npu-silero-20261211/bench/linux-arm64-container-3runs.txt` | `41140c9f161e` |
| `npu-silero-20261211/scripts/gen_probs.py`, `score_probs.py`, `score_batched.py` | `42af60cc21fb`, `09701fe1961f`, `702904704c6b` |
| `npu-silero-20261211/branch-check/results.txt`, `branch_check.py` | `64532809fae8`, `5f358a264a07` |
| `npu-silero-20261211/quiet-sweep/sweep.txt`, `scores.txt`, `score_quiet.py` | `ebef30c2068d`, `16684fbd1622`, `43e05ed3f5f7` |
| `attention-live-20261209/monitor-noisy/run-20261209-151413/attn-mon-1796804101952/journal-mono.txt` | `401a6004a21a` |
| `attention-live-20261209/monitor-fastreads-off/talk10-20261210-002917/attn-mon-1796837400480/journal-mono.txt` | `3a9d5bcdadac` |
| `attention-live-20261209/monitor-noisy/run-20261210-102755/attn-mon-1796873326767/journal-mono.txt` | `e8867da6c52f` |
| `attention-live-20261209/product-path-smoke/run-20261211-000210/journal-main.txt` | `8e02060a7956` |

The recordings (`attention-live-20261209/monitor-quiet/run-20261209-204504`,
`run-20261210-223043`, `run-20261211-054747`,
`monitor-noisy/run-20261209-151413`, each `attn-mon-*/mic2.wav`), the
probabilities and the journals stay on the vision builder's Mac. Numbers
only here.
