# 20 things to build

Each one moves, lights up or talks in the room. Pick one, start from the page it names and make it
yours. Each says what it uses: a Physical Skill's steps, or topics and services from the
[reference](../reference/). In Python, `pai.gesture` and `pai.move` are `body/mood`, `pai.light`
is `light/request` and `pai.say` is `voice/say` ([all the helpers](concepts.md#python-helpers)).

All but 11 also run on the [simulated lamp](../README.md#1-set-up), where the brains answer fixed lines and you
call a skill with `pai call skills/call`. `pai deploy` (18) works on `pai sim` too.

## No code: Physical Skills

1. **Magic 8-ball:** ask it a yes-or-no question; it glows purple, then nods, shakes its head or looks confused, with one mysterious line. A `[choice]` of yes, no and maybe mapped to `nod`, `headshake` and `confused`; `light`, `say`. Start from [Celebrate](tutorials/skills/04-celebrate.md).
2. **Lamp charades:** "Hey Lamp, let's play charades": it acts out a feeling (`happy`, `sleepy`, `surprised` or `shy`) and you guess which. A `[choice]` mapped to those gestures; `say`. Start from [Celebrate](tutorials/skills/04-celebrate.md).
3. **Bedtime story:** "Hey Lamp, tell me a story": its light turns to a flickering candle and it tells a short story in its own words. `light` with the `candle` pattern, `say`. Start from [Your first Physical Skill](tutorials/skills/02-first-skill.md).
4. **Breathe with me:** "Hey Lamp, help me breathe": its light breathes slowly while it talks you through three long breaths. `light` with the `breathe` pattern, `say`. Start from [Plan my evening](tutorials/skills/06-plan-my-evening.md), whose light breathes.
5. **Blush:** pay it a compliment; it ducks shyly and blushes pink. `gesture` (`shy`), `light`, `say`. Start from [Your first Physical Skill](tutorials/skills/02-first-skill.md).
6. **Party light** (proactive): music has played for a while; its light turns pink and pulses for a minute. A `[[trigger]]` on `ears/classes` (`scores.music` above a bar), `light` with the `pulse` pattern. Start from [Proactive Skills](tutorials/skills/03-proactive-skills.md).

## Reflexes: a few lines of Python

7. **Applause meter:** the louder the room cheers a demo, the higher it lifts its head and the brighter it glows. `ears/level`, `body/mood`, `light/request`. Start from [Light that listens](../examples/sound_light.py).
8. **Rubber duck:** explain your bug out loud; it nods now and then at your pauses, and looks up at you when you stop. `ears/level`, `body/mood`. Start from [Clap twice for light](../examples/showcase/clap-light/README.md), which tells loud from quiet.
9. **Hide and seek:** it counts to ten out loud; when your face comes back into view, it laughs: "Found you!" `voice/say`, `humans/faces/tracked`, `body/mood` (`laugh`). Start from [A reflex](tutorials/05-reflex.md).
10. **Red light, green light:** it glows green and turns away while you creep closer, then turns back glowing red; move now and it shakes its head: "I saw you!" `light/request`, `body/mood`, `humans/faces/tracked`, `voice/say`. Start from [Look this way](../examples/turn_to_face.py).
11. **Boop:** push it gently and let go; it shakes it off and laughs. `body/hand`, `body/mood` (`headshake`, `laugh`). Start from [Hello nod](../examples/showcase/hello-nod/README.md).
12. **Puppet show:** your keyboard plays it: the arrows look left, right and up, the space bar nods. `body/mood`, `body/gesture`. Start from [A curious look](../examples/new_gesture.py).
13. **Terminal portrait:** smile; it counts "three, two, one" as its ring steps down, then your face appears in the terminal in grey characters, saved nowhere. `camera/jpeg` with `pai.thumbnail`, `light/request`, `voice/say`. Start from [Camera and microphone](tutorials/07-camera-and-mic.md).

## With a brain: think fast and think slow

14. **Lunch fortune:** get up for lunch and it turns your way with a one-line fortune cookie. `room/stood_up`, `think/fast`, `voice/say`, `body/mood`. Start from [See you](../examples/showcase/see-you/README.md).
15. **Knock for courage:** stuck? Knock twice on the desk; it glows warm and gives you one line of courage. `ears/sudden`, `think/fast`, `voice/say`, `light/request`. Start from [Clap twice for light](../examples/showcase/clap-light/README.md).
16. **Trivia night:** it asks a true-or-false question in a purple glow; knock once for true, twice for false; it nods or shakes its head and keeps the score. `think/fast`, `ears/sudden`, `voice/say`, `body/mood`, `light/request`. Start from [Clap twice for light](../examples/showcase/clap-light/README.md).
17. **Weather window:** sit down in the morning and its light takes today's weather for a minute, blue for rain, yellow for sun, as it tells you in one line. `room/presence`, `think/slow`, `light/request`, `voice/say`. Start from [Plan my evening](../examples/showcase/plan-evening/README.md).

## All day on the lamp: deploy

18. **Build light:** your tests fail and it slumps, glowing red; they pass and it does a happy wiggle in green. `body/mood`, `light/request` and your CI's web API, with `urllib.request` (a deployed program has no pip packages). Start from [Focus buddy](../examples/showcase/focus-buddy/README.md).
19. **Your day in one line:** at six it gives a proud little nod and sums up your day: hours at the desk, breaks taken. `room/activity`, `think/fast`, `voice/say`, `body/mood`. Start from [Focus buddy](../examples/showcase/focus-buddy/README.md).

## Two lamps

20. **Lamp telephone:** pet your lamp's head, and your teammate's lamp across the room nods and glows in your colour. `controls/pet` on one lamp; `body/mood` and `light/request` on the other, each lamp with its own `pai.connect`. Start from [Connect](tutorials/01-connect.md).
