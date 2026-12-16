"""LAMPOS_LOG=debug: every frame to and from the lamp, one line each on stderr.

Off by default. What would let someone pair or say hello as this computer, or
read the lamp's pin, never reaches the log: `proof`, `sig`, `key`, `nonce`,
`pin` and `fp` are replaced, and so is a pair request's `code`, the owner's
one-time code (a reply's `code` is a refusal's, and is kept). A say's `text`
and a turn's `prompt` are given only as their length and a tag keyed for this
run (an HMAC), and a pushed skill part's or an uploaded clip's `data` only as
its length.
"""

from __future__ import annotations

import hashlib
import hmac
import json
import os
import sys
from typing import Any

# Fields replaced wherever they appear in a frame.
# A note's key and value and a list's prefix are the program's own: `key` was
# secret already (the pairing key), and `value` and `prefix` join it. A skill
# run's `service.read` / `service.write` `args` and their `result` are the
# person's mail, calendar and the like: never logged.
# An installed app's panel text (`title`, `lines`) and the owner's `settings` values are the app's own and the
# person's (a learner's name may be one): never logged; the keys that `changed` and a manifest `trigger`'s name are shown.
# An app's context line (`apps.context` `line`) is what the person is doing now: never logged.
# A `pose` answer's keypoints are where a person's body is in a picture: never logged.
SECRET = frozenset({"path", "proof", "sig", "key", "nonce", "pin", "fp", "value", "prefix", "token", "args", "result", "title", "lines", "line", "settings", "keypoints"})
# Fields given only as a summary: a said text or a turn's prompt, a pushed
# skill part's bytes, a camera picture.
SUMMARISED = frozenset({"text", "prompt", "data", "jpeg"})
# Every other field the protocol has, printed as it is. A test fails on any
# field of control.schema.json in none of these, so a new one is decided here,
# not found later in a log; and at run time a field in none of them prints as
# `<not shown>`, so one from a newer lamp is hidden until decided (fails closed). Shown as they are, so on a terminal or in the logs
# an MCP client keeps of stderr: a registered phrase and a `phrase.heard`
# phrase, events' fields, and a refusal's `why`.
SHOWN = frozenset({
    # `account.request`'s method: GET, POST, PUT, PATCH or DELETE (its `path` is secret: an owner's id may sit in it).
    "method",
    # hello's lamp: the owner's language (en, vi, ja, zh, ko), and the
    # lamp's build (`143+ab12cd34ef56`, the text the app shows).
    "language",
    "build",
    # Lamp Doctor's `turns.finished` and `log.send`: counts and fixed codes,
    # never a word (`failed` is a turn's failed calls, each a case of fixed
    # names and numbers; `failures` a report's categories with their counts;
    # `tool_errors` a count).
    "failed",
    "failures",
    "tool_errors",
    # TurnRecord v2's names (#8830): counts, fixed names and a 12-hex
    # build id, never a word. Not in turns.finished today.
    "epoch", "seq", "admission", "origin", "terminal",
    "provider_wrote", "local_wrote", "provider_audio", "settled", "provider_complete",
    "playback_gaps", "build_id", "clock_set", "cases_truncated", "proofs_truncated",
    "signals_measured",
    "answered_within_5s_pct", "asked_again", "at_min", "band", "cases",
    "cases_dropped", "category", "cut_ins", "diagnosis_version", "fault",
    "heard_to_first_sound_ms", "heard_to_first_sound_ms_median", "heard_to_first_sound_ms_p90", "heard_wrongly", "held",
    "held_then_repeated", "http", "name_missed", "outcome", "proofs",
    "proved", "report", "request", "route", "stuck",
    "tier", "tool_calls", "tool_timeouts", "turns", "waited_ms",
    "words_heard", "words_said",
    # A skill run's `service.read` / `service.write`: the service's code (its
    # grants, `<code>-read` / `<code>-write`, show in `grants`).
    "service",
    # A dev lamp's `--rates off`, said in hello's limits.
    "rates",
    # `say`'s choice of the model's words over the exact ones.
    "rephrase",
    # `get` `air` and `device`, and `air.changed`: readings, never who.
    "air", "co2_ppm", "cpu_load", "device", "disk_free", "feel", "humidity", "known", "memory_used", "pm10", "pm1_0",
    "pm2_5", "pm4_0", "temperature", "temperature_c", "uptime_s",
    # A camera picture's size, age and a stream's rate (never the picture).
    "age_ms", "bytes", "fast", "fps", "fps_now", "stream",
    # A `pose` answer's shape: whether a person was found (`pose`, its
    # `score`), the picture's size, the model and its times; the person's
    # keypoints are secret above, never shown.
    "pose", "width", "height", "model", "decode", "npu", "post",
    # A computer's own notes (`notes.*`) and hello's limits for them: whether a
    # key was found or deleted, how many it keeps and the bounds; a key, a
    # value and a prefix are secret above, never shown.
    "notes", "found", "deleted", "keys", "count", "total", "keys_max", "bytes_max", "key_max_bytes", "value_max_bytes",
    "writes", "reads",
    # `lamp.said`: who had the line said and whether it was cut (its `text` is summarised above).
    "by", "cut",
    # A computer's own clips (`sound.upload`, `sound.list`, `sound.remove`)
    # and hello's limits for them: names, sizes and lengths, never the bytes; a
    # pushed skill's whole hash and each part's number (`skill.push`).
    "sound", "sounds", "removed", "moves", "kept", "left_out", "ms", "sha256", "part", "rate_hz", "clip_max_ms",
    "clip_max_bytes", "part_max_chars", "parts_max", "clips_max", "store_max_bytes",
    # `light`'s own colours (the ring, pixel by pixel) and hello's ring.
    "brightness", "fade_ms", "pixels", "rgb", "ring",
    # The `volume` op, its `get` state and `volume.changed`.
    "muted", "step", "volume",
    # `get` `body`: the body's bounds and where each joint is, its numbers, never who.
    "app_reach", "acceleration_deg_s2", "body", "counts", "counts_per_turn", "deg", "folded_counts", "heat_stop_c", "home_counts",
    "load_limit", "max_counts", "max_deg", "min_counts", "min_deg", "speed_deg_s", "stand_counts", "stands",
    # Each joint of a `body.state` beyond `get` `body`'s.
    "goal_deg", "load", "moving", "temp_c",
    # A microphone stream's shape and a block's count (never the sound, which
    # comes binary and is never logged).
    "block_ms", "channels", "format", "lost", "sample_rate", "sequence", "source",
    # A speaker stream's shape and its counters (every 2 s): numbers, never the sound,
    # which the client sends binary and never logs.
    "buffer_ms", "buffered_ms", "frame_ms", "limited", "stray", "underruns",
    "asleep", "at", "clamped", "class", "client", "code", "colour", "confidence", "count", "elbow", "error", "ev", "events",
    "express", "facing", "from", "feeling", "for_ms", "frames", "got", "grants", "hold_max_ms", "how", "lease_max_ms", "say_max_bytes",
    "id", "joints", "kind", "lamp", "lamp_state", "lease", "level", "light", "limits", "manage",
    "mood", "most", "motion", "motion_done", "mute", "muted_after_fault", "name", "near", "ok", "on", "op", "open", "parts", "pattern", "paused", "phrase",
    "phrases", "pitch", "presence", "press", "private", "push", "quiet_hours", "re", "refused",
    "retry_ms", "roll", "say", "say_max_chars", "score", "seen", "shoulder", "shows", "side", "size", "skill", "skills",
    "started", "state", "step_ms", "strength", "take_max_ms", "talking", "targets", "to", "turn", "until", "v", "where",
    "why", "within_ms", "x", "y", "yaw",
    # An installed app's `app.settings` event and `app.trigger` (#7415).
    "changed", "trigger",
    # An app's tools (#8406): the call's id, whether an answer was taken, hello's `tools`; `args` and `result` are secret.
    "call", "taken", "tools",
    # A computer's own pushed apps (`app.push`'s last answer, `app.list`); an app's title is secret above.
    "app", "apps",
    # `agent.task`'s answer and its `task.progress` / `task.done`: the task's number, the engine, a step's number and
    # the agent's tool name; a step's `args` and `result` (the agent's own words) are secret above, `text` summarised.
    "task", "engine", "n", "tool",
})
# Fields a lamp sends that the schema leaves open (`limits`, an `express`
# answer, `mood`, `light`, a pushed skill's parts, Nine's `shows` and `hand`,
# and a `look` at `hand`'s `follow`).
SHOWN_BEYOND_SCHEMA = frozenset({
    "to", "move", "on", "energy", "warmth", "awake", "shows", "seen", "x", "y", "size", "open",
    "confidence", "follow",
})
# A said text's tag is keyed with this process's own random key: the same text
# gives the same tag within a run, and nobody holding the log can test a guess.
_TAG_KEY = os.urandom(16)


