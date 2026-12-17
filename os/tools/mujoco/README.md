# MuJoCo lamp (sim only)

The lamp's body for the virtual lamp, in MuJoCo (Apache-2.0): its arm, its head camera and its ring of 32 lights, moved by the real pai-body
through `pai-sim run DIR --mujoco SOCKET`. Nothing here is built into a product lamp.

```
world/mujoco_body.py   the room, and the bridge to `pai-sim run DIR --mujoco DIR/world.sock`: physics, the head camera's sight, people, the world stream
world/test_world.py    its tests            world/run.sh + demo.mjs: the earlier lamp-body on it, with a short demo video
lamp/build_assets.py   lamp.glb + docs/lamp.model.json  ->  build/lamp.xml + meshes/*.stl   (a few seconds; run once)
lamp/lamp_model.py     LampModel: load lamp.xml, counts in, state out, speed-capped, ring colours
requirements.txt       to run a built model (mujoco, numpy, pillow); requirements-build.txt adds the CAD tools (trimesh, scipy, fast-simplification, networkx)
lamp/live_texture.py   push camera frames into a texture (a screen in the room); saves and logs nothing
lamp/test_lamp.py      the model's tests            lamp/camera_test.py, render_check.py, render_still.py: look at it
```

```sh
python3 -m venv .venv && .venv/bin/pip install -r requirements-build.txt   # requirements.txt alone is enough to RUN a built model
cd lamp && ../.venv/bin/python build_assets.py            # writes lamp/build/ (git-ignored)
MUJOCO_GL=egl ../.venv/bin/python -m unittest -v test_lamp   # 11 tests, about 25 s
```
`MUJOCO_GL=egl` (or `osmesa`) must be set in the environment BEFORE python starts.

## How the model is made, and what is a choice

