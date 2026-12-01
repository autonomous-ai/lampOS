# MuJoCo lamp (sim only)

The lamp's body for the virtual lamp, in MuJoCo (Apache-2.0): its arm, its head camera and its ring of 32 lights, moved by the real lamp-body
through `lamp-sim run DIR --mujoco SOCKET`. Nothing here is built into a product lamp.

```
world/                 the room and the bridge to lamp-sim --mujoco (a separate change, stacked on this one)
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
  level; the CAD's shade axis itself points about 40 degrees down. A mount chosen by lamp-sim's convention, not measured. Its position is the ring's centre.
- **Not physics-true**: masses and inertias (URDF estimates), servo gains and damping (guessed), the 250 degrees-a-second speed cap (the wrapper,
  MuJoCo's position actuator has none), the torque limit (3 N.m, the placeholder), friction, the ring (emissive spheres, no light cast), the camera mount.
- **Names other code relies on**: top body `lamp_base` (Z-up; the glTF's Y-up turn is inside it), joints and actuators `base_yaw`, `base_pitch`,
  `elbow_pitch`, `wrist_pitch`, `wrist_roll` / `act_<joint>` (ctrl in radians), geoms and materials `ring_0` ... `ring_31`, camera `head_cam`,
  keyframes `home` (deg 0, folded) and `stand`.
