"""Still A: the lamp on a desk in a room, MuJoCo's own renderer (shadows, key + fill, skybox, 4x MSAA, 1920x1080).
  MUJOCO_GL=egl python render_still.py OUT.png [--pose stand|home]"""
import sys, pathlib, numpy as np, mujoco
from PIL import Image
sys.path.insert(0, str(pathlib.Path(__file__).parent))
from lamp_model import LampModel
out = sys.argv[1]; pose = sys.argv[sys.argv.index("--pose") + 1] if "--pose" in sys.argv else "stand"
here = pathlib.Path(__file__).parent; xml = here / "build" / "lamp.xml"; test = xml.parent / "_still.xml"
test.write_text('''<mujoco><include file="lamp.xml"/>
<asset><texture name="sky" type="skybox" builtin="gradient" rgb1="0.78 0.84 0.92" rgb2="0.95 0.93 0.9" width="512" height="512"/>
<texture name="wood" type="2d" builtin="checker" rgb1="0.46 0.30 0.17" rgb2="0.44 0.28 0.16" width="256" height="256" mark="random" markrgb="0.38 0.24 0.13" random="0.04"/>
<material name="woodm" texture="wood" texuniform="true" texrepeat="3 3" specular="0.1" shininess="0.1"/>
<texture name="fl" type="2d" builtin="checker" rgb1="0.62 0.58 0.52" rgb2="0.55 0.51 0.46" width="256" height="256"/>
<material name="flm" texture="fl" texuniform="true" texrepeat="6 6" reflectance="0.05"/></asset>
<worldbody>
<geom name="floor" type="plane" size="4 4 .1" pos="0 0 -0.75" material="flm"/>
<geom name="wall" type="box" size="4 .05 1.5" pos="0 1.2 0.75" rgba="0.86 0.85 0.82 1"/>
<geom name="desk_top" type="box" size="0.6 0.35 0.02" pos="0.2 0 -0.02" material="woodm"/>
<geom name="leg1" type="box" size=".025 .025 .37" pos="-.35 -.28 -.41" material="woodm"/><geom name="leg2" type="box" size=".025 .025 .37" pos=".75 -.28 -.41" material="woodm"/>
<geom name="leg3" type="box" size=".025 .025 .37" pos="-.35 .28 -.41" material="woodm"/><geom name="leg4" type="box" size=".025 .025 .37" pos=".75 .28 -.41" material="woodm"/>
<geom name="book" type="box" size=".09 .065 .015" pos="0.38 0.1 0.015" rgba="0.7 0.12 0.1 1"/>
<geom name="mug" type="cylinder" size=".035 .045" pos="0.3 -0.15 0.045" rgba="0.15 0.4 0.7 1"/>
</worldbody></mujoco>''')
lamp = LampModel.load(test); test.unlink(); lamp.reset(pose)
for _ in range(100): lamp.step(0.02)
lamp.set_ring([1.0, 0.62, 0.2])
r = mujoco.Renderer(lamp.model, 1080, 1920)
cam = mujoco.MjvCamera(); cam.lookat[:] = [0.05, 0, 0.17]; cam.distance = 0.75; cam.azimuth = 125; cam.elevation = -12
opt = mujoco.MjvOption(); r.update_scene(lamp.data, cam, opt)
r.scene.flags[mujoco.mjtRndFlag.mjRND_SHADOW] = 1; r.scene.flags[mujoco.mjtRndFlag.mjRND_SKYBOX] = 1
Image.fromarray(r.render()).save(out); print("wrote", out)
