"""Synthetic recordings in `lamp-bus record`'s own line format."""

import base64
import json

import count

S = 1_000_000


def write(folder, topic, rows):
    lines = [json.dumps({"topic": topic, "declaration": {}})]
    for at_us, payload in rows:
        body = base64.b64encode(json.dumps(payload).encode()).decode()
        lines.append(json.dumps({"header": {"topic": topic, "at_us": at_us}, "payload_b64": body}))
    (folder / (topic.replace("/", "_") + ".jsonl")).write_text("\n".join(lines) + "\n")


def face(across):
    """A near face whose centre is `across` half-pictures from the middle."""
    x = (across + 1) / 2
    return {"faces": [{"xmin": x - 0.1, "xmax": x + 0.1, "ymin": 0.35, "ymax": 0.65}]}


def said(turn, speaking=True):
    return {"session_id": "s", "turn": turn, "speaking": speaking}


def joints(yaw):
    return {"name": ["base_yaw", "head_pitch"], "position": [yaw, 0.0], "commanded": [yaw, 0.0]}


def run(tmp_path, faces, activity, moves):
    write(tmp_path, "humans/faces/tracked", faces)
    write(tmp_path, "voice/activity", activity)
    write(tmp_path, "body/joint_states", moves)
    return count.count(count.load(tmp_path))


def test_a_head_that_turns_in_time_and_stays_counts(tmp_path):
    result = run(
        tmp_path,
        [(9 * S, face(0.6)), (10 * S + 700_000, face(0.05)), (11 * S + 500_000, face(0.0)), (12 * S, face(0.1))],
        [(10 * S, said(1)), (12 * S, said(1))],
        [(9 * S, joints(0.0)), (10 * S + 300_000, joints(0.3)), (13 * S, joints(0.0))],
    )
    row = result["rows"][0]
    assert (row["right"], row["already"], row["moved_s"], row["centred_s"]) == (True, False, 0.3, 0.7)
    assert row["let_go_s"] == 1.0
    assert result["right"] == 1


def test_a_late_turn_does_not_count(tmp_path):
    result = run(
        tmp_path,
        [(9 * S, face(0.6)), (10 * S + 500_000, face(0.6)), (12 * S + 400_000, face(0.0))],
        [(10 * S, said(1)), (13 * S, said(1))],
        [(9 * S, joints(0.0)), (12 * S, joints(0.3))],
    )
    assert result["rows"][0]["within_1s"] is False
    assert result["right"] == 0


def test_looking_away_while_they_still_talk_does_not_count(tmp_path):
    result = run(
        tmp_path,
        [(9 * S, face(0.0)), (11 * S + 500_000, face(0.7)), (12 * S, face(0.7))],
        [(10 * S, said(1)), (12 * S, said(1))],
        [(9 * S, joints(0.0))],
    )
    row = result["rows"][0]
    assert (row["already"], row["within_1s"], row["kept"], row["right"]) == (True, True, 0.0, False)


def test_out_of_view_and_no_camera_are_reported_apart(tmp_path):
    result = run(
        tmp_path,
        [(9 * S, {"faces": []}), (10 * S + 500_000, {"faces": []})],
        [(10 * S, said(1)), (30 * S, said(2))],
        [(9 * S, joints(0.0))],
    )
    assert (result["out_of_view"], result["no_eyes"], result["in_view"]) == (1, 1, 0)


def test_a_pause_alone_is_no_turn(tmp_path):
    result = run(tmp_path, [], [(10 * S, said(1, speaking=False))], [])
    assert result["turns"] == 0
