"""Separate count/time-only diagnostic for calls that have to be repeated.

The deadline is inclusive and measured from Mac playback end. Classification
uncertainty never moves that deadline, and a frozen decision is never revised
by a late journal event. Speaker handoff is the available audible-start proxy;
no local ASR, recorder, or persisted synthetic text is used here.
"""
import math

import evaluation
import scenes

DEADLINE_S = 8.0
POLL_S = 0.1


def _healthy(runner):
    process = getattr(runner, "FOLLOW_PROCESS", None)
    return process is not None and process.poll() is None


def _requests(runner):
    # Include pre-block history: an old request's late output must keep its
    # original process/request identity, even if it arrives during a repeat.
    with runner.lock:
        events = list(runner.lines)
    return evaluation.requests(events)


def reclassify(result, events, offset, uncertainty):
    """Reassess uncertainty using final journal events and clock calibration.

    Return a copy. Frozen answered/repeat_required decisions, issued-repeat
    counts, and collection completeness are unchanged. Uncertainty can only
    increase: later evidence never erases ambiguity observed during collection.
    events are the parsed (time, process-aware Unit, message) journal tuples.
    """
    if not math.isfinite(offset):
        raise ValueError("clock offset must be finite")
    if not math.isfinite(uncertainty) or uncertainty < 0:
        raise ValueError("timing uncertainty must be finite and nonnegative")
    updated = dict(result)
    updated["plays"] = [dict(play) for play in result["plays"]]
    updated["attempts"] = [dict(attempt) for attempt in result["attempts"]]
    reqs = evaluation.requests(events)
    for index, attempt in enumerate(updated["attempts"]):
        answered, unknown = _assessment(reqs, updated["plays"], offset, uncertainty, index)
        # Delayed delivery or clock recalibration can contradict the evidence
        # available at the deadline. Preserve the action, not its certainty.
        attempt["unknown"] = max(attempt["unknown"], unknown,
                                 int(answered != attempt["answered"]))
    updated["unknown_count"] = sum(a["unknown"] for a in updated["attempts"])
    return updated


def _assessment(reqs, plays, offset, uncertainty, index=None):
    if index is None:
        index = len(plays) - 1
    current = plays[index]
    a, b = current["t0"] + offset, current["t1"] + offset
    deadline = b + DEADLINE_S
    slots = [{"index": i, "a": p["t0"] + offset,
              "b": p["t1"] + offset, "play": {"scene": "A", "role": "line"}}
             for i, p in enumerate(plays)]
    owners = evaluation.ownership(reqs, slots, uncertainty)
    answered = False
    unknown = False
    for key, q in reqs.items():
        owner = owners[key]
        if q["began"] is None:
            # Even an output-only request cannot establish that this call was
            # answered; unlike the scene scorer, this diagnostic flags it.
            evidence_times = [q["first"]]
            evidence_times.extend(t for t, _ in q["audio"])
            evidence_times.extend(t for t, _, _ in q["verdicts"])
            if any(a - uncertainty <= t <= deadline + uncertainty for t in evidence_times):
                unknown = True
            continue
        if owner["status"] == "unknown" and index in owner["possible"]:
            unknown = True
            continue
        if owner["owner"] != index:
            continue
        if key[0] is None:
            unknown = True
            continue
        # When supplied, input-end evidence must agree with temporal ownership.
        # This prevents delayed processing of an earlier utterance from being
        # assigned to the new playback just because its start log arrived late.
        input_end = q["input_end"]
        if input_end is not None and not a + uncertainty < input_end <= b + uncertainty:
            unknown = True
            continue
        # Starts beyond playback can be delayed starts or unrelated new input.
        # The scene parser's five-second ownership tail is not enough evidence
        # to credit such a request to a repeated call.
        if q["began"] >= b - uncertainty and input_end is None:
            unknown = True
            continue
        speech = q["speech_start"]
        if speech is None:
            continue
        if speech < q["began"] or speech < a - uncertainty:
            unknown = True
            continue
        if abs(speech - deadline) <= uncertainty:
            unknown = True
        if speech <= deadline:
            answered = True
    return int(answered), int(unknown)


