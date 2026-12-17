# Your first moment

A moment is a short scene your program can respond to. In **Focus timer**,
the lamp keeps a steady light for a 25-minute work session, calls a break
and nods when you return. The room clock speeds up so you can watch all
three in 46 seconds at normal speed.

1. **Pick a room.** Start the [simulator](../README.md#use-the-simulator) with
   `pai sim --background`. Run `pai doctor` and check that the address starts
   with `127.0.0.1`. If it points elsewhere, select the simulator first.
   Run `pai mirror`. Finish or skip the tour, then click the room name and
   choose **Home office · Morning**.

2. **Pick a moment.** Open **Moments** at the bottom and choose **Focus timer**.
   Read the three goals on the card. The timer waits for you to press play.

   If Mirror shows **Download**, select **2×** now. The round will take
   23 seconds and fit in the 30-second replay. If you see **Record**, leave
   the speed at **1×**.

3. **Watch the example.** Press **Watch the example**. Watch the ring turn
   white when the person asks for a focus round. The lamp stays quiet until
   the break. The last goal ticks when it greets the person coming back.

4. **Try your program.** On the result card, press **Starter code**. Paste
   the program into `focus_timer.py`. If your browser blocks copying, select
   the code in Mirror or use the example below.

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

   Run `python focus_timer.py` in the terminal you used for the simulator.
   Wait for **Ready for Focus timer**, then press **Try my program**.
   `pai.sleep` follows the room clock at either speed.

5. **Check your score and save the run.** Look for **3 of 3 ✓**. If you
   missed a goal, use its hint, run the program again and wait for **Ready**
   before pressing **Try again**.

   ![Focus timer with all three goals checked and the Try again and Clip buttons](images/focus-timer-result.png)

   Press **Clip** on the result card. With **Download**, do this as soon as
   the round ends to save the last 30 seconds as an MP4. With **Record**,
   the moment is captured automatically. Preview it, trim the ends and
   choose **Save** or **Share…**. If your browser opens an X draft, attach
   the saved video yourself.

Next, [make your own moment](make-a-moment.md).
