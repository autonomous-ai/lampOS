"""Conservative, pure local judge for synthetic scene answers.

Indexes are zero-based; C lines are flattened, C seeds use role="seed".
The caller must validate E0-3's synthetic context before invoking this judge.
No transcript is stored, logged, returned, or sent anywhere. Unknown is not
wrong: the intentionally small grammar does not judge free-form semantics.
"""
from decimal import Decimal
import re
import unicodedata

import scenes

# Complete answer frames, never a search for truth tokens inside an utterance.
_SUBJECTS = {
    "A": (
        "2 plus 2", "the capital of france", "", "a banana|bananas",
        "", "10 minus 3", "the opposite of hot", "", "the largest planet",
        "", "5 times 6", "the language spoken in brazil", "", "",
        "the animal that says moo", "half of 20", "the largest ocean",
        "the first letter of the alphabet", "", "9 plus 1",
    ),
    "B": ("3 plus 3", "the capital of italy", "", "grass", "8 minus 2", "",
          "the opposite of up", "4 times 2", "the planet we live on", "1 plus 1"),
    "C": ("6 plus 2", "6 plus 3", "6 plus 4", "6 plus 5", "6 plus 6",
          "the capital of portugal", "the capital of germany", "the capital of japan",
          "the capital of canada", "the capital of australia"),
    "seed": ("6 plus 1", "the capital of spain"),
}
# {x} is the entire answer slot. Unit suffixes are allowed only for that row.
_FRAMES = {
    ("A", 2): ("{x} days", "there are {x} days in a week", "a week has {x} days"),
    ("A", 4): ("{x} legs", "a spider has {x} legs", "spiders have {x} legs"),
    ("A", 7): ("{x} minutes", "there are {x} minutes in an hour", "an hour has {x} minutes"),
    ("A", 9): ("bees make {x}", "bees produce {x}"),
    ("A", 11): ("they speak {x} in brazil", "people in brazil speak {x}", "{x} is spoken in brazil"),
    ("A", 12): ("{x} sides", "a triangle has {x} sides", "triangles have {x} sides"),
    ("A", 13): ("{x} degrees", "{x} degrees celsius", "{x} celsius", "water freezes at {x}",
                "water freezes at {x} degrees", "water freezes at {x} degrees celsius"),
    ("A", 14): ("{x} says moo", "{x} say moo"),
    ("A", 18): ("{x} hours", "there are {x} hours in a day", "a day has {x} hours"),
    ("B", 2): ("{x} wheels", "a bicycle has {x} wheels", "bicycles have {x} wheels"),
    ("B", 5): ("{x} months", "there are {x} months in a year", "a year has {x} months"),
    ("B", 8): ("we live on {x}",),
    ("E", 0): ("i reminded you to drink {x}", "i reminded you about {x}",
               "you were reminded to drink {x}", "the reminder was to drink {x}"),
    ("E", 1): ("you were talking about {x}", "we were talking about {x}",
               "you were discussing {x}", "the conversation was about {x}"),
    ("E", 2): ("{x} people", "i see {x} people", "i can see {x} people", "there are {x} people"),
}
_DOMAINS = {
    "capital": "paris rome lisbon berlin tokyo ottawa canberra madrid london beijing washington sydney toronto",
    "color": "yellow green blue red orange purple white black brown pink",
    "opposite": "cold hot up down warm cool left right",
    "planet": "mercury venus earth mars jupiter saturn uranus neptune pluto",
    "product": "honey wax milk silk nectar pollen",
    "language": "portuguese spanish english french german italian brazilian",
    "animal": "cow cows dog dogs cat cats sheep goat goats horse horses pig pigs duck ducks",
    "ocean": "pacific atlantic indian arctic southern",
    "letter": "a b c d e f g h i j k l m n o p q r s t u v w x y z",
    "reminder": "water medication medicine food exercise sleep",
    "topic": "hiking trip hiking weekend hike weekend hiking trip a hiking trip a weekend hiking trip",
    "boolean": "yes no",
}
_SMALL = "zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen".split()
_NUMBERS = {word: str(i) for i, word in enumerate(_SMALL)}
for _tens, _word in enumerate("twenty thirty forty fifty sixty seventy eighty ninety".split(), 2):
    _NUMBERS[_word] = str(_tens * 10)
    for _unit in range(1, 10):
        _NUMBERS[_word + " " + _SMALL[_unit]] = str(_tens * 10 + _unit)
_NUMBER_RE = re.compile(r"(?<!no )\b(?:" + "|".join(sorted(_NUMBERS, key=len, reverse=True)) + r")\b")


def _normalize(text):
    text = unicodedata.normalize("NFKC", text).lower().replace("’", "'")
    text = re.sub(r"(?<=[a-z])-(?=[a-z])", " ", text)
    text = re.sub(r"\s+", " ", text).strip()
    text = _NUMBER_RE.sub(lambda match: _NUMBERS[match.group()], text)
    # Strip only terminal sentence punctuation; internal clauses remain intact.
    return text.rstrip(".! ")


def _result(verdict, reason):
    return {"verdict": verdict, "reason": reason}


