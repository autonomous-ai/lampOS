# Turning the lamp off safely (#3697)

Until now the only way to turn a lamp off was to pull the plug, which can
corrupt the SD card. V1 had a shutdown from the app, from a held button and by
voice; `v1-verdicts.md` says how to rebuild it: the buttons are needed
(GO-2.20), a destructive action happens on release by hold time (HAL-5.7), the
servos are parked before the power goes (HAL-5.18), and the park is V1's order,
"move to rest over 2 s, wait 0.4 s, then torque off, reporting each joint"
(HAL-4.12).

This page is the lamp's side of it. The first change builds the runner and the
body's let-go; the ways a person asks come after it (below).

## The runner

`lamp-setup` owns it, beside the reset: the reset already stops the lamp with
every part named and read back stopped (`reset::stop_and_wait`), hands itself to
a unit of its own so that stopping the lamp cannot stop it, holds the setup
light's ring writer, and builds against `lamp-update`'s lock. The keeper owns
`lamp/pause`, which the runner asks of it (`lamp-keeper pause`), and the body
owns the servo port, which the runner asks of it (`lamp-body-measure let-go`).

```sh
lamp-setup shutdown [--dry-run]       # hands shutdown-now to lamp-setup-shutdown, a unit of its own
lamp-setup shutdown-now [--dry-run]   # the shutdown itself, as root
```

`shutdown` runs `systemd-run --no-block --collect --unit=lamp-setup-shutdown
--property=Type=oneshot lamp-setup shutdown-now`, outside `lampos.target`, as the
reset's `lamp-setup-wipe` is started.

`shutdown-now`, as root, in order, one journal line a step (`lamp-setup:
shutdown: ...`) and one JSON line of the steps at the end:

