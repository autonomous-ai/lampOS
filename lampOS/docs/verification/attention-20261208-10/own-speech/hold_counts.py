"""The lamp-speaking hold's effect on the quiet run, with cv_tune.py and joint_veto.py imported unchanged.

    LAMP_VISION_EVALS=... python -I -B guard_run.py hold_counts.py                       # Silero restarted after holds (joint-r7), hold on
    LAMP_VISION_EVALS=... OWN_PROBS=continuous python -I -B guard_run.py hold_counts.py  # Silero never restarted, hold on and off
"""
import os
import sys

sys.path.insert(0, os.environ["LAMP_VISION_EVALS"] + "/data/attention-own-vad-20261209/scripts")
sys.argv = ["joint_veto.py"]
import joint_veto as J  # noqa: E402

C = J.C
P = (0.98, 0.05, 2, 640, 96, 0, 0.3)
ctx = C.load("quiet 20:45")
voice = J.voice_parts_looks(ctx, 0.5)
probs = os.environ.get("OWN_PROBS", "reset")
for veto in ((-2.0, None, None, "line"), J.DEFAULT_VETO):
    for hold in ((True, False) if probs == "continuous" else (True,)):
        c = J.score(ctx, J.union_looks(C.own_looks(ctx, P, hold), voice), veto)
        print(f"quiet 20:45 probs {probs:10} veto {str(veto):28} lamp hold {'on ' if hold else 'off'}: "
              f"caught {c['alone_talk_yes']}/{c['alone_talk']}  silent false {c['alone_silent_yes']}/{c['alone_silent']}"
              f"  tv false {c['tv_silent_yes']}/{c['tv_silent']}")
