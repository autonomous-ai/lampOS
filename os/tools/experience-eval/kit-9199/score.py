# Scores lamp journals for the experience eval (first builder, 30 Nov 2026). Counts and times only: it never reads
# or keeps a person's words (lamp-voice's journal carries word counts, not words).
import re
from evaluation import parse, requests, kind_of, speech_intervals, pct, score_played_core

LINE = re.compile(r"^(\d{9,11}\.\d+)\s+\S+\s+([\w.-]+?)(?:\[\d+\])?:\s(.*)$")
LINE_PRECISE = re.compile(r"^(\w{3} +\d+ \d\d:\d\d:\d\d\.\d+)\s+\S+\s+([\w.-]+?)(?:\[\d+\])?:\s(.*)$")

RX = {
    "heard": re.compile(r"request (\d+) heard (\d+) words"),
    "answered": re.compile(r"request (\d+): its answer is played: (.*)"),
    "held": re.compile(r"request (\d+): its answer is held back: (.*)"),
    "first_audio": re.compile(r"request (\d+) first answer audio (\d+) ms"),
    "speaker": re.compile(r"request (\d+) piece (\d+) handed to the speaker: (\d+) ms of audio"),
    "request": re.compile(r"request (\d+)\b"),
    "offered": re.compile(r"offered to the voice"),
    "wake": re.compile(r"lamp-name: (heard its name: score=([0-9.]+)|accepted-wake counts-only)"),
    # #9784: the lamp's answer cut by a person (journal_counts.EVENTS keeps these lines count-only).
    "cut_in": re.compile(r"request \d+: \d+ of its answer's \d+ words were played, \d+ ms of it, before it was cut"),
    "yield": re.compile(r"lamp-voice: a yield(?:'s words came| ended before its words came)"),
    "began_over": re.compile(r"request \d+: it began over the lamp's answer"),
    "name_passed_over": re.compile(r"lamp-name: passed over a hearing that began while the lamp spoke"),
    "body_called": re.compile(r"lamp-body: (?:step \d+ )?gesture called$"),
    "not_turned": re.compile(r"lamp-body: a name hearing with no line within \d+ ms: not turned"),
    # #9861: the line said over a slow recall (journal_counts keeps it count-only).
    "recall_line": re.compile(r'request (\d+): .* ms after the line with nothing said; said (?:"[^"]*"|the line) \((?:PAI|LAMP)_RECALL_CHECKING_LINE\)'),
    "name_looked": re.compile(r"request (\d+): (?:its answer is held back: only the lamp's name, looked at \((?:PAI|LAMP)_NAME_ALONE_LOOKS\)"
                              r"|only the lamp's name: its answer waits \d+ ms for the line after it \((?:PAI|LAMP)_SECOND_NAME_CARRIES, "
                              r"the stir's hold: the lamp only looks, (?:PAI|LAMP)_NAME_ALONE_LOOKS\))"),
    # #9992: a due reminder said as the lamp's fixed line (journal_counts keeps it count-only).
    "reminder_fixed": re.compile(r"request \d+: a due reminder is said as the lamp's own line, no chat asked \((?:PAI|LAMP)_REMINDER_SAID_FIXED\)"),
    "name_carried": re.compile(r"request \d+ is said by the name of request \d+(?:: [^()]+)? \((?:PAI|LAMP)_SECOND_NAME_CARRIES\)"),   # the why kept or not
    "name_joined": re.compile(r"request \d+ is said by the name of request \d+ \((?:PAI|LAMP)_CALLED_NAME_JOINS\)"),   # #10108
    # #10108 (Reviewer 3, 11 Dec): one face in view at each line, a room not quiet: not joined, by design.
    "name_one_face_not_joined": re.compile(r"request \d+ is not said by the name of request \d+: one face in view at each, "
                                           r"not both in a quiet room \((?:PAI|LAMP)_SECOND_NAME_CARRIES\)"),
    "stop": re.compile(r"stop words: a held stop phrase acts"),
    "privacy_closed": re.compile(r"AuthorityLost\(PrivacyClosed\)"),
    "volume_down": re.compile(r"lamp-actions: volume_(down|mute): done"),
    "decision": re.compile(r"lamp-policy: decision \d+ about=(\w+) choice=(\w+)"),
}


