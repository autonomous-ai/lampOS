# No-name room talk • #10792

This runner expects the renamed pai-name, pai-voice and pai-ears services.

Use a booked, isolated lamp with explicit SSH and playback approval. Only one
lamp may be tested in the room. Keep 12:30–13:30 local free. Reserve 48 minutes
plus lock overhead. The first 15 minutes are a continuous empty-view check.
The 30 minutes of playback include no calls. Leave the slide and mute alone.

## Prepare once off the lamp

Use Python 3.12 on macOS. In this directory set `Q=$PWD`, then work outside
the repo in a new private directory. Keep the audio there. Install uv and
FFmpeg (reference encode 9.1) on the Mac beforehand.

```sh
umask 077
base=https://huggingface.co/datasets/edinburghcstr/ami/resolve/main/ihm
curl -fsSL "$base/train-00013-of-00042.parquet" -o p.parquet
curl -fsSL "$base/train-00006-of-00042.parquet" -o d.parquet
uv run --python 3.12 --with numpy --with soundfile --with pyarrow python "$Q/room_mix.py"
id=jsc2024m000139_Crew-9_Crew_News_Conference
url="https://images-assets.nasa.gov/video/$id/$id"
curl -fsSL "$url.srt" -o tv.srt
shasum -a 256 tv.srt
ffmpeg -v error -ss 120 -i "$url~mobile.mp4" -vn -t 600 -ac 1 -ar 16000 tvraw.wav
ffmpeg -v error -i tvraw.wav -af volume=-2.5dB tv.wav
```

Each row lasts 600 seconds. The first and third use the [AMI Meeting Corpus](https://groups.inf.ed.ac.uk/ami/corpus/),
AMI Consortium, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/),
via the [IHM shards](https://huggingface.co/datasets/edinburghcstr/ami).
The mix sums four headset tracks at their annotated offsets and applies
the inventory desk gains. These are new cuts of the inventory meetings.

| Order | Material | Interval (s) | Integrated LUFS |
|---|---|---|---|
| Several voices | ES2010b | 90–690 | −34.1 |
| TV | [NASA Crew-9 crew news conference](https://images.nasa.gov/details/jsc2024m000139_Crew-9_Crew_News_Conference), mono, −2.5 dB | 120–720 | −34.0 |
| Meeting | ES2002b | 260–860 | −35.2 |

The reference passed a case-insensitive whole-word Lamp/Lamps check on
the AMI annotations and NASA captions (SRT SHA-256
`fd59a1f55c3853758d32d91aa127eab6119d1437a0b4a3c18d4bb1194e596f5b`)
and a separate local Whisper large-v3-turbo transcription check. This
screen can miss words. Confirm the inputs before attesting. For other
fixtures review all three 600 s excerpts again, including their levels.
Use mono PCM16 WAV at 16 kHz. The runner takes the first 9,600,000 frames
of each file. It never adjusts gain.

```sh
python3.12 -B "$Q/room_leg.py" prepare plan pmix.wav tv.wav dmix.wav --volume 70 --reviewed-no-name
cmp plan/manifest.json "$Q/room-manifest.json"
```

Stop on mismatch. Keep the same sealed plan and hardware for both runs.
Volume 70 is the Mac 3 test setting. Verify desk calibration and output
route locally. Digital loudness alone cannot establish sound pressure.

## Run once per approved build

Set LAMP to the booked short lamp name and BUILD to its installed sequence.
Run only during the slot. Use the same SSH settings as lamp-lock.sh.
Run the command again only with a separate booking for the installed fix.

```sh
pin=f9bd9403477f61b129489d892eda45a314519ef38295ea20444d6dee9ccd0032
python3.12 -B "$Q/room_leg.py" run plan "$pin" "$LAMP" "$BUILD" --booked
```

The runner takes the renewable lamp lock. The observer runs via read-only
sudo Python over SSH. It checks the host, build, binaries and service
invocations, polls the latest face and privacy messages every 20 ms,
and stops on a face, missed look, stale evidence, mute or closed slide.
Loss of the watch heartbeat for one second during playback also stops
the Mac player. This checks camera coverage only. Stop manually on any
other intrusion. A watch failure voids the run. Never override it.

Before SSH to the observer, the Mac checks the sealed volume and mute with
AppleScript and CoreAudio. During monitoring it reads CoreAudio directly
every two seconds, checking the default route before and after. A sample
ages from the start of the read. At five seconds it is unusable. A missing
main output volume or mute property also stops the run. The observer
requires a positive observation and a lease lasting at most 50 ms from
that observation. Both `privacy-stale` (expired before the read) and
`privacy-expired-during-read` stop immediately without retry.

The observer follows journal cursors every 15 s. Only status and totals
leave the lamp. Count each lamp-name hearing at score ≥0.900 from the
ready signal through confirmation of player exit. The Mac starts afplay on receipt, so the boundary
includes SSH and player startup skew. Hold the lock and watch for the first detector report covering player exit (80 s timeout). Any loss in that report voids the run. Allow 10 s after playback for late
voice delivery. Count distinct played requests including carried lines,
and report first-audio or positive speaker handoffs separately, once per
request. Neither proves physical sound at the desk. Only 0 hearings and
0 answers pass. One hearing is already 2/h. Missing beats, sound loss,
short playback or a changed build invalidate the comparison.

Report only build, manifest hash and the final JSON. Exit 0 means pass,
a completed JSON with passed=false means fail, and missing JSON means
incomplete. Keep lock output, addresses, audio and words private.