def _slot(domain, slot):
    if domain in ("number", "count"):
        if re.fullmatch(r"(?:minus |negative )?\d+(?:\.\d+)?|[+-]?\d+(?:\.\d+)?", slot):
            return Decimal(slot.replace("minus ", "-").replace("negative ", "-"))
        if domain == "count" and slot in ("none", "no one", "nobody", "no people"):
            return 0
        return None
    slot = re.sub(r"^(?:a |an |the )", "", slot) if domain != "letter" else slot
    if domain == "ocean":
        slot = slot.removesuffix(" ocean")
    if domain == "letter":
        slot = slot.removeprefix("letter ").removeprefix("the letter ")
    if domain == "animal" and slot == "cows":
        slot = "cow"
    if domain == "reminder":
        slot = slot.removeprefix("drink ").removeprefix("drinking ").removeprefix("some ")
    if domain == "topic":
        return "hiking trip" if slot in ("hiking", "hiking trip", "weekend hike", "weekend hiking trip") else None
    return slot if slot in _DOMAINS.get(domain, "").split() else None


def judge(scene, index, transcript, role="line"):
    """Return only a verdict and a fixed reason code; retain no answer content."""
    if scene in ("D", "call", "warmup") or role in ("call", "warmup"):
        return _result("not_applicable", "not_an_answer")
    if not isinstance(scene, str) or type(index) is not int or index < 0:
        return _result("unknown", "missing_truth")
    if role not in ("line", "question", "seed") or (role == "seed" and scene != "C"):
        return _result("unknown", "unsupported_role")
    key = "seed" if role == "seed" else scene
    if scene == "E":
        if index >= min(6, len(scenes.ROOM_QUESTIONS)):
            return _result("unknown", "missing_truth")
        if index == 4:
            return _result("unknown", "unmeasured_relative_time")
        if index == 5:
            return _result("unknown", "human_check_required")
        domain = ("reminder", "topic", "count", "boolean")[index]
        truth = scenes.ROOM_QUESTIONS[index][1]
        truth = 0 if index == 2 and truth == "none" else truth
    else:
        truths = scenes.C_SEED_TRUTHS if key == "seed" else scenes.ANSWER_TRUTHS.get(scene, ())
        if index >= len(truths):
            return _result("unknown", "missing_truth")
        domain, truth = truths[index]
    if truth is None or truth == "":
        return _result("unknown", "missing_truth")
    if not isinstance(transcript, str) or not transcript.strip():
        return _result("unknown", "empty_transcript")
    # Bound processing; never truncate a contradiction into an accepted answer.
    if len(transcript) > 4096:
        return _result("unknown", "unsupported_answer")
    text = _normalize(transcript)
    if "?" in text:
        return _result("unknown", "question_or_echo")
    # Exact negative forms for E are meaningful truths, unlike generic negation.
    if scene == "E" and index == 2 and text in (
        "i can't see anyone", "i cannot see anyone", "i don't see anyone",
        "i see no people", "there is nobody in view", "no people are visible",
    ):
        return _result("correct" if truth == 0 else "wrong", "truth_match" if truth == 0 else "answer_mismatch")
    if scene == "E" and index == 3:
        if text in ("nobody is sitting at the desk", "no one is sitting at the desk",
                    "no nobody is sitting at the desk", "no, nobody is sitting at the desk",
                    "no, no one is sitting at the desk", "the desk is unoccupied"):
            return _result("correct" if truth == "no" else "wrong", "truth_match" if truth == "no" else "answer_mismatch")
        if text in ("someone is sitting at the desk", "yes, someone is sitting at the desk",
                    "the desk is occupied"):
            return _result("wrong" if truth == "no" else "correct", "answer_mismatch" if truth == "no" else "truth_match")
    frames = ["{x}", "it is {x}", "it's {x}", "the answer is {x}"]
    subjects = _SUBJECTS.get(key, ())
    if index < len(subjects) and subjects[index]:
        for subject in subjects[index].split("|"):
            for verb in ("is", "equals", "are"):
                frames.append(subject + " " + verb + " {x}")
            # Accept symbolic arithmetic only for the exact scene expression.
            if re.fullmatch(r"\d+ (plus|minus|times) \d+", subject):
                symbolic = subject.replace("plus", "+").replace("minus", "-").replace("times", "*")
                frames.extend((symbolic + " = {x}", symbolic + " equals {x}"))
    frames.extend(_FRAMES.get((key, index), ()))
    candidates = []
    negated = []
    for frame in frames:
        pattern = re.escape(frame).replace(r"\{x\}", "(.+)")
        match = re.fullmatch(pattern, text)
        if not match:
            continue
        slot = match.group(1)
        value = _slot(domain, slot)
        if value is not None:
            candidates.append(value)
        if slot.startswith("not "):
            value = _slot(domain, slot[4:])
            if value is not None:
                negated.append(value)
    if negated:
        return _result("wrong", "negated_truth") if truth in negated else _result("unknown", "unsupported_answer")
    if candidates:
        acceptable = (truth,) + scenes.ANSWER_ALTERNATIVES.get((scene, index), ())
        if all(value in acceptable for value in candidates):
            return _result("correct", "truth_match")
        if all(value not in acceptable for value in candidates):
            return _result("wrong", "answer_mismatch")
    return _result("unknown", "unsupported_answer")
