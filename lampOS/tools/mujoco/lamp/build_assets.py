#!/usr/bin/env python3
"""Build the lamp's MuJoCo model (sim-2, pilot): meshes + lamp.xml.

Kinematics come from docs/lamp.model.json (the twin's model: bone origins, rest rotations, axes, signs, zero) and the geometry from
robots/lamp/hardware/cad/glb/lamp.glb, split per link by the node-name prefix; NOT from the URDF, whose axis signs disagree with the
twin's on yaw, shoulder, elbow and roll (see the plan's "Sign check"). Every joint's qpos IS the body's `deg` (degrees from home, as
pose.rs / body.state have it, in radians): axis = sign * axis in the bone frame, `ref` = zero_deg. The yaw alone is flipped against the
twin: lamp-body's documented convention (docs/control.md) is that the base turns RIGHT (clockwise from above) with more counts.
The model is Z-up (the glTF is Y-up): the root body `lamp_base` carries the 90 degree turn.

  python build_assets.py [--out DIR] [--faces 45000]
Needs: mujoco, numpy, trimesh, fast-simplification (pip). Writes DIR/lamp.xml and DIR/meshes/*.stl.
"""
import argparse, json, math, pathlib, re
import numpy as np, trimesh

from lamp_model import JOINT_LIMIT_DEG  # each joint's range and its actuator's (radians below)

HERE = pathlib.Path(__file__).resolve()
REPO = next(p for p in HERE.parents if (p / "robots/lamp/hardware/cad/glb/lamp.glb").exists())
LAMPOS = REPO / "lampOS" if (REPO / "lampOS/docs/lamp.model.json").exists() else REPO
GLB = REPO / "robots/lamp/hardware/cad/glb/lamp.glb"
MODEL = json.load(open(LAMPOS / "docs/lamp.model.json"))

# The five joints in chain order, with the URDF's names (the plan's names), the link body each drives, its mesh prefix, mass (URDF estimate).
CHAIN = [  # json name, hal/urdf joint name, body, mesh prefix, mass kg (ESTIMATE from the URDF)
    ("yaw", "base_yaw", "swivel", "1_base_yaw", 0.12),
    ("shoulder", "base_pitch", "lower_arm", "2_base_pitch", 0.10),
    ("elbow", "elbow_pitch", "upper_arm", "3_elbow_pitch", 0.14),
    ("pitch", "wrist_pitch", "neck", "5_wrist_pitch", 0.05),
    ("roll", "wrist_roll", "head", "4_wrist_roll", 0.18),
]
BASE_MASS = 0.9
YAW_FLIP = -1.0   # lamp-body: the base turns right (clockwise from above) with more counts; the twin draws it the other way
RING = {"pixels": 32, "y": 0.072, "radius": 0.072, "centre": (0.0, -0.017), "dot": 0.0045}  # scene.js, in the head bone's frame
CAMERA_LEVEL_AT_STAND = True   # the mount is chosen by lamp-sim's convention (level at STAND), not measured on a lamp
CAMERA_FOVY = 60.0  # CAMERA_FOV_DEG; the real mount and lens are a guess until measured on the CAD


def q2m(q):
    x, y, z, w = q; n = math.sqrt(x*x + y*y + z*z + w*w); x, y, z, w = x/n, y/n, z/n, w/n
    return np.array([[1-2*(y*y+z*z), 2*(x*y-z*w), 2*(x*z+y*w)], [2*(x*y+z*w), 1-2*(x*x+z*z), 2*(y*z-x*w)], [2*(x*z-y*w), 2*(y*z+x*w), 1-2*(x*x+y*y)]])


def rot(axis, a):
    axis = np.array(axis, float); axis /= np.linalg.norm(axis); x, y, z = axis; c, s = math.cos(a), math.sin(a); C = 1 - c
    return np.array([[c+x*x*C, x*y*C-z*s, x*z*C+y*s], [y*x*C+z*s, c+y*y*C, y*z*C-x*s], [z*x*C-y*s, z*y*C+x*s, c+z*z*C]])


