# Mirror

`sdk/apps/mirror/` contains the browser interface served by the
[developer bridge](../../bridge/). Follow the [Mirror tutorial](../../guide/tutorials/cli/08-mirror.md)
to inspect a robot's pose, sensors and messages.

Orbit by dragging and zoom by scrolling or pinching. Choose **Morning** or **Late night**
to relight the home office. The choice is local to this page and leaves the robot and
simulator inputs alone.

Open **Inspector** for joint readings, camera, sound, captions, simulator senses,
topics, publishing and service calls. Press Escape to close it. Closing releases
the camera, audio and expanded topic subscriptions. To hear the microphone again,
open Inspector and press **Listen**.

To work on the page, run `npm ci` and `npm run dev` in this directory.
Run `npm run build` to type-check the app and regenerate the files in `dist/`
that the bridge embeds. The 3D scene shares code with [Lamp School](../lamp-school/README.md).


## Scenes

The lighting presets in `src/places/` are bundled into the page. Each file gives
the picker an ID, label and place, plus sky, wall, sun and screen colours and
light intensities. `src/office.ts` builds the room and props in code. The two
presets reuse those objects and the same lamp, so switching keeps the orbit,
zoom, live pose and WebSocket. The ring spotlight follows the head.

The WebGL renderer uses a local room environment, neutral tone mapping and soft
shadows. The contact shading pass runs at half resolution on devices with floating
point render targets. Software rendering uses direct lighting and contact textures
to keep interaction responsive.

Run `npm test` for the unit tests. For the browser suite, run `npm run fake:setup`,
`npm run build` and `npm run test:e2e` with Chrome installed.
