"""Proof that head_cam sees the world in front of the lamp: a coloured box 0.5 m along the camera's view direction (and a floor), rendered from head_cam.
  MUJOCO_GL=egl python camera_test.py [--out DIR]"""
import argparse, pathlib, numpy as np, mujoco, tempfile
from PIL import Image
from lamp_model import LampModel
ap = argparse.ArgumentParser(); ap.add_argument("--out", default="shots"); a = ap.parse_args(); out = pathlib.Path(a.out); out.mkdir(exist_ok=True)
lamp0 = LampModel.load(); lamp0.reset("stand")
for _ in range(100): lamp0.step(0.02)
cid = mujoco.mj_name2id(lamp0.model, mujoco.mjtObj.mjOBJ_CAMERA, "head_cam")
pos = lamp0.data.cam_xpos[cid].copy(); fwd = -lamp0.data.cam_xmat[cid].reshape(3, 3)[:, 2]   # MuJoCo cameras look along -z
print("head_cam at %s looking along %s (up is %s)" % (np.round(pos, 3), np.round(fwd, 3), np.round(lamp0.data.cam_xmat[cid].reshape(3, 3)[:, 1], 3)))
box = pos + 0.5 * fwd
xml = pathlib.Path(lamp0.mjcf_path)
test = xml.parent / "_camera_test.xml"
test.write_text('<mujoco><include file="lamp.xml"/><worldbody>'
                '<geom name="floor" type="plane" size="2 2 0.1" pos="0 0 -0.001" rgba="0.55 0.5 0.45 1"/>'
                '<geom name="test_box" type="box" size="0.08 0.08 0.08" pos="%s" rgba="0.9 0.1 0.1 1" contype="0" conaffinity="0"/>'
                '</worldbody></mujoco>' % " ".join("%.5f" % v for v in box))
lamp = LampModel.load(test); lamp.reset("stand")
for _ in range(100): lamp.step(0.02)
r = mujoco.Renderer(lamp.model, 480, 640); r.update_scene(lamp.data, "head_cam"); img = r.render()
Image.fromarray(img).save(out / "head_cam_box_test.png")
red = (img[..., 0] > 150) & (img[..., 1] < 80) & (img[..., 2] < 80)
print("red box pixels in head_cam: %d of %d (%.1f%%), centroid x,y = %s" % (red.sum(), red.size, 100 * red.mean(), (np.round(np.argwhere(red).mean(0)[::-1]) if red.any() else None)))
test.unlink()
