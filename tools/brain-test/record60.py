"""Records the panel page at the display's rate and the speech the PAGE plays, for muxing elsewhere (ffmpeg is not needed here).
Usage: record60.py <panel-url> <seconds> <outdir>
Frames: Page.startScreencast (jpeg, as the compositor produces them, up to 60 a second), each stamped with its arrival time.
Speech: Mirror gets each line's sound from the sim/speech service as base64 PCM over its socket; the same bytes are read from that
socket with CDP (Network.webSocketFrameReceived), stamped on arrival. The page's own output is muted, so nothing is played here.
Writes <outdir>/frames/*.jpg, frames.json [[t, file]], speech.json [{"t", "rate", "pcm"}]. mux60.py makes the mp4."""
import base64, json, os, shutil, subprocess, sys, tempfile, threading, time, urllib.request
from websockets.sync.client import connect

url, secs, out = sys.argv[1], float(sys.argv[2]), sys.argv[3]
os.makedirs(out + "/frames", exist_ok=True)
CHROME = os.environ.get("CHROME", "google-chrome")
port = int(os.environ.get("CDP_PORT", "9334"))
prof = tempfile.mkdtemp(prefix="rec60-prof-")
flags = ["--headless=new", f"--remote-debugging-port={port}", f"--user-data-dir={prof}", f"--window-size=1280,{os.environ.get('WINDOW_H', '720')}", "--mute-audio",
         "--autoplay-policy=no-user-gesture-required", "--disable-renderer-accessibility", "--use-fake-device-for-media-stream",
         "--use-fake-ui-for-media-stream", "--no-first-run", "--disable-frame-rate-limit", "--disable-gpu-vsync"]
if os.environ.get("RECORD_GL") == "1":
    flags += ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"]
if os.environ.get("NO_SANDBOX") == "1":
    flags.append("--no-sandbox")
audio_ch = None
if os.environ.get("AUDIO_URL"):
    # Mirror holds the speaker only as a top-level page (main.ts: window.top === window), never inside the panel's iframe: a second
    # headless Chrome, unseen, holds Mirror itself (AUDIO_URL); only its socket is read, for the speech bytes. Started FIRST: on a Mac
    # the later window is the one that is visible, and a hidden page gets no screencast frames.
    prof2 = tempfile.mkdtemp(prefix="rec60-audio-")
    audio_ch = subprocess.Popen([CHROME, *[f.replace(f"--remote-debugging-port={port}", f"--remote-debugging-port={port + 1}").replace(prof, prof2) for f in flags], "about:blank"],
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={**os.environ, "NO_AT_BRIDGE": "1"})
    time.sleep(3)
