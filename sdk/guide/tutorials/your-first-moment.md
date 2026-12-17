# Your first moment

A moment is a short scene that gives your program something to respond to.
Try a 25-minute focus round in less than a minute.

1. **Pick a room.** Start the [simulator](../README.md#use-the-simulator) with
   `pai sim --background`. Run `pai doctor` and check that the address
   starts with `127.0.0.1`. If it points elsewhere, select the simulator first.
   Open `pai mirror`, click the room name at the top
   and choose **Home office · Morning**.

2. **Pick a moment.** Open **Moments** and choose **Focus timer**. Watch once
   at **1×**. Someone sits down, asks for a focus round, takes a break and
   comes back. The room supplies the spoken request.

3. **Write your program.** Save this as `focus.py`. The lamp listens for the
   request, keeps its ring white while the person works and nods when they
   return. `pai.sleep` follows the room clock, which speeds up during the round.

   ```python
   import pai

   with pai.connect() as lamp:
       with lamp.listen("voice/heard") as speech:
           for line in speech:
               if line["finished"] and "focus round" in line["text"]:
                   break

       with lamp.light("white", 3):
           pai.sleep(25 * 60)
       lamp.say("Time for a break.")

       with lamp.listen("room/activity") as activity:
           for change in activity:
               if change["state"] == "away":
                   break
           for change in activity:
               if change["state"] == "at_desk":
                   lamp.gesture("nod")
                   break
   ```

4. **Watch the goals tick.** Run `python focus.py` in the simulator’s terminal,
   then click **Restart** in Mirror. Look for **Show white**, **Stay quiet**,
   **Signal a break** and **Move**. The nod when the person returns earns
   that last tick at the end. Run the program again before each replay.

5. **Save or share.** At the end, choose **Download** to save the last 30 seconds
   as an MP4, or **Share** to download a clip and open an X draft. Each click
   captures a fresh clip. Review the file and attach it yourself before posting.
   To fit the whole round in one clip, run the program again and select **2×**
   to restart the moment. Save as soon as it ends.
