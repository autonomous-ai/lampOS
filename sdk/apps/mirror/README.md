# Mirror

`sdk/apps/mirror/` contains the browser interface served by the
[developer bridge](../../bridge/). Follow the [Mirror tutorial](../../guide/tutorials/cli/08-mirror.md)
to inspect a robot's pose, sensors and messages.

Press **F** for full screen and Escape to leave. Drag to orbit the lamp in its morning office. Scroll or pinch to zoom. The
live camera and readings float above the room. Press **T** to hide or show
the panels. The speaker icon stays visible in every room. Live keeps its red badge and input controls visible too. Drag a pane by its title to either side, or focus
its title and use Alt with an arrow key. Click the title to fold it. Use the menu to show or hide each pane. The browser remembers the layout.

Hover over the robot's name to see its address, or edit it under **Switch robot** in the menu.
**Change room** opens a gallery. In the simulator, click the robot's head to pat it.

The speaker icon mutes the robot and the people in the room. Live adds camera and microphone icons.
They start enabled and remember your choices in this browser. They leave
robot-wide privacy settings alone. To monitor a robot audio topic, select
it in the menu. Muting the speaker stops playback.

Simulated rooms use simulated inputs. To use this computer, open the
room gallery on the local simulator and choose **LIVE**. Only then does
the browser ask for the enabled camera and microphone. A red **LIVE**
badge stays in the top bar. Webcam frames go to `camera/jpeg`, where
programs connected to that simulator can see them. Hiding the panes
keeps capture running. Use the icons to stop capture, or switch rooms
to release both devices and clear the replay. Reloading starts in the
simulated room.

The microphone drives the local meter and replay even without a key.
With a voice relay, **Send recent speech** in the menu submits up to
the last minute of buffered mic audio. Muting or leaving Live discards
unsent speech.

**Learn** starts open on the left. Its markers appear only in Parts.
**Customize** starts folded beneath it. Click the robot or its name to open it.
The right side shows Camera and Sound with Robot, Topics and Publish and Call folded.
Choose **Reset layout** from the menu to restore this arrangement.
[Make and share a skin](SKINS.md) with one JSON file.

To work on the page, run `npm ci` and `npm run dev` in this directory.
Run `npm run build` to type-check the app and regenerate the files in `dist/`
that the bridge embeds. The 3D scene shares code with [Lamp School](../lamp-school/README.md).


## Instant replay

Use localhost or HTTPS in a browser that supports WebCodecs H.264. Mirror
keeps up to 30 seconds of the current room in memory, starting on a keyframe.
Video targets 720p at 30 fps. When drawing or encoding falls behind, Mirror
steps down to 24, 20, 15 or 10 fps and recovers when the room runs smoothly.
The previous picture stays on screen during a stall so time stays in sync
with the audio. At 16 MB of encoded data, older keyframe groups expire early.
Download makes a 16:9 MP4 on this computer. Share downloads the same file
and opens an X draft. Attach the file yourself. Mirror never uploads it.
Download shows how many seconds are ready. The menu explains when replay is unavailable.

Changing a device setting clears the current replay. Changing tabs, leaving
the page or losing the robot connection also clears it. Hiding a pane keeps
replay running. Use the top-right icons to exclude a device from your clip.

The picture comes from camera/jpeg. Mirror mixes the first declared microphone and speaker
playback streams (for example, mic1/audio and speaker1/play). On a simulator, the browser relay supplies the local
microphone and voice through the replay audio tap. Without the relay, the
simulator supplies its test picture and no live sound. If AAC encoding is
unavailable, the replay is silent. The room and controls still work when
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

## More rooms

Each room besides the morning office is a lazy pack in `public/rooms/`: a glTF
of CC0 props, two WebP surfaces and a small panorama, loaded only when someone
opens that room. The gallery, `?room=<id>` and `pai sim scene <id>` choose
rooms by the simulator's place id. A room module in `src/rooms/` builds the
walls and signs in code and returns its root, light and panorama
(`src/rooms/index.ts` describes the shape; `src/rooms/kit.ts` holds helpers).

- **Hotel front desk** (`hotel-front-desk`): late evening, paper lanterns, key
  cubbies, the Wi-Fi card. Moments: Late check-in (Japanese) and Ramen nearby.
- **Office reception** (`office-reception`): the day's meetings on a screen, a
  desk phone, a parcel. Moments: Visitor for a meeting and A delivery.

- **Music corner** (`music-corner`): an evening practice corner with a keyboard,
  a guitar on felt panels, records, string lights and a metronome ticking at 90.
  Moments: Keep time and Wrong chord.

- **Photo booth** (`photo-booth`): a party booth with a sequin backdrop,
  balloons, a ring light and the night's photo strip. Moments: Group photo,
  Share it and Wait for every smile.

- **Cat on the desk** (`cat-desk`): a sunny home desk and Biscuit, a ginger cat
  built in code who breathes, blinks, twitches her ears and swishes her tail.
  Moments: Light-spot chase, A photo for Jo and Off the keyboard.

- **Shop counter** (`shop-counter`): a small electronics repair shop with a
  bilingual price chalkboard. Moments: Price and repair, in Spanish; Welcome
  in; Phone drop-off.

