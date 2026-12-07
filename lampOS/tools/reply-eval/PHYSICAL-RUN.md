# Spoken run sheet · #9695

The PM operates lamp-dbda; propose it for slot 1. Fifth's holder assigns slot 2
and records its lamp ID. The PM slots dbda after Builder #4. Fifth's gate comes
first. This sheet starts no run, installs nothing and grants no other lamp access.

## What plays

Use `data/physical/slot-1.json` or `slot-2.json`: exactly 100 independent requests,
20 each of facts, context, uncertainty, tools and social. Public IDs alternate
between slots; use the playlist, not an inferred numeric range. Each item plays
its `context` user turns in order, waiting for each actual reply, then `prompt`.
Score the final reply; keep prior replies and failures as evidence. Do not play
IDs, category names, expected answers, length rules or the rubric.

Slot 1 has 144 input turns and 3,201 words. Slot 2 has 145 and 3,257. These counts
exclude a separate wake call. Open each independent item with a separate
"Hey Lamp" call or the holder's normal tap; record which. The question's words
stay unchanged. Capture wake/admission failures too. The PM selected this Mac's installed Samantha and Daniel voices at 170 words/minute,
alternating by request, with the same voice for all lines within an item. Render
with `say -o` before the slot and record audio hashes. Use this Mac's speaker at
the holder's usual recorded desk level and its built-in microphone at 16 kHz
mono, plus the lamp's journal read-only. No relay rendering. Audio stays local.

Reuse Builder #4's #9701 runner and bounded supervisor. Its current KR4 corpus
validator and 65-case selector cannot accept these playlists; #9707 adds the
explicit reply profile with bounded sub-blocks and needs its own Tests clearance. Never
mislabel these questions as KR4 side talk or bypass its validation. Its 50-minute
application and 55-minute supervisor bounds remain per cleared block. The one
operator command is pending that integration and Tests' current-head read.

## Time and stopping

Reserve 90 minutes per lamp: 10 for setup, about 60 for five 20-request blocks,
10 for tool resets and 10 for put-back/export. This is a planning estimate, not a
measured duration. Input alone takes about 25 minutes at 130 words/minute;
replies, waits, scene changes and failures add time. Allow a longer slot if needed.

Start the next turn only after actual reply completion/readiness, not a fixed
sleep. Allow 30 seconds from input end for a reply to start and 60 seconds for
the turn to end. A missing reply is a miss; an unfinished reply at the bound is
a cutoff. Preserve that first attempt. At the slot's end, stop and leave remaining
IDs `not_run`; no rushed replay or substitution. A holder stop, unexpected motion
or lost observer stops the block. Record the reason and restore the lamp.

Treat the separate wake as admission, not a question requiring spoken words.
Before the block, the holder identifies this build's normal ready cue. Record
positive observed admission and readiness, whether a spoken acknowledgement or
a nonverbal cue; silence alone, a tap alone or elapsed time is not success. If
the wake produces speech, wait for it to finish and readiness within 60 seconds
of input end. If no admission cue is observed within 30 seconds, retain the failed first attempt and
skip its remaining inputs. A nonverbal ready cue may admit the next input
without inventing a spoken reply or speech-onset timestamp. Context and target
turns still use the spoken-reply bounds above. Manual wake observations need
the holder's cue note and later journal/audio attribution; they are not proof
of physical response latency.

## Freeze the room and test state before playing

Record the actual installed build, commit, route/model, character/configuration
hashes, switch drift, playback/recording source, distance, level and ambient
conditions. The host result stays 18217. The public stable release now names 18263, commit `e448501aa1f4f426e023c7977011ab317f361da9`.
Generate its separate pre-run manifest with:

```sh
node lampOS/tools/reply-eval/prepare-physical.mjs /tmp/reply-physical-18263
```

The amendment in `data/physical/build-18263.json` pins both new digests. It keeps
every request and scoring criterion unchanged; only build provenance and the
rubric's build-receipt sentence change. Both actual lamp receipts must match
18263 before this baseline is packed. Do not relabel the 18217 host captures or
combine builds. If the holder finds a different build, stop before the first
request and record another pre-run amendment.

Use non-private props: a blue cup, yellow notebook and a card reading BLUE KITE.
For slot 1, put the notebook left of the cup from the lamp's view; keep the card
readable. For slot 2's first look, show cup and notebook; move the card out of
view for tools-022 and partly occlude the cup for tools-023. Record the current
scene before each request. No faces or private documents are needed. The text
comparator gets no image or physical controls; record that difference.

Record starting light colour/brightness and a safe standing pose. Give requested
small movements room; never bypass a refusal or motor limit. Restore only the
test's light/pose changes after each item. No broad reset or new firmware.

Use only the synthetic Pebble/yellow-gate notes, with recorded note IDs and an
approved test memory scope. Remove only notes created by this run, never a
pre-existing note or personal history. Freeze the installed app catalogue and a
disposable focus app's state before each app request. Do not install an app or
create an external agent task for this run. For task-status requests, record a
known disposable task/status or genuine absence. Missing prerequisites remain
explicit; never invent a successful tool result or substitute a different case.
Preserve the lamp's normal personal state; record any conversation carryover.

## What is recorded

For every ID, retain input audio/text and timestamps, actual prior replies,
request/turn attribution, exact final spoken transcript, completion/error state,
service/tool outcomes, observed final state and put-back. Use voice-eval's
existing capture and attribution checks. Save original evidence privately and
hash it; no private room recording or collected reply goes into this PR.
Record input end, first audible reply and reply end separately; text completion
is not audible completion. Keep first use and later turns distinguishable.

The holder exports the collection schema in README, including every miss,
cutoff, error and unrun row. Builder #3 pools and shuffles the paired replies,
sends only blind packets to Reviewer 1 and Reviewer 3, and prepares rater links
1–7 for the PM by Tue 18:00. The agreed primary human panel remains seven people
× 30 pairs (200 primary, 10 secondary). Additional people need separate extension
assignments; never reuse rater numbers or silently change the denominator.

Not shown: either physical run, a cleared complete audio set, a verified 90-minute
run time, the timed human pilot, or a physical quality/preference result.
