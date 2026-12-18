"""On the laptop: <outdir> from record60.py -> mp4 at 60 fps with the page's speech placed at the times it arrived.
Usage: mux60.py <outdir> <out.mp4> [speech.json [offset_s]]
speech.json from the laptop (speechtap.py) uses the laptop clock; offset_s = (recording machine clock) - (laptop clock)."""
import array, base64, json, subprocess, sys, wave
out, mp4 = sys.argv[1], sys.argv[2]
fr = json.load(open(out + "/frames.json"))
speech = json.load(open(sys.argv[3] if len(sys.argv) > 3 else out + "/speech.json"))
offset = float(sys.argv[4]) if len(sys.argv) > 4 else 0.0
for sp in speech:
    sp["t"] += offset
t0, end, frames = fr["t0"], fr["end"], fr["frames"]
with open(out + "/list.txt", "w") as f:
    for i, (t, name) in enumerate(frames):
        nxt = frames[i + 1][0] if i + 1 < len(frames) else end
        f.write(f"file 'frames/{name}'\nduration {max(nxt - t, 0.001):.4f}\n")
    f.write(f"file 'frames/{frames[-1][1]}'\n")
args = []
if speech:
    rate = speech[0]["rate"]
    total = int((end - t0) * rate) + rate
    buf = array.array("h", bytes(2 * total))
    for s in speech:
        assert s["rate"] == rate
        pcm = array.array("h"); pcm.frombytes(base64.b64decode(s["pcm"]))
        at = int((s["t"] - t0) * rate)
        for k, v in enumerate(pcm[: max(0, total - at)]):
            buf[at + k] = max(-32768, min(32767, buf[at + k] + v))
    w = wave.open(out + "/speech.wav", "wb"); w.setnchannels(1); w.setsampwidth(2); w.setframerate(rate); w.writeframes(buf.tobytes()); w.close()
    args = ["-i", out + "/speech.wav", "-c:a", "aac", "-t", f"{end - t0:.2f}"]
    print("speech starts (s):", [round(s["t"] - t0, 1) for s in speech])
subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", out + "/list.txt", *args, "-vf", "fps=60,format=yuv420p", "-r", "60", mp4], check=True)
dur = float(subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", mp4], capture_output=True, text=True).stdout)
print(f"video {dur:.1f} s for {end - t0:.1f} s recorded; {len(frames)} frames, {len(frames) / (end - t0):.1f}/s")
assert abs(dur - (end - t0)) < 1.5, "video timeline differs from the recorded time"
print(mp4)
