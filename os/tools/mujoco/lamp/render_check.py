"""Stills for a look: the lamp at its stand pose from a 3/4 view and from the head camera; and the settled sag under gravity.
  MUJOCO_GL=egl python render_check.py [--out DIR]"""
import argparse, pathlib, numpy as np, mujoco
from PIL import Image
from lamp_model import LampModel, STAND
ap = argparse.ArgumentParser(); ap.add_argument("--out", default="shots"); a = ap.parse_args(); out = pathlib.Path(a.out); out.mkdir(exist_ok=True)
lamp = LampModel.load(); lamp.reset("stand")
for _ in range(100): lamp.step(0.02)
m, d = lamp.model, lamp.data
sag = np.linalg.norm(lamp.head_position() - (lambda: (lamp.model.opt.gravity.__setitem__(slice(None), 0), lamp.reset("stand"), [lamp.step(0.02) for _ in range(100)], lamp.head_position())[-1])())
print("head sag under gravity at the stand pose: %.2f mm" % (sag * 1000))
lamp.model.opt.gravity[:] = [0, 0, -9.81]; lamp.reset("stand")
for _ in range(100): lamp.step(0.02)
lamp.set_ring([1.0, 0.55, 0.0])
r = mujoco.Renderer(m, 720, 960)
cam = mujoco.MjvCamera(); cam.lookat[:] = [0, 0, 0.16]; cam.distance = 0.6; cam.azimuth = 135; cam.elevation = -15
r.update_scene(d, cam); Image.fromarray(r.render()).save(out / "lamp_stand_34.png")
r2 = mujoco.Renderer(m, 480, 640); r2.update_scene(d, "head_cam"); Image.fromarray(r2.render()).save(out / "head_cam_stand.png")
print("wrote", out)
