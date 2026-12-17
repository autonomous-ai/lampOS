# Mirror

`sdk/apps/mirror/` contains the browser interface served by the
[developer bridge](../../bridge/). Follow the [Mirror tutorial](../../guide/tutorials/cli/08-mirror.md)
to inspect a robot's pose, sensors and messages.

Press **F** for full screen and Escape to leave. Drag to orbit the lamp in its morning office. Scroll or pinch to zoom. The
live camera and readings float above the room. Press **T** to hide or show
the panels. Camera, mic and speaker controls stay visible. Drag a pane by its title to either side, or focus
its title and use Alt with an arrow key. Click the title to fold it. Use the menu to show or hide each pane. The browser remembers the layout.

Hover over the robot's name to see its address, or edit it under **Switch robot** in the menu.
**Change room** opens a gallery. In the simulator, click the robot's head to pat it.

The three top-right icons control camera, mic and speaker in Mirror.
They start enabled and remember your choices in this browser. They leave
robot-wide privacy settings alone. To monitor a robot audio topic, select
it in the menu. Muting the speaker stops playback.

When a local simulator serves Mirror, the browser asks permission to use
your devices. Webcam frames appear on the simulator's shared camera topic.
Other programs and tabs connected to that simulator can see them. Hiding
panes does not mute devices. Use the icons to stop capture. With a voice
relay, **Send recent speech** in the menu submits up to the last minute
of buffered mic audio. Muting discards unsent speech.

To work on the page, run `npm ci` and `npm run dev` in this directory.
Run `npm run build` to type-check the app and regenerate the files in `dist/`
that the bridge embeds. The 3D scene shares code with [Lamp School](../lamp-school/README.md).


## Record a clip

[Record and share a clip](../../guide/share-a-clip.md) is the beginner guide.
Nothing is recorded until the person presses ● Record or a moment's run
plays. R starts and stops it too. Record stops by itself at 60 seconds. A moment's run is captured from
its first playing `sim/stage` update until 1.5 s after its last, then
offered as "🎬 Clip this run?". With the moment player on screen, its result
card's own 🎬 button offers the clip instead, by a cancelable `mirror:clip`
window event. While it holds a run's clip, the recorder sets `data-run-clip="ready"`
on `<body>` and fires `mirror:clip-ready` on window, so the card can show that
button. The simulator's colour-bar test card is left out of clips.

Use localhost or HTTPS in a browser that supports WebCodecs H.264. Clips are
720p. They record at 60 fps when the room runs at high quality at 60 Hz, as on
Apple silicon, and at 30 fps otherwise, as on an Intel Mac. While recording,
the room draws every refresh. When drawing or encoding falls behind, Mirror
steps down to 30, 24, 20, 15 or 10 fps and recovers when the room runs
smoothly. One long stall does not lower the rate, and the previous picture
stays during it so the sound stays in sync. The H.264 encoder is started once
on a blank picture at the page's first quiet moment, because a cold hardware
encoder took about four seconds to deliver its first picture. Memory
holds at most 65 seconds or 24 MB of encoded samples.

After Stop, the clip panel loops the clip with trim handles. The title card,
captions and mark are drawn by one function for both the preview and the
saved file (src/clip-card.ts). Save and Share… decode the trimmed range once,
draw the overlay on each picture and encode it again, preferring the hardware
encoder. Share… uses the Web Share API with the file, or saves it and opens a
ready X post. The 9:16 switch saves a vertical 720×1280 clip instead: the
whole 16:9 picture in the middle over a blurred fill, the title above and the
captions below. Discard forgets the clip. Leaving the page, hiding the tab or
losing the connection ends a Record and opens what was captured.

The picture comes from camera/jpeg. Mirror mixes the first declared microphone and speaker
playback streams (for example, mic1/audio and speaker1/play). On a simulator, the browser relay supplies the local
microphone and voice through the replay audio tap. Without the relay, the
simulator supplies its test picture and no live sound. If AAC encoding is
unavailable, the clip is silent. The room and controls still work when
the browser has no video encoder.

## The morning room

The [Brown Photostudio 02](https://polyhaven.com/a/brown_photostudio_02)
panorama provides daylight reflections. High quality adds ambient occlusion,
window light scattering, dust, selective focus and bloom. Medium reduces the
occlusion resolution and omits bloom and lens blur. Low keeps direct light,
reflections and contact shading. Try `?quality=high`, `medium` or `low`.
Reduced motion stops the camera drift, simulated breathing, clouds and steam.

### Offline art sources

The [Poly Haven assets](https://polyhaven.com/license) are CC0. Download
the 1K glTF of each model into its own folder under a source directory, with
its buffer and textures. Name the folder and the .gltf file after the asset ID.

- [Wooden table](https://polyhaven.com/a/wooden_table_02), [chair](https://polyhaven.com/a/dining_chair_02), [plant](https://polyhaven.com/a/potted_plant_04)
- [Laptop](https://polyhaven.com/a/classic_laptop), [notebook](https://polyhaven.com/a/binder_notebook), [books](https://polyhaven.com/a/book_encyclopedia_set_01)
- [Framed print](https://polyhaven.com/a/hanging_picture_frame_02)

Save the CC0 [ceramic mug by mattashes](https://propcommons.github.io/propcommons/assets/mattashes/ceramic-mug/v1/)
as `mug.glb` in the source directory. Run `node scripts/props.mjs <source-directory>`
to make `public/room.glb`. Run `node scripts/daylight.mjs <path-to-brown_photostudio_02_1k.hdr>`
to make `public/daylight.hdr`. Both outputs are committed. The page needs no
internet access and does not run these scripts at startup.

Run `npm test` for the unit tests. For the browser suite, run `npm run fake:setup`,
`npm run build` and `npm run test:e2e` with Chrome installed.

## MP4 muxer license

MIT License

Copyright (c) 2023 Vanilagy

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
