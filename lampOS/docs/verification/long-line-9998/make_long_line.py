"""#9998 ROW: one held line of about 130 s for lamp-dbda's speech detector.

Three synthetic voices (macOS `say`) read three different passages, offset
by 0.4 s and mixed at -6 dB each, so that while one pauses another speaks:
the check below fails if any 10 ms frame run quieter than -45 dBFS lasts
over 100 ms. Output: long-line-9998.wav, 16 kHz mono 16-bit, 130 s, and its
SHA-256 with the longest quiet run, the clip's own numbers only.
"""
import array, hashlib, math, os, subprocess, sys, tempfile, wave

RATE, SECONDS = 16000, 130
VOICES = ("Samantha", "Daniel", "Karen")
TEXT = (
    "the river runs past the old mill and the farmers bring their grain to the market every morning "
    "while the children walk along the bank counting boats and the baker opens his shop and the bells ring "
)
here = os.path.dirname(os.path.abspath(__file__))

def voice(name, words, tmp):
    aiff = os.path.join(tmp, f"{name}.aiff")
    wav = os.path.join(tmp, f"{name}.wav")
    subprocess.run(["say", "-v", name, "-r", "190", "-o", aiff, words], check=True)
    subprocess.run(["afconvert", "-f", "WAVE", "-d", f"LEI16@{RATE}", "-c", "1", aiff, wav], check=True)
    with wave.open(wav) as w:
        return array.array("h", w.readframes(w.getnframes()))

with tempfile.TemporaryDirectory() as tmp:
    tracks = []
    for i, name in enumerate(VOICES):
        words = (TEXT * 40)[i * 37:]
        samples = voice(name, words, tmp)
        offset = array.array("h", bytes(2 * int(0.4 * i * RATE)))
        tracks.append(offset + samples)
n = RATE * SECONDS
if min(len(t) for t in tracks) < n:
    sys.exit("a voice is shorter than the clip")
mixed = array.array("h", (max(-32768, min(32767, int(sum(t[k] for t in tracks) * 0.5))) for k in range(n)))
frame = RATE // 100
quiet = longest = 0
for f in range(0, n, frame):
    chunk = mixed[f:f + frame]
    rms = math.sqrt(sum(s * s for s in chunk) / len(chunk)) or 1
    if 20 * math.log10(rms / 32768) < -45:
        quiet += 1
        longest = max(longest, quiet)
    else:
        quiet = 0
out = os.path.join(here, "long-line-9998.wav")
with wave.open(out, "wb") as w:
    w.setnchannels(1); w.setsampwidth(2); w.setframerate(RATE); w.writeframes(mixed.tobytes())
print(f"seconds {SECONDS} longest_quiet_ms {longest * 10} sha256 {hashlib.sha256(open(out, 'rb').read()).hexdigest()}")
sys.exit(0 if longest * 10 <= 100 else 1)
