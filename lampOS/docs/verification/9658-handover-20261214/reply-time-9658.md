# Builder 2 · #9658 · 13 December 2026

## What to test before Monday

Test whether an interim at ordinary End can keep the simple-call instruction after a pause was withdrawn or never offered. The frozen replay suggests this rescues one more borderline turn per 18. The larger opportunity is retaining the original pause work. First count how often that work actually survives on the lamp. The 11 December run retained zero early chats according to the pause-chat README, and the words comparison has since changed.

At 82c2a82c53, lampOS/crates/voice/src/second_provider/net/stt.rs lines 1644–1651 send EndWords only in AtEnd mode. Pause mode sends Words there. In second_provider.rs lines 18598–18660 only PauseWords and EndWords qualify for the provisional SIMPLE_NOTE when simple calls and a call note are active. A missing instruction can force fresh work on admission even with identical words. An already prepared identical request returns early.

For an isolated host comparison, exercise EndWords in pause mode when no live preview remains and an interim exists. Keep the normal final words, notes, conversation and admission checks. Compare request counts, selected prompts, emitted pieces and tools, including resumed speech, a changed final qualifier and an identical held preview. Check whether a withdrawn request still consumes the request budget. The existing Nova test at stt.rs line 3930 pins today's behavior. Keep this experiment separate from #9697.

## Paired estimate

I joined the frozen s0 reference and speaker-write stamps to the field-clock replay by play. Each column below spans two synthetic voices and two orders of the same questions. Each group has 18 of 22 questions with complete-question receipts, a reference offset, a speaker write and a reported absent cue. Each row uses nearest-rank p50 after subtracting the paired chat saving on each play.

| Scenario | Reference to speaker write, p50 ms | Within 2,200 ms | Within 2,100 ms |
|---|---:|---:|---:|
| Original s0 | 2,790 | 0 | 0 |
| End with simple-call note | 2,360–2,463 | 4 | 4 |
| Pause | 2,229–2,311 | 7–8 | 6–7 |
| Pause with End fallback | 2,190–2,295 | 8–9 | 7–8 |

The fallback selects the End-only saving when an interim exists and the last preview was withdrawn or absent. It uses only information available at End. Play 39 crosses 2,200 ms in all four groups, saving 254–258 ms. Plays 35 and 76 also save over 300 ms but stay above the threshold. The median improves by only 15–40 ms over pause alone. An extra 100 ms of delay would put every group below nine passes.

This is a timing model. It assumes unchanged recognition, downstream work and service latency, and ignores contention from discarded requests. The replay used local transcripts and recorded service delays. The reference is the scheduled last-word mark and the speaker write precedes room playback. The goal requires measured last voiced sound to audible answer onset on at least 30 lamp replies. The PM's approximate 2.9 s figure and the handoff's 24 replies are separate from this sample. No new lamp measurements or one-hop results enter this estimate.

## Reproduce from the worktree root with Python 3

```python
import json
import subprocess

def read(path):
    return subprocess.check_output(["git", "show", path])

def rows(name):
    data = read("82c2a82c53:lampOS/docs/verification/pause-chat-9658/" + name + ".jsonl")
    return [json.loads(line) for line in data.splitlines()]

ledger = json.loads(read("fff239e599:lampOS/docs/verification/s0-reply-timeline-9658/s0-prefix.json"))["replies"]
speech = {(s["voice"], s["play"]): s for s in rows("speech")}
results = {(r["voice"], r["order"], r["play"], r["arm"]): r
           for r in rows("results") if r["clock"] == "field"}
for voice, order in sorted({key[:2] for key in results}):
    times = {name: [] for name in ("ordinary", "end_fixed_note", "pause", "fallback")}
    changes = []
    for row in ledger:
        play = row["play"]
        marks = row["marks_us"]
        reference = row["reference_to_endpoint_ms"]
        if ((voice, play) not in speech or row["receipt"] != "complete_question"
                or reference is None or row["cue_status"] != "reported_absent"
                or marks["speaker_write"] is None):
            continue
        base = reference + (marks["speaker_write"] - marks["endpoint"]) / 1000
        times["ordinary"].append(base)
        for arm in ("end_fixed_note", "pause"):
            trial = results[voice, order, play, arm]
            saving = trial["ordinary_words_to_first_ms"] - trial["words_to_first_ms"]
            times[arm].append(base - saving)
        s = speech[voice, play]
        events = s["events"]
        fallback = bool(s["end_interim"]) and (not events or events[-1][1] == "withdraw")
        selected = "end_fixed_note" if fallback else "pause"
        times["fallback"].append(times[selected][-1])
        if fallback:
            changes.append((play, round(times["pause"][-1] - times[selected][-1])))
    print(voice, order, changes)
    for name, values in times.items():
        assert len(values) == 18
        print(name, round(sorted(values)[8]), sum(t <= 2200 for t in values),
              sum(t <= 2100 for t in values))
```
