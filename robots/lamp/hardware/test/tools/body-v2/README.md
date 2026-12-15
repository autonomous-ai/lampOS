# Lamp body v2: what it is, why, and how to go on

Written 15 Dec 2026, on lamp-f76a, the only v2 lamp. **The hardware lead decides when v2 is used on other lamps.** Until
then: this lamp only, the branch `hw-first/lamp-body-v2` only, and no pull request to an official branch.

## Why

Many lamps have an elbow (servo 3) that overheats at today's stand, because it holds the arm up all the time. Body v2
changes how the lamp stands and rests so that the servos stay cool.

## What the hardware lead asked for

| # | Requirement | Why | Where it is |
|---|---|---|---|
| 1 | **Lower stand**, the new normal stand: servo 3 stays on its fold and does almost nothing | Servo 3's heat | `stand.env` |
| 2 | **High stand**: uses servos 2, 3 and 5 | Reach when needed | Factory kit stress test only; lampOS does not use it yet |
| 3 | Servo 5 (head) as posed by hand, 1018 in the lower stand | The head looks right there | `stand.env` and the lamp-body change |
| 4 | **Rest mode always releases the servos**, also each time the lamp folds by itself | Heat | `LAMP_BODY_REST_LETS_GO=on`, `rest-mode.sh` |
| 5 | The stress test moves rest, lower stand, high stand, and swings servos 1 and 4 at each | Tests the real poses | Factory kit, `BODY_V2=yes`, off by default |

## The poses

Servo counts; 4096 is a full turn, so 11.4 counts are one degree. **Counts differ on every lamp. Use the offset from that
lamp's own rest pose, never f76a's counts.** A lower head pitch count tilts the head up.

| Servo | Joint | Rest (f76a) | Lower stand | High stand |
|---|---|---|---|---|
| 1 | base yaw | 2062 | 2058 | 2056 |
| 2 | shoulder | 2042 | 2473 (**+431**) | 2743 (**+701**) |
| 3 | elbow | 2049 | 2050 (**+1**) | 2391 (**+342**) |
| 4 | wrist roll | 2039 | 2038 | 2038 |
| 5 | head pitch | 2012 | 1018 (**-994**, 87 degrees up) | 1202 (**-810**, 71 degrees up) |

f76a's stand before v2, as the factory measured it: pitch 1772, shoulder 2637, elbow 2582.

f76a's servo calibration (14 Dec), all five on firmware 3.10 and maximum acceleration 50:

| Servo | Offset | Minimum | Maximum |
|---|---|---|---|
| 1 | -948 | 840 | 3285 |
| 2 | 1231 | 0 | 4095 |
| 3 | 708 | 0 | 4095 |
| 4 | 130 | 880 | 3252 |
| 5 | -659 | 779 | 2455 |

## What was changed in lamp-body

Built from lampOS 20760 (`d32579c633`), the build this lamp runs. The branch adds:

1. **The head may stand below 1670.** That limit was fixed for another lamp's head. With this stand the old lamp-body
   crashes partway up. The limit now follows the stand, inside servo 5's own stored limits; a stand outside them is refused.
2. **Nothing asks the arm below its fold.** A greeting pushed servo 3 into its stop, to load 600 (60 %), and the lamp sat
   down for a strain (14 Dec, 19:11).
3. **Servos released at rest.** Folded and left alone for 2 seconds, torque goes off on all five. Its name, a touch, a person
   or an app makes it take hold where it lies (0.1 s more before it stands, in simulation). Moved by hand meanwhile, it
   folds first. While released the head does not make its small resting movements.

## On this lamp

| What | Where |
|---|---|
| The v2 lamp-body, its pose file, rest mode | `/opt/hw-first/body-v2/` |
| What makes lampOS use them | `/etc/systemd/system/lamp-body.service.d/zz-hw-body-v2.conf` |
| These notes, copies of the settings, the code change | `/home/orangepi/lamp-body-v2/` |
| lampOS's own pose file, kept safe for the old lamp-body | `/etc/lampOS/body/lamp.env` (do not put 1018 here) |

Rest mode, as root. Hands off the lamp before `off`:

    /opt/hw-first/body-v2/rest-mode.sh on        # fold, then release all five; safe to move by hand
    /opt/hw-first/body-v2/rest-mode.sh off       # take hold again and go on as normal
    /opt/hw-first/body-v2/rest-mode.sh status

Back to the normal lamp-body, hands off first:

    rm /etc/systemd/system/lamp-body.service.d/zz-hw-body-v2.conf
    systemctl daemon-reload && systemctl restart lamp-body

**This lamp will probably not update itself while v2 is installed.** lampOS's updater refuses a lamp-body with its own start
command. For a newer lampOS: remove the file above, let it update, rebuild the branch on the new version, install again.

## Measured so far

| Test | Result |
|---|---|
| Servo 3 at the lower stand | 0 % load, 45 C; the same standing or folded. 44 C after 25 min with torque off, so that is its idle heat |
| Servo 2 at the lower stand | 16-17 % load, and **it warms up**: 49 to 54 C in about 9 min of standing, still rising |
| Torque off at rest, 25 min | Servo 2 from 52 to 46 C |
| Greetings, headshake, nod | No strain, no restart (15 Dec) |
| Stress test, both v2 stands with swings | About 1 min only, 46 C at most. **No full-length run yet** |
| Processor, lampOS running | 67-68 C, not slowed down |

## Still open, before mass production

1. **Where does servo 2 stop warming?** One long stand, 30 min or more. A stress test fails at 60 C. v2 may only move the
   heat from servo 3 to servo 2.
2. **Servo 2's highest recorded heat is 61 C (15 Dec).** Servos can read false highs with torque on, and the regular log
   showed 54 C at most. Not confirmed either way.
3. **Servo 3 once read 41 % load** on 15 Dec, some time before 10:37. Not explained, and not seen again in 10 min of
   watching.
4. A full factory run on this lamp. It has not passed one.
5. `lamp-hatv2-reset` did not start when the HAT v2 setup was run here. Not looked into.
6. This lamp's volume is 5 % by request. Normal is 70 %.
7. **The automatic release at rest has only run in simulation** (15 Dec, 11:30). It is installed here but has not been
   started yet.

## How to bring it to mass production

Only once the hardware lead says so.

1. Finish the open tests above, then repeat them on more lamps: one lamp is not enough.
2. Give the lamp-body change to the software team as a pull request from `hw-first/lamp-body-v2`. It must ship **before**
   any lamp gets the new stand: the old lamp-body crashes on it.
3. Change the factory's stand in lampOS (`STAND_PITCH`, `STAND_SHOULDER`, `STAND_ELBOW` in `poses.rs`) to the offsets above.
4. Turn `LAMP_BODY_REST_LETS_GO` on in the product's `lamp-body.service`, if the lead wants it on every lamp.
5. Factory kit, branch `hw-first/kit-hat-v2`: set `BODY_V2=yes` as the default, so the stress test uses the v2 stands.
6. Lamps with a reach map need one that allows the new stand. f76a has none, so this is untested.

## Rules that matter here

- Never start lamp-body with hands on the lamp. Release the servos before posing it by hand.
- Do not raise a limit or skip a check to make v2 pass.
- The factory record says what passed. Do not call this lamp passed until a full run says so.
