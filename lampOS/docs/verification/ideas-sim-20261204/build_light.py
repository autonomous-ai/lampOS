import json, urllib.request
import lamp
with lamp.connect():
    for state in ("fail", "pass"):
        with urllib.request.urlopen("http://127.0.0.1:57734/" + state, timeout=3) as response:
            passed = json.load(response)["passed"]
        with lamp.light("green" if passed else "red", 3) as glow:
            assert glow.shown is True
            result = lamp.move([[0,0,0,0,0],[3,0,5 if passed else -5,0,0],[0,0,0,0,0]],step_ms=800,name="build-light")
            assert result["state"] == "over"
            print(state, "shown", flush=True)
