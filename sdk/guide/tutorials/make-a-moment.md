# Make a moment

A moment is a JSON file: a short story in a room, and the goals a program
should reach. Mirror turns it into a card, a live checklist and a result
with hints, for any robot.

1. **Start from a room.** Make `my-moments.json` with `"in"` naming a room
   from `pai sim scene`. Your moments join that room.

   ```json
   {
     "scene": 1,
     "in": "home-office-morning",
     "moments": [
       {
         "name": "coffee-break",
         "title": "Coffee break",
         "lasts": 20,
         "level": "easy",
         "story": "You stretch and say you need coffee. Your robot cheers you on.",
         "starter": [
           "import pai",
           "",
           "with pai.connect(), pai.listen(\"voice/heard\") as heard:",
           "    print(\"Ready for Coffee break\", flush=True)",
           "    for line in heard:",
           "        if line[\"finished\"] and \"coffee\" in line[\"text\"]:",
           "            pai.gesture(\"nod\")",
           "            break"
         ],
         "steps": [
           {"at": 2, "do": "stretch", "who": "you"},
           {"at": 4, "do": "say", "who": "you", "text": "I need a coffee.", "takes": 1.5, "to": "lamp"}
         ],
         "goals": [
           {"say": "Nod", "group": "Cheer them on", "from": 5.5, "to": 12,
            "topic": "body/gesture", "is": {"state": "began"},
            "hint": "No nod: call pai.gesture(\"nod\") when voice/heard brings a finished line."}
         ]
       }
     ]
   }
   ```

2. **Tell the story.** `story` is the card's one line, and `level` (`easy`,
   `normal` or `expert`) puts a badge beside the title. Every step can carry
   a `caption`, the line Mirror shows while it plays. Give one to each
   `event`, `screen` and `sound` step; people's actions and speech caption
   themselves ("You stretch", "You: I need a coffee.").

3. **Write at most three goals.** A goal checks one topic in a time window.
   Goals that share a `group` tick as one plain line, so a card never lists
   more than three. Each goal's `hint` appears on the result card when it
   misses: name the topic to publish or call.

4. **Add starter code.** `starter` is the program Mirror copies, one string
   per line (scene strings cannot hold line breaks or links). Use the exact
   topics your goals check, and print a line starting `Ready` once it
   listens. Add `starter_js` for JavaScript too. If the starter leaves a
   `TODO` for the learner, add `answer` (and `answer_js`): the complete
   program Mirror offers after three missed tries.

5. **Load and play it.** Run `pai sim scene my-moments.json`, open
   **▶ Moments** in Mirror and choose **Coffee break**. Run your starter,
   press **▶ Try my program** and read the result. Only the kit's own
   moments have **Watch the example**.
