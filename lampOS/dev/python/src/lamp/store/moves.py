"""The bounds of a skill's move, as the SDK's lampos.moves holds lamp-body's `moves::check`
(crates/body/src/moves.rs), and the body's own gestures a skill's move may not be named as (the
v1 protocol's `gesture` examples, docs/control.schema.json). tests/test_store_parity.py keeps
them equal to the SDK's and the schema's."""

from __future__ import annotations

MOVE_STEP_MS = (40, 1_000)
MOVE_LASTS_MS = (1_500, 10_000)
# What a skill's move may take a joint (lamp_body::moves::FARTHEST, as the load-time check has it):
# head pitch, head roll, base yaw, shoulder, elbow, in counts from rest.
SKILL_FARTHEST = (200, 200, 250, 350, 350)
# Counts a second, each joint.
MOVE_FASTEST = (900.0, 1_300.0, 1_000.0, 800.0, 800.0)
GESTURES = (
    "nod", "headshake", "greeting", "laugh", "shy", "stretching", "acknowledge", "curious", "happy",
    "caring", "surprised", "confused", "sleepy", "excited", "dance_chill", "dance_groove", "dance_hype",
    "dance_waltz", "dance_jazz",
)
