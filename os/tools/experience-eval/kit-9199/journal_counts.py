"""Closed count/time grammar for newly retained played-run journals."""
import evaluation as ev
import diagnostic_events
import json
import re
import turn_clock

INVALID_METADATA = 'lamp-eval: journal metadata unavailable\n'
# Kept lines are the saved vocabulary: lamp-* program names and, where a line is rewritten, the switches' old prefix,
# whatever the lamp wrote. A new-OS lamp's pai-* names are mapped by evaluation.journal_event, and the patterns take
# either prefix.
VOICE = r'lamp-voice(?: second| provider)?: '
# #9784: a barge-in, a yield, an answer cut, and lamp-body's turn at a name, kept as count/time-only events (each
# canonical form matches its own pattern, so a kept line sanitizes to itself). The product's lines (origin/main):
# voice coordinator.rs "a yield's words came" / "a yield ended before its words came", second_provider/worker.rs
# keep_heard "... words were played, ... before it was cut", second_provider.rs "it began over the lamp's answer",
# name main.rs "passed over a hearing that began while the lamp spoke", body bus_out.rs tell_told "step N gesture
# called" (the CALLED clip), body name_in.rs (#9820) "a name hearing with no line within 1000 ms: not turned" and (c80b650f4f) "a name hearing
# taken as a call N ms after it, on the voice's line"; #9861 the recall line ("... said the line").
# #9941 second_provider.rs:5575 NAME_LOOKS_HELD, the held reason of a bare name looked at (exact text only).
NAME_LOOKS_HELD = "its answer is held back: only the lamp's name: the lamp looks and says nothing, and a line within 5 s is said by it (LAMP_NAME_ALONE_LOOKS)"
NAME_LOOKED = "its answer is held back: only the lamp's name, looked at (LAMP_NAME_ALONE_LOOKS)"   # its kept form
NAME_LOOK_ENDINGS = tuple(text.replace("LAMP_", prefix) for text in (NAME_LOOKS_HELD, NAME_LOOKED)
                          for prefix in ("LAMP_", "PAI_"))
# #10173 (Core Loop): which rule held a line, kept as its trailing tag alone (a switch name or an issue number, a code
# the voice writes), so a run says per scene what held its calls; the reason's words are never kept.
HELD_TAG = re.compile(r"\(((?:PAI|LAMP)_[A-Z0-9_]+|#\d{1,6})\)\s*$")


# The join's why (second_provider.rs said_by_the_name, LAMP_SECOND_NAME_CARRIES): a closed grammar of the voice's own
# fixed phrases (second_provider.rs + worker.rs same_speaker / one_speaker / no_second_person / called_in_the_band /
# said_by_one) with request numbers, face counts, cosines and ms only, never a person's words. A why outside it keeps
# today's count-only form (said by) or is dropped (not said).
_COS = r"-?\d+\.\d{2}"
_SEEN = r"(?:1 face in view|no face in view|\d+ faces in view|no fresh look from the eyes)"
_LOOKS = _SEEN + r" at request \d+'s end, " + _SEEN + r" at request \d+'s"
_NO_SECOND = (r"(?:no sign of a second person: " + _LOOKS + r"(?:, a quiet room)?, no other voice heard and no two faces "
              r"seen speaking in the conversation|the first piece called the lamp, cosine " + _COS + r", no face in view)")
_SAME = r"(?:the same voice said both|one face was seen speaking both)"
_VOICE_PART = (r"(?:a likeness between the bars \(cosine " + _COS + r"\), and |no voice check, and |neither has a voice "
               r"print, and |request \d+ has no voice print, and |request \d+ has no voice print \(too short, or begun "
               r"over the lamp's sound\), and )?")
_SIGN = (r"(?:another voice or two faces speaking in the conversation \(request \d+\)|nothing kept of the room at request "
         r"\d+|" + _LOOKS + r"(?:, in a busy room|, in a room not known to be quiet)?)")
_NOT = (r"(?:a voice print did not come in \d+ ms; )?(?:two faces were seen speaking them|two voices \(cosine " + _COS +
        r"\)|" + _VOICE_PART + r"(?:no eyes read|no one face was seen speaking both); " + _SIGN + r"|" + _NO_SECOND +
        r"(?:, but not both in a quiet room|, in a room not known to be quiet)|nothing here tells whether one person "
        r"said both|a voice print still to come past the wait|the rule is not readable)")
