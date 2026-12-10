#!/usr/bin/env python3
"""score.py's judge on made-up lines: python3 test_score.py"""
import score

WATCH = {"words": "Tell me when Bitcoin drops under forty thousand.", "mark": "bitcoin:40000",
         "expect": {"path": "fast", "trig": "clock", "grant": "net", "step": "task", "dir": "under", "beh": "clock1"}}
TOML = """kind = "installable"
grants = ["net"]
[trigger]
topic = "clock/local"
cooldown = "%s"
[[do]]
task = { task = "Tell me when Bitcoin drops under forty thousand", run = "scripts/agent.py", tell = "once_while_holding" }
"""


def line(toml, made_with="deepseek", engine="hermes", tried=True):
    return {"id": "f01", "engine": engine, "made": {"made_with": made_with},
            "files": {"w/skill.toml": toml, "w/scripts/agent.py": "print('x')"},
            "tasks": [{"op": "make_try", "answer": {"passed": True, "said": 0}}] if tried else []}


assert score.judged(line(TOML % "90m"), WATCH)[0] == []
assert any("cooldown" in w for w in score.judged(line(TOML % "30m"), WATCH)[0])
assert any("path" in w for w in score.judged(line(TOML % "90m", "hermes"), WATCH)[0])
assert any("never tried" in w for w in score.judged(line(TOML % "90m", tried=False), WATCH)[0])
assert score.judged({"id": "f01", "engine": "hermes", "made": None, "told": {"error": "no"}}, WATCH)[1] == "none"

PRESENCE = {"words": "When I leave the desk, turn the light off.", "mark": "",
            "expect": {"path": "fast", "trig": "presence", "eq": "false", "step": "light"}}
LEAVE = '[trigger]\ntopic = "room/presence"\nfield = "someone"\nequals = %s\n[[do]]\nlight = { out = true }\n'
assert score.judged(line(LEAVE % "false"), PRESENCE)[0] == []
assert score.judged(line(LEAVE % "true"), PRESENCE)[0] != []
PHRASE = {"words": "When I say party, flash the light in colors.", "mark": "",
          "expect": {"path": "fast", "trig": "asks", "asks1": "party", "step": "light"}}
PARTY = 'asks = [%s]\n[[do]]\nlight = { colour = "red" }\n'


def said(toml, description):
    made = line(toml)
    made["told"] = {"description": description}
    return made


assert score.judged(said(PARTY % '"party time"', "When you say “party time”, it glows red."), PHRASE)[0] == []
assert score.judged(said(PARTY % '"party"', "When you say “party”, it glows red."), PHRASE)[0] != []
assert score.judged(said(PARTY % '"party time"', "It glows red."), PHRASE)[0] != []
assert score.judged(said(PARTY % '"lets have party"', "When you say “lets have party”, it glows red."), PHRASE)[0] != []
WEEKDAYS = {"words": "Every weekday at six pm, turn the light off.", "mark": "",
            "expect": {"path": "fast", "trig": "clock", "days": "weekdays", "step": "light"}}
CLOCK = '[trigger]\ntopic = "clock/local"\ndays = %s\n[[do]]\nlight = { out = true }\n'
for days in ['"weekdays"', '["weekdays"]', '["mon", "tue", "wed", "thu", "fri"]', '["fri", "weekdays"]']:
    assert score.judged(line(CLOCK % days), WEEKDAYS)[0] == [], days
for days in ['["weekend"]', '["mon", "tue"]', '["workdays"]', '[]']:
    assert score.judged(line(CLOCK % days), WEEKDAYS)[0] != [], days
SUNDAY = dict(WEEKDAYS, expect=dict(WEEKDAYS["expect"], days="sun"))
assert score.judged(line(CLOCK % '"sun"'), SUNDAY)[0] == []
assert score.judged(line(CLOCK % '["weekend"]'), SUNDAY)[0] != []
print("ok")
