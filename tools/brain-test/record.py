"""Records the panel page (Mirror + wiring) to an mp4: own headless Chrome, screenshots over CDP, ffmpeg.
Usage: record.py <panel-url> <seconds> <out.mp4>"""
import base64, json, os, shutil, subprocess, sys, tempfile, time, urllib.request
from websockets.sync.client import connect

url, secs, out = sys.argv[1], float(sys.argv[2]), sys.argv[3]
prof, frames = tempfile.mkdtemp(prefix="rec-prof-"), tempfile.mkdtemp(prefix="rec-frames-")
port = 9333
ch = subprocess.Popen(["google-chrome", "--headless=new", "--no-sandbox", f"--remote-debugging-port={port}", f"--user-data-dir={prof}",
                       "--window-size=1600,900", "--mute-audio", "--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream", "about:blank"],
                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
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
    cmd("Emulation.setDeviceMetricsOverride", width=1600, height=900, deviceScaleFactor=1, mobile=False)
    cmd("Page.navigate", url=url)
    t0, i, fps = time.time(), 0, 4
    while time.time() - t0 < secs:
        t = time.time()
        shot = cmd("Page.captureScreenshot", format="jpeg", quality=70)
        if "data" not in shot:
            time.sleep(0.3)
            continue
        open(f"{frames}/f{i:05d}.jpg", "wb").write(base64.b64decode(shot["data"]))
        i += 1
        time.sleep(max(0, 1 / fps - (time.time() - t)))
    real = i / (time.time() - t0)
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-framerate", f"{real:.2f}", "-i", f"{frames}/f%05d.jpg", "-pix_fmt", "yuv420p", out], check=True)
    print("frames", i, "fps", round(real, 2), "->", out)
finally:
    ch.terminate()
    shutil.rmtree(prof, ignore_errors=True)
    shutil.rmtree(frames, ignore_errors=True)
