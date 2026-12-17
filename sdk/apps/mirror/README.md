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

**Customize** opens below **Robot** on the right. Fold or move it like any
pane, and turn it off or on in ☰. Click the robot or its name to unfold it.
Pick a colour, then a finish (matte, satin, gloss, metallic, chrome, pearl,
frosted or soft-touch), or a pattern. A finish also works on a pattern or the
factory colour. [Make and share a skin](SKINS.md) with one JSON file.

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

## The robot's camera in a simulated room

In a simulated room the robot sees the 3D room. Mirror renders a 320x240
picture from the lamp's head twice a second and publishes it on `camera/jpeg`
with `frame_id: "head"`, so programs, vision skills and the Camera pane see
the desk and anyone at it. With its first ready frame, Mirror claims the
simulator's camera turn on `sim/camera` (`{on, id, source: "head"}`). If the
turn lapses (the simulator takes it back after 3 s without a frame, for
example after a slow load or a busy tab), the next frame claims it again. If
another tab takes the camera, this tab stops drawing head frames until that
tab lets go or the person switches this tab's camera on again (`CameraTurn`
in `src/headcam.ts`). Its claims' ids start with `head:`, so the See pane says
"Robot's camera · in another tab" rather than calling it someone's webcam. Mirror releases the turn when the tab is hidden, the bridge is not the kit
simulator, or the Live room is entered (the camera icon is this computer's webcam, in Live)
(`document.body.dataset.place === "live"` with a `mirror:place` window event).
The Live room uses the computer's webcam, with `frame_id: "webcam"`. A real
robot always sends its own camera. The code lives in `src/headcam.ts` and loads
lazily on the first simulator connection. The robot's own head is hidden from
its camera, and the picture uses the room's tone mapping.

## A person for moments

Open `/?person=type` for the seated morning preview. Drag left or right to see
the keyboard. The default room loads no character, motion code or texture
decoder. The preview runs entirely in the scene and uses no camera or audio.

Call `const person = await office.placePerson()` once the stage exists. This
waits for the furniture, adjusts the chair and desk props and returns the
same rig on subsequent calls. The office advances it on its own render loop.
Use `person.play(action)` with `sit`, `type`, `lean`, `stand`, `walk`, `wave`,
`talk` or `look`. Walk enters from the right and stops beside the chair.
Wave, talk and look preserve the current seated or standing posture and face
the robot. Call `person.lookAt(worldPosition)` after play to follow a Three.js
Vector3 in metres until the next action, or pass null to release the gaze.

The scenario rooms' moves are actions too: `squat` (counted down and up every
2.4 s), `plank` (on the forearms, with a tremble after 20 s), `cards` and
`write` (seated at a table), `toast`, `dance`, `luggage` (walks in from 2.4 m
with a carry-on, then sets down), `cook` (stirring a pot at a counter) and
`gesture` (talking with hands), `read` (a finger follows the lines of an open book) and `stroll` (walking while a room or the stage moves the person).
`clap`, `laugh`, `yawn` (a hand to the mouth), `stretch` (arms overhead) and `nod` move only the upper body and the face, so a
seated person stays seated; someone who starts with one of them stands. Cards, a glass, a pen, a spoon and the bag are
small props made in code. Dance, gesture, toast and the walk-in play clips
retargeted from the Quaternius Universal Animation Library 1 and 2 (CC0) by
`scripts/person-clips.mjs`. The other moves are aimed on top of the procedural
pose in `src/moves.ts`. Every move works on any rig with the mannequin bone names.
Changes cross-fade over 0.25 s. Open `/?person=dance` (or any action) to preview, and add `&floor` to see a seated move from the front.

On the kit simulator, Mirror draws the scene's people from `sim/stage` by
itself (`src/stagepeople.ts`), so a room needs no code for them. Each person stands at
their spot `[x, z, facing degrees]` in room metres, on the place's floor
(`place.floor` in the scene file, default -0.73). Their `colour` dyes the
sweater. Poses map to actions: sit, type, lean, stand, look and wave map directly, `drink` plays the toast,
clap, laugh, stretch and yawn gesture, and speaking talks. A walk follows the
simulator's move at the walk clip's pace. A seated person's spot is the seat of their chair. The
nearest chair, stool or seat within a metre is pulled under them. An optional
fourth spot number gives the seat height above the floor. Without it, a
stool or bar seat counts as 0.78 m and anything else as 0.45 m.

