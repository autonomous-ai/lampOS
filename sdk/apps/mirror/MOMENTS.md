# Morning moments

Use the normal simulator from #11335 with this checkout's `sdk/scenes`.
The catalog loads `morning-work.json` alongside Focus timer. It adds the
Build light and Rubber duck scripts to the morning office without switching
to the night room. Rebuild the SDK if running from an installed wheel.

Open **▶ Moments** and pick a moment to start it, or press Play for the
first one. Set 1×, 2× or 4× before playing. Changing speed starts a new
run because the simulator sets speed at launch. Pause and resume preserve
room time. Fold with − while playing, or choose **None: just the room**
to stop. T hides the interface without stopping playback.

Mirror reads the simulator's `sim/scene` catalog and `sim/stage` updates.
It uses the same `sim/play` service as `pai sim play focus-timer`.
Goals show what your connected skill actually did. To watch the bundled
example instead, run `pai sim play focus-timer --example` in a terminal.
Starting a new run from Mirror returns to testing your skill.

The simulator sends scripted speech to the robot. Mirror also displays
captions and reads the person's lines with browser speech synthesis where
available. With no scene service the player stays hidden.
