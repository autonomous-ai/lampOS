# Mirror

`sdk/apps/mirror/` contains the browser interface served by the
[developer bridge](../../bridge/). Follow the [Mirror tutorial](../../guide/tutorials/cli/08-mirror.md)
to inspect a robot's pose, sensors and messages.

Drag the lamp’s surroundings to orbit. Scroll or pinch to zoom. On a real lamp the
desk follows the browser’s local clock, in daylight from 06:00 to 18:00. The real
camera view stays inside **Tools**.

Press **T** or open **Tools** for joint readings, camera, sound, captions, simulator
senses, topics, publishing and service calls. Press Escape to close it. Mirror remembers
the drawer and camera choices. Closing Tools or folding a section releases the camera,
audio or expanded topic subscriptions it owns. Listening always needs a new click.

To work on the page, run `npm ci` and `npm run dev` in this directory.
Run `npm run build` to type-check the app and regenerate the files in `dist/`
that the bridge embeds. The 3D scene shares code with [Lamp School](../lamp-school/README.md).


## Scenes

On `pai sim`, choose **Places** to see the home office by day or night, the open
office and the meeting room. Use the arrow keys to move between places or keys
1–4 to choose one. The strip folds after four seconds. On a phone, Tools slides
up from the bottom.

On simulators advertising scripted moments, select a moment and press Space to
play or pause, or R to restart. Choose 1×, 2× or 4× before playing or restarting.
For a bundled moment, clear **Example skill** before playing to check your own
connected program. Only the simulator can supply an example. Tick marks show the steps.
The room reports which goals were met or missed. The blue line shows people’s
words, and the amber line shows the lamp’s reply. Read aloud is optional.
A script checks program behaviour with simulated inputs. It cannot verify that
a real microphone or camera detected the same event. Work events are simulated.
Older simulators without playback services can still preview the places locally.

The lighting presets in `src/places/` and procedural props in `src/office.ts`
share the live Lamp School model. The ring spotlight follows the head. The high
setting uses room reflections, ACES tone mapping, soft shadows and ambient
occlusion from the scene depth. Medium halves the occlusion resolution. Software
WebGL uses low quality with direct lighting and contact textures. For comparison,
append `?quality=high`, `?quality=medium` or `?quality=low` to the URL.

Run `npm test` for the unit tests. For the browser suite, run `npm run fake:setup`,
`npm run build` and `npm run test:e2e` with Chrome installed.
