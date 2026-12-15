"""n/N behind the LAMP_EYES_SPEECH_OWN figures, with cv_tune.py and joint_veto.py imported unchanged.

    LAMP_VISION_EVALS=... python -I -B guard_run.py own_counts.py r7 OUT_DIR        # OWN_PROBS unset: Silero restarted after holds (joint-r7)
    LAMP_VISION_EVALS=... OWN_PROBS=continuous python -I -B guard_run.py own_counts.py before OUT_DIR
"""
import json
import os
import sys

sys.path.insert(0, os.environ["LAMP_VISION_EVALS"] + "/data/attention-own-vad-20261209/scripts")
mode, out_dir = sys.argv[1], os.path.abspath(sys.argv[2])
sys.argv = ["joint_veto.py"]
import joint_veto as J  # noqa: E402

C = J.C
fmt = lambda c: (f"{c.get('alone_talk_yes')}/{c.get('alone_talk')} {100 * C.rates(c)[0]:.1f}%  "
                 f"{c.get('alone_silent_yes')}/{c.get('alone_silent')} {100 * C.rates(c)[1]:.1f}%  "
                 f"{c.get('tv_silent_yes')}/{c.get('tv_silent')} {100 * C.rates(c)[2]:.1f}%")
os.makedirs(out_dir, exist_ok=True)
print(f"# OWN_PROBS={os.environ.get('OWN_PROBS', 'reset')}; columns: alone talk caught, alone silent read speaking, "
      "TV silent read speaking")
if mode == "r7":
    folds = {"quiet 20:45": ((0.98, 0.05, 2, 640, 96, 0, 0.3), (-2.0, None, None, "line")),
             "noisy 13:34": ((0.98, 0.15, 4, 640, 96, 0, 0.3), (-2.0, None, None, "line")),
             "loud 15:14": ((0.85, 0.05, 4, 640, 0, 0, 0.3), (-1.75, None, None, "line"))}
    for name, (params, veto) in folds.items():
        ctx = C.load(name)
        lines = J.union_looks(C.own_looks(ctx, params), J.voice_parts_looks(ctx, 0.5))
        print(f"{name:12} held out {params} union 0.5, its fold's veto {veto}: {fmt(J.score(ctx, lines, veto))}")
        print(f"{name:12} held out {params} union 0.5, today's veto {J.DEFAULT_VETO}: "
              f"{fmt(J.score(ctx, lines, J.DEFAULT_VETO))}", flush=True)
    for veto in ((-2.0, None, None, "line"), J.DEFAULT_VETO):
        for lamp_hold in (True, False):
            d = f"{out_dir}/why-r7-veto{veto[0]}{'-long' if veto[1] else ''}"
            os.makedirs(d, exist_ok=True)
            J.why(d, (0.98, 0.05, 2, 640, 96, 0, 0.3), 0.5, veto, lamp_hold=lamp_hold)
else:
    ctx = C.load("quiet 20:45")
    own = C.own_looks(ctx, (0.3, 0.05, 4, 480, 32, 96, 0.3))
    print("quiet 20:45  own spans alone (0.3, 0.05, 4, 480, 32, 96, 0.3), today's veto:", fmt(C.score(ctx, own)))
    print("quiet 20:45  the voice's lines alone (parts + 0.5 s), today's veto:",
          fmt(C.score(ctx, C.voice_looks(ctx, 0.5)[0])))
    for lamp_hold in (True, False):
        d = f"{out_dir}/why-continuous-veto-2.0"
        os.makedirs(d, exist_ok=True)
        J.why(d, (0.98, 0.05, 2, 640, 96, 0, 0.3), 0.5, (-2.0, None, None, "line"), lamp_hold=lamp_hold)
