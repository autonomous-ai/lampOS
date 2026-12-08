"""Closed producer grammars for separate diagnostic exposures; never retain words."""
import re

WAKE = re.compile(r"lamp-name: heard its name: score=(\d+\.\d{3}) began_ms_ago=(\d+)(?: rescued=(?:yes|no))?(?: after_speech_ms=\d+)?")
REMINDER = re.compile(r"lamp-voice schedule-consumer: reminder id ([1-9]\d*) delivery ([1-9]\d*): (.+)")
OFFER = re.compile(r"due, offered to the voice \(attempt ([1-9]\d*)(?:, late)?(?:, [1-9]\d* more as late in the same line)?(?:, said as a repeat)?\)")
KEPT_WAKE = re.compile(r"lamp-name: accepted-wake counts-only(?: began_ms_ago=\d+)?")
COMPLETIONS = {
    "said; its completion is kept, to be acknowledged",
    "said in one line with another late one; its completion is kept, to be acknowledged",
}


def canonical(unit, message):
    import reminder_timing
    timing = reminder_timing.canonical(unit, message)
    if timing is not None:
        return timing
    wake = WAKE.fullmatch(message) if unit == 'lamp-name' else None
    if wake:
        # Preserve time and event identity, not acoustic features; began_ms_ago dates the call's start (#9784 perk-up).
        return f'lamp-name: accepted-wake counts-only began_ms_ago={int(wake[2])}'
    if unit == 'lamp-name' and KEPT_WAKE.fullmatch(message):
        return message
    if unit != 'lamp-voice':
        return None
    match = REMINDER.fullmatch(message)
    if not match:
        return None
    ident, delivery, what = match.groups()
    offer = OFFER.fullmatch(what)
    if offer:
        what = f'due, offered to the voice (attempt {int(offer[1])})'
    elif what not in COMPLETIONS:
        return None
    return f'lamp-voice schedule-consumer: reminder id {int(ident)} delivery {int(delivery)}: {what}'


def false_wakes(events, start, end, uncertainty, *, complete):
    """Count accepted wake emissions inside a measured no-call block, including its tail."""
    count = boundary = 0
    for ts, unit, message in events:
        if unit != 'lamp-name' or not KEPT_WAKE.fullmatch(canonical(unit, message) or ''):
            continue
        if start + uncertainty < ts < end - uncertainty:
            count += 1
        elif start - uncertainty <= ts <= end + uncertainty:
            boundary += 1
    exposure = max(0, end - start)
    unknown = boundary + int(not complete or exposure <= 0)
    return {'kind': 'false_wakes', 'count': count, 'boundary_count': boundary,
            'unknown_count': unknown, 'exposure_s': exposure,
            'rate_per_hour': count * 3600 / exposure if exposure and not unknown else None,
            'complete': unknown == 0, 'basis': 'accepted_name_event_emission'}


def reminder_completions(events, ident, delivery, start, end):
    """Existing voice proof only. No inference from a nearby generic speaker event."""
    offers, completions, pids = set(), [], set()
    for ts, unit, message in events:
        if unit != 'lamp-voice' or not start <= ts <= end:
            continue
        match = REMINDER.fullmatch(message)
        if not match or (int(match[1]), int(match[2])) != (ident, delivery):
            continue
        pids.add(getattr(unit, 'pid', None))
        offer = OFFER.fullmatch(match[3])
        if offer:
            offers.add(int(offer[1]))
        elif match[3] in COMPLETIONS:
            completions.append(ts)
    return {'id': ident, 'delivery': delivery, 'offered_attempt_count': len(offers),
            'completion_observed': bool(completions),
            'completion_lamp_s': min(completions) if completions else None,
            'voice_process_count': len(pids),
            'schedule_due_association': 'unknown', 'speech_interval_association': 'unknown',
            'unknown_count': 1, 'complete': False,
            'reason': 'producer_due_inventory_and_id_to_speech_interval_missing'}