ch = subprocess.Popen([CHROME, *flags, "about:blank"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                      env={**os.environ, "NO_AT_BRIDGE": "1", "GTK_A11Y": "none"})
frames, speech, seq = [], [], 0
try:
    for _ in range(100):
        try:
            tabs = json.load(urllib.request.urlopen(f"http://127.0.0.1:{port}/json"))
            break
        except OSError:
            time.sleep(0.2)
    ws = connect([t for t in tabs if t["type"] == "page"][0]["webSocketDebuggerUrl"], max_size=None)
    n = 0

    def send(method, _session=None, **params):
        global n
        n += 1
        ws.send(json.dumps({"id": n, "method": method, "params": params, **({"sessionId": _session} if _session else {})}))
        return n

    def handle(m):
        global seq
        ev = m.get("method")
        if ev == "Target.attachedToTarget":  # an iframe in its own process (the panel holds Mirror in one): its socket too
            send("Network.enable", _session=m["params"]["sessionId"])
            send("Runtime.runIfWaitingForDebugger", _session=m["params"]["sessionId"])
        if "result" in m and "result" in m["result"] and isinstance(m["result"]["result"].get("value"), str):
            print("speaker button before the click:", m["result"]["result"]["value"], flush=True)
        if ev == "Page.screencastFrame":
            p = m["params"]
            now = time.time()
            name = f"f{seq:06d}.jpg"
            open(f"{out}/frames/{name}", "wb").write(base64.b64decode(p["data"]))
            frames.append([now, name])
            seq += 1
            send("Page.screencastFrameAck", sessionId=p["sessionId"])
        elif ev == "Network.webSocketFrameReceived":
            data = m["params"]["response"].get("payloadData", "")
            if os.environ.get("DEBUG_WS") and ("speech" in data or "speaker" in data or len(data) > 20000):
                print("ws frame", m["params"]["response"].get("opcode"), len(data), data[:160].replace("\n", " "), flush=True)
            if m["params"]["response"].get("opcode") == 2 and len(data) > 1000:
                # a Foxglove service-call response: op 3, service id, call id, encoding length + encoding, then the JSON body
                try:
                    raw = base64.b64decode(data)
                    if raw[0] != 3:
                        return
                    k = int.from_bytes(raw[9:13], "little")
                    j = json.loads(raw[13 + k:])
                except (ValueError, IndexError):
                    return
                if isinstance(j, dict) and "pcm" in j:
                    speech.append({"t": time.time(), "rate": j.get("rate"), "pcm": j["pcm"], "line": j.get("line")})

    send("Network.enable")
    send("Target.setAutoAttach", autoAttach=True, waitForDebuggerOnStart=False, flatten=True)
    send("Emulation.setDeviceMetricsOverride", width=1280, height=720, deviceScaleFactor=1, mobile=False)
    send("Page.navigate", url=url)
    send("Page.startScreencast", format="jpeg", quality=int(os.environ.get("JPEG_Q", "50")), everyNthFrame=1)
    # Mirror's speaker is OFF by default (the sim then plays on the host): turn it ON, so the page holds the speaker and takes the PCM.
    # Mirror holds the speaker only as a top-level page (main.ts: window.top === window), never inside the panel's iframe: a
    # second headless Chrome, unseen, holds Mirror itself (AUDIO_URL); only its socket is read, for the speech bytes.
    if audio_ch:
        for _ in range(100):
            try:
                tabs2 = json.load(urllib.request.urlopen(f"http://127.0.0.1:{port + 1}/json"))
                break
            except OSError:
                time.sleep(0.2)
        ws2 = connect([t for t in tabs2 if t["type"] == "page"][0]["webSocketDebuggerUrl"], max_size=None)
        ws2.send(json.dumps({"id": 1, "method": "Network.enable"}))
        ws2.send(json.dumps({"id": 2, "method": "Page.navigate", "params": {"url": os.environ["AUDIO_URL"]}}))

        def listen2():
            while True:
                try:
                    handle(json.loads(ws2.recv(timeout=1.0)))
                except TimeoutError:
                    continue
                except Exception:
                    return
        threading.Thread(target=listen2, daemon=True).start()
    t_click = time.time() + 6
    clicked = False
    t0 = time.time()
    while time.time() - t0 < secs:
        if not clicked and time.time() > t_click:
            clicked = True
            send("Runtime.evaluate", expression="(()=>{const b=document.querySelector('[data-device=speaker]');"
                 "if(!b)return 'no speaker button';const before=b.outerHTML.slice(0,160);return before})()", returnByValue=True)
        try:
            handle(json.loads(ws.recv(timeout=1.0)))
        except TimeoutError:
            pass
    send("Page.stopScreencast")
    json.dump({"t0": t0, "end": time.time(), "frames": frames}, open(out + "/frames.json", "w"))
    json.dump(speech, open(out + "/speech.json", "w"))
    print(f"frames {len(frames)} ({len(frames) / secs:.1f}/s), speech lines {len(speech)}", flush=True)
finally:
    if os.environ.get('AUDIO_URL') and 'audio_ch' in globals() and audio_ch:
        audio_ch.terminate()
    ch.terminate()
    shutil.rmtree(prof, ignore_errors=True)
