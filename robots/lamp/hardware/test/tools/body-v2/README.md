# Lamp body v2 on a bench lamp

The low stand with the head up, and servos let go at rest. For a HAT v2 lamp on lampOS **21233** (`lamp-body.commit`;
`install.sh` refuses any other). One agent per lamp. **Never lamp-f76a**: it is with the dev team.

In `robots/lamp/hardware/test/bench`, with ID like `51e3` and its address from `dns-sd -G v4 lamp-ID.local`:

1. The lamp is set up from the app and has updated itself to 21233 (a new lamp: about 5 minutes).
2. `git show origin/lamp-voice:lampOS/deploy/factory/steps.sh > /tmp/steps.sh`, then

       PATH=$PWD:$PATH BODY_V2=yes SERVO_STRESS_MIN=5 SERVO_STRESS_CPU=0 STEPS=/tmp/steps.sh bash frun.sh ID IP

   The lamp says its own ID before and after the calibration. A person must be there. Within 300 s: every joint through its full range, **the head all the way up and down**, folded
   again, **each head pad twice, the main button twice**, then BT_3 once. Hands off only once the status says `servo stress`.
   Stopped on the inputs? Run it again: the calibration is kept, only the touches are asked again.
3. Follow `/var/lib/lamp-test/factory-run.status` on the lamp. `SERVO_STRESS=PASS` and `HATV2_SETUP=PASS` must both be in
   `/var/lib/lamp-test/factory.env`. The run ends PARTLY TESTED: 5 minutes is not the full 25.
4. Hands off, then `PATH=$PWD:$PATH bash ../tools/body-v2/put.sh ID IP on` (`off`: lampOS's own body again; `status`).

Good to know:

- **No camera on USB stops the run.** Fix its cable first. `touch /home/orangepi/NO_CAMERA_OK` on the lamp tests the rest
  and keeps the camera recorded as FAIL.
- **v2 holds lampOS updates, and a reset keeps v2 on.** `put.sh ID IP off` before a lamp goes to a customer.
- The fan starts at the next power-on after the board setup, not before.
- A replaced servo: calibrate and test again from step 2, with `CALIBRATE=yes`.

The source of the v2 lamp-body is the branch `hw-first/lamp-body-v2-21233`.
