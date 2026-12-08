# A complete recorded answer before the first mic gap

The retained s0 scorer already recognizes answers from an uninterrupted prefix when it has five seconds of recording after the first word. A short answer can finish well before that limit. This offline variant tests whether the entire answer was recorded before the first skipped native block.

The original exporter at d7388408c8 runs its full-window and five-second prefix paths first. For a short prefix, it still requires a continuous mic track from before the question through the entire scheduled answer-onset search, the original room-word evidence and the independent near-onset word decode. The alternate path also requires all of the following.

- The bus has a unique cue-free scheduled first audio and consistently attributed playout. Every playout range has ordered integer timestamps. The continuous recording extends at least 350 ms beyond the latest reported playout end and 1,100 ms beyond the measured first answer sound.
- The said stream contains a finished, nonempty answer for the same request. Two decodes, one ending 160 ms earlier than the other, must each reproduce every normalized emitted word in order. Every decoded word must have probability at least 0.65. Both inputs contain original PCM from 120 ms before the located onset. Both end after the speaker’s reported playout.
- Only the original isolated native-source skip is eligible. A header gap, restart, invalid clock, longer loss or gap within the required continuous evidence retains its exclusion. This path labels each recovered row `complete_answer_prefix`. It preserves the distinction between an attributed answer word and a direct opening. The pinned joiner drops the basis, so retain the exporter output and report each recovered play and basis separately.

On ten synthetic native tracks, the isolated skips on plays 1 and 2 occurred after the complete spoken answers but before five seconds of decoder context. Both recovered the same room timestamps, request identity and direct-opening verdict as the uninterrupted version. The remaining eight cases retained their earlier results, including gaps in the question and answer, a reported playout extending past the gap, a two-block skip, a bus-header gap, an intact play, a cue and an existing long prefix. These results concern the synthetic fixture.

## Reproduce the comparison

Use a Python 3.12 environment with NumPy and SciPy, the original 5657c4f81 scorer, and the pinned scorer’s local decoder and model via `ANSWER_VENV` and `ANSWER_MODEL`. From the repository root run the following commands.

```sh
old_exporter=$(mktemp)
git show d7388408c8:lampOS/docs/verification/s0-room-export-9658/room_marks.py > "$old_exporter"
python3.12 -IB lampOS/docs/verification/s0-room-export-9658/verify_complete_prefix.py SCORER_DIR "$old_exporter"
```
