# Lamp hardware test (bench and qualification)

The hardware side's bench scripts for production testing
([#1700](https://github.com/autonomous-ai/lampOS/issues/1700)), ported to V2
lamps one at a time ([#1764](https://github.com/autonomous-ai/lampOS/issues/1764),
item 3). How the hardware side works, and the stress tests these serve, are in
[lampOS/docs/hardware-process.md](../../../../lampOS/docs/hardware-process.md).
Every limit here is a proposal until the hardware lead approves it.

## `tools/burn-in.sh`: memory, storage and board heat

```bash
sudo ./burn-in.sh            # full run: RAM, 256 MB SD check, 10-minute heat soak
sudo ./burn-in.sh --quick    # spot check: 512 MB RAM, 64 MB SD, 60 s soak
sudo ./burn-in.sh --io-mbps 2 --io-mb 128   # gentler on the SD card
```

Needs root and `memtester`; `stress` is used when installed, otherwise shell
busy loops. Results go to `/var/lib/autonomous/burn-in.{log,json}`.

| Stage | What runs | Pass |
|---|---|---|
| Memory | `memtester` over the free RAM, less 1 GB | no mismatch |
| Storage | ext4 state, then a write and read-back in 1 MB chunks, at most 4 MB/s, each chunk synced, lowest I/O priority, read with the cache bypassed | clean filesystem, checksums match |
| Board heat | every core loaded for 10 minutes | hottest zone under 85 °C for the whole run |

**Thermal guard.** For the whole run, memtester included, the hottest thermal
zone is read every second. At 85 °C the load (memtester, the soak) is paused,
and resumed at 80 °C. At 88 °C the load is killed and the run is stopped, so
the CPU never reaches 90 °C. Pausing at the pass limit means a pause is already
a thermal FAIL: the guard protects the board without hiding a bad heatsink or
a stopped fan.

**Exit codes.** 0 PASS, 1 FAIL, 2 could not run, 3 INCOMPLETE: a stage was
skipped or stopped. A skipped or stopped stage is never a pass.

A run moves no part of the lamp, but it heats the board and writes to the SD
card: on a lamp, only with its person's yes.

## `tools/routine-run.py`: the routine run, each step spoken

The routine cases of [cases/test-cases-v0.toml](cases/test-cases-v0.toml) on one
V2 lamp, in order: assembly inspection, head pads (`steps.sh` step 2), the
factory self-test (step 4), ring pixels, privacy switch, speaker buzz, the
spoken exchange. Each step is announced on the lamp's speaker first, as the
bench test `lamp_fulltest.py` does. It writes `answers.json` and
`selftest.json` for `lamp-station`. An unanswered question or a step that
could not run is `not_checked`, never a pass.

```bash
bash tools/make-prompts.sh prompts          # once, on a Mac: the spoken prompts (not committed)
scp -r prompts tools orangepi@<lamp>:/tmp/
ssh orangepi@<lamp> 'sudo mkdir -p /var/lib/lamp-test/factory && sudo cp -r /tmp/prompts /tmp/tools /var/lib/lamp-test/'
# steps.sh from lampOS/deploy/factory/ goes to /var/lib/lamp-test/factory/steps.sh
lamp-lock.sh <lamp> run <builder> <session> routine -- \
  ssh -t orangepi@<lamp> sudo python3 /var/lib/lamp-test/tools/routine-run.py --unit-id <lamp>
```

- **The prompts** are short phrases from macOS `say`, levelled to about
  -20 dBFS, the lamp's own speech, and played at the lamp's own volume. The
  runner never changes the volume and never plays a tone. `--no-voice` mutes
  them, and a missing prompt is silence.
- **lamp-voice holds the speaker on V2.** So each prompt is played with
  lamp-voice stopped, and lamp-voice is started again (`--voice-settle`, 6 s)
  before every step that needs it. A prompt is always finished before a step
  uses the microphones or speaker.
- **Post a slot first:** the prompts, the self-test and the spoken exchange
  make sound, so post `PLAYING <lamp> HH:MM–HH:MM` on the software Queue
  (#3126) before a run, as every builder does (hardware-process.md, "How a
  hardware builder works").
- `--only` / `--skip` take the step names; `--dry-run` says what it would do.
- `tools/routine-run-test.py` tests it on a host with stand-ins (no lamp, no sound).

## `tools/factory-voice.py`: the factory steps, each step spoken

`steps.sh` (4c, 4c4) with every step told to the person at the lamp on the
lamp's own speaker, as it is needed ([#3576](https://github.com/autonomous-ai/lampOS/issues/3576)).
On [#3530](https://github.com/autonomous-ai/lampOS/issues/3530) the self-test's
20 s touch window closed four times before its console prompt reached the lamp.
`steps.sh` runs unchanged under a pseudo-terminal: its questions, its output,
Ctrl-C and its exit status are its own.

```bash
bash tools/make-prompts.sh prompts          # once, on a Mac: includes the factory_* prompts
# prompts to /var/lib/lamp-test/prompts, factory-voice.py beside steps.sh, as above
sudo python3 factory-voice.py -- ./steps.sh --unit-id <ID> --write --to 3     # 4c1-4c3, lamp unset
sudo python3 factory-voice.py -- ./steps.sh --unit-id <ID> --write --from 4   # 4c4, lamp set up
```

- **What it says.**
  - **Each question:** what to do, then "Say ready when you are ready".
  - **Step 1:** each stand, "Arm measured", and a refused rest read ("My head
    is not on its stop…").
  - **Step 2:** the head pads' timeline, started at the yes. It fits inside
    discover-head's fixed 40 s:
    - hands away for 11 s;
    - then **10 s for pad one** ("Press and hold it for two seconds,
      twice");
    - 10 s for pad two;
    - any other pad until 39 s.
- **`--auto`, one go.** At each question (the stand, letting a held lamp go,
  the head pads, the self-test) the lamp says what to do, then "Starting in
  five seconds", and answers the question itself after those 5 s. The reset
  is never answered for the person. Ctrl-C stops at any time.
  `factory-lamp.sh` runs this way by default; `ASK=1` answers each question
  at the laptop.
  - **Step 4:** the self-test's touch window as it opens, its result and the
    reset.
  - **Any failed step:** "A step failed. Please check the laptop."
- **The strip.** On r2 the base strip is not read (`LAMP_CONTROLS_STRIP` is
  unset), so the touch window asks for the head and the button only; `--strip`
  asks for the swipe too.
- **The speaker.**
  - **Steps 1 to 3** run on a lamp not set up: lamp-voice is not running and
    `aplay -D device_speaker` has the speaker.
  - **Step 4** runs on a set-up lamp. lamp-voice holds the speaker the whole
    time it runs (a continuous PCM clock, `crates/voice/src/playback.rs`) and
    must keep running for the self-test. So before `steps.sh` starts, as
    `routine-run.py` does, lamp-voice is stopped and the whole self-test is
    told up front: "In about one minute I will stand up. When I am up, touch
    my head, then press my button. Keep doing it for twenty seconds." Then
    lamp-voice is started again and given `--voice-settle` (6 s). During step
    4 a prompt the speaker refuses is skipped and said once on the console.
  - **`--auto-reset`** (a batch's explicit choice) answers a passed
    self-test's reset too, after `--before-reset CMD` has run.
- **A factory tool, not the product:** the prompts belong to the hardware
  team's bench and are never part of the image.
- `--no-voice` mutes it and `--dry-run` prints each prompt instead.
  `tools/factory-voice-test.py` tests it on a host with stand-ins (no lamp, no
  sound).

## `tools/factory-lamp.sh` and `tools/factory-run.sh`: many lamps from one Mac

Each lamp runs its own factory steps (`factory-run.sh`, started detached on
the lamp) and says every step on its speaker. The Mac only starts runs and
collects results, so one person keeps several lamps going at once:

```bash
export LAMP_PASS=<lamp password> STEPS=<steps.sh from lamp-voice> STEPS_SHA=<its sha256> PROMPTS=prompts
tools/factory-lamp.sh start 3e83 29e7 75c9     # unset lamps: ~20 s each over its hotspot, then the next
tools/factory-lamp.sh follow 3e83              # optional: watch one lamp's run
# … set every lamp up from the app (iPhone Auto-Join off) …
RESET=yes tools/factory-lamp.sh selftest 172.168.20.180 172.168.20.189   # all at once, bench network
tools/factory-lamp.sh collect 3e83 29e7 75c9   # one table: factory-records.csv
```

**The unset run, on the lamp:**
1. **Checks:** r2 (no `country_code`), 4b (camera `01da:5875@3-1.1.4`), 4f, 4g, and that the lamp is unset.
2. **The head onto its stop:** `head-nudge.py`, when the rest read refuses.
3. **Step 1, the arm stand.**
4. **Every input in one window** (`input-check.py`, below).
5. **Step 3, the key.**
6. **4d:** `--gaze`.
7. **4h:** the arm stress test.

**Lamp body v2** (14 Dec, posed by hand on lamp-f76a): it has two new stands for mass production, because many elbow servos (servo 3) overheat at the old stand.
- **Lower stand:** the elbow stays folded and does almost no work. Shoulder +431, elbow +1, head pitch −994 from the lamp's rest. On f76a: 2473/2050/1018.
- **High stand:** moves servos 2, 3 and 5. Shoulder +701, elbow +342, head pitch −810. On f76a: 2743/2391/1202.

`BODY_V2=yes factory-lamp.sh start ID` makes 4h cycle rest → lower stand → high stand → rest, for 5 min, then holds the lower stand, the lamp's everyday v2 stand, for the other 20 of the 25 min (the hardware lead, 18 Dec). On v2 the elbow carries almost no load, so the hold is what heats the shoulder (servo 2). Standing, the temperature register reads high at random, so the hold keeps the lowest of five reads, folds for a clean read when one reaches 60 C, and fails only on a clean 60 C, as the cycle does. It ends folded with a clean read. At each stand it holds 4 s, then swings the base yaw ±250 and the wrist roll ±300 (servos 1 and 4). `BODY_V2_LOWER` and `BODY_V2_HIGH` (`SHOULDER,ELBOW,PITCH` offsets) replace the stands. 

**A check left out is never a pass.** A run with `/home/orangepi/NO_CAMERA_OK` (the camera is out, the rest tested anyway) or with `SERVO_STRESS_MIN=0` (no arm stress) ends as `RESULT_UNSET=PARTLY TESTED: not tested: …`. The Device Tests API gets it as `partial`. Its status starts with `FAIL unset: partly tested`, so nothing follows, resets or ships it as passed. The lamp passes only on a run with nothing left out.

**The servos are let go** whenever the run has stopped lamp-body, which leaves them holding: before the inputs are read, and when the run ends with lamp-body stopped (a failure). `servo-calibrate.py release` turns torque off on all five and reads it back, recorded as `SERVO_RELEASED`; an arm that is not folded is left holding, so that it does not drop.

The person answers nothing: each question is said, then "Starting in five seconds", then answered (`factory-voice.py --auto`).

**The self-test (step 4)** runs on set-up lamps in parallel.
- **The ring:** the hardware process accepts a colour drawn **within 4 s**; lamp-selftest allows 1 s, which can't be changed. When the ring is the self-test's only failed part, `ring-check.py` decides it. Any other failed part fails the lamp.
- **Not checked:** only `touch_by_hand` and `storage` may be not checked (#3530; `ALLOWED_NOT_CHECKED`). Any other part not checked (`head_move` while the lamp listens or a joint is warm, the speaker, the camera) fails the step, to be run again, and the lamp is never reset.
- **The reset:** with `RESET=yes`, a passed lamp is reset for packing the way `steps.sh` resets it. Its record is written first; then the lamp is stopped and each part waited on, then `lamp-setup reset-now` runs as `lamp-setup-wipe`.

**On the lamp, in `/var/lib/lamp-test`** (outside the reset's wipe list, so it survives the 5 s reset):
- `factory.env` — the record:
  - `HAT` (`v1` or `v2`, and why);
  - `HEAD_PAD_LINES` (two of 37, 96, 97, 98, differing by unit; 99 and 98 on HAT v2);
  - `BUTTON_PRIMARY`, `RESET_BUTTON`, `PRIVACY_SWITCH` (on HAT v2: `BUTTON_PRIMARY`, `BUTTON_BT3`, `SLIDE_SWITCH`, `PRIVACY_MAP`, `PRIVACY_PINS`);
  - `HEAD_REST`, `BODY_POSES`;
  - each step's result, `SELFTEST_FAILED`, the build and `steps.sh`'s sha256.
- `factory-run.log` — everything the steps printed.
- `factory-run.status` — `RUNNING <step>`, `PASS <mode>` or `FAIL <mode>: <why>` (`FAIL unset: partly tested, not tested: …` when a check was left out).
- `history/<start>-<mode>-<pass or fail>/` — each run's own copy of the record, its part of the log and the files its steps wrote, so the next run does not write over them.

**The Mac:** each unset lamp is at `192.168.100.1`, so each gets its own `known_hosts` (in `STATE`, default `~/.factory-lamp`), and its hostname is read before anything runs. A re-flashed card's new host key is accepted once, and that hostname check decides. `follow` and `collect` use the bench network first, and a lamp's hotspot only when it is unset.

## `tools/results.py`: every lamp's results, saved and read back

Each lamp's test results are kept in three places:

| Where | What | How long |
|---|---|---|
| The lamp | `/var/lib/lamp-test`: the record and every run's own copy | through a factory reset |
| The bench Mac | `~/.factory-lamp/records/lamp-ID/`: the same, with the burn-in's result and the backend's entries (`device-tests.json`) | always; what changes on the lamp is kept in `before/` |
| The backend | the Device Tests API | 90 days |

```bash
tools/results.py                          # one line a lamp: its last factory run
tools/results.py 17f0                     # every test of one lamp, then its last record
tools/results.py --key SERVO_STRESS       # one key of every lamp's record (more: KEY,KEY)
tools/results.py --fail --since 2026-12-10
tools/results.py pull                     # the backend's entries for every lamp, onto this Mac
tools/results.py save 17f0 <ip>           # one lamp's results, off the lamp now
```

**Saving is automatic:** the bench's factory-env and burn-in scripts save when the run ends, `factory-lamp.sh` when `follow` or `collect` ends, and `bench/reset-lamp.sh` before every reset. **A lamp whose results did not reach the Mac is not reset.** A run the lamp could not send itself (on its own hotspot, or without the key) is sent by the Mac; with no internet there either, the next save sends it. A run started by hand needs `results.py save ID IP` after it. A self-test with `RESET=yes` resets the lamp by itself, so its result goes to the backend and stays on the lamp: `results.py pull` brings it to the Mac.

## `tools/input-check.py`: every input in one window

```bash
sudo python3 input-check.py            # 30 s touch and press, 30 s hands off, write the pins
sudo python3 input-check.py --dry-run  # the same reading, nothing written
```

**The windows** (nobody races a clock):
1. **Waiting.** The lamp says "Input test. Touch any head pad or press my button to begin." and waits up to 5 min (`--wait-seconds`).
2. **30 s touch,** from that first touch, which counts: "Thirty seconds. Touch each head pad, press my button, and press the reset button briefly. Any order, as many times as you like."
3. **Hands off.** After "Now hands off me", touches finishing late still count as touches. The 30 s quiet window opens only once nothing has been touched for 3 s (`--settle-seconds`).

**What it reads:**
- the four pad candidates, each probed with both pulls (a driven line is a pad's chip, and its level is its rest);
- the button (line 99), the reset (line 100) and the privacy switch (chip 1, line 9), where the pins file names them.

**When it passes:**
- two or more pads, each touched twice or held 0.5 s, and still in the quiet window, as `steps.sh` judges;
- the button and the reset each pressed;
- nothing stuck.

The privacy switch is recorded whether or not it moved.

**What it writes:** the pads into the pins file exactly as `steps.sh` step 2 writes them (`head_pads` and `head_rest`, which lamp-controls reads, #711), with the profile kept beside. Every result goes out as `RECORD` lines for `factory.env`.

**lamp-controls is stopped** while the lines are read, so a reset held here resets nothing.

### HAT v1 and HAT v2

**A touched head pad says its number**, "one" or "two" (v2: Touch 1 and Touch 2; v1: by line), in the touch window and while `servo-calibrate.py` counts touches. It cuts a prompt short, so no touch is silent, except the one that opens the touch window: the prompt answers that. The sounds are `factory_number_*.wav`, from `make-prompts.sh`.

The main board decides which lines are read. `factory-run.sh` reads it first (`input-check.py --detect`) and records it as `HAT=`. `HAT=v1` or `HAT=v2` in the run's environment sets it instead.

- **How it is told:** v2's slide switch holds PL4 (chip 1, line 4) at a level in either position, through the HAT's 10 kΩ pull-up or the switch's ground. On v1 nothing is wired to PL4, so it follows each pull. PL5 (BT_3) is read beside it for the record. Both are read as inputs only.
- **HAT v1:** everything above.
- **HAT v2** ([`../hat-v2/pinmap.md`](../hat-v2/pinmap.md)):
  - **Pads:** Touch 1 and Touch 2, chip 0 lines 99 and 98, LOW when touched, with a pull-up. Both must pass.
  - **Buttons:** BT_2 (PL12) is the main button, recorded as `BUTTON_PRIMARY`. BT_3 (PL5), recorded as `BUTTON_BT3`, has no product role yet: it is pressed as v1's reset is, and it ends a calibration. Both must be pressed.
  - **Slide switch:** PL9 and PL4, recorded as `SLIDE_SWITCH` (moved or not, and an end that never moved is named). It fails with both ends low at once, a short: where it starts, or at any poll of the waiting, touch or hands-off window.
  - **Filter:** every v2 input is read as the hardware team's handoff of 8 Dec reads it (`hat_inputs.py`, `hat_test.py`). A pad counts as touched after 80 ms LOW and as released after 100 ms high, and a new touch waits 250 ms after a release; the buttons and the slide take 30 ms each way. The lit LED ring makes the touch chips blink LOW for a few ms: `input-check.py` drops those blinks, prints how many (`HAT v2 filter: … blinks dropped`) and keeps them in its report (`glitches`). servo-calibrate.py reads the inputs the same way.
  - **Never claimed by the input reads:** line 37 (MUTE_AMP, held only by the run's amp holder below), 96 (the fan's tacho), 97 (ENA_PWR, wired to 3V3), 100 (unused) and PK24 (line 344).
  - **The pins file is left as it is** (`PINS_FILE=not written`), but for its privacy section (next item). lamp-controls reads v1's lines and cannot read a button on `gpiochip1`, so a v2 profile waits for lampOS.
  - **Privacy slide:** privacy ON is the slide's position 2, PL9 high and PL4 low (the hardware lead, 9 Dec, read on a v2 lamp). lampOS reads the slide from the pins file's `privacy` section. Before build 19998 it takes only v1's, chip 1 line 9 LOW muted (any other section fails the whole pins file), so it reads the v2 slide backwards; from 19998 ([#9964](https://github.com/autonomous-ai/lampOS/pull/9964)) it takes the section as written. `factory-run.sh` records v2's section, `{"chip":"/dev/gpiochip1","line":9,"active_low":false,"pull":"up"}` (PL9 HIGH muted, so a lost contact or a slide between positions reads muted too), on every v2 lamp as `PRIVACY_MAP`. From `V2_PRIVACY_FROM_BUILD` (default 19998), the first lampOS build whose lamp-controls takes it, the run also writes it into the lamp's own pins file, which updates and the reset keep, with the old file kept beside (`PRIVACY_PINS=written`). On an older build, or with `V2_PRIVACY_FROM_BUILD=` empty: `PRIVACY_PINS=not written`. **Flash v2 lamps with an image from 19998 on**: on an older one the setup at the end has to take the dev way (below), and that lamp stays on its build.
  - **Both microphones are found and heard** before anything moves (`MIC_1`, `MIC_2`: which card, and its level), by `tools/hatv2/mics.py`, on every run. lampOS's own `asound.conf` puts mic 1 (`device_micro1`, the room's) on v1's C-Media card, so on v2 it is deaf until the setup below (lamp-17f0, 10 Dec). Mic 2 (`device_micro2`, the voice's) is the ReSpeaker Lite, or on the basic variant the one USB mic of any make that is not the camera's or the DAC's; mic 1 is the onboard codec, or the DAC's own input when a mic on CN1 is heard there. Every lamp has both (the hardware lead, 11 Dec), so nothing stands in for a missing one: without the USB mic the run fails and says what it saw on the HAT's USB port 2, such as a mic that connects as low-speed (its two data wires are likely swapped, lamp-776b). A mic that gives no audio or a flat line fails the run.
  - **The speaker is set for the run only** (`SPEAKER_LEVEL=70% (HAT v2: …)`, `LAMP_VOLUME=not set`). v2 has no C-Media speaker and lampOS has no v2 audio yet, so the run plays its prompts the way [`../hat-v2/docs/03_CHUC_NANG.md`](../hat-v2/docs/03_CHUC_NANG.md) (3.2, 3.3) does:
    - the ReSpeaker Lite (card `Lite`, 16 kHz only) through the softvol `HAT Volume`, at `LAMP_VOLUME`;
    - or, on the **basic** variant (the handoff's `asound.conf.basic`; `HAT_V2_AUDIO=basic`), the USB DAC that drives the amp in the ReSpeaker's place. `tools/hatv2/dac.sh` finds it on every run, whatever its make: the one USB sound card that plays and is neither a camera nor the voice mic (so far the AB17X, `001f:0b23`, on lamp-1baa, lamp-b841 and lamp-879b). It writes `/etc/udev/rules.d/90-lamp-hat-dac.rules` for that card's USB id, so the card is `lamp_dac` now and after each boot, and waits until the renamed card answers. No such card, or more than one, fails the run with the USB cards it saw. The DAC's own level (its first playback volume control, `Headset` on the AB17X) goes to 100% (the AB17X dropped off USB for a second there on lamp-17f0: the run waits up to 10 s for it and records `DAC_DROPPED`) and the softvol on the HDMI card to `LAMP_VOLUME`, as lampOS's speaker will be;
    - the TPA3138 amp unmuted while a prompt plays on either card (line 37, MUTE_AMP, held low; high again after 2 s of quiet, and when the run ends). The run waits for the holder to own line 37 and fails, with the holder's reason, if it cannot (the prompts would be silent).
  - **lamp-controls is held off until the next boot** (`CONTROLS=held off until the next boot`). It reads v2's floating line 100 as v1's reset button ([#9865](https://github.com/autonomous-ai/lampOS/issues/9865)), and it holds line 37. A runtime drop-in (`/run/systemd/system/lamp-controls.service.d/zz-factory-hat-v2.conf`) with a condition that never holds stops anything from starting it again during the run, including `lamp-voice`, which wants it; the run does not start it at the end. A reboot clears `/run`. v2 lamps stay unset and unshipped until #9865's fix is on stable.
    - Only the run's `aplay` sees it: an `aplay` first on `PATH` gives it its own `.asoundrc` in `/var/lib/lamp-test/hat-v2-audio`. lampOS's `/etc/asound.conf` is not touched, and nothing is kept after the run.
    - lamp-controls holds line 37 as a v1 pad, so it stays stopped for the run and is started again at the end.
    - The first prompt (`factory_run_start`) plays before the board is read, so it is silent. So is `factory_failed` when a run fails in its checks (the camera, the build): read the run's status instead.
  - **A passed run ends with the lamp's lampOS setup** (`tools/hatv2/hatv2-setup.sh`, recorded as `HATV2_*`; [#9865](https://github.com/autonomous-ai/lampOS/issues/9865)). lampOS has no v2 support yet, so the kit sets up each v2 lamp itself. It runs after the last prompt, and the run's amp holder hands line 37 over first. A failed setup fails the run. The reset and lampOS updates keep it all. By hand: `sudo bash hatv2/hatv2-setup.sh`, safe to run again. It installs:
    - **the HAT's overlays** (`uart7`, `pwm5`), from the lists in the hardware team's `setup_hat_test.sh` but without its `apt-get`: the image has the packages, and a lamp on its hotspot has no internet;
    - **the hardware team's `lamp-amp-auto` and `lamp-fan`** (`hatv2/code/`, from the 8 Dec handoff, unchanged). The fan follows temperature from the next boot;
    - **`/etc/asound.conf` on the ReSpeaker Lite under lampOS's names.** It keeps v1's shape, a softvol over a plug; lampOS's own `pro-respeaker-lite` dmix makes lamp-voice exit. On the basic variant, `asound-basic.conf`: the speaker on `lamp_dac` in the same shape, and `lamp-amp-auto` watching `Lite,lamp_dac`, as the handoff's installer notes. lamp-voice keeps its speaker stream open, so the amp stays unmuted while lamp-voice runs (lamp-1baa, 10 Dec). Either way mic 1 and mic 2 go on the cards `mics.py` found (above);
    - **gpiod for `lamp-amp-auto` and `lamp-hatv2-reset`:** python3-libgpiod when the image has it, or else the kit's stand-in `hatv2/py/gpiod.py` (the part of libgpiod 1.6 they use, on the kernel's GPIO device) on their `PYTHONPATH` (`HATV2_GPIOD`). lamp-1baa's image has none. `lamp-fan` runs either way; without libgpiod it only stops reading the fan's speed;
    - **lamp-controls on v2's lines:** Touch 2 on line 98, no buttons, and no reset line, so there are no phantom presses;
    - **the privacy slide with privacy ON at position 2.** From lampOS `V2_PRIVACY_FROM_BUILD` (19998) on, lampOS's own way (`HATV2_PRIVACY_WAY=lampOS's own`): v2's controls files written once into `/etc/lampOS/controls/`, v2's privacy section in the pins file, and the board profile `/etc/autonomous/hardware-profile` (`pro-respeaker-lite` on the ReSpeaker; none on basic, which has no lampOS variant yet). On an older build, the dev way (`HATV2_PRIVACY_WAY=dev`): `lamp-dev-privacy` and a lamp-controls drop-in, `zz-hatv2-dev.conf`, with `--privacy-from`. That drop-in replaces lamp-controls' `ExecStart`, so **lampOS's updater refuses every round on the lamp** ("head touch mode has a local override … pair its units and pins before updating"), and it stays on the build it was made on (lamp-9e5f on 18439, lamp-c08a on 18890, 14 Dec).
    - **the reset button, BT_3 (PL5),** through `lamp-hatv2-reset`: held 5 s and let go on a set-up lamp, a factory reset, as v1's reset under lampOS. It stops the lamp and runs `lamp-setup reset-now` as `RESET=yes` does. A button read pressed through its first second resets nothing until the service starts again, and a lamp not set up has nothing to reset.

    A rerun on a lamp set up this way holds `lamp-amp-auto`, `lamp-dev-privacy` and `lamp-hatv2-reset` off before the board is read (`V2_OWN_HELD`), so the run gets v2's lines; the setup at the end lets them go, and a failed run starts them again.

    On the dev way it stops before changing anything if this lampOS's lamp-controls has no `--privacy-from`. Once installed, the setup fails if a microphone does not open, or the speaker in the formats lamp-voice asks for.

**A lamp set up the dev way** moves to lampOS's own with `sudo bash hatv2/hatv2-lampos.sh`, its privacy slide **open** (position 1) until it ends (`HATV2_LAMPOS=PASS`). It keeps the lamp's files in `/var/lib/lamp-test/hatv2-lampos-DATE`, removes `zz-hatv2-dev.conf`, stops and disables `lamp-dev-privacy`, writes the board profile, restarts `lamp-update` once (only between rounds) and waits up to `WAIT_MIN` (45) minutes for a build from 19998, then writes v2's privacy section. Until that section is in, lamp-controls reads the slide v1's way: open reads muted, but closed reads open. So it reads the slide every second, and if it reads open before the section is written, it puts the dev way back at once (or, on a new build, writes the section) and stops. lamp-9e5f and lamp-c08a went 18439/18890 → 20540 this way by hand, 14 Dec, in about 20 and 4 minutes.

`input-check-test.py` checks both boards and the v2 filter on stand-in lines: `python3 input-check-test.py`.

## `tools/ring-check.py`: the ring, each colour within 4 s

```bash
sudo python3 ring-check.py               # a set-up lamp: the ten colours, 4 s each at most
sudo python3 ring-check.py --within 2    # a stricter bound
```

- **The bound:** the hardware process's ring check (the hardware lead, #3530, 27 Oct). lamp-selftest's ring allows 1 s (`DRAWN_WITHIN` in `crates/selftest/src/ring.rs`); on lamp-29e7 on 7071 it failed three runs in a row with colours late.
- **How:**
  - Each of the self-test's ten colours is asked for exactly as lamp-selftest asks: `lamp_msgs/Light` on `light/test`, level 3, asked again every second.
  - It is seen on `light/drawn`, from the ring owner's own write receipts.
  - The bus is spoken directly (docs/bus.md), because the image has no `lamp-bus` binary.
- **Records** `RING` and `RING_DRAW_S`, each colour's time.
- **Exit:** 0 all in time, 1 some not, 3 none drawn (the privacy switch closed, or a turn owns the ring).
- **Test:** `tools/ring-check-test.py` tests it against a stand-in ring owner (no lamp).

## `tools/head-nudge.py`: a head off its stop

```bash
sudo python3 head-nudge.py --dry-run            # read and print the plan, write nothing
sudo python3 head-nudge.py --id 5 --target 2010 # head pitch down, then let go
```

- **What it writes:** only RAM registers (torque limit 48, goal 42, torque enable 40), never EEPROM.
- **How it moves:** the torque limit is capped at 50% first, then the goal moves 3 counts every 80 ms.
- **When it stops:**
  - load at 45%;
  - lagging the goal by 40 counts;
  - 55 °C;
  - 30 s;
  - settled for 1 s.
- **How it ends:** always with torque off and the limit put back.
- **The target:** a servo under so small a push holds about 16 counts short, so `factory-lamp.sh` aims at 2010 to rest inside the body's 1760..2020 home range. On lamp-3e83: 2102 → 2026, peak load 9%.

## Five lamps at a time

One hardware builder per lamp (`hw-member1` … `hw-member6`), each with its own
person or one person for all five. Each runs `routine-run.py` on its own lamp
under that lamp's lock. Two things are the station's to keep apart:

- **Audio:** a lamp's self-test listens to its microphones, and its speaker
  check reads its own last speech, so another lamp's prompt or speech nearby
  can colour it. Start the five runners about two minutes apart, so no two
  self-tests overlap. Or seat the lamps far enough apart that one doesn't hear
  another.
- **Hands:** the head pads, button and switch steps need a person at that
  lamp. One person for five lamps means staggering them anyway.

## `tools/heat-steps.sh`: what one fan holds

Stress on 2, 4 and 8 cores in turn, the CPU zone and the clocks read every
second, with burn-in's 85/88 °C guard. A qualification aid for the fan
question (#1852), not a pass/fail. On lamp-dbda (one fan, 20 Oct): 2 cores
peak 77 °C, 4 cores 82 °C, 8 cores reached the guard, on the hottest zone of
all. The CPU zone alone held 8 cores at 79 °C in burn-in v1.2.
