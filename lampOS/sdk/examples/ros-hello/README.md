# ros-hello

The kit's `hello-nod` and `see-you` as one app with the ROS-style interface (`import lampos.ros as lamp`), an app folder that runs on the lamp.

- Back at the desk after a minute or more away: a warm glow and a small nod.
- Standing up to leave after a sitting of 30 minutes or more: a look their way, a small nod up and one quiet goodbye ("See you later."), at most once in two hours.

`app.json` grants: `bus` (this interface), `look` (room/presence, room/stood_up), `body` (the nod, the look), `light`, `speak` (voice/say). No think fast: no grant an app can hold gives it today.

```sh
python -m pytest tests                  # on the fake lamp (lampos.ros.testing), no lamp needed
lamp app check sdk/examples/ros-hello
lamp app pack  sdk/examples/ros-hello
```

As a program on your computer (paired, `bus` ticked): `python -c "import lampos.ros as lamp, threading; from ros_hello import app; lamp.connect(); app.run(threading.Event())"` with `src/` on the path (`LAMP=lamp-xxxx.local` in front only if this computer holds more than one pairing).