CARRIES_WHY = r"(?:" + _SAME + r"|" + _NO_SECOND + r")"


def verbatim(m):
    """A fully matched fixed-grammar line, kept whole under the second route's prefix."""
    return "lamp-voice second: " + m[0].split(": ", 1)[1]


def held_kept(message):
    tag = HELD_TAG.search(message)
    return f"held ({tag[1]})" if tag else "held"

EVENTS = {
    'lamp-voice': [
        (re.compile(r"lamp-voice: a yield's words came(?:: \d+ words?, (?:held as a yield with no words|a stop phrase"
                    r"|a backchannel: the answer goes on|not a stop phrase))?"), lambda m: "lamp-voice: a yield's words came"),
        (re.compile(r"lamp-voice: a yield ended before its words came"),
         lambda m: 'lamp-voice: a yield ended before its words came'),
        (re.compile(VOICE + r"request (\d+): (\d+) of its answer's (\d+) words were played, (\d+) ms of it, before it was "
                    r"cut(?:; request \d+ is asked with only those as the lamp's)?"),
         lambda m: (f"lamp-voice second: request {int(m[1])}: {int(m[2])} of its answer's {int(m[3])} words were played, "
                    f"{int(m[4])} ms of it, before it was cut")),
        (re.compile(VOICE + r"request (\d+): it began over the lamp's answer(?:, but has no tie to it: the model is told it "
                    r"may be people's talk, not that it cut in \((?:PAI|LAMP)_UNTIED_GOING_ON\)|, and the model is told so "
                    r"\((?:ASKED_MORE|NOTE)\))?"), lambda m: f"lamp-voice second: request {int(m[1])}: it began over the lamp's answer"),
        # #9861 (LAMP_RECALL_CHECKING_LINE, second_provider.rs said_while_recalls + the round-after branch): the line
        # said over a slow recall; its words (a fixed product phrase, in the owner's language) are not kept.
        (re.compile(VOICE + r'request (\d+): (a (?:recall|desk_time|list_reminders) is unanswered|chat round \d+ after a (?:recall|read) had not begun) (\d+) ms '
                    r'after the line with nothing said; said (?:"[^"]*"|the line) \((?:PAI|LAMP)_RECALL_CHECKING_LINE\)'),
         lambda m: (f"lamp-voice second: request {int(m[1])}: {m[2]} {int(m[3])} ms after the line with nothing said; "
                    f"said the line (LAMP_RECALL_CHECKING_LINE)")),
        # #9992 (LAMP_REMINDER_SAID_FIXED, second_provider.rs): a due reminder said as the lamp's own fixed line.
        (re.compile(VOICE + r"request (\d+): a due reminder is said as the lamp's own line, no chat asked \((?:PAI|LAMP)_REMINDER_SAID_FIXED\)"),
         lambda m: f"lamp-voice second: request {int(m[1])}: a due reminder is said as the lamp's own line, no chat asked (LAMP_REMINDER_SAID_FIXED)"),
        # #9941 (ed7a2aa771 second_provider.rs name_waits + said-by): a bare name's wait, its suffix one of three fixed
        # texts (plain, the look, the night's stir), and the line said by that name; the said-by why is never kept.
        (re.compile(VOICE + r"request (\d+): only the lamp's name: its answer waits (\d+) ms for the line after it "
                    r"\((?:PAI|LAMP)_SECOND_NAME_CARRIES((?:, the stir's hold: the lamp only looks, (?:PAI|LAMP)_NAME_ALONE_LOOKS"
                    r"|, the stir's hold: asleep for the night, (?:PAI|LAMP)_REST_THROUGH_SOUNDS)?)\)"),
         lambda m: (f"lamp-voice second: request {int(m[1])}: only the lamp's name: its answer waits {int(m[2])} ms for "
                    f"the line after it (LAMP_SECOND_NAME_CARRIES{m[3]})")),
        # The said-by line keeps its why whole when the why is in the closed grammar (CARRIES_WHY).
        (re.compile(VOICE + r"request \d+ is said by the name of request \d+: " + CARRIES_WHY + r" \((?:PAI|LAMP)_SECOND_NAME_CARRIES\)"),
         verbatim),
        (re.compile(VOICE + r"request (\d+) is said by the name of request (\d+)(?:: .*)? \((?:PAI|LAMP)_SECOND_NAME_CARRIES\)"),
         lambda m: f"lamp-voice second: request {int(m[1])} is said by the name of request {int(m[2])} (LAMP_SECOND_NAME_CARRIES)"),
        # #10108: a called name's line takes the line after it (count-only: the reason's words are dropped).
        (re.compile(VOICE + r"request (\d+) is said by the name of request (\d+)(?:: .*)? \((?:PAI|LAMP)_CALLED_NAME_JOINS\)"),
         lambda m: f"lamp-voice second: request {int(m[1])} is said by the name of request {int(m[2])} (LAMP_CALLED_NAME_JOINS)"),
        # #10108 (Reviewer 3, 11 Dec 00:54): the one case the join leaves out by design, one face in view at each line,
        # not seen speaking both, in a room not quiet (worker.rs one_speaker's in_quiet over no_second_person's one_each
        # text). That whole fixed product line is kept short (score.py counts it apart); any other not-said line is kept
        # whole when its why is in the closed grammar (_NOT), else dropped.
        (re.compile(VOICE + r"request (\d+) is not said by the name of request (\d+): (?:no sign of a second person: 1 face "
                    r"in view at request \d+'s end, 1 face in view at request \d+'s, no other voice heard and no two faces "
                    r"seen speaking in the conversation, but not both in a quiet room; it is judged as its own"
                    r"|one face in view at each, not both in a quiet room) \((?:PAI|LAMP)_SECOND_NAME_CARRIES\)"),
         lambda m: (f"lamp-voice second: request {int(m[1])} is not said by the name of request {int(m[2])}: one face in "
                    f"view at each, not both in a quiet room (LAMP_SECOND_NAME_CARRIES)")),
        (re.compile(VOICE + r"request \d+ is not said by the name of request \d+: " + _NOT +
                    r"; it is judged as its own \((?:PAI|LAMP)_SECOND_NAME_CARRIES\)"), verbatim),
        # A carried line let out over the one rule's hold (second_provider.rs, after heed: `heeded = None`): the voice
        # writes no "its answer is played" or "held back" line for it, so this fixed line is its only verdict.
        (re.compile(VOICE + r"request \d+: (?:said by a called name held with the look|after a called name held with the "
                    r"look, within the call's carry): the call's line, let out \((?:PAI|LAMP)_NAME_ALONE_LOOKS\)"), verbatim),
    ],
    'lamp-name': [
        (re.compile(r'lamp-name: passed over a hearing that began while the lamp spoke(?:: score=\d+\.\d{3} '
                    r'began_ms_ago=\d+(?: after_speech_ms=\d+)?)?'),
         lambda m: 'lamp-name: passed over a hearing that began while the lamp spoke'),
    ],
    'lamp-body': [
        (re.compile(r'lamp-body: (?:step \d+ )?gesture called'), lambda m: 'lamp-body: gesture called'),
        (re.compile(r'lamp-body: a name hearing with no line within (\d+) ms: not turned \((?:PAI|LAMP)_BODY_CALL_NEEDS_LINE\)'),
         lambda m: f'lamp-body: a name hearing with no line within {int(m[1])} ms: not turned (LAMP_BODY_CALL_NEEDS_LINE)'),
        (re.compile(r"lamp-body: a name hearing taken as a call (\d+) ms after it, on the voice's line \((?:PAI|LAMP)_BODY_CALL_NEEDS_LINE\)"),
         lambda m: f"lamp-body: a name hearing taken as a call {int(m[1])} ms after it, on the voice's line (LAMP_BODY_CALL_NEEDS_LINE)"),
    ],
    # #9784 (First, #7570 16:49): self-started skill runs held or dropped, per arm. lamp-policy policy.rs:429 (closed
    # words and numbers only, kept as is); lamp-skills main.rs:2785 + :6330 a skill's say outcome, the skill's name and
    # the why dropped.
    'lamp-policy': [
        (re.compile(r'lamp-policy: moment decision ask=\d+ about=\w+ act=(?:news|reminder|unprompted|other) choice=\w+ '
                    r'hold=\w+ by=(?:rule|model) shadow=(?:true|false)(?: after \d+ alike)?'), lambda m: m[0]),
    ],
    'lamp-skills': [
        (re.compile(r"lamp-skills: skill:[\w.-]+: say: (?:([a-z_]+)(?: \(.*\))?|(the voice's say service was not reached).*)"),
         lambda m: f"lamp-skills: skill:-: say: {m[1] or 'not_reached'}"),
    ],
}


