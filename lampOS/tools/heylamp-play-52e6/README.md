# The 52e6 recording: lamp-dbda's 3,200 clips, the same clips in the same order

For V2 (the first builder, 30 Nov 14:4x): record Backend's 3,200 "Hey Lamp" clips through lamp-52e6 once, as
lamp-dbda heard them on 28 Nov (session r1). The 52e6 copies are then the held-out lamp for heylamp-7 (the same
clips, only the lamp changes), and training data for heylamp-7-all afterwards.

## What is here

| File | What | SHA-256 |
|---|---|---|
| `play-list.tsv` | The 3,200 clips in play order: `order`, `block` (0-31), `level` (afplay's volume for the block), `clip_in_block`, `offset_s` (where the clip starts in its block), `duration_s`, `file` (its member in hey-lamp-1.tar), `sha256` (that member's bytes), provider, voice, style, label, split, use, text | see `SHA256SUMS` |
| `blocks.tsv` | The 32 blocks: level, SHA-256, length (s), clips | see `SHA256SUMS` |
| `build_blocks.py` | The script that made dbda's blocks (seed 1128): run on hey-lamp-1.tar, it makes them to the byte | see `SHA256SUMS` |
| `check_blocks.py` | Rebuilds the blocks and checks them against dbda's (used here on 30 Nov: all 32 the same, and index.tsv too) | see `SHA256SUMS` |

The clips come from `hey-lamp-1.tar` (Backend's #8907 tar on the CDN, 3.6 GB, SHA-256
`4fe9cfc9b8ce12f5e3dfcb316904e843861738adbd6ccd970b7b426ed563cc34`). It holds 2,400 training clips (1,200 calls and
1,200 not-calls, ElevenLabs and Gemini), 600 of the held-out test voices (300 and 300) and 200 of OpenAI's test-only
slice (100 and 100). There are 2.26 h of clips and 2.80 h of blocks: each block is a 0.3 s sync chirp (500 Hz to
4 kHz), 0.5 s of silence, then 100 clips with 0.6 s of silence after each, 16 kHz mono 16-bit.

## Making the blocks

    mkdir -p OUT/blocks
    python3.12 -I build_blocks.py hey-lamp-1.tar OUT        # numpy needed; writes OUT/index.tsv, OUT/blocks/

Check every block with `shasum -a 256 OUT/blocks/*.wav` against `blocks.tsv`, and `OUT/index.tsv` against the
play list (the same rows, without `order` and `sha256`).

## Playing and recording, as dbda's session did (tools/play-session.sh)

- On the lamp, stop lamp-name so that it answers nothing, and record `mic2/audio` from the bus through the whole session.
- From the Mac's speaker, play blocks 000 to 031 in order, each with `afplay -v LEVEL` at its level in `blocks.tsv`
  (1.0 for even blocks, 0.5 for odd ones).
- Before and after each block, log the lamp's CLOCK_MONOTONIC (ns) and the Mac's wall clock (ns), one line a block:
  `block, level, lamp_mono_ns_before, mac_wall_ns_before, mac_wall_ns_after` (dbda's plays.tsv). The cuts are made
  from those lines and the chirps.
- Note the Mac's output volume and the speaker's place and distance to the lamp. dbda's were not logged. dbda heard
  the level-1.0 blocks at a median of -15.2 dBFS speech (10-90 %: -26.8 to -13.0), and the level-0.5 blocks at
  -18.1: its AGC took up most of the 6 dB. Its floor was -75 dBFS. A volume that puts 52e6's level-1.0 speech near
  -15 dBFS matches it. Sixth's A/B volume of 70 is a good start.
- The session takes about 2 h 50 min of playback, plus about 1 s a block for the clock lines.

Keep the recording whole (KEEP ALL THE DATA): the cuts, labels and lamp-set come after, on Mac 2.