`person.say(text, seconds?)` speaks a line on the face. The jaw and the
MakeHuman visemes (A, E, I, O, U and closed lips) follow the spelling, about 14
letters a second unless `seconds` is given, and the head nods with each word.
The brows rise on a question or an exclamation. The pose doesn't change.
`src/speech.ts` makes the track. Talking with no words known babbles. On the simulator, a
`sim/stage` speaker says their caption line, keeps their posture (seated people
talk with their hands, standing ones gesture) and looks at the person their
`look` names. A voice that speaks the line can set its exact length with
`window.dispatchEvent(new CustomEvent('mirror:say', { detail: { who, text, seconds } }))`,
sent when the utterance starts, with `text: null` when it ends.
Add `&say=Hello` to a standing preview to watch it.

Someone right in front of the viewer's camera fades out smoothly (fully hidden within 0.35 m, solid again from 0.6 m), so a blurred shoulder never fills the frame. The robot's own head camera always sees them whole.

Groups behave like people. Each person keeps their own rhythm (`phase`,
random by default), so breathing, blinks and dance loops never move in
unison. Anyone with nowhere of their own to look turns to the nearest speaker within
3.5 m, and back again when the speaking stops. Open `/?people=party` for five
people taking turns, listening, dancing and raising a glass, run through
the same stage code a scene uses.

