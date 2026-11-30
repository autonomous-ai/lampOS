# Trial journal watchdog

[Task #9038](https://github.com/autonomous-ai/lampOS/issues/9038), assigned in
[#8971](https://github.com/autonomous-ai/lampOS/issues/8971).

This local observer warns about speech loops while a trial is running. It reads
a journal and emits one JSON object per alert, with fixed codes, timestamps and
numbers. It never copies speech, diagnostic suffixes, names, hostnames, process
IDs, request IDs or file paths into its output. It does not stop, restart or
otherwise control the lamp.

## Run

Node.js 20 or later; no packages to install. Commands below start in the lampOS
repository root.

Replay an existing saved journal (plain or gzip):

~~~sh
node tools/trial-watchdog/watch.mjs /path/to/journal-run.txt.gz
~~~

Follow an already-authorized journal source on the machine hosting that source:

~~~sh
set -o pipefail
journalctl --follow --no-pager --output=json --since='5 minutes ago' \
  _SYSTEMD_UNIT=lamp-voice.service + _SYSTEMD_UNIT=lamp-name.service + \
  SYSLOG_IDENTIFIER=lamp-trial-ask |
  node tools/trial-watchdog/watch.mjs --follow
~~~

Include both voice and name services, plus operator markers when used. Adapt the
unit names to the actual installation. Start observation before the trial and
retain at least the entire configured window. Do not filter down to just speech
lines: that removes call evidence. Stream transport and device access are the
trial operator's responsibility; this tool opens no network connection.

JSON journal output is preferred: it supplies host, boot and service invocation
metadata. Saved short-ISO and short-ISO-precise output is also accepted, with a
timestamp, hostname, program and PID on every relevant line. Plain timestamps
cannot distinguish PID reuse across a boot or service invocation. Mixing hosts,
changing boots, malformed metadata and backwards timestamps stop interpretation
with an alert. Input lines must end with a newline; a torn last line is not
accepted as a complete event.

~~~sh
node tools/trial-watchdog/watch.mjs --help
node --test tools/trial-watchdog/test.mjs
~~~

## Rules and defaults

| Code | Trigger |
|---|---|
| SPEECH_WITHOUT_CALL | More than 3 distinct first-answer-audio events in the trailing 5 minutes and no accepted call event in that window. |
| REPEATED_LENGTH | The third consecutive started answer with an equal, complete TTS character total. |
| OWN_LINE_WITHOUT_SETUP | An onboarding-owned output diagnostic without preceding, unexpired setup-request evidence for that voice process. |

The window is (time minus M minutes, time], including its upper boundary. Set
--max-lines N, --minutes M and --repeat N to change the limits. N is 1–1000
for rate counting; repetition is 3–100; windows are 1 second–60 minutes.
Decimal minutes are supported when they convert to an integer millisecond.

The rate alert fires on entry to a violating window and rearms when it stops
violating. The most recent N+1 audio timestamps decide the condition exactly;
the emitted lines_at_least field is a lower bound, not a total. A call does not
erase the audio history. Follow mode checks idle-time expiry every 250 ms. These projected checks retain
the bounded event-time history so a delayed, ordered record cannot lose prior
speech evidence. The exact call-expiry deadline is also evaluated when crossed,
so a short violating window cannot fall between two timer ticks.

Repetition uses the completed whole-turn TTS summary, not its individual pieces
and not an input's word count. Only a summary with all requested pieces begun
and a positive character count supplies a length. Missing, partial or unknown
length breaks the streak. Metadata may arrive out of completion order: the
watchdog evaluates it in first-audio order, waiting at most 30 seconds for an
earlier missing total. LENGTH_UNAVAILABLE warns once, counts missing lengths,
and makes the final observation incomplete. Cached fixed audio or other
providers without this summary cannot qualify this check.

The first third-equal-length alert is emitted once per uninterrupted streak.
A changed or unknown length rearms it. One orphan-setup alert is emitted per
continuing missing-evidence episode; all distinct orphan lines are still counted.
The three rules are independent. A name detector hit may suppress the rate
rule, but it does not authorize setup and does not stop repetition detection.

## Setup-request evidence

The audited runtime does **not** emit a fixed journal diagnostic that proves
a person asked to start or redo setup. A model's redo_setup tool call, a resume
message, an automatic name question, the walk's own input transcript, or a step
marked asked cannot establish that provenance.

OWN_LINE_WITHOUT_SETUP therefore means **no preceding setup-request evidence
was observed**. Missing history may produce the same alert as an unasked walk.
It is not proof that a person never asked.

An operator who has actually witnessed a setup or redo request can record this
optional observer marker on the journal host, using the current voice PID:

~~~sh
logger --tag lamp-trial-ask -- 'setup_requested voice_pid=12345 kind=setup'
~~~

Use kind=redo for a witnessed redo. Replace the example PID with the observed
live voice PID. This is a new operator evidence convention, not a runtime event.
Do not emit it merely because a trial is scheduled, a model proposed a tool,
or a walk has begun. It records the observation when emitted; it cannot erase
an earlier alert or attest missing history retroactively.

A marker lasts 5 minutes by default (--setup-minutes), applies only to its voice
PID, voice epoch and current journal source, and is revoked by an observed
pause. Once bound, it is invalidated by every intervening voice-process change,
including a later reuse of the original PID. A changed service invocation
invalidates it even if the PID is reused. With plain journal
input, same-PID reuse cannot be identified. Do not carry one marker across a
restart, a completed trial, or a new attempt. Setup evidence has no effect on
the other two rules.

## Diagnostic contract

The parser is pinned to source commit
0bc0d7355a9f9e8d8b8a8ba457119c9d81c2430d. Exact diagnostic templates come from:

- crates/voice/src/second_provider.rs: first answer audio, onboarding ownership,
  and the dedicated how_you_sound call diagnostic.
- crates/voice/src/second_provider/net/tts.rs: complete TTS character totals.
- crates/name/src/main.rs: the positive heard-its-name detector event and its
  numeric suffixes.
- crates/voice/src/onboarding.rs: pause revocation.

Accepted call evidence is a positive name-detector event or the dedicated
how_you_sound call diagnostic. In the V2 branch the latter accepts the strict
Hey Lamp phrase; the legacy branch may accept a bare name. Startup text,
health counters, near-name events, rejected hearings and model guesses do not
count. The generic played-answer reason combines a name, tap and computer
turn, so it cannot prove a spoken call and is excluded. A literal hey_lamp
keyword by itself is not a journal event.

These are observed diagnostics, not proof of an attended call or acoustic
playback. A character count is a synthesis proxy; equal counts do not prove
identical words. First-answer-audio measures the runtime's logged boundary,
not the final physical speaker. The watchdog cannot prove that a journal
contains every event or that missing call-source coverage means no call.

## Timing, limits and exit status

The local target is an alert within one second after the qualifying complete
line reaches stdin, and under 60 seconds including an unresolved preceding
length (bounded to 30 seconds). Replay should complete within five seconds for
the assignment's saved journal. Tests exercise first-use streaming before EOF,
idle expiry, repeated input, and unknown lengths. These local boundaries exclude
journal delivery, network lag, device clocks and acoustic latency.

Memory is bounded: 64 KiB per line, 4096 recent request identities per voice
process, 256 pending answer totals, N+1 rate timestamps, a capped repeat counter,
and 64 queued alert objects. A batch that exceeds the alert queue is drained
before its fixed overflow error is reported. Active-state overflow stops observation instead
of silently dropping it. stdout backpressure is bounded to five seconds; an
unreadable output sink terminates the observer with a fixed error.

Alerts go to stdout immediately; a numeric summary goes to stderr at EOF.
Do not discard stderr when retaining a replay receipt.

- Exit 0: observation ended with no detected rule violation; this is not a trial
  pass, proof of coverage, or an all-clear.
- Exit 1: one or more behavioral alerts were observed.
- Exit 2: observation was incomplete or failed.

Follow mode emits INPUT_STALE after 60 seconds with no valid journal record
(configurable with --stale-seconds). A quiet source can trigger this warning;
it says that fresh evidence is unavailable, not that the lamp failed.
Follow EOF emits INPUT_ENDED. Malformed, truncated, conflicting or oversized
input emits a fixed monitoring error. A later resumed stream does not erase
an already observed coverage gap.

The repository contains synthetic fixtures only. Actual saved inputs, replay
receipts and timing evidence stay in the assignment's private local handoff.
Use this observer alongside an attended trial's own ledger and evidence; an
unattended replay is zero attended attempts.
