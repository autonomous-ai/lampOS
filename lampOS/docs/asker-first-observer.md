# Asker-first numeric observer

For #9680. `LAMP_ASKER_FIRST=record` records the existing rule without making
it act. Unset and `on` create no observer directory or writer. The source
default is off; the product unit already selects `record`. This change does
not alter that unit, admission, playback, cut-in or the 45-unit margin.

The old `asker_first` event remains. It records selected Keeps only and cannot
be used as a population of decisions. The new observer writes below the
session output in `asker-first/`, outside the shared session-reader files.
Its directory is 0700 and files are 0600. It records integers, fixed enums and
run-local identifiers only: no sound, words, names, images or speaker labels.

## What a row means

`candidate` opens a run-local window linked to the original admission candidate,
capture worker, capture/DSP/privacy epochs and trigger/read/deadline clocks.
`evaluation` records calls reaching the rule for an open live or shadow window.
A boundary closes that window; later legacy shadow calls do not reopen it.
A live retry cannot reopen a shadow after its decision or baseline change.
It includes the evaluation number, matching window, latest retained frame,
consumed-name timing, last-chance cause, original-reply cancellation and censor
flags. `observation` holds the exact branch reason, Take/Wait/Keep, baseline
status, retained counts, medians and candidate p90, saturation counts, ring
capacity/evictions, time bounds, name/line state and saturating threshold.
Missing values are null. Early-exit statistics are descriptive; only
`level_evaluated` means the level comparison was reached.

`end` retains the number of evaluations and the disposition. Zero evaluations
means the candidate never reached this rule, not a Take. Acceptance by the
admission gate does not prove a provider request or an audible answer. Live
and shadow lifetimes are separate. Replacement, baseline change, privacy,
capture discontinuity and run/cycle end censor incomplete windows. A name's
onset is the reader's estimate, not an independently measured acoustic onset.

Record admits a candidate immediately. Its shadow may lose the old baseline
or follow an already cancelled reply. These rows cannot reconstruct a complete
On counterfactual. Count candidates separately from repeated Wait evaluations.
Exclude censored or unknown pairs from a fitted-margin numerator, but retain
them in the reported denominator and report why they could not be used.

## Bounds and failures

The rule retains at most 400 blocks per collection. The diagnostic scan uses
256 fixed histogram bins. The legacy judge still supplies the returned decision.
Only Record enables additional numeric retention. No filesystem call, JSON
encoding, network call, wait or allocation occurs in the queue submission.
A separate writer serializes fixed rows from a 64-entry SPSC queue.

The recorder admits at most 200 rows in a sliding second. Every attempted row
advances its sequence before admission. Each envelope carries prior drop/rate
counters. Health retains queue loss, unavailable writer, serialization failures,
unwritten rows and rolling-file generations. Four segments are bounded to
4 MiB each; records are bounded to 4096 bytes. Old segments are overwritten.
Contiguous retained rows alone do not prove complete history.

An initialization error disables the observer without authorizing input or
returning a voice error. Directory and file creation is synchronous during run
setup; its latency is separate from queue submission and must be measured on
the lamp. Shutdown waits
at most 500 ms for this writer, then reports whether it acknowledged; it never
joins a stuck disk thread. The coordinator's final `asker_observer_health` and
the private health file are separate evidence. A missing final report, loss,
failed writer or missing prefix makes the affected observation interval unknown.
No row claims complete evidence.

## Measurement still required

Host synthetic checks cover branch parity, invalid/short baselines, saturation,
eviction, clocks, candidate/shadow ownership, privacy/gap censorship and bounded
storage failures. They do not measure hardware or room behavior.

The intended added cost is p99 below 100 microseconds per evaluation and a
maximum below 1 ms, measured on an authorized lamp against the base build with
Record enabled on both builds and matched input. Off and On are negative controls
for observer creation, not measurements of observer overhead. Cover first use,
repeated evaluations, full queue, slow/failed
disk, privacy changes and capture-to-decision tails. Those measurements are not
yet available. A host microbenchmark is not an acoustic latency result.

After the exact read, use consenting labeled trials on the next authorized
lamp-dbda slot. Separate asker continuation, another person's side talk,
same-person side talk and directed address. Preserve session/participant held-outs,
unknown role/timing labels and saturated/clipped windows. Dividing level units
by 7.5 is the rule's nominal conversion, not a calibrated dB measurement. Reproduce
`saturating_sub(45)` near zero. No margin or activation recommendation follows
from this implementation alone.

[Tiếng Việt](vi/asker-first-observer.md).

[Host verification](verification/asker-first-observer-20261208/README.md).