def rest_frames():
    """World matrices (glTF frame) of the bones at the CAD rest pose: T(origin) * R(rest_quat) down the chain."""
    joints = {j["name"]: j for j in MODEL["joints"]}
    M = np.eye(4); out = {}
    for name, *_ in CHAIN:
        j = joints[name]
        step = np.eye(4); step[:3, 3] = j["origin_m"]
        r = np.eye(4); r[:3, :3] = q2m(j["rest_quat"])
        M = M @ step @ r; out[name] = M.copy()
    return out, joints


def stand_elevation_deg():
    """Elevation of the head bone's +y (the shade's axis) at lamp-sim's STAND pose (pose.rs: shoulder 2621, elbow 2558 counts from HOME 2048 / 1946)."""
    joints = {j["name"]: j for j in MODEL["joints"]}
    deg = {"yaw": 0.0, "shoulder": (2621 - 2048) * 360 / 4096, "elbow": (2558 - 1946) * 360 / 4096, "pitch": 0.0, "roll": 0.0}
    M = np.eye(4)
    for name, *_ in CHAIN:
        j = joints[name]; step = np.eye(4); step[:3, 3] = j["origin_m"]
        r = np.eye(4); r[:3, :3] = q2m(j["rest_quat"]); t = np.eye(4); t[:3, :3] = rot(j["axis"], math.radians(j["sign"] * (deg[name] - j["zero_deg"])))
        M = M @ step @ r @ t
    d = M[:3, :3] @ np.array([0.0, 1.0, 0.0])          # glTF is y-up
    return math.degrees(math.asin(d[1] / np.linalg.norm(d)))


def fmt(v): return " ".join("%.6g" % x for x in v)


def quat_wxyz(R):
    t = np.trace(R)
    if t > 0:
        s = math.sqrt(t + 1) * 2; return [0.25*s, (R[2,1]-R[1,2])/s, (R[0,2]-R[2,0])/s, (R[1,0]-R[0,1])/s]
    i = int(np.argmax(np.diag(R))); j, k = (i+1) % 3, (i+2) % 3
    s = math.sqrt(R[i,i]-R[j,j]-R[k,k]+1) * 2; q = [0]*4; q[1+i] = 0.25*s; q[0] = (R[k,j]-R[j,k])/s; q[1+j] = (R[j,i]+R[i,j])/s; q[1+k] = (R[k,i]+R[i,k])/s
    return q


