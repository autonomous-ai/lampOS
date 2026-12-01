"""Independent file-only ordinary lamp replies for the playback-bar holdout."""

import argparse
import json
from pathlib import Path

import numpy as np
from generate import RATE, put, rms, voice_cache
from scipy import signal

TEMPLATES = [
    "There are {} minutes left on the timer. I'll let you know when it is time to check the oven.",
    "The forecast is {} degrees tomorrow morning. Bring a jacket if you go out before breakfast.",
    "Your next meeting is in {} minutes. You have enough time to finish your notes before it starts.",
    "I turned the desk light down to {} percent. The other light will stay at its current brightness.",
    "The volume is now {} percent. I can read that last sentence again if you like.",
    "Here is the first entry on your list. Pick up {} notebooks and bring the receipt back to the office.",
    "I have a reminder for you in {} minutes. It says to take the keys and close the windows before you leave.",
    "The message from Liam says the train is delayed by {} minutes. He will call again when he arrives.",
    "I counted {} pages in that chapter. Shall I read the title and the first paragraph aloud?",
    "It is {} minutes past the hour. The library will still be open when you get there.",
    "The plant by the lamp needs water in {} days. I've added that to the list for next week.",
    "The walking route takes {} minutes. Turn left by the old market, then keep going until the bridge.",
    "The note for Helen says to pack {} folders for the afternoon session. The blue ones are on the shelf.",
    "I found {} photos from the trip. The first one shows the street beside the hotel.",
    "The next bus leaves in {} minutes. You can catch it from the stop across the street.",
    "The recipe calls for {} grams of butter. Mix it with the flour before adding the milk.",
]
REPLICATION_TEXTS = [
    "I set the alarm for {} minutes from now. The chime will play once, and you can ask me for more time.",
    "Your shopping list has {} items left. The first things to pick up are apples, rice, and tea.",
    "The brown box weighs {} kilograms. Put it on the lower shelf and leave the aisle clear.",
    "I saved the bookmark at page {}. You can start reading from that paragraph after dinner.",
    "The hallway light will switch off in {} minutes. The light by the armchair will stay on.",
    "The speaker is set to {} percent. That should be easier to hear from the other side of the room.",
    "Your first appointment moved by {} minutes. The afternoon is free until the next call.",
    "The morning train stops at platform {}. Keep your ticket handy until you reach the exit.",
    "The instructions say to heat the pan for {} seconds, then add the oil and stir slowly.",
    "There are {} messages in the folder. Maya sent the newest one just before lunch.",
    "I added a break of {} minutes to your schedule. Stand up and stretch before starting the next chapter.",
    "The garage door has been closed for {} minutes. The desk lamp is still on upstairs.",
    "I found the recording at track {}. Its title is Early Light, and the introduction is instrumental.",
    "Your target is {} more steps. A short walk around the garden will get you close.",
    "The delivery is about {} minutes away. Leave a clear space on the table by the front door.",
    "I wrote down {} as the room number. Take the lift to the floor above reception.",
]
CONFIRMATION_TEXTS = [
    "I put a marker on slide {}. It shows the diagram you were looking for during the presentation.",
    "Your headphones have {} percent charge left. The case is on the shelf beside the door.",
    "It will take {} minutes to reach the station. The earlier train is still running on schedule.",
    "The bread should cool for {} minutes. Leave it on the rack before you cut the first slice.",
    "There are {} guests on the list so far. Two more invitations are waiting for a reply.",
    "I will lower the kitchen lights in {} seconds. The reading light beside the desk will stay on.",
    "The parcel will arrive between noon and {} minutes past the hour. There is no signature required.",
    "I set aside {} minutes for practice. Start with the slow passage and then play the piece again.",
    "The meeting starts in room {}. I found the address and added it to your calendar entry.",
    "The last note says to collect {} envelopes from reception. The stamps are already on the counter.",
    "We reached chapter {} last night. The next section opens with a description of the old house.",
    "I moved the alarm by {} minutes. Your regular weekday alarm is still set for the usual time.",
    "The reading is {} degrees at the window. It may feel warmer once the sun reaches the room.",
    "Your saved route includes {} turns. Follow the river path and take the stairs up to the street.",
    "I have {} songs in the queue. The next one is an instrumental recording from the concert.",
    "The printer has {} sheets remaining. You can finish the draft before adding more paper.",
]
VOICES = ["Samantha", "Karen", "Daniel", "Moira", "Tessa", "Fred"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    cohort = parser.add_mutually_exclusive_group()
    cohort.add_argument("--replication", action="store_true")
    cohort.add_argument("--confirmation", action="store_true")
    args = parser.parse_args()
    root = args.out
    root.mkdir(parents=True, exist_ok=True)
    cache = root / "voices"
    cache.mkdir(exist_ok=True)
    say = voice_cache(cache)
    rng = np.random.default_rng(
        89072008 if args.confirmation else 89072007 if args.replication else 89072006
    )
    # Each voice gets different number substitutions. Sources and scenes repeat
    # in different combinations; none of these texts occurred on the frozen bench.
    templates = (
        CONFIRMATION_TEXTS
        if args.confirmation
        else REPLICATION_TEXTS
        if args.replication
        else TEMPLATES
    )
    prefix = (
        "confirmation"
        if args.confirmation
        else "replication"
        if args.replication
        else "playback"
    )
    sentences = [
        (text.format(3 + ((i * 7 + v * 11) % 56)), voice)
        for v, voice in enumerate(VOICES)
        for i, text in enumerate(templates)
    ]
    utterances = [say(text, voice) for text, voice in sentences]
    manifest = []
    for i in range(48):
        n = 150 * RATE
        render = np.zeros(n)
        spans = []
        pos = RATE // 4
        while pos < n - 2 * RATE:
            j = int(rng.integers(len(sentences)))
            text, voice = sentences[j]
            x = utterances[j]
            gain = 10 ** (rng.uniform(-37, -21) / 20)
            put(render, x * gain, pos)
            spans.append(
                {
                    "start": pos,
                    "end": min(n, pos + len(x)),
                    "text": text,
                    "voice": voice,
                }
            )
            pos += len(x) + int(RATE * rng.uniform(0.2, 1.5))
        direct = int(rng.uniform(0.032, 0.057) * RATE)
        taps = np.zeros(direct + 3000)
        taps[direct] = rng.uniform(0.5, 0.99)
        for lag in (87, 210, 500, 966):
            taps[direct + lag] = rng.uniform(-0.34, 0.38)
        taps[direct + 1 :] += rng.normal(0, 0.009, 2999) * np.exp(
            -np.arange(2999) / rng.uniform(280, 700)
        )
        # Vary speaker response and room gain across independent scenes.
        drive = (1, 2, 3, 4)[i % 4]
        echo = signal.fftconvolve(np.tanh(drive * render) / drive, taps)[:n]
        mic = echo + rng.normal(0, 10 ** (rng.uniform(-74, -58) / 20), n)
        r24 = signal.resample_poly(render, 3, 2)
        scale = min(1, 0.92 / max(np.max(abs(r24)), np.max(abs(mic))))

        def pcm(x, scale=scale):
            return np.rint(x * scale * 32768).astype("<i2")

        key = f"{prefix}-{i:02}"
        folder = root / key
        folder.mkdir(exist_ok=True)
        np.column_stack((pcm(r24).reshape(-1, 240), pcm(mic).reshape(-1, 160))).tofile(
            folder / "mix.pcm"
        )
        (folder / "render-text.json").write_text(json.dumps(spans))
        manifest.append(
            {
                "id": key,
                "seconds": 150,
                "kind": "holdout",
                "onset_ms": None,
                "end_ms": None,
                "reply_seconds": sum(r["end"] - r["start"] for r in spans) / RATE,
                "render_nonzero_seconds": np.count_nonzero(pcm(r24)) / 24000,
                "direct_ms": round(1000 * direct / RATE, 3),
                "rms_dbfs": round(20 * np.log10(rms(mic) * scale), 3),
            }
        )
    (root / "manifest.json").write_text(json.dumps(manifest))
    print(
        len(manifest),
        "scenes",
        sum(r["reply_seconds"] for r in manifest),
        "reply seconds",
    )


if __name__ == "__main__":
    main()