- **Kinematics** come from `docs/lamp.model.json` (the SDK twin's model: bone origins, rest rotations, axes, signs, zero), geometry from the CAD
  (`robots/lamp/hardware/cad/glb/lamp.glb`, 459k triangles, split per link by node name, decimated to about 300k, every face written in both
  orientations because the CAD's shells have no consistent winding and MuJoCo culls back faces). Each joint's `qpos` IS the body's `deg` (degrees
  from home, in radians), so counts <-> deg are exactly `crates/sim/src/pose.rs`: `deg = SIGN * (counts - HOME) * 360 / 4096`, SIGN `[1,1,1,1,-1]`.
- **The URDF (`robots/lamp/urdf/lamp.urdf`) is not used for kinematics**: its axis signs for yaw, shoulder, elbow and roll disagree with the twin's
  model (only the head's pitch agrees), and its q = 0 is not the CAD's rest pose. Its masses are the only thing taken from it (estimates).
- **Yaw**: the twin's model carries sign -1 for it (measured on lamp-75c9, 1 Dec: +yaw is clockwise from above, as `docs/control.md` says), so
  the model needs no flip of its own (an earlier flip here was removed when that sign landed; a test checks +10 deg turns the base clockwise). Shoulder, elbow and roll signs are the twin's and are **not measured on a real lamp** (the model file
  says so; one motion each on a lamp will settle them). The head's pitch is measured.
- **The head camera** (`head_cam`, 60 degrees) is tilted so that at STAND (`pose.rs`: "the pose in which the lamp faces the person") it looks
  level; the CAD's shade axis itself points about 40 degrees down. A mount chosen by pai-sim's convention, not measured. Its position is the ring's centre.
- **Not physics-true**: masses and inertias (URDF estimates), servo gains and damping (guessed), the 250 degrees-a-second speed cap (the wrapper,
  MuJoCo's position actuator has none), the torque limit (3 N.m, the placeholder), friction, the ring (emissive spheres, no light cast), the camera mount.
- **Names other code relies on**: top body `lamp_base` (Z-up; the glTF's Y-up turn is inside it), joints and actuators `base_yaw`, `base_pitch`,
  `elbow_pitch`, `wrist_pitch`, `wrist_roll` / `act_<joint>` (ctrl in radians), geoms and materials `ring_0` ... `ring_31`, camera `head_cam`,
  keyframes `home` (deg 0, folded) and `stand`.

## The room and the bridge (`world/`)

`mujoco_body.py --dir DIR` is the MuJoCo side of `pai-sim run DIR --mujoco DIR/world.sock` (`crates/sim/src/mujoco.rs`,
`docs/simulator-lamp.md`):

- **The servo link** (`DIR/world.sock`): pai-sim sends the five servos' goals, torque and whether the eyes want a
  picture, about 50 times a second. It reads back where the joints are (counts) and their loads, so the real pai-body
  reads what the physics did. Simulated time follows the wall clock. pai-sim is taken again after a restart. The world's joints start where
  its first goals are (the servos' found pose: lamp-75c9's fold by default, `crates/sim/README.md`), and the shoulder and elbow have
  their lower stop there, as a folded arm rests on its own.
  Torque off makes that joint limp (its actuator's gain and bias at 0: it sinks under its own weight, load 0); torque on
  again holds it where it is then, never a snap to a goal from before. Under overload the room never jumps more than
  0.12 s at once: a longer stall (or the time between two links) is not caught up, so the room then runs behind the
  wall clock by that much. Both sockets are mode 0600, and a line over 4096 bytes drops the link.
- **Faces for the gaze** (`DIR/gaze.sock`, five times a second): where the person stand-in's head is in the head
  camera's picture, from the world's own geometry (no detector), in pai-eyes' shape (`{"face":{"x","y","size",
  "turned"}}` or `{"face":null}`), to the pai-body `pai-sim run` starts with `--gaze-socket` and `--gaze 428,341`
  (this camera's turn, checked by a test). The body turns to it in small corrections, and only while the lamp
  listens or speaks.
- **The room:** a desk with a mug and a book, and walls. The person stand-in (a capsule and a head) is **off unless
  `--stand-in` is given**: nobody walks in, `DIR/people` stays 0 and presence comes from the voice. With `--stand-in` it walks in at
  `--walk FROM,STOP` simulated seconds and stops 1.6 m in front of the lamp, 0.55 m to its right; `DIR/people` says 1
  while it is in the room (pai-sim's eyes' stand-in reads it). `world/run.sh` (the demo) starts it with `--stand-in`.
- **Sight:** the head camera's render goes to `DIR/sight.jpg` (pai-sim's own picture file) about 10 times a second,
  only while pai-sim says the eyes want a picture. pai-sim's stand-in eyes say each one on `camera/image`, where
  pai-control, the voice's look and the developer kit's `camera/jpeg` take it; none of them reads the file.
- **The world stream** (`DIR/world-stream.sock`): the room for the twin page. One JSON line per frame at 25 Hz to every
  client, the newest at once on connect:
  `{"v":1,"t":ms,"person":null|{"x","z","yaw","height"},"objects":[{"id","kind","size","x","y","z","yaw","color"}],"screen":{"on":false}}`.
  - Units are metres in the lamp-base frame (x to the lamp's right, y up, z toward its front); yaw is in degrees.
  - The twin server bridges it to the page's `/world.ws`. It never carries a camera picture.
- **The screen** (`--screen-camera DEVICE`, off unless given; `--screen-feed` takes a page's pictures the same way): the WHOLE
  front wall the lamp faces, floor to ceiling and side wall to side wall, shows that camera live, a picture cover-fitted (its
  aspect kept, scaled to cover the wall, the overflow cropped at the edges, no dark bands) (`/dev/video0` on Linux), so the head camera, and the eyes after it, see a real picture in the
  simulated room. ffmpeg reads the device, and only the newest frame is kept, in memory. The world stream says only
  `"screen": {"on": true}` and lists the screen as an object; it never carries the picture.
  **PRIVATE:** the camera shows the room and people. A video recorded with the screen on (`run.sh` with
  `SCREEN_CAMERA=...`), and the run's `sight.jpg`, hold it: keep them out of the repo and off GitHub, and delete them
  after.
- **Demo with the earlier binaries:** `world/run.sh OUT.mp4` expects the pre-rename binaries in `BIN`, starts `mujoco_body.py` and `lamp-sim run DIR --mujoco SOCKET`, and runs
  `demo.mjs`. That script pairs as a program would, plays the recorded nod and greeting, then makes one look at the
  stand-in and holds it, through the earlier `lamp-control`. The video's card says what is not physics-true.

```sh
MUJOCO_GL=egl ../.venv/bin/python -m unittest -v test_world    # from world/: 6 tests, about 25 s (builds the lamp once)
```
