"""Play only the bytes sent by this session, while the same kit package is still installed."""

import base64
import json
import re
from collections import OrderedDict

from mcp.server.fastmcp.exceptions import ToolError
from pai import skills

from .gaps import unavailable
from .motion import degrees


class Recordings:
    def __init__(self):
        self.sent = OrderedDict()

    def push(self, lamp, path):
        name, files, _ = skills.skill_files(path)
        answer = lamp.call("skills/push", {"name": name, "files": files}, timeout=60)
        if not answer.get("ok") or not isinstance(answer.get("skill"), dict):
            raise ToolError(answer.get("error", "no skill receipt"))
        skill = answer["skill"]
        self.sent.pop(name, None)
        digest = skill.get("sha256")
        if skill.get("name") == name and isinstance(digest, str) and re.fullmatch("[0-9a-f]{64}", digest):
            moves = {k: v for k, v in files.items() if k.startswith("moves/") and k.endswith(".json")}
            if moves:
                self.sent[name] = (digest, moves)
                if len(self.sent) > 16:
                    self.sent.popitem(last=False)
        return skill

    def play(self, lamp, name, skill):
        if not re.fullmatch("[a-z0-9_-]{1,32}", name):
            raise ToolError("use a recorded move name")
        path = f"moves/{name}.json"
        if not self.sent:
            unavailable("remote move lookup. Push the skill with lamp_skill_push in this session first")
        matches = []
        for row in skills.list_skills(lamp=lamp):
            key = row["name"]
            if skill is not None and key != skill:
                continue
            if key not in self.sent:
                if skill is None:
                    unavailable("remote move lookup. Specify a skill pushed in this session")
                continue
            digest, moves = self.sent[key]
            if digest != row.get("sha256"):
                unavailable("remote move lookup after a package change. Push the skill again")
            if path in moves:
                matches.append(moves[path])
        if not matches:
            unavailable("remote move lookup. No matching move in this session's installed skills")
        if len(matches) > 1:
            raise ToolError("more than one skill has this move. Specify skill")
        move = json.loads(base64.b64decode(matches[0], validate=True))
        if move["name"] != name or any(type(n) is not int for row in move["frames"] for n in row):
            raise ToolError("invalid move name or frame")
        return lamp.move(degrees(move["frames"]), move["step_ms"], name=name)