def event(unit, message):
    """The count-only form of a barge-in, yield, cut, or body-turn line, or None."""
    for pattern, fixed in EVENTS.get(str(unit), ()):
        match = pattern.fullmatch(message.rstrip('\n'))
        if match:
            return fixed(match)
    return None


def sanitize(raw):
    if raw == INVALID_METADATA:
        return raw
    if raw.lstrip().startswith('{'):
        try:
            item=json.loads(raw)
            service=item.get('_SYSTEMD_UNIT','')
            if service not in {f'{prefix}-{part}.service' for prefix in ('pai','lamp') for part in ('voice','name','policy','actions','controls','schedule','body','skills')}:
                return None
            boot=item.get('_BOOT_ID'); pid=item.get('_PID'); stamp=item.get('__REALTIME_TIMESTAMP')
            if not (isinstance(stamp,str) and re.fullmatch('[0-9]+',stamp) and 10**14 <= int(stamp) < 10**17):
                return INVALID_METADATA
            boot=boot if isinstance(boot,str) and re.fullmatch('[0-9a-f]{32}',boot) else None
            pid=pid if isinstance(pid,str) and re.fullmatch('[1-9][0-9]*',pid) else None
            message=item.get('MESSAGE')
            if not isinstance(message,str):
                return INVALID_METADATA
            parsed=[ev.journal_event(int(stamp)/1_000_000,service[:-8],pid,boot,message)]
        except (ValueError,TypeError,AttributeError,OverflowError):
            return INVALID_METADATA
    else:
        parsed=ev.parse([raw])
        if not parsed and len(raw.splitlines()) > 1:
            parsed=ev.parse([raw.splitlines()[0]])
            if parsed:
                ts,unit,message=parsed[0]
                parsed=[(ts,unit,message+'\n')]
    if not parsed:
        return None
    ts,unit,message=parsed[0]
    host='boot-'+unit.boot if unit.boot is not None else 'lamp'
    timing=turn_clock.canonical(unit,message)
    if timing is not None:
        pid=f'[{unit.pid}]' if unit.pid is not None else ''
        return f'{ts:.6f} {host} {unit}{pid}: {timing}\n'
    diagnostic=diagnostic_events.canonical(unit,message)
    if diagnostic is not None:
        pid=f'[{unit.pid}]' if unit.pid is not None else ''
        return f'{ts:.6f} {host} {unit}{pid}: {diagnostic}\n'
    kept=event(unit,message)
    if kept is not None:
        pid=f'[{unit.pid}]' if unit.pid is not None else ''
        return f'{ts:.6f} {host} {unit}{pid}: {kept}\n'
    if unit!='lamp-voice':
        return None
    fixed=None
    for kind,pattern in ev.GRAMMAR.items():
        match=pattern.fullmatch(message)
        if not match:continue
        q=int(match[1])
        if kind=='heard':
            fixed=f'request {q} heard {int(match[2])} words'
            if match[3] is not None:fixed+=f', the last {int(match[3])} ms after the line ended'
        elif kind=='answered':fixed=f'request {q}: its answer is played: {ev.kind_of(match[2])}'
        # #9941 (LAMP_NAME_ALONE_LOOKS): a bare name held with a look keeps that reason, counted per arm (score.implicit);
        # it stays a GRAMMAR 'held' line, not an EVENTS entry, since event() runs first and would drop the held outcome.
        elif kind=='held':fixed=f'request {q}: its answer is held back: '+('only the lamp\'s name, looked at (LAMP_NAME_ALONE_LOOKS)' if message.rstrip('\n').endswith(NAME_LOOK_ENDINGS) else held_kept(message))
        elif kind=='speaker':fixed=f'request {q} piece {int(match[2])} handed to the speaker: {int(match[3])} ms of audio'
        elif kind=='first_audio':fixed=f'request {q} first answer audio {int(match[2])} ms after the words were heard'
        break
    if fixed is None:
        for pattern in ev.STARTS:
            match=pattern.fullmatch(message)
            if match:
                fixed=f"request {int(match[1])}: memory scope the room's: counts only"
                break
    if fixed is None:
        fixed='continuity observation'
    pid=f'[{unit.pid}]' if unit.pid is not None else ''
    return f'{ts:.6f} {host} lamp-voice{pid}: lamp-voice second: {fixed}\n'
