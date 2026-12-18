"""Where does a recording's audio have sound? Usage: audio_check.py <video>   (prints the intervals, in seconds)
A recording of the page with nothing spoken must print none: any sound there is not the sim (a screen reader, a notification)."""
import re, subprocess, sys
vid = sys.argv[1]
dur = float(subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", vid], capture_output=True, text=True).stdout)
r = subprocess.run(["ffmpeg", "-i", vid, "-vn", "-af", "silencedetect=noise=-50dB:d=0.3", "-f", "null", "-"], capture_output=True, text=True).stderr
starts = [float(x) for x in re.findall(r"silence_start: (-?[\d.]+)", r)]
ends = [float(x) for x in re.findall(r"silence_end: ([\d.]+)", r)]
sound, prev = [], 0.0
for s, e in zip(starts, ends + [dur]):
    if s - prev > 0.2:
        sound.append((round(prev, 1), round(s, 1)))
    prev = e
if prev < dur - 0.2 and len(ends) == len(starts):
    sound.append((round(prev, 1), round(dur, 1)))
print("sound:", sound or "none")