| Step | What | Bound |
|---|---|---|
| Refused | While `lamp-update` holds its lock (an update installs), or the lock cannot be checked, nothing is done: `{"refused": ...}`, exit 1. Otherwise the lock is held to the end, so no update starts under the shutdown. | waited for up to 5 s (`LOCK_WAIT`), as the change helper lets it go; the helper's own take doesn't wait |
| Say | The lamp says `shutdown::GOING_TO_SLEEP`, "Going to sleep now. Unplug me when my light turns green.", through the voice's say service (`LAMP_SAY_SOCKET`, `/run/lampos-say/say.sock`; speaking-first.md, "the say service"), from the skill `shutdown` at priority 9. First as `text` with `"cache": true` (speaking-first.md, "A cached line"): played from the voice's speech cache, the line rendered once in the lamp's own speech voice and kept on the lamp, keyed by the SHA-256 of voice, model, language and these words (the text is `lamp_msgs::GOING_TO_SLEEP`, one source for both), and rendered by the voice at its start, so it needs no model and no network at the shutdown: on lamp-52e6 a `text` say answered `dropped: no_audio_answer` after 3 s, a voice restarted 2 min before, and the lamp powered off silently. The skill `shutdown` is root's alone, and its say is the lamp's last words (speaking-first.md, "The shutdown's last words"): taken before any other, held by no quiet, rarity, listening or speaking gate, the lamp's own speech cut for it, so a shutdown asked right after a turn or while the lamp speaks is still said; only the keeper's pause and the privacy switch keep it silent (`the lamp is muted`). Not played (no cache: `the speech cache is off`; never rendered and offline), the same words follow as `text` for the voice's model, in the time left. Either way it waits for `{"outcome":"spoken"}`, played whole. Neither: said as "not said (the cached line: ...; the words: ...)", and the shutdown goes on. A dry run says it too, so that it can be heard. | 10 s (`SAY_WITHIN`), the cached line and the words together |
| Chime | Only on a lamp not set up yet (no `/var/lib/lampos-setup/done`), whose say was not played: before setup no voice runs, and a silent shutdown reads wrong. The lamp's own chime (`shutdown::chime`), two soft falling notes, G5 then C5, each ringing out as a small bell does, about 1.4 s, no sample past -20 dBFS (`CHIME_PEAK`), 16-bit mono at 24 kHz, played by `aplay` onto `plug:device_speaker`, the board's speaker as the voice names it (`CHIME_PLAYER`). After setup a say that failed plays no chime: the voice's mute and volume are not gone around (`a_set_up_lamp_never_chimes`). A chime that fails is said and the shutdown goes on. | 5 s (`CHIME_WITHIN`), then the player is ended |
| Pause | `lamp-keeper pause`: each part that honours `lamp/pause` takes no new work, and the body goes to rest, folding if it stands. A product lamp has no keeper (lamp-52e6 on 7071): that is said as "no keeper on this lamp: the body rests as it stops", and no resume is asked; any other failed pause is said too. Either way the body's own stop folds it. | one command |
| Rest | The body's `body/joint_states`, fresh, every 100 ms: every joint still within 0.01 rad (about 6 counts) for 2 s (`STILL_FOR`, HAL-4.12's two seconds). Not waited for when the body's service is not active (`systemctl is-active lamp-body.service`, `BODY_RUNNING`), as before setup, when it never started: said as "no body runs on this lamp: nothing to rest" (`no_body`). | 15 s (`REST_WITHIN`): a standing lamp folds over its 6 s stand time and is then still for 2 s. After it the shutdown goes on and says so. |
| Stop | `systemctl stop lampos.target` with every part named and each read back `inactive` or `failed`, and the reset's starters and writers stopped with it (`reset::stop_and_wait`). The body folds on its stop and keeps its torque. Stopped, the pause is cleared, so a lamp started again without a power-up is not left paused. The voice is stopped on its own first, with `lampos-setup-done.path`, which would otherwise start the target, and with it the voice, again while it stops (lamp-52e6, 28 Oct: the voice back for 6 s between the two stops) (`VOICE_FIRST`; a dry run starts the path again with the rest): a voice that loses the privacy switch while it stops counts it a fault, so its restart guard muted lamp-52e6 at each next power-on (27 Oct). Every other stop of the target is voice-first by the units themselves: the product's `lamp-voice.service` is `After=lamp-controls.service` and lamp-controls is no longer after the voice, so `systemctl stop lampos.target`, the reset's `reset::stop_and_wait` and the keeper's `stop lamp` and `restart` (the app's restart) stop the voice before Controls. `VOICE_FIRST` stays for a lamp whose units are older. | each part's own `TimeoutStopSec` (the body's 25 s) |
| Let go | 0.4 s after the stop (`LET_GO_AFTER`, HAL-4.12), `lamp-body-measure let-go` as the body's user (`setpriv --reuid=lampos --regid=lampos --groups=dialout`; the servo port's owner refuses root): it takes the port and its lock as the body does, reads each joint, and only for a lamp that is down, the head within 20 counts of `lamp.env`'s `--home` and the arm within 20 of its `--folded-arm` (a seated lamp has none, and its arm is not judged), writes torque off to all five and reads each joint's torque back. One JSON line, each joint with where it was and its torque. A lamp found up keeps its torque: let go, it would fall. | the port's own read deadlines, well under a second |
| Light | Only after a let-go whose report says so, `"let_go": {"let_go": true, …}` under the port's report, or one whose five joints all read back with torque off (`"torque": 0`): a body that never ran, as before setup, holds nothing, and its let-go finds the arm where a hand left it, says it is not down and writes nothing, yet no joint is up on its torque (lamp-4ace on its hotspot, 4 Dec: all five read 0 and the ring stayed dark; `only_all_five_read_back_off_count_as_let_go_when_not_down`). Then the setup light's ring writer (`lamp_ring::linux::open_setup`, which the voice has let go with its stop) shows the whole ring in soft green, steady (`SetupLook::Unplug`), and is left with that frame on. A lamp not let go (found up, `"let_go": false`, or a let-go that failed) is never lit green, since green is the "Unplug me" the lamp just said and an arm held up by its torque would fall: `not_lit` "not let go: keep it plugged in" (`NOT_LET_GO`; `a_lamp_not_let_go_never_turns_the_ring_green`). | one frame |
| Sync | `sync`. | |
| Power off | `systemctl poweroff`; one that fails is forced once synced, as the reset forces its reboot. With `--dry-run`: not run, and `dry run: would run /usr/bin/systemctl poweroff` said instead. | |

Nothing that fails stops it short of the power: a step that fails is said, and
the next runs. A lamp that asked to be turned off and is left half stopped
helps nobody, and the system's own poweroff stops what is left in its order.
This is the reset's policy for a stop that fails (it reboots all the same). A
body that never shows rest is stopped after 15 s; its stop folds it, and the
let-go writes nothing to a lamp it finds up.

`--dry-run` does everything but the poweroff: the lamp says its line, is paused, stopped, let
go and lit, and then starts again every `lamp*` unit that was active before its stop and is not after (`systemctl list-units --state=active lamp*` read before and after, then one `systemctl start`; an accepted connection's `@` instance is left to its socket), said as `dry run: started again ...`. The stop ends more than `lampos.target`'s parts: the reset's writers and starters (`reset::WRITERS`, `reset::STARTERS`), `lamp-update.service` among them (WantedBy `multi-user.target`), which `systemctl restart lampos.target` never brought back after a dry run on a real lamp. A real power-off reads and starts nothing. `systemctl stop lampos.target` warns that `lampos-setup-done.path` can start the target again: before a power-off that does not matter.

## The switch

`LAMP_SHUTDOWN` (`on` exactly; off unless set; `switches.md`) is for the ways
a person asks: `lamp-cloud` reads it for the app (below); the button's, below; the voice's
comes with a later change. The runner itself is not behind it: it is only ever started by
one of those, or by hand. The product sets it on in every unit whose part reads it (#4867).
For the button it is set on three units: Controls
(`lamp-controls.service`), the voice (`lamp-voice.service`, which hands it to
its ring worker, and to its provider worker so a model with no
`prepare_to_unplug` says to turn it off from the app first, #4595, unplug.md) and setup's watcher (`lamp-setup-reset.service`).
The product leaves it off in all four, those three and `lamp-cloud.service`,
until the button's 5 to 15 s hold, beside the 2 to 5 s sleep on the same
button, is checked on a product lamp (#3697). The app's Turn off was shown
on lamp-0c89 (#3698) and was on with it in #4633; it comes back with the
switch. Setup's
`the_product_sets_the_shutdown_switch_in_every_unit_whose_part_reads_it_or_in_none`
fails if the product sets it in some of those units and not the others, or
if a part that reads it has no unit listed.

## The request

Whoever asks, the lamp is asked the same way: one bus message, which only
setup's watcher acts on. Nobody else runs a root command. On a product lamp
there is no keeper; `lamp-setup watch-reset` (`lamp-setup-reset.service`,
root) is the only privileged part that runs, so it is the one that listens.

- Topic `lamp/shutdown_request`, type `lamp_msgs/ShutdownRequest` (version 1,
  an event lasting 2 s): `{stamp: {clock_id, at_us, sequence}, source,
  reason}`. The stamp is the asker's boot clock (`boot_id`); `reason` is for
  the journal (1 to 200 bytes).
- `source` is `button` (published by `controls`), the only source: the app
  asks through setup's change helper instead ([below](#the-ways-a-person-asks)). A request is taken only from its
  source's own bus publisher; a source this build does not know does not
  parse.
- `ShutdownRequest::accept` (in `lamp-msgs`) takes any source the same way:
  valid, from that source's publisher, this boot's clock, younger than 2 s
  (`SHUTDOWN_REQUEST_TTL_US`). The watcher adds its own checks: its
  `LAMP_SHUTDOWN` on, and `--enable`. Off, a valid request is logged
  (`… not acted on, LAMP_SHUTDOWN is not on`) and nothing happens.
- An accepted request starts `lamp-setup shutdown` (the detached runner
  above) unless the runner is still at work: its unit `lamp-setup-shutdown`
  loaded (`systemctl show -p LoadState`), when it is logged `already turning
  off`. The watcher keeps no flag of its own: a runner that refused (an update
  installing) or ended without powering off is collected (`--collect`), so
  the next request, a second hold, starts it again (#3729). A start that
  fails is logged, and the reset is still watched.

## The button held

The primary button (the one whose short press is Stop, or wakes a sleeping
lamp as a head tap does (#9036, controls.md), and whose 2 s hold
puts the lamp to sleep, as in V1), released by hold time (HAL-5.7):

| Held, then released | `LAMP_SHUTDOWN` off | `LAMP_SHUTDOWN=on` |
|---|---|---|
| under 2 s | Stop; on a sleeping lamp, a wake | Stop; on a sleeping lamp, a wake |
| 2 s to under 5 s | sleep | sleep |
| 5 s to 15 s | sleep | **turn off**: no sleep; one `lamp/shutdown_request` from `button` |
| over 15 s | sleep | nothing (cancelled, V1's 5 to 10 s window, widened) |

**Touch it, press it, or replug it, and it's back; the privacy switch is the
only thing that stays** (#9036, controls.md). A head tap or a short press
ends a sleep, the app's `mic.set` may end it, and pulling the plug ends it
too: a replugged lamp comes back listening and
says "I'm back and listening." once, only when the cut ended a sleep. The
privacy switch keeps its closed state across a replug. Use the privacy
switch to keep me from listening, even across a power cut.

Nothing happens before the release. Controls' touch path publishes the hold
on `controls/touch` as `TouchIntent::Shutdown` (not retained in
`controls/touch_state`'s `latest`) and, from an enabled Controls, the request.
Its legacy engine, which gives the voice its hold (a sleep, #9036) in touch mode, asks no sleep
for a hold of 5 s or more with the switch on.

While the button is held from 5 s to 15 s, the ring shows the warning: the
whole ring in the setup light's amber (`SetupLook::Failed`, no channel over
24), steady, in place of its face. The voice's ring worker reads the button's
held time from `controls/touch_state` (`held_us`, as for the head's
countdown) and draws through its usual authority: a resting frame only while
the lamp may listen, so a lamp that is muted shows no warning. Past 15 s the
warning goes, as the hold no longer asks anything.
Before 5 s, from 2 s, the ring shows the sleep hold's cue instead: a steady
soft blue (#9208, ring-choreography.md "The button's sleep cue"). The ring
reads the button for that cue with the switch off too.

`lamp-setup-reset.service` needs its reset plan to start
(`ConditionPathExists=/etc/lampOS/setup/reset-plan.json`); without it the
button's request is not heard.

### Before setup

On its setup hotspot a lamp runs neither `lampos.target`'s Controls nor its
watcher: both wait for setup's marker. Before this, the button held 5 to 15 s
did nothing there (lamp-4ace, 4 Dec). Two units of their own run the same
commands only while the marker is missing, each enabled for
`multi-user.target` and for `lamp-setup.service`, so a reset that starts setup
again in place starts them too:

- `lamp-controls-setup.service`: Controls as `lamp-controls.service` runs it
  (`--touch`, `LAMP_PRIVACY_CONTROLS=on`, `LAMP_SHUTDOWN=on`).
  `Conflicts=lamp-controls.service`: when the marker starts the target, it
  stops first and the GPIO lines are free.
- `lamp-setup-watch.service`: `lamp-setup watch-reset` as
  `lamp-setup-reset.service` runs it, which starts the shutdown on the
  button's request. `Conflicts=lamp-setup-reset.service`. The reset button
  held 5 s resets as after setup.

No voice runs before setup, so the warning while held is setup's own light
(`lamp-setup serve`, the only writer of the ring then, with
`LAMP_SHUTDOWN=on` in `lamp-setup.service`): it reads the button's
`held_us` from `controls/touch_state` every 50 ms (`light::primary_held`,
the ring worker's own rule) and shows the same steady amber
(`light::WARNING`) in place of its breath while the hold is in the window,
the breath coming back past 15 s. The lamp's words are its chime instead
(the steps above), the rest is not waited for, and the ring turns green once
the let-go reads all five off.

## The ways a person asks

1. **The app** (Mobile's off button, #3698): `system.shutdown` to
   `lamp-cloud`, which sends `{"shutdown":"lamp"}` to setup's change helper
   (`lamp-setup change` on `/run/lampos-setup-change/change.sock`, root's,
   on every lamp; setup.md, "Changed after setup"). The helper takes
   lamp-update's lock without waiting: held by an update (or not checkable),
   it refuses with why ("an update is being installed: try again once it is
   done"). Otherwise it lets the lock go, answers
   `{"done":{"shutting_down":true}}`, so the app hears `success` before the
   lamp goes down, and starts `lamp-setup shutdown` (the runner above, which
   takes the lock again itself, waiting up to 5 s for the helper to let it
   go, `shutdown::LOCK_WAIT`, and refuses, logged, if an update holds it past
   that). `lamp-cloud` keeps the yes for 60 s: an app that asks again within
   it is answered the same and the helper is asked once; after it, a lamp
   still on is asked again (cloud.md, "The lamp turned off from the app").
   No keeper is needed: a product lamp has none.

2. **The button held**, acting on release by hold time (HAL-5.7), with
   warning lights while it is held: [The button held](#the-button-held),
   through [The request](#the-request).

3. **"I'm unplugging you"** (#5763): with `LAMP_UNPLUG=on` and
   `LAMP_UNPLUG_OFF_SOCKET` set (both in the product), the prepare-unplug
   skill's confirmed fold asks the change helper the same
   `{"shutdown":"lamp"}` as the app (the helper takes that one request from
   `lamp-skills.service` and no other, #5747), so the person hears this runner's line,
   not "You can unplug me now" from a running lamp (unplug.md, step 7).

Still to come:

4. Voice: "Lamp, turn off", only with a spoken yes, never on a guess. The
   runner itself says it is going to sleep first (the Say step). Its first
   use is the product's unplug: a confirmed fold asks, and only a spoken
   yes (`first_stand::is_yes`) sends the helper's request (unplug.md, step 7).

The button (and later the voice) asks through [the request](#the-request); every way is behind `LAMP_SHUTDOWN`.

## Not yet seen on a lamp

Host tests only (`lamp-setup`'s `shutdown`, its watcher on a real bus and its
change helper's answer under a held update lock, `lamp-body`'s let-go against
simulated servos, `lamp-cloud`'s `system.shutdown` against a stand-in helper
answering with the helper's own code, Controls' holds of 1, 3, 6 and 20 s with
the switch on and off, the ring's warning window). Not seen on a lamp: the
amber while held on a set-up lamp, and how soon after the release the runner
starts. Seen on lamp-4ace before setup, 4 Dec, with the two units alone: the
button held 7.0 s, the request taken, the runner started in the same second,
and the lamp off 17 s later, silent and dark (no voice, a 15 s wait for a body
that was not running, and no green); the chime, the warning and the green
light were added for that. On a lamp still to see: the app's `success`
before the lamp goes down, and the helper's `systemd-run` from its sandboxed
unit; the rest proof on a standing lamp;
the let-go's per-joint read-back; whether the ring keeps its frame after the
poweroff (it does only while the LEDs keep power); whether the servos keep
power after the board's poweroff; and a clean boot with no filesystem repair.

Related: preparing to unplug without turning off (unplug.md), the reset
(setup.md, "The reset"), the pause (keeper.md).