def main():
    ap = argparse.ArgumentParser(); ap.add_argument("--out", default=str(HERE.parent / "build")); ap.add_argument("--faces", type=int, default=300000); ap.add_argument("--keep-wire", action="store_true")
    a = ap.parse_args(); out = pathlib.Path(a.out); (out / "meshes").mkdir(parents=True, exist_ok=True)
    frames, joints = rest_frames()
    link_of = {prefix: name for name, _, _, prefix, _ in CHAIN}
    scene = trimesh.load(str(GLB), force="scene")
    prims = []  # (link name or 'base', geometry, rgba)
    total = 0
    for node in scene.graph.nodes_geometry:
        T, gname = scene.graph[node]; g = scene.geometry[gname].copy(); g.apply_transform(T)
        prefix = re.match(r"^(\d+_[a-z_]+?)(?:_[0-9a-f]{6})?$", node)
        key = prefix.group(1) if prefix else node
        if key == "6_wire" and not a.keep_wire: continue   # a static CAD cable: with the arm moving it hangs in the air, so it is left out unless asked
        if key == "0_base" or key == "6_wire": link = "base"
        else: link = link_of.get(key, "base")
        mat = getattr(g.visual, "material", None); base = getattr(mat, "baseColorFactor", None)
        rgba = [float(v) / 255 for v in (base if base is not None else [128, 128, 128, 255])]
        prims.append((link, g, rgba)); total += len(g.faces)
    ratio = min(1.0, a.faces / total)
    geoms = {k: [] for k in ["base"] + [c[0] for c in CHAIN]}
    n = 0; kept = 0
    for link, g, rgba in prims:
        if link != "base":
            g.apply_transform(np.linalg.inv(frames[link]))      # into the link's bone frame
        target = len(g.faces) if len(g.faces) <= 60 else min(90000, max(40, int(len(g.faces) * ratio)))  # MuJoCo reads at most 200000 faces per STL (both orientations are written)
        if target < len(g.faces): g = g.simplify_quadric_decimation(face_count=target)
        if len(g.faces) == 0: continue
        # The CAD's shells have no consistent outward winding and MuJoCo culls back faces: keep both orientations of every face, so a face
        # shows (and is lit) from whichever side the camera is on.
        g.merge_vertices(); g.fix_normals()
        g = trimesh.Trimesh(vertices=g.vertices, faces=np.vstack([g.faces, g.faces[:, ::-1]]), process=False)
        name = "m%03d_%s" % (n, link); g.export(out / "meshes" / (name + ".stl")); n += 1; kept += len(g.faces)
        geoms[link].append((name, rgba))
    # ---- XML
    X = ['<mujoco model="autonomous_lamp">', '  <compiler angle="radian" meshdir="meshes" autolimits="true"/>',
         '  <option timestep="0.002" gravity="0 0 -9.81"/>', '  <visual><global offwidth="1920" offheight="1080"/><quality shadowsize="4096" offsamples="4"/><map shadowclip="1.5" shadowscale="0.6"/><headlight ambient="0.28 0.28 0.28" diffuse="0.25 0.25 0.25" specular="0 0 0"/></visual>', '  <asset>']
    for link, items in geoms.items():
        for name, _ in items: X.append('    <mesh name="%s" file="%s.stl" inertia="shell"/>' % (name, name))
    X.append('    <material name="matte" rgba="1 1 1 1" specular="0.05" shininess="0.05" reflectance="0"/>')
    for i in range(RING["pixels"]): X.append('    <material name="ring_%d" rgba="0.15 0.15 0.15 1" emission="1" specular="0" shininess="0"/>' % i)
    X.append('  </asset>'); X.append('  <worldbody>')
    X.append('    <light name="key" directional="true" pos="0.5 -0.5 1" dir="-0.4 0.4 -1" diffuse="0.75 0.7 0.62" specular="0.1 0.1 0.1" castshadow="true"/>')
    X.append('    <light name="fill" directional="true" pos="-0.5 0.5 0.5" dir="0.6 -0.5 -0.4" diffuse="0.22 0.25 0.3" specular="0 0 0" castshadow="false"/>')
    # The glTF is Y-up: lamp_base turns it to Z-up (x, y, z) -> (x, -z, y), a +90 degree turn about x.
    X.append('    <body name="lamp_base" pos="0 0 0" quat="0.70710678 0.70710678 0 0">')
    X.append('      <inertial pos="0 0 0" mass="%g" diaginertia="9e-5 9e-5 9e-5"/>' % BASE_MASS)
    for name, rgba in geoms["base"]:
        X.append('      <geom name="g_%s" type="mesh" mesh="%s" material="matte" rgba="%s" contype="0" conaffinity="0" group="1"/>' % (name, name, fmt(rgba)))
    X.append('      <geom name="base_foot" type="box" size="0.06 0.012 0.06" pos="0 0.012 0" rgba="1 1 1 0" group="3"/>')
    indent = "      "; closes = []
    for name, urdf, body, prefix, mass in CHAIN:
        j = joints[name]; flip = YAW_FLIP if name == "yaw" else 1.0
        axis = [flip * j["sign"] * v for v in j["axis"]]
        q = quat_wxyz(q2m(j["rest_quat"]))
        X.append('%s<body name="%s" pos="%s" quat="%s">' % (indent, body, fmt(j["origin_m"]), fmt(q)))
        indent += "  "
        X.append('%s<inertial pos="0 0 0" mass="%g" diaginertia="%g %g %g"/>' % (indent, mass, mass * 1e-4, mass * 1e-4, mass * 1e-4))
        X.append('%s<joint name="%s" type="hinge" axis="%s" ref="%.8g" range="-%.8g %.8g" damping="0.05" armature="0.01" frictionloss="0.01"/>' % (indent, urdf, fmt(axis), math.radians(j["zero_deg"]), math.radians(JOINT_LIMIT_DEG[urdf]), math.radians(JOINT_LIMIT_DEG[urdf])))
        for gn, rgba in geoms[name]:
            X.append('%s<geom name="g_%s" type="mesh" mesh="%s" material="matte" rgba="%s" contype="0" conaffinity="0" group="1"/>' % (indent, gn, gn, fmt(rgba)))
        if name == "roll":
            for i in range(RING["pixels"]):
                t = i / RING["pixels"] * 2 * math.pi
                pos = (RING["centre"][0] + math.cos(t) * RING["radius"], RING["y"], RING["centre"][1] + math.sin(t) * RING["radius"])
                X.append('%s<geom name="ring_%d" type="sphere" size="%g" pos="%s" material="ring_%d" contype="0" conaffinity="0" group="1"/>' % (indent, i, RING["dot"], fmt(pos), i))
            cam_pos = (RING["centre"][0], RING["y"] - 0.004, RING["centre"][1])
            # lamp-sim's convention (crates/sim/src/pose.rs camera_in_head): in the head bone's frame the camera's right = -x, down = +z,
            # forward = +y. CHOSEN, NOT MEASURED: tilted up about its right axis by the shade axis's downward angle at STAND, so that at STAND
            # the camera looks LEVEL (the pose "in which the lamp faces the person"); the CAD's shade axis itself points about 40 degrees down.
            tilt = math.radians(-stand_elevation_deg()) if CAMERA_LEVEL_AT_STAND else 0.0
            fwd = np.array([0.0, math.cos(tilt), -math.sin(tilt)])             # +y tipped toward -z (up) by `tilt`
            right = np.array([-1.0, 0.0, 0.0]); up = np.cross(-fwd, right)      # camera frame: x = right, y = up, z = -forward
            X.append('%s<camera name="head_cam" pos="%s" xyaxes="%s %s" fovy="%g"/>' % (indent, fmt(cam_pos), fmt(right), fmt(up), CAMERA_FOVY))
            X.append('%s<site name="head_cam_site" pos="%s" size="0.003"/>' % (indent, fmt(cam_pos)))
            X.append('%s<light name="ring_light" pos="%s" dir="0 1 0" cutoff="75" exponent="4" diffuse="0.6 0.5 0.4" specular="0 0 0" castshadow="false"/>' % (indent, fmt((RING["centre"][0], RING["y"], RING["centre"][1]))))
        closes.append(indent)
    for ind in reversed(closes): X.append('%s</body>' % ind[:-2])
    X.append('    </body>'); X.append('  </worldbody>'); X.append('  <actuator>')
    for _, urdf, *_ in CHAIN:
        X.append('    <position name="act_%s" joint="%s" kp="30" kv="1.5" ctrlrange="-%.8g %.8g" forcerange="-3 3"/>' % (urdf, urdf, math.radians(JOINT_LIMIT_DEG[urdf]), math.radians(JOINT_LIMIT_DEG[urdf])))
    X.append('  </actuator>'); X.append('  <sensor>')
    for _, urdf, *_ in CHAIN:
        X.append('    <jointpos name="pos_%s" joint="%s"/><jointvel name="vel_%s" joint="%s"/><actuatorfrc name="frc_%s" actuator="act_%s"/>' % ((urdf,) * 6))
    X.append('  </sensor>')
    # keyframes: home (deg 0, folded) and the pose lamp-sim calls STAND (shoulder 2621, elbow 2558 counts), qpos = deg in radians
    home = [0.0] * 5
    stand = [0.0, math.radians((2621 - 2048) * 360 / 4096), math.radians((2558 - 1946) * 360 / 4096), 0.0, 0.0]  # order of the CHAIN: yaw shoulder elbow pitch roll
    X.append('  <keyframe><key name="home" qpos="%s" ctrl="%s"/><key name="stand" qpos="%s" ctrl="%s"/></keyframe>' % (fmt(home), fmt(home), fmt(stand), fmt(stand)))
    X.append('</mujoco>')
    (out / "lamp.xml").write_text("\n".join(X) + "\n")
    print("wrote %s: %d meshes, %d faces kept of %d (%.0f%%)" % (out / "lamp.xml", n, kept, total, 100 * kept / total))


if __name__ == "__main__":
    main()
