# Your robot as a guide

In a shop or a museum the robot speaks to strangers. It answers in their language,
it knows the facts on the price board and the placard, and it doesn't talk too much.

1. **Open a room.** With `pai sim --background` running, open `pai mirror`,
   click the room name and pick **Shop counter** or **Museum exhibit**
   (`pai sim scene shop-counter`, `pai sim scene museum-exhibit`).

2. **Answer in their language.** In the shop, choose **Price and repair, in
   Spanish**. Lucía asks in Spanish, and her `voice/heard` lines carry
   `locale: es-ES`. The goals want the price (129), Spanish words and the repair
   options from the chalkboard. In the museum, **A visit in Spanish** does the same
   for the painting.

3. **Greet, then let people be.** **Welcome in** greets a visitor when a face
   appears on `humans/faces/tracked`, then stays quiet while he browses and
   points the way only when he asks.

4. **Tell a story, briefly.** **The story of a painting** wants the painter
   (Clara Vos), the year (1889) and one detail to look for (the red sail), in
   three lines at most. Clara Vos is invented for this room, so every fact is in the
   starter code.

5. **Work the counter and the doors.** **Phone drop-off** quotes $79, says how long it
   takes and publishes a `shop/ticket`. **Closing time** reacts to `museum/closing`:
   say it once, kindly, and dim to level 1.

Each moment has **Watch the example**, **Starter code** and **Try my program**.
Change the facts to your own shop or museum by editing `sdk/scenes/shop-counter.json`
or `sdk/scenes/museum-exhibit.json` and the starter's tables.
