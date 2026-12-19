"""Tip check of each long dance in MuJoCo: the zero-moment point's distance from the base's axis, mm."""
import os, sys, collections
sys.path.insert(0, os.environ["LAMP_MUJOCO"])
import mujoco, numpy as np
m = mujoco.MjModel.from_xml_path(os.path.join(os.environ["LAMP_MUJOCO"], "build", "lamp.xml"))
d = mujoco.MjData(m)
import lamp_model as L
adr = [m.jnt_qposadr[mujoco.mj_name2id(m, mujoco.mjtObj.mjOBJ_JOINT, n)] for n in L.SERVO_JOINT]
root = mujoco.mj_name2id(m, mujoco.mjtObj.mjOBJ_BODY, "lamp_base")
def com(counts):
    for i, c in enumerate(counts):
        d.qpos[adr[i]] = np.radians(L.counts_to_deg(i, c))
    mujoco.mj_forward(m, d)
    return d.subtree_com[root].copy()
runs = collections.defaultdict(list)
for line in open("poses.txt"):
    f = line.split()
    runs[(f[1], f[2], f[3])].append([float(x) for x in f[4:]])
print("mass kg", round(float(m.body_subtreemass[root]), 3))
for (name, level, taken), rows in runs.items():
    a = np.array(rows)
    t, idx = np.unique(a[:, 0] / 1000, return_index=True)
    c = a[idx, 1:]
    tt = np.arange(t[0], t[-1], 0.02)
    q = np.stack([np.interp(tt, t, c[:, j]) for j in range(5)], 1)
    p = np.array([com(r) for r in q])
    k = 7  # 140 ms mean: the servos do not follow faster
    s = np.stack([np.convolve(p[:, j], np.ones(k) / k, mode="valid") for j in range(3)], 1)
    acc = np.gradient(np.gradient(s, 0.02, axis=0), 0.02, axis=0)
    zmp = s[:, :2] - (s[:, 2:3] / 9.81) * acc[:, :2]
    gap = np.diff(t) > 0.5
    r = np.hypot(zmp[:, 0], zmp[:, 1]) * 1000
    st = np.hypot(s[:, 0], s[:, 1]) * 1000
    # split at the middle of the play: the first dance alone against the hand-over
    n = len(r)
    lo, hi = int(n * 0.40), int(n * 0.60)
    print(f"{name:13s} level {level} blended {taken}  {tt[-1]-tt[0]:5.1f} s  first dance: {r[:lo].max():5.1f}  round the hand-over: {r[lo:hi].max():5.1f}  second: {r[hi:].max():5.1f}  static: first {st[:lo].max():5.1f}  hand-over {st[lo:hi].max():5.1f}  second {st[hi:].max():5.1f} mm")
