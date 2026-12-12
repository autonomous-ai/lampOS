#!/bin/zsh
# Tonight's three-arm numbers in one go (#9658, 12 Dec), numbers only, for the post:
#   1. three_arm_post.py: the goal's clock per arm, the rule and its arm;
#   2. the goal's clock split at the line-end decision, per arm (friday-cases.json);
#   3. arm_stage_split.py: line end -> final words -> chat posted -> first words ->
#      first answer audio, and chats posted before the line end, per arm, if
#      STAGE_RECORDS (stage_records.py's lamp read) is given.
#
#   KIT_SUMS=<the kit's SHA256SUMS hash> zsh three_arm_all.zsh KIT RUN [STAGE_RECORDS]
set -eu
KIT=${1:?kit folder} RUN=${2:?run folder} RECORDS=${3:-}
: ${KIT_SUMS:?}
HERE=${0:A:h}
print "## 1. The goal's clock (three_arm_post.py)"
KIT_SUMS=$KIT_SUMS python3.12 -I $HERE/three_arm_post.py $KIT $RUN
print "\n## 2. The goal's clock split at the line end (median / p90 / n, ms)"
python3.12 -I - $RUN/friday-cases.json <<'PY'
import json, sys
arms = json.load(open(sys.argv[1]))["arms"]
keys = ("last_voiced_to_answer_start", "last_voiced_to_line_end", "line_end_to_answer_start",
        "stage_first_answer_audio")
print("| arm | " + " | ".join(keys) + " |")
print("|---|" + "---:|" * len(keys))
for arm, a in arms.items():
    cells = []
    for k in keys:
        s = a.get(k) or {}
        cells.append(f"{s.get('median_ms')} / {s.get('p90_ms')} / {s.get('timed', s.get('n'))}")
    print(f"| {arm} | " + " | ".join(cells) + " |")
PY
if [[ -n $RECORDS ]]; then
  print "\n## 3. Where the time goes (arm_stage_split.py)"
  python3.12 -I $HERE/arm_stage_split.py $RUN $RECORDS | tail -n +2
fi