def _pause(runner, until):
    """Bounded condition waits, with live follower checks even in silence."""
    while runner.now() < until:
        if not _healthy(runner):
            return False
        before = runner.now()
        runner.wait_for(lambda event: False, runner.mark(), min(POLL_S, until - before))
        # A broken/mock wait implementation must not spin forever.
        if runner.now() <= before:
            return False
    return _healthy(runner)


def run_block(runner, offset, *, count=5, max_repeats=2, uncertainty=.001):
    """Return a diagnostic without writing files or changing existing scenes.

    plays/attempts contain only numeric values (indices are zero based).
    repeat_count counts say() calls that returned playback times, including
    repeats whose subsequent observation was interrupted. unknown_count counts
    uncertain attempts, independently of repeat_count. exhausted_calls counts
    calls with no attributable timely output after their final allowed attempt.
    complete describes collection, not whether the lamp answered successfully.

    A failed/missing live journal follower aborts collection with complete=False.
    The caller owns playback exceptions and recording lifecycle. No ASR is run.
    """
    if type(count) is not int or not 1 <= count <= len(scenes.CALLS):
        raise ValueError("count must be between 1 and the number of A calls")
    if type(max_repeats) is not int or not 0 <= max_repeats <= 2:
        raise ValueError("max_repeats must be between 0 and 2")
    if not math.isfinite(offset):
        raise ValueError("clock offset must be finite")
    if not math.isfinite(uncertainty) or uncertainty < 0:
        raise ValueError("timing uncertainty must be finite and nonnegative")
    result = {"kind": "required_repeats", "t0": runner.now(), "t1": 0.0,
              "duration_s": 0.0, "plays": [], "attempts": [],
              "repeat_count": 0, "exhausted_calls": 0, "unknown_count": 0,
              "complete": False}
    plays, attempts = result["plays"], result["attempts"]
    finished = 0
    for call_index, text in enumerate(scenes.CALLS[:count]):
        if not _healthy(runner):
            break
        # Only original calls get a quiet gap. Repeats start immediately after
        # the eight-second decision, without quiet-gap or transcription delay.
        reqs = _requests(runner)
        last_end = max((q["speech_end"] - offset for q in reqs.values()
                        if q["speech_end"] is not None), default=None)
        if plays:
            last_end = max(last_end or plays[-1]["t1"], plays[-1]["t1"])
        quiet_until = runner.now() + 3 if last_end is None else last_end + 22
        if not _pause(runner, quiet_until):
            break
        voice = scenes.VOICES[call_index % len(scenes.VOICES)]
        for attempt_index in range(max_repeats + 1):
            if not _healthy(runner):
                break
            t0, t1 = runner.say(text, voice)
            play = {"call_index": call_index, "attempt_index": attempt_index,
                    "t0": t0, "t1": t1, "word_count": len(text.split())}
            plays.append(play)
            if attempt_index:
                result["repeat_count"] += 1
                attempts[-1]["repeat_issued"] = 1
            attempt = {"call_index": call_index, "attempt_index": attempt_index,
                       "t0": t0, "t1": t1, "deadline": t1 + DEADLINE_S,
                       "answered": 0, "repeat_required": 0, "repeat_issued": 0,
                       "unknown": 0, "complete": 0}
            attempts.append(attempt)
            deadline = t1 + DEADLINE_S
            # Observe through the deadline even when output starts early, so
            # ambiguity and follower failure in this window remain visible.
            covered = _pause(runner, deadline)
            answered, unknown = _assessment(_requests(runner), plays, offset, uncertainty)
            attempt.update(answered=answered, unknown=unknown if covered else 1,
                           complete=int(covered), repeat_required=int(covered and not answered))
            result["unknown_count"] += attempt["unknown"]
            if not covered:
                break
            if answered:
                finished += 1
                break
            if attempt_index == max_repeats:
                result["exhausted_calls"] += 1
                finished += 1
        if not attempts or not attempts[-1]["complete"] or not _healthy(runner):
            break
    result["t1"] = runner.now()
    result["duration_s"] = max(0.0, result["t1"] - result["t0"])
    result["complete"] = finished == count and _healthy(runner)
    # Later arrivals may reveal uncertainty, but can never undo a required or
    # issued repeat, nor turn a previous attempt's answer into this one's.
    with runner.lock:
        events = list(runner.lines)
    return reclassify(result, events, offset, uncertainty)
