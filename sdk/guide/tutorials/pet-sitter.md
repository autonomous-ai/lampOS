# Your robot as a pet sitter

Jo is at work and Biscuit the cat has the desk. Your robot keeps her company:
it plays, it stays quiet when she sleeps, and it protects Jo's laptop.

1. **Open the room.** With `pai sim --background` running, open `pai mirror`,
   click the room name and pick **Cat on the desk** (or `pai sim scene cat-desk`).

2. **Light-spot chase.** Open **Moments**, choose **Light-spot chase** and press
   **Watch the example**. When `pet/cat` says `bored`, the robot shines a red spot
   and sweeps it with `headshake` gestures. When she's `tired`, it stops.

3. **Your program.** Press **Starter code**, save and run it, then press **Try my
   program**. A gesture takes the robot real time, so keep the play short: the
   goal checks that it rests once she's tired.

4. **A photo for Jo.** Biscuit falls asleep in her basket. Don't speak (it would
   wake her). Publish `photo/take`, then a `messages/send` to Jo.

5. **Off the keyboard.** She sits on the laptop and types `jjjjkkk`. Notice within
   three seconds, ask her off once, and publish `laptop/lock`.

On a real robot `pet/cat` would come from a vision model on `camera/jpeg`, and
`laptop/lock` and `messages/send` from your own home and chat tools.