There are eight looks: `owner` (the art direction's person at the desk, `person.glb`), `ana`, `ben`, `kim`,
`elder` (about 70, grey hair and glasses), `young` (about 19), `ren` (an Asian man of about 30) and `teen`
(the youngest the CC0 maker builds, chosen only by name or appearance), each in
`public/people/<look>.glb` (0.7 to 1.0 MB; the owner's `person.glb` is 1.2 MB). Each look loads only when someone wears it.
They differ in age, ancestry, skin, hair, face and clothes, all CC0 pieces.
`scripts/person.mjs` builds them from the LOOKS table, with clips
retargeted to each body. The leg IK measures each body's own legs. A scene
person may name a look with `"appearance"`. Otherwise `you` is the owner, a common first name
picks a fitting look (Kenji is `ren`, Priya is `ana`), and everyone else keeps a look chosen by their id. Open `/?people=lineup`
to see the adults; add `&look=teen` to a standing or `&floor` preview for any one look.

For any room, `await office.addPerson({ at, facing, action, robot, top, look })` adds
another person on the floor at `at` (metres), facing `facing` radians about +Y.
The office advances that person each frame. `top` dyes the sweater for a second
or third person. Every person shares one download and decode, and each
clone costs only its skeleton. The same `addPerson(scene, renderer, options)`
is exported from `person.ts` for a room with its own render loop, which then
calls `person.update(seconds)` each frame.

The person follows the art direction on #11318 (section 11): a plain knit
sweater dyed sage, charcoal wool trousers and short combed hair, seen over the
shoulder. Skin, cloth, eyes and hair use physical materials with sheen,
clearcoat and alpha-to-coverage hair (`dress` in person.ts). The
[MakeHuman asset list and credits](https://github.com/ffunch/vrm-avatar-maker/blob/1435345c66da752e0e7a3b6cbae2c09bb1766c98/ASSETS.md)
cover the CC0 body, skin, eyes, hair, sweater, trousers and shoes. The build
trims the trousers' waistband under the sweater so it never pokes through. Posture,
sitting, standing, walking and talk gestures follow landmarks sampled from the
[Quaternius Universal Animation Library](https://quaternius.com/packs/universalanimationlibrary.html)
(CC0, read from a hash-pinned copy that carries its CC0 licence file). Typing,
gaze, blinks and breathing are made in person.ts.
Three.js supplies the [Basis Universal decoder](https://github.com/BinomialLLC/basis_universal).
Its [Apache 2.0 license](public/assets/basis_transcoder.LICENSE.txt) ships alongside
the decoder in the embedded page and the Python wheel.

The checked-in GLB requires no download at build time. To regenerate it with
Git and Chrome installed, run these commands from this directory.

```sh
npm ci
npm install --prefix .model @gpu-tex-enc/basis@1.16.4
npm run person
npm test
npm run build
```

## The team desk, meeting room and kitchen

**Change room** offers three more places, each a lazy pack that loads only when chosen:

- **Office · Team desk** (`open-office`): a bench desk with a coding agent on the monitor,
  the team's desks beyond, and daylight from a wall of windows.
- **Meeting room** (`meeting-room`): an oak table under a linear pendant, six chairs,
  a wall display with the agenda, a whiteboard and a city window.
- **Kitchen counter** (`kitchen-counter`): a quartz island with a hob, an onion in the pan,
  sage cabinets, white tiles and morning sun through a garden window.

Open one directly with `?room=open-office`, `?room=meeting-room` or `?room=kitchen-counter`.
Their moments are in `sdk/scenes/team-desk.json`, `meeting-work.json` and `kitchen-counter.json`.
[Rooms at work and in the kitchen](../../guide/tutorials/work-and-kitchen-rooms.md) walks a first-timer through them.

Each pack holds Poly Haven CC0 models: [arm chair](https://polyhaven.com/a/modern_arm_chair_01),
plants ([02](https://polyhaven.com/a/potted_plant_02), [04](https://polyhaven.com/a/potted_plant_04),
[01](https://polyhaven.com/a/potted_plant_01), [pachira](https://polyhaven.com/a/pachira_aquatica_01)),
[notepads](https://polyhaven.com/a/office_notepads), [notebook](https://polyhaven.com/a/binder_notebook),
[shelves](https://polyhaven.com/a/steel_frame_shelves_03), [wall clock](https://polyhaven.com/a/wall_clock),
[coffee cart](https://polyhaven.com/a/CoffeeCart_01), [books](https://polyhaven.com/a/book_encyclopedia_set_01),
[sideboard](https://polyhaven.com/a/modern_wooden_cabinet), [cutting board](https://polyhaven.com/a/wooden_cutting_board),
[onion](https://polyhaven.com/a/yellow_onion), [kettle](https://polyhaven.com/a/vintage_electric_kettle),
[spoon](https://polyhaven.com/a/wooden_spoon), [cake](https://polyhaven.com/a/strawberry_chocolate_cake),
[bottles](https://polyhaven.com/a/wine_bottles_01), [basket](https://polyhaven.com/a/wicker_basket_02),
[stool](https://polyhaven.com/a/bar_chair_round_01) and [clay pot](https://polyhaven.com/a/planter_pot_clay).
The desks, monitors, keyboards, mugs, table, island, hob, pan, windows and lights are built in code.
Surfaces use the CC0 [white oak](https://polyhaven.com/a/white_oak_veneer), [wool carpet](https://polyhaven.com/a/poly_wool_herringbone),
[plaster](https://polyhaven.com/a/white_plaster_02), [tiles](https://polyhaven.com/a/long_white_tiles) and
[oak planks](https://polyhaven.com/a/oak_wood_planks) textures. Reflections come from the CC0
[unfinished office](https://polyhaven.com/a/unfinished_office), [small empty room 3](https://polyhaven.com/a/small_empty_room_3)
and [Lythwood room](https://polyhaven.com/a/lythwood_room) panoramas, downsampled to 128 × 64.

To rebuild them, download each model's 1K glTF into `<source>/<id>/<id>.gltf`, each texture's 1K maps as
`<source>/<id>/Diffuse.jpg` and `nor_gl.jpg`, and each panorama as `<source>/<id>_1k.hdr`. Then run
`npm install --no-save sharp` and `node scripts/rooms-office.mjs <source>`. The outputs in `public/rooms` are committed.
