# ros-hello (JavaScript)

The kit's `hello-nod` and `see-you` as one program with the bus layer (`lampos/ros`), the twin of the Python `sdk/examples/ros-hello`.

- Back at the desk after a minute or more away: a warm glow and a small nod.
- Standing up to leave after a sitting of 30 minutes or more: a look their way, a small nod up and one quiet goodbye ("See you later."), at most once in two hours.

**A program on your computer, not an installed app:** the lamp runs no JavaScript today (its apps are `python3`), so there is no `app.json` here. It needs this computer paired with the `bus` grant ticked, and `look` (room/presence, room/stood_up), `body` (the nod, the look), `light` and `speak` (voice/say) for what it asks. No think fast.

```sh
node examples/ros-hello/src/app.js                 # the only pairing; LAMP=lamp-xxxx.local or a pairing's id picks another
node --test test/ros-hello.test.js                 # on the fake lamp's bus, no lamp needed
```
