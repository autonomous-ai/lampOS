# Your robot as a practice coach

A good practice partner keeps time without talking over you and points at the
one thing you got wrong. Teach your robot both in the **Music corner**.

1. **Open the room.** With `pai sim --background` running, open `pai mirror`,
   click the room name and pick **Music corner** (or run
   `pai sim scene music-corner`). The metronome on the desk ticks at 90.

2. **Keep time.** Open **Moments**, choose **Keep time** and press
   **Watch the example**. You start playing (`music/playing` says `started`) and
   the robot nods on every bar. It stays quiet while you're steady. When
   `music/tempo` says `rushing`, it tells you.

3. **Write it yourself.** Press **Starter code**, save it as `tempo.py` and run
   it. One bar at 90 beats a minute lasts `4 * 60 / 90` seconds. `pai.sleep`
   follows the room's clock, so your nods stay on the beat at 2× too. Press
   **Try my program** and watch the three goals.

4. **Wrong chord.** Choose **Wrong chord**. The simulator reports each bar
   on `music/chord` as `{bar, chord, expected}`. Bar 3 is played as E minor
   where the sheet says C major. Your robot names the bar and the right chord, then
   publishes `music/play` with that bar so it can be played back.

5. **Tune up.** Choose **Tune up**. `music/pitch` reports the A string in
   cents from true: negative is flat. Light red while it's off, say which way
   to turn the peg, and light green once it's within 5 cents.

6. **Make it yours.** Change the tempo, nod with a light pulse as well
   (`pai.light("warm", 4, 0.2)`), or say the chord names in another language.
   On a real robot, `music/tempo` and `music/chord` come from a program that
   listens to the microphone, and `music/play` goes to whatever plays sound.

Make your own practice moment by copying `sdk/scenes/music-corner.json`
(see [Play a moment on your virtual lamp](../simulator-scenes.md)).
