"""Records the panel page (Mirror + wiring) to an mp4: own headless Chrome, screenshots over CDP, ffmpeg.
Usage: record.py <panel-url> <seconds> <out.mp4>"""
import base64, json, os, threading, shutil, subprocess, sys, tempfile, time, urllib.request
from websockets.sync.client import connect

url, secs, out = sys.argv[1], float(sys.argv[2]), sys.argv[3]
prof, frames = tempfile.mkdtemp(prefix="rec-prof-"), tempfile.mkdtemp(prefix="rec-frames-")
port = 9333
AUDIO = os.environ.get("RECORD_AUDIO_SINK")  # a pipewire null sink the page plays into (not the room speakers)
GL = os.environ.get("RECORD_GL") == "1"  # software WebGL (slow, but Mirror's 3D lamp shows and moves)
W, H = (1280, 720) if GL else (1600, 900)
GLFLAGS = ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] if GL else []
ch = subprocess.Popen(["google-chrome", "--headless=new", "--no-sandbox", f"--remote-debugging-port={port}", f"--user-data-dir={prof}",
                       f"--window-size={W},{H}", *(["--autoplay-policy=no-user-gesture-required"] if AUDIO else ["--mute-audio"]), *GLFLAGS, "--disable-renderer-accessibility", "--disable-speech-api", "--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream", "about:blank"],
                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                      env={**os.environ, "NO_AT_BRIDGE": "1", "GTK_A11Y": "none", **({"PULSE_SINK": AUDIO} if AUDIO else {})})  # no a11y bridge: a screen reader on this desktop must not announce the page
rec = None
wav = os.path.join(frames, "audio.wav")
if AUDIO:
    rec = subprocess.Popen(["pw-record", "--target", AUDIO, "-P", "stream.capture.sink=true", wav], stderr=subprocess.DEVNULL)
    t_audio = time.time()

    def only_chrome():
        """The sink takes ONLY Chrome's stream: the desktop's own audio (a screen reader, notifications, the person's media)
        may get routed to a new sink as well, so any other link into it is removed, again and again."""
        while not stop_guard.is_set():
            cur = None
            for line in subprocess.run(["pw-link", "-l"], capture_output=True, text=True).stdout.splitlines():
                if not line.startswith((" ", "\t")):
                    cur = line.strip()
                elif "|->" in line and AUDIO + ":playback" in line and cur and not any(k in cur.lower() for k in ("chrom", "paplay", "aplay", "ffplay")):
                    subprocess.run(["pw-link", "-d", cur, line.split("|->")[1].strip()], capture_output=True)
            stop_guard.wait(0.3)
    stop_guard = threading.Event()
    threading.Thread(target=only_chrome, daemon=True).start()
try:
    for _ in range(50):
        try:
            tabs = json.load(urllib.request.urlopen(f"http://127.0.0.1:{port}/json"))
            break
        except OSError:
            time.sleep(0.2)
    ws = connect([t for t in tabs if t["type"] == "page"][0]["webSocketDebuggerUrl"], max_size=None)
    n = 0

    def cmd(method, **params):
        global n
        n += 1
        ws.send(json.dumps({"id": n, "method": method, "params": params}))
        while True:
            m = json.loads(ws.recv())
            if m.get("id") == n:
                return m.get("result", {})
    cmd("Emulation.setDeviceMetricsOverride", width=W, height=H, deviceScaleFactor=1, mobile=False)
    cmd("Page.navigate", url=url)
    t0, i, stamps = time.time(), 0, []
    while time.time() - t0 < secs:
        shot = cmd("Page.captureScreenshot", format="jpeg", quality=60, optimizeForSpeed=True)
        if "data" not in shot:
            time.sleep(0.3)
            continue
        open(f"{frames}/f{i:05d}.jpg", "wb").write(base64.b64decode(shot["data"]))
        stamps.append(time.time() - t0)
        i += 1
        if not GL:
            time.sleep(0.15)
    print("captured", i, flush=True)
    # what the panel showed, as text, to check no secret is on screen
    dom = cmd("Runtime.evaluate", expression="document.getElementById('side').innerText", returnByValue=True)
    open(out + ".panel.txt", "w").write(dom.get("result", {}).get("value", ""))
    # real-time playback whatever the capture rate: each frame lasts until the next one was taken
    with open(f"{frames}/list.txt", "w") as f:
        for k in range(i):
            f.write(f"file 'f{k:05d}.jpg'\nduration {(stamps[k + 1] if k + 1 < i else secs) - stamps[k]:.3f}\n")
        f.write(f"file 'f{i - 1:05d}.jpg'\n")
    if rec:
        rec.send_signal(2)
        rec.wait(10)
    audio = ["-ss", f"{t0 - t_audio:.2f}", "-i", wav, "-t", f"{secs:.2f}", "-c:a", "aac", "-shortest"] if rec else []
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", f"{frames}/list.txt", *audio,
                    "-vf", "fps=10,format=yuv420p", out], check=True)
    print("frames", i, "avg fps", round(i / secs, 2), "->", out)
finally:
    if AUDIO:
        stop_guard.set()
    ch.terminate()
    shutil.rmtree(prof, ignore_errors=True)
    shutil.rmtree(frames, ignore_errors=True)