def on() -> bool:
    """Read at each frame, so setting LAMPOS_LOG in a running program takes effect."""
    return os.environ.get("LAMPOS_LOG", "").strip().lower() == "debug"


def _decided(key: str) -> bool:
    return key in SECRET or key in SUMMARISED or key in SHOWN or key in SHOWN_BEYOND_SCHEMA


def redact(value: Any, key: str | None = None) -> Any:
    """A copy of `value` safe to print."""
    if key in SECRET and value is not None:
        return "<redacted>"
    if key in ("text", "prompt") and isinstance(value, str):
        tag = hmac.new(_TAG_KEY, value.encode(), hashlib.sha256).hexdigest()[:8]
        return f"<{len(value)} chars, tag {tag}>"
    if key == "data" and isinstance(value, str):
        return f"<{len(value)} chars>"
    if isinstance(value, dict):
        pairing = value.get("op") == "pair"
        # An `account.request` and its answer (a `status` beside a `body`) carry the owner's account data: never shown.
        account = value.get("op") == "account.request" or ("status" in value and "body" in value)
        return {
            k: "<redacted>" if (pairing and k == "code") or (account and k == "body") else redact(v, k) if _decided(k) else "<not shown>"
            for k, v in value.items()
        }
    if isinstance(value, list):
        return [redact(v) for v in value]
    return value


def frame(direction: str, value: Any) -> None:
    """Print one frame, `->` sent or `<-` received, when LAMPOS_LOG=debug."""
    if on():
        print(f"lampos {direction} {json.dumps(redact(value), separators=(',', ':'), ensure_ascii=False)}", file=sys.stderr, flush=True)