- **Museum exhibit** (`museum-exhibit`): the robot on a plinth beside "Harbour
  at Dusk" by Clara Vos, an invented painter, painted stroke by stroke in code.
  Moments: The story of a painting, A visit in Spanish and Closing time.

[Your robot at the front desk](../../guide/tutorials/front-desk.md),
[Your robot as a practice coach](../../guide/tutorials/practice-coach.md) and
[Your robot runs the photo booth](../../guide/tutorials/photo-booth.md),
[Your robot as a pet sitter](../../guide/tutorials/pet-sitter.md) and
[Your robot as a guide](../../guide/tutorials/guide.md) walk through them. The instruments, balloons, backdrop and cat are built in code.

The props are [Poly Haven](https://polyhaven.com/license) CC0 models at 1K:
`alarm_clock_01`, `ceramic_vase_01`, `ceramic_vase_03`, `potted_plant_02`,
`vintage_stapler`, `standing_picture_frame_02`, `modern_ceiling_lamp_01`,
`pachira_aquatica_01`, `cardboard_box_01`, `book_encyclopedia_set_01`,
`portable_cassette_player`, `Camera_01`, `classic_laptop`, `potted_plant_04`,
`wicker_basket_01`, `CashRegister_01`, `boombox`, `alarm_clock_01`,
`retro_multimeter`, `screwdrivers_02` and `magnifying_glass_01`. The surfaces are Poly Haven's
`checkered_pavement_tiles`, `floor_tiles_06`, `dark_wooden_planks`, `herringbone_parquet` and
`grey_oak_veneer_01`. The panoramas are Poly Haven's `hotel_room`,
`photo_studio_loft_hall`, `lebombo` and
`brown_photostudio_02`. Download each model's 1K glTF into a folder named
after it, and the 1K diffuse JPEGs and 1K HDRs into another folder, then run
`node scripts/rooms.mjs <models> <textures>`. The gallery pictures in
`public/rooms/*.jpg` are screenshots of each room.

## Poker night and the house party

Two more rooms in the gallery, each its own lazy pack under `public/rooms/`:
the room's code, models, surfaces and light load only when someone chooses it.
In the simulator, choosing one also runs `pai sim scene poker-night` or
`house-party`, whose moments are in `sdk/scenes/`. The
[beginner guide](../../guide/tutorials/poker-night-and-house-party.md) plays them.

All art is CC0 from [Poly Haven](https://polyhaven.com/license), or drawn in code
(the felt table, chips, cards, sideboard, records, string lights, sign and mirror ball).

- Poker night: [chair](https://polyhaven.com/a/dining_chair_02), [pendant](https://polyhaven.com/a/hanging_industrial_lamp),
  [bottles](https://polyhaven.com/a/wine_bottles_01), [bowl](https://polyhaven.com/a/wooden_bowl_01),
  [lighter](https://polyhaven.com/a/vintage_lighter), [cabinet](https://polyhaven.com/a/modern_wooden_cabinet),
  [bookshelf](https://polyhaven.com/a/wooden_bookshelf_worn), [frame](https://polyhaven.com/a/fancy_picture_frame_01),
  [plant](https://polyhaven.com/a/potted_plant_04); textures [old wood floor](https://polyhaven.com/a/old_wood_floor),
  [velour](https://polyhaven.com/a/velour_velvet), [leather](https://polyhaven.com/a/brown_leather),
  [panelling](https://polyhaven.com/a/dark_paneled_wood); light [Billiard Hall](https://polyhaven.com/a/billiard_hall).
- House party: [sofa](https://polyhaven.com/a/sofa_03), [coffee table](https://polyhaven.com/a/modern_coffee_table_02),
  [side table](https://polyhaven.com/a/side_table_01), [boombox](https://polyhaven.com/a/boombox),
  [lounge chair](https://polyhaven.com/a/mid_century_lounge_chair), [plant](https://polyhaven.com/a/potted_plant_02),
  [frame](https://polyhaven.com/a/standing_picture_frame_02), [shelves](https://polyhaven.com/a/steel_frame_shelves_01),
  [candelabra](https://polyhaven.com/a/brass_candleholders), [bottles](https://polyhaven.com/a/wine_bottles_01),
  [clock](https://polyhaven.com/a/wall_clock); textures [parquet](https://polyhaven.com/a/rectangular_parquet),
  [walnut](https://polyhaven.com/a/black_walnut_veneer_01), [plaster](https://polyhaven.com/a/painted_plaster_wall);
  light [Lythwood Lounge](https://polyhaven.com/a/lythwood_lounge).

To remake a pack, put the 1K glTF models in one folder (a folder per asset ID) and
the 1K diffuse JPEGs and 1K HDRIs in another, then run
`node scripts/rooms.mjs <models> <textures> poker-night house-party`.
For the gallery picture, build, serve with `.venv/bin/python dev/fake_bridge.py --port 8898`
and run `node scripts/room-picture.mjs poker-night public/rooms/poker-night.jpg`.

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

The [MakeHuman asset list and credits](https://github.com/ffunch/vrm-avatar-maker/blob/1435345c66da752e0e7a3b6cbae2c09bb1766c98/ASSETS.md)
cover the CC0 skin, eyes, hair, shoes and casual clothes. The GLB retains
the recipe, rig and expression shapes. All motion is authored in person.ts.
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
