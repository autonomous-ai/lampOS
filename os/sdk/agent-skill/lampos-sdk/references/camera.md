# The camera

The camera comes through lamp-control with the `camera` grant. On a lamp
without it, the calls are refused, or the `camera` grant can't be given.

- **A picture:** Python `await lamp.camera_snapshot()` returns the JPEG
  bytes of the camera's newest frame, as the camera made it (1280x960 on
  the product; about 320 across from the eyes' sight file before #10152). JS
  `await lamp.cameraSnapshot()` returns a Buffer.
- **From lamp-mcp:** `lamp_camera_snapshot()` returns the picture as an
  image. The stream has no tool: its frames are for a program, not an
  agent's turn.
- **A stream:** Python `await lamp.camera_stream(True, fps=2)`, or with a
  size `camera_stream(True, 24, "640x480")`; JS takes them in order,
  `lamp.cameraStream(true, 2)` or `lamp.cameraStream(true, 24, '640x480')`
  (positional, not an options object). It sends `camera.frame` events, `fps`
  1 to 30 a second at most, each new frame once as it comes, until
  `camera_stream(False)` / `cameraStream(false)`, `stop`, or a
  `camera.ended` event (with its `why`). You don't subscribe to these: they
  come with the stream you asked for. Listen with
  `lamp.on("camera.frame", handler)`.
- **Two paths, and the lamp picks:** the answer says which.
  - **`fast: true`** (every frame the camera makes, from the lamp's
    `camera/image`, where lamp-control can see the eyes' folder for its
    file; #10152): either `size`, `640x480` (the default when you give
    none) or `1280x720`, gets the camera's own frame as it made it
    (1280x960 on the product). The JPEG comes as bytes in `data`; read
    the frame's size from its own `width` and `height`, and `age_ms`, the
    time from its capture to its sending.
  - **Otherwise:** each new `camera/image` frame as the camera made it
    (#10152), the JPEG as base64 `jpeg`. On older stables this was the
    eyes' sight file, about 1 to 2 new frames a second, and on 11450 and
    before it is the only path.

  The answer and each frame carry `fps_now`, the rate new frames come at.
  Measured on lamp-75c9 before #10152, when the fast path was the eyes'
  frames socket: asked 24 fps at 640×480, the lamp said `fps_now` 24–25,
  and a laptop on Wi-Fi received 14.4 fps at about 730 KB/s. The
  `camera/image` path is not yet measured on a lamp. Pick the size and
  rate for what your program does with the picture, not the largest.
- **Never while private:** a stream ends (`camera.ended`, "the lamp is
  private") and a snapshot is refused `private` while the person has set the
  lamp private.
- **Only on the lamp's own network:** its physical LAN (Ethernet or Wi-Fi,
  one hop) or link-local. A VPN (WireGuard, a tailnet, ZeroTier) is not, and
  neither is a private address by itself. A computer admitted from beyond it
  (the lamp's remote opt-in) never gets the camera. An ssh tunnel is local to
  the lamp and carries it: that is the owner's choice when they give ssh,
  never a way around it.
- **Only while the ring shows its mark:** if the ring can't draw the red dot,
  a stream ends with `camera.ended` ("the ring is not showing the camera's
  mark") and a snapshot is refused the same way. Handle it; don't retry in a
  loop.
- **A pose (in development: unit tests only, not yet on a lamp, last
  verified 2026-11-19):** Python `await lamp.pose(jpeg)`, JS
  `await lamp.pose(jpeg)` (a Buffer), sends a JPEG of your own (a frame you
  have, at most 150 KiB: a 640x480 frame at high quality fits) to the
  lamp's NPU and returns `pose` (`score` and the 17 COCO `keypoints`, each
  `x`, `y` in your picture's pixels and `score`; null with no person),
  `width`, `height`, `model` and `ms`. The same `camera` grant, the same
  local-only and private rules. Off unless the lamp's `LAMP_NPU` switch is
  on (`off`); `preparing` with `retry_ms` while the lamp fetches its model on
  first use; `unavailable` with no model or no NPU; `rate` (15 a second, 5
  warm, 1 hot) and `busy`, each with `retry_ms`. lamp-mcp has no pose tool.
- **The microphone** comes the same way, with its own grant:
  [api.md](api.md#the-microphone).
