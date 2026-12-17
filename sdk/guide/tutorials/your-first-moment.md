# Your first moment

A moment is a short scene that gives your program something to respond to.
Try a 25-minute focus round in less than a minute.

1. **Pick a room.** Start the [simulator](../README.md#use-the-simulator) with
   `pai sim --background`. Run `pai doctor` and check that the address
   starts with `127.0.0.1`. If it points elsewhere, select the simulator first.
   Open `pai mirror`, click the room name at the top
   and choose **Home office · Morning**.

2. **Pick a moment.** Open **▶ Moments** at the bottom (or press **M**). It
   lists the room's moments, easiest first. Choose **Focus timer · Normal**.
   Its card tells the story in one line and lists what
   your robot should do: keep a steady white light while you focus, tell
   you when it's time for a break, and welcome you back. Nothing plays yet.

3. **Watch the example.** Press **▶ Watch the example**. The built-in skill
   plays the moment and the checklist ticks ✓ as it goes. The room speeds
   up during the round; the clock beside the timeline shows room time.

4. **Try your program.** Press **</> Starter code**. Mirror shows a short
   program and copies it. Save it as `focus_timer.py` and run
   `python focus_timer.py` in the simulator's terminal. When it prints
   **Ready for Focus timer**, press **▶ Try my program**. If Mirror says no
   program is listening yet, your program isn't running: start it first.

   ```python
   import pai

   with pai.connect():
       print("Ready for Focus timer", flush=True)
       with pai.listen("voice/heard") as speech:
           for line in speech:
               if line["finished"] and "focus round" in line["text"]:
                   break
       with pai.light("white", 3):          # a steady light while they work
           pai.sleep(25 * 60)                # room seconds: the room speeds up
       pai.say("Time for a break.")         # or a gesture
       with pai.listen("room/activity") as activity:
           for change in activity:
               if change["state"] == "away":
                   break
           for change in activity:
               if change["state"] == "at_desk":
                   pai.gesture("nod")         # welcome them back
                   break
   ```

   `pai.sleep` follows the room clock. Change a colour, a line or a
   gesture and try again: run the program before each try.

   Prefer JavaScript? Switch the card to **JavaScript**. Install the kit with
   `npm install @autonomous-ai/physical-ai`, save the program as
   `focus-timer.mjs` beside `node_modules` and run `node focus-timer.mjs`.

5. **Read the result and share it.** At the end a card shows your score,
   for example **2 of 3 ✓**, with one hint for each miss naming the topic
   to publish or call. **What your robot did** lists its lights, gestures and
   lines with their times, to compare with the goals. A perfect run offers
   the next moment. Press **↺ Try again**, or **🎬 Clip** to save the
   run as a video you can share. Stuck after three tries on a moment whose
   starter leaves a gap to fill? **💡 Show me the answer** shows a complete
   program.

Next, [make your own moment](make-a-moment.md).
