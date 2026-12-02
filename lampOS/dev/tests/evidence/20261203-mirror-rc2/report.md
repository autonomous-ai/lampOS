# RC2 Mirror in headless Chromium, 3 December 2026

Tests opened the real lamp's served Mirror through the holder's local tunnel,
read-only, **04:54:13.296–04:55:32.458 GMT+7**. The browser/context were closed
at the end, before the05:20 deadline. No lamp lock was needed or taken for this
read-only check. No Call/Publish/Sound Listen operation, motion, speech, injection,
product setting, SSH or deployment. The probe permits only WebSocket subscribe
and unsubscribe and only HTTP GET; observed unsafe/denied outgoing frames both0.
No screenshots, HAR, tracing, video, camera frames, audio or caption transcripts
were saved. Camera/speech payloads were counted without decoding in Node; the
page rendered its camera normally. Caption matching, had an event arrived,
would compare text in browser memory and return counts only.

## Identity and load

Before/after version agrees on bridge984ca4e500, lampos-kit0.1.32. Chrome's
Chromium158.0.8127.107 ran headless with Playwright1.65.1, one fresh context/tab,
1280×900 viewport. The page loads/connects and the model initializes in606ms;
canvas705×538,145 topics/20 services. All six panels exist; Sound Listen stays
off. No page/console errors were recorded.

The served index.html, assets/mirror.js, assets/mirror.css and lamp.glb all
return200 and byte-match their committed RC2 dist blobs. Hashes and sizes are
in receipt.json; no asset binary is committed here. This pins the served Mirror
assets, not the installed bridge binary or product build.

## Model and ring

-813 incoming joint messages map to exactly the same five target angles as
  Mirror's `said()` hook: maximum conversion error0degrees. The independent
  probe applies the documented count/radian/sign conversion and the received
  shoulder/elbow stand offsets; other reference offsets follow RC2 source.
-650 samples of the stage's `drawn()` pose follow the natural joint changes.
  Target and drawn spans match: pitch19.335938°,roll0°,yaw0.263672°,
  shoulder50.712891°,elbow44.121094°. Maximum instantaneous drawn-to-target
  difference2.141529° reflects the observed smoothing lag; no latency threshold
  or independent physical-motion claim. This is programmatic model/stage-state
  evidence, not a saved-pixel or human visual comparison. No motion was requested
  by this probe; the natural posture changes are not attributed to it.
-63 light/drawn messages match the fresh light-chip source/on/colour and all63
  match the stage ring RGB within1e-5 using the source's tint/brightness/gamma
  conversion. No light-change command or colour-transition test was performed.

## Subscriptions and bandwidth

The initial live subscription set is exactly body/joint_states,body/limits,
light/state,light/drawn,voice/heard,voice/said,voice/state,camera/jpeg.
Unopened topics are advertised but not subscribed. No audio or voice/privacy
subscription occurs. Opening the ears/level row adds its subscription and live
JSON at9.7Hz; closing removes it and restores open to read. Opening/closing the
body/joint_states row keeps the subscription needed by the3D lamp. Its row
shows12Hz and name/position/velocity/effort/commanded keys.

| One-tab steady window | Received WebSocket bytes | Duration | Rate |
|---|---:|---:|---:|
| Camera open |465877|30.004986s|15.162747 KiB/s|
| Camera closed |152455|30.004693s|4.961952 KiB/s|

Boundary: incoming WebSocket payload bytes (JSON controls plus binary messages,
including their13-byte protocol header), excluding HTTP asset loading,
WebSocket/TCP/IP/TLS/SSH framing, outgoing traffic and other tabs. One sample per
state, after3s initial settling and2s camera-close settling. This uses the same
payload-count boundary as #9490, whose14.9/4.0 estimates used a fake at lamp rates;
it is not a controlled before/after old-version benchmark.

Camera-open has50 JPEG messages/317818bytes (10.343919KiB/s), and its data-frames
counter advances6→56. This is the received-message counter copied on image
load, not evidence of50 separately decoded images. Closed has0 JPEG messages/0bytes and counter56→56;
the camera frame element is hidden and the subscription absent. Total traffic
falls67.275%. Closed joint traffic alone is4.791601KiB/s; the observed4.96 total
is above the approximate4.0 estimate, while open15.16 is near15. No venue-wide
capacity or worst-case ceiling is inferred from these two30s samples.

## Captions and remaining limits

Voice heard/said subscriptions are active, but **zero heard/said events arrive**
and the caption DOM stays empty. Actual caption rendering is NOT OBSERVED, not
PASS and not a reproduced failure. The65 voice/state events all match the visible
state indicator. No words were induced to close this gap.

No hand tilt, physical appearance/sign, acoustic result, current Call/Publish,
mic playback, direct-hostname CLI, clean-machine or multi-tab test is claimed.
Earlier read-only browser-tool availability failures are historical; this later
explicitly requested Playwright run uses a different access mechanism. Source
census stays frozen; new observations only qualify the mapped real-lamp cells.

Command from the coverage worktree: `node probe.mjs` with its documented local
Playwright import path. The hard deadline and3-minute browser lifetime are in
probe.mjs; finally closes the context/browser. receipt.json retains metadata
only; manifest.json hashes the probe, receipt and this report.