def implicit(events, reqs, t0, t1):
    """The lamp's own signals of a good or bad experience, in [t0, t1]: counts and times only."""
    ev = [e for e in events if t0 <= e[0] <= t1]
    iv = [i for i in speech_intervals(events, reqs) if i[0] and t0 <= i[0] <= t1]
    ends = [i[1] for i in iv]
    hours = max((t1 - t0) / 3600.0, 1e-9)

    def after_speech(ts, within):
        return any(0 <= ts - e <= within for e in ends)

    def during_speech(ts, slack=2.0):
        return any(s - 0.2 <= ts <= e + slack for s, e, _ in iv)

    cut_ins = [e for e in ev if RX["cut_in"].search(e[2])]
    stops = [e for e in ev if RX["stop"].search(e[2]) or (RX["volume_down"].search(e[2]) and "mute" in e[2]
                                                           and during_speech(e[0]))]
    pulls = [e for e in ev if (RX["privacy_closed"].search(e[2]) or RX["volume_down"].search(e[2]))
             and after_speech(e[0], 30.0)]
    answered = sorted((q for q in reqs.values() if q["answered"] and t0 <= q["answered"][0] <= t1),
                      key=lambda q: q["answered"][0])
    engagement = [q for q in answered if kind_of(q["answered"][1]) == "window"]
    wakes = [e for e in ev if RX["wake"].search(e[2])]
    turns, stray = _turns(wakes, [e[0] for e in ev if RX["body_called"].search(e[2])], reqs)
    false_starts = 0
    for w in wakes:
        near = [q for q in reqs.values() if q["first"] and -3.0 <= q["first"] - w[0] <= 6.0]
        if not any(q["answered"] for q in near) or all((q["words"] or 0) == 0 for q in near):
            false_starts += 1
    repeats = 0
    for prev, cur in zip(answered, answered[1:]):
        if prev["speech_end"] and cur["heard_at"] and 0 <= cur["first"] - prev["speech_end"] <= 20.0:
            if prev["words"] and cur["words"] and abs(prev["words"] - cur["words"]) <= 1:
                repeats += 1
    active_hours = len({int(q["answered"][0] // 3600) for q in answered}) or 0
    row = lambda n: {"count": n, "per_hour": round(n / hours, 2),
                     "per_active_hour": round(n / active_hours, 2) if active_hours else None}
    return {
        "span_hours": round(hours, 2), "active_hours": active_hours, "answers": len(answered),
        "cut_ins": row(len(cut_ins)), "stops": row(len(stops)), "pull_aways": row(len(pulls)),
        "false_starts": row(false_starts), "repeats_approx": row(repeats), "engagement": row(len(engagement)),
        "unprompted_speech": row(_dedupe([e[0] for e in ev if RX["offered"].search(e[2])], 2.0)),
        "wakes": row(len(wakes)),
        "yields": row(len([e for e in ev if RX["yield"].search(e[2])])),
        "began_over_answer": row(len([e for e in ev if RX["began_over"].search(e[2])])),
        "name_passed_over_while_speaking": row(len([e for e in ev if RX["name_passed_over"].search(e[2])])),
        "turns": row(turns), "stray_turns": row(stray),
        "not_turned": row(len([e for e in ev if RX["not_turned"].search(e[2])])),
        "recall_lines": row(len([e for e in ev if RX["recall_line"].search(e[2])])),
        # #9941: a look's wait and its held line (when no line follows) are one look: counted once per request.
        # ponytail: keyed by request number only, so a restart reusing a number inside one window undercounts.
        "name_alone_looked": row(len({m[1] for e in ev for m in [RX["name_looked"].search(e[2])] if m})),
        "name_carried": row(len([e for e in ev if RX["name_carried"].search(e[2])])),
        "name_joined": row(len([e for e in ev if RX["name_joined"].search(e[2])])),
        "name_one_face_not_joined": row(len([e for e in ev if RX["name_one_face_not_joined"].search(e[2])])),
        "reminder_fixed": row(len([e for e in ev if RX["reminder_fixed"].search(e[2])])),
        "policy_decisions": row(sum(1 for e in ev if RX["decision"].search(e[2]))),
    }


# #9784 (the Lead, 8 Dec): a turn is lamp-body's called gesture within TURN_S of a wake; it is stray when no request
# was heard with words from HEARD_BEFORE_S before the wake to HEARD_WITHIN_S after it. Report-only, not a bad moment.
TURN_S, HEARD_BEFORE_S, HEARD_WITHIN_S = 1.5, 3.0, 8.0


def _turns(wakes, called, reqs):
    """(turns, stray turns): each wake and each called gesture counts in at most one turn."""
    heard = [q["heard_at"] for q in reqs.values() if q["heard_at"] is not None and (q["words"] or 0) > 0]
    called, turns, stray = sorted(called), 0, 0
    for w in sorted(e[0] for e in wakes):
        hit = next((t for t in called if 0 <= t - w <= TURN_S), None)
        if hit is not None:
            called.remove(hit)
            turns += 1
            stray += not any(-HEARD_BEFORE_S <= h - w <= HEARD_WITHIN_S for h in heard)
    return turns, stray


def _dedupe(times, within):
    """Counts events, taking those within `within` s of the previous one as the same (a reminder is logged twice)."""
    n, last = 0, None
    for t in sorted(times):
        if last is None or t - last > within:
            n += 1
        last = t
    return n


def score_played(events, plays, offset, uncertainty=0.001, reminder_context=None):
    """Score recorded utterances, retaining unknown ownership and legacy B gaps."""
    result = score_played_core(events, plays, offset, uncertainty)
    if plays:
        t0 = min(p["t0"] for p in plays) + offset - 5
        t1 = max(p["t1"] for p in plays) + offset + 30
        result["implicit"] = implicit(events, requests(events), t0, t1)
    if reminder_context is not None:
        import reminder_timing
        context = reminder_context
        timing = reminder_timing.score(events, [p for p in plays if p.get('scene') != 'warmup'], offset,
            start=context['start'], end=context['end'], pause_start=context['pause_start'],
            uncertainty=uncertainty, complete=context['complete'] and context.get('expected') is not None,
            expected=context.get('expected'), continuity=context.get('continuity'))
        result['reminder_timing'] = timing
        measured = {'coverage': ['reminder'] if timing['complete'] else [], 'events': []}
        for index, occurrence in enumerate(timing.get('occurrences', [])):
            event = {'kind': 'reminder', 'event_id': index}
            if occurrence.get('missed') is True:
                event['missed'] = True
            elif ((type(occurrence.get('over_talk')) is bool
                  and (occurrence.get('after_pause_s') is not None or occurrence['over_talk']))
                  or (occurrence.get('bad') is True and occurrence.get('after_pause_s') is not None
                      and occurrence['after_pause_s'] > 10)):
                event.update(over_talk=occurrence['over_talk'], after_pause_s=occurrence.get('after_pause_s'))
            else:
                continue
            if occurrence.get('bad') is not None:
                measured['events'].append(event)
        result['measured_bad_moments'] = measured
        occurrences = timing.get('occurrences', [])
        if len(occurrences) == 1:
            occurrence = occurrences[0]
            result['reminder'] = {'due_to_speech_s': occurrence.get('due_to_speech_s'),
                'over_a_line': occurrence.get('over_talk'), 'after_pause_s': occurrence.get('after_pause_s'),
                'missed': occurrence.get('missed', False), 'output_association': occurrence.get('status')}
    return result


def table(result):
    r, im = result.get("rows", {}), result.get("implicit", {})
    rows = []
    def add(name, value, target):
        rows.append(f"{name:<46} {str(value):<22} {target}")
    if r:
        f = lambda d: f"{d['ok']}/{d['n']}; late {d.get('late', 0)}, unknown {d.get('unknown', 0)}" if d and d.get("n") else "-"
        add("Calls answered, one person (A)", f(r["calls_answered"]), ">= 95 %")
        add("Call, pause, question answered (B)", f(r["call_then_pause_answered"]), ">= 95 %")
        add("Follow-ups in the 20 s window (C)", f(r["follow_ups_answered"]), ">= 95 %")
        add("Unprompted answers to room talk (D)", f"{r['room_talk_unprompted_answers_per_hour']}/h", "<= 1/h")
        add("  window answers after the lamp spoke (D)", r["room_talk_window_answers_after_lamp_spoke"], "(the owner's window)")
        add("Interruptions (lamp spoke over a line)", r["interruptions_lamp_spoke_over_a_line"], "0")
        add("Room questions answered (E)", f(r["room_questions_answered"]), ">= 90 % right (human check)")
        add("A/C/E play end -> speaker handoff", f"p50 {r['latency_s_p50']} s, p90 {r['latency_s_p90']} s (n={r['latency_n']})", "<= 1.5 s p50")
        add("B question end -> speaker handoff", f"p50 {r['B_latency_s_p50']} s, p90 {r['B_latency_s_p90']} s (n={r['B_latency_n']})", "recorded question start required")
        add("Unknown interruption lines", r["interruption_unknown_lines"], "component timestamps missing")
        if "over_person_yielded" in r:
            add("  of those: lamp yielded / talked on", f"{r['over_person_yielded']} / {r['over_person_talked_on']}",
                "report-only (yield or cut within 3 s)")
    if result.get("reminder"):
        rm = result["reminder"]
        add("Reminder: due -> spoken (s)", rm.get("due_to_speech_s") if rm.get("due_to_speech_s") is not None else "unknown", "verified output association required")
        add("Reminder spoke over a room line", rm.get("over_a_line") if rm.get("over_a_line") is not None else "unknown", "no")
    if result.get('reminder_timing'):
        timing = result['reminder_timing']
        add('Reminder timing: known bad / unknown', f"{timing['count']} / {timing['unknown_count']}", 'same boot/store/id/delivery')
    if result.get("answer_correctness"):
        for verdict, count in result["answer_correctness"]["counts"].items():
            add("Answer correctness: " + verdict, count, "local ASR; first-night qualification required")
    if result.get("bad_moments"):
        bm = result["bad_moments"]
        for name, row in bm["rows"].items():
            add("Bad moments: " + name, f"{row['known_count']} known; {row['unknown_count']} unknown", "deduplicated; unknown is not zero")
        add("Full bad moments per hour", bm["total_per_hour"] if bm["total_per_hour"] is not None else "unknown", "complete coverage required")
    if im:
        for k in ("cut_ins", "stops", "pull_aways", "false_starts", "repeats_approx", "engagement",
                  "unprompted_speech", "wakes", "policy_decisions", "yields", "began_over_answer",
                  "name_passed_over_while_speaking", "turns", "stray_turns", "not_turned"):
            v = im.get(k)
            if v is None:
                continue
            add(f"Implicit: {k}", f"{v['count']} ({v['per_hour']}/h)", "")
        add("Implicit span (h) / answers", f"{im['span_hours']} / {im['answers']}", "")
    return "\n".join(rows)
