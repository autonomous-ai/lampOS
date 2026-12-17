# Your robot at the front desk

A receptionist talks to strangers all day: in their language, with the right
answer, and it gets things to the right person. Teach your robot that in two
simulated rooms, the **Hotel front desk** and the **Office reception**. Each
has three moments, and each moment has an example, starter code and up to three goals.

1. **Open the room.** Start the simulator with `pai sim --background` and open
   `pai mirror`. Click the room name at the top and pick **Hotel front desk**.
   The terminal does the same with `pai sim scene hotel-front-desk`.

2. **Watch the example.** Open **Moments**, choose **Late check-in** and press
   **Watch the example**. A guest arrives near midnight and speaks Japanese.
   The robot greets him in Japanese, gives him room 1204 and the Wi-Fi password.
   Captions translate what he says.

3. **Get the starter code.** Press **Starter code** and save it as
   `checkin.py`. It listens on `voice/heard`, where each finished line carries
   its `locale` (`ja-JP` for this guest), looks the name up in a small booking
   table and answers with `pai.say`. Run `python checkin.py`. Wait until it
   prints that it's ready.

4. **Try your program.** Press **Try my program**. The goals tick as your robot
   reaches them, and the result card names what to fix: for example
   "say the password, moonlight24". Change the booking table, the greeting or
   the language, run it again and press **Try again**.

5. **Do the other five.** Each starts the same way:

   | Room | Moment | What the robot learns |
   |---|---|---|
   | Hotel front desk | Ramen nearby | Wait for the whole question, pick the shop that's still open, give directions |
   | Hotel front desk | Wake-up call | Publish `hotel/wake_up` with the room and time, confirm it, answer about breakfast |
   | Office reception | Visitor for a meeting | Read the host from `work/calendar`, publish `phone/call` to them, tell the visitor where to wait |
   | Office reception | A delivery | Find the right person and publish exactly one `messages/send` to them |
   | Office reception | Find the way | Greet someone lost, look the team up in the directory, send them to the 2nd floor |

   `phone/call`, `messages/send` and `hotel/wake_up` are topics your program publishes. On a
   real robot, connect them to your calendar, phone or chat app. In the
   simulator, the goals check what was published and to whom.

When a moment goes well, press **Clip** to share the run.

These rooms work for any robot with a voice. The robot stands on the counter,
and the room supplies the people, their words and their calendar. Make your own
front desk by copying `sdk/scenes/office-reception.json` (see
[Play a moment on your virtual lamp](../simulator-scenes.md)).
