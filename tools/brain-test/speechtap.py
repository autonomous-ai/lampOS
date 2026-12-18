"""A page's job for the sound, done from a bus client: it holds the speaker (sim/speaker {on}), asks the sim for each line's PCM
(sim/speech) as Mirror's page does, and keeps the bytes with their arrival time, so that nothing plays on the machine the sim runs on.
This is the speech path Mirror takes when it is the top-level page (it is not, inside the panel's iframe). speech.json: [{"t", "rate", "pcm", "line", "text"}].
t is the laptop's clock when the line's sound was taken (the moment a page would start playing it)."""
import json, threading, time
import pai


class SpeechTap:
    def __init__(self, port, log=None, path="speech.json"):
        self.lamp, self.log, self.path, self.lines, self.stop = pai.connect("127.0.0.1", port, timeout=5), log, path, [], False
        self.lamp.call("sim/speaker", {"on": True})
        threading.Thread(target=self.hold, daemon=True).start()
        self.lamp.subscribe("voice/said", self.on_said)

    def hold(self):
        while not self.stop:
            try:
                self.lamp.call("sim/speaker", {"on": True})
            except Exception:
                pass
            time.sleep(2)

    def on_said(self, msg):
        text = msg.get("text") if isinstance(msg, dict) else None
        if isinstance(text, str) and text.strip() and msg.get("finished") is not False:
            threading.Thread(target=self.take, args=(text,), daemon=True).start()

    def take(self, text):
        asked = time.time()
        try:
            r = self.lamp.call("sim/speech", {"text": text}, timeout=90)
            if r.get("line") is None or not self.lamp.call("sim/speaker", {"play": r["line"]}).get("play"):
                return
        except Exception:
            return
        got = time.time()
        self.lines.append({"t": got, "rate": r["rate"], "pcm": r["pcm"], "line": r["line"], "text": text})
        if self.log:
            self.log("speech", text=text[:60], asked=round(asked, 2), got=round(got, 2), seconds=round(len(r["pcm"]) * 3 / 4 / 2 / r["rate"], 1))
        self.save()

    def save(self):
        json.dump(self.lines, open(self.path, "w"))

    def close(self):
        self.stop = True
        try:
            self.lamp.call("sim/speaker", {"on": False})
        except Exception:
            pass
        self.save()
