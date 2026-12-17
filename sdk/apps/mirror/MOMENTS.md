# Moments

Use the normal simulator from #11335 with this checkout's `sdk/scenes`.
The catalog loads `morning-work.json` alongside Focus timer. It adds the
Build light and Rubber duck scripts to the morning office. Rebuild the SDK
if running from an installed wheel. The player shows the moments of
whichever room the simulator is in, so any robot's rooms use it.

## The player

Open **▶ Moments** and pick a moment. Picking only opens its card, even for a
moment that just ran:

- **Before:** the moment's one-line story, what your robot should do (three
  lines at most), and three ways in. **Watch the example** plays the
  bundled skill so you see success first. **Try my program** plays it for
  your own connected program. Start your program first so it is listening.
  **Starter code** shows and copies a short program with the right topics.
- **While playing:** the story as one caption, and the goals as a checklist
  that ticks ✓ live. Nothing turns red mid-play. The people's lines come
  from the scene's say steps: each person in a room speaks in a different
  local browser voice in the line's own `locale` (never a novelty voice or
  the robot's default), and the caption shows the step's `caption` (a
  translation, say) in the heard blue. The robot's replies follow in amber.
  A spoken line stays 2.5 s after it ends, then the story returns. The
  speaker icon mutes the voices. The room clock sits beside the timeline,
  with the room's own speed-ups.
- **After:** a result card such as "2 of 3 ✓", one hint for each miss
  naming the topic to publish or call, then **Try again** and **🎬 Clip**.
  **What your robot did** lists, in moment time, the robot's light changes
  (`light/drawn`), gestures (`body/gesture`) and spoken lines (`voice/said`) during the run,
  to set beside the goals.

Before a program run, Mirror asks `sim/play` (with an empty request) how many
subscriptions each topic has, and subtracts its own. If nothing else listens, the card
says no program is listening yet and offers **Try anyway**, so a first-timer doesn't
sit through a run that can only score nothing.

1×, 2× or 4× apply to the next run. Changing speed while playing starts a
new run because the simulator sets speed at launch. Pause and resume keep
room time. Fold with − while playing, or choose **None: just the room** to
stop. T hides the interface without stopping playback. **M** opens or folds the player and **P** pauses or
resumes a run (not while typing). A run started from
a terminal (`pai sim play build-light`) opens here too.

## Writing a moment for the player

Mirror reads everything from the scene file through `sim/scene`, and the
live results from `sim/stage` (whose `example` says whether a run is the bundled example, so
only a learner's own runs count as progress or tries):

| Field | Where | What the player does with it |
|---|---|---|
| `story` | moment | The card's one line and the first caption. Falls back to `promise` |
| `starter` | moment | Python starter code, as an array of lines. Scene strings cannot hold newlines or `://`. Print a line starting `Ready` once it listens. It may leave a TODO for the learner |
| `starter_js` | moment | The same in JavaScript; the card offers Python and JavaScript |
| `answer`, `answer_js` | moment | The complete program, required when the starter leaves a TODO. After three missed runs the result card offers **💡 Show me the answer** |
| `level` | moment | `easy`, `normal` or `expert`: a badge on the card, and the picker lists the easiest first |
| `example` | moment | Shows **Watch the example** when the simulator has a bundled example for it |
| `caption` | step | The story caption while playing. Give every `event`, `screen` and `sound` step one |
| `group` | goal | The plain checklist line. Goals sharing a group tick as one; three groups at most |
| `hint` | goal | Shown on the result card when this goal misses. Without one, Mirror names the goal's topic and window |

Every starter (or its answer) is run as a test against a real simulator at 2×:
`PAI_STARTERS=1 python -m pytest sdk/python/tests/test_moment_starters.py` from the
repository (or `PAI_STARTERS=<room or moment>` for one). JavaScript runs need Node 22.

## Clip

**🎬 Clip** appears once replay has finished capturing the run: it sets
`document.body.dataset.runClip = 'ready'` and dispatches `mirror:clip-ready` on `window`
(after the recorder's short tail). Clicking it dispatches a cancelable `mirror:clip` event on `window` with
`{ moment, title, score, since, until }` (`performance.now()` times of the
run). The replay module claims it when it captured that run and opens its
clip panel with the score. If nothing claims it, the card says the run was
not captured and drops the button.

## Try your own program

1. Pick **Build light**. With the SDK installed, set `ROBOT` to your
   simulator's address and run `python dev/build-light.py` from this folder.
   The [sample program](dev/build-light.py) listens on `work/build`.
2. When the terminal says **Ready for Build light**, press **Try my program**.
   The program turns the light red for a failure and green for a pass.
   The result card shows 3 of 3 at 45 seconds. Stop it with Ctrl+C.

The live browser test runs this same program in a separate process.
After building Mirror and setting up the test bridge, run
`npm run test:e2e -- tests/moments`. When testing before #11335 lands,
point `MIRROR_SIM_SRC` at its `sdk/python/src` with the morning scripts
installed in its `sdk/scenes`.

## Events for other modules

- `mirror:clip` (above), dispatched by the result card.
- People's voices come from the simulator when it offers `sim/speech` with a `voice`
  (#11407): Mirror asks for the line in that person's local voice name, plays the PCM
  through Web Audio and hands it to replay as what the robot's microphones hear, so a clip
  has it. It uses the audio only when the reply echoes the voice it asked for, so an older
  simulator never gives people the robot's voice; otherwise browser speech speaks the line.
- `mirror:moments` on `window` (no detail) opens the player and its chooser, when this room has moments.
- `mirror:say` on `window`, while a person's line is spoken: `{ who, text, seconds }` when the
  voice starts (`seconds` is an estimate) and `{ who, text: null }` when it ends, so the person's
  mouth can follow the voice.
