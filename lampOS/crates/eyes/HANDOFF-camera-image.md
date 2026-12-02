# Handoff: the eyes publish `camera/image` (#9416)

For the builder who owns the pull request and its upkeep from here. Branch
`first/kit-camera`, cut from `lamp-voice` at `6ec9b1353`. Not pushed, no pull
request yet.

## What is done

- `LAMP_EYES_CAMERA_IMAGE`, `on` exactly, off unless set, and set in no unit
  under `deploy/`. It also needs `LAMP_BUS=on` (every eyes unit sets it);
  without the bus the journal says so once and nothing is written.
- `src/camera_image.rs` (new): while the camera is open, the camera's own
  newest frame (MJPEG as the camera made it, never decoded or encoded for
  this) replaces `/run/lampos-eyes/camera.jpg` at most every 250 ms, written
  to `camera.jpg.new` and renamed over it, mode 0640 set whatever the umask.
  After each new frame, `camera/image` says `lamp_msgs::ImageRef` (path,
  width and height from the frame's own SOF header, `jpeg`, the capture time
  from the driver's monotonic timestamp taken onto the wall clock), declared
  with `ImageRef::declaration()`, source `eyes`, each message good for 2 s.
  Only a whole JPEG with its own Huffman tables (`kept::whole_jpeg`) is kept;
  a refused frame or a failed write is said once in the journal until a
  frame goes again. The first frame after each camera open is journaled with
  its size. The publisher is kept alive while the camera is shut.
- `src/kept.rs`: `Kept::shared()` gives a kept file mode 0640 and sets it
  with `fchmod` after the open. Every existing kept file (sight, still)
  takes exactly the path it took before: 0600, no extra call.
- `src/main.rs` (Linux `run` only): the stream is made after `bus_out`; a
  frame read this turn is offered after the frame link's offer, only while
  `permit.holds()`; `closed()` sits beside each of the four
  `kept::forget_all` calls (not permitted, failed, full-size retry, fast
  reader's reopen); `alive()` beside `bus.tick`. Usage text updated.
- Docs: `docs/switches.md` (a row in "The other parts", counted `off`),
  `docs/msgs.md` (the `ImageRef` row and the "nothing publishes" line),
  `docs/eyes.md` ("The camera stream: `camera/image`" under "On the bus", and
  the "no frame is written" line), `docs/skills.md` (one stale line).

## Where `sight.jpg` comes from, and why the stream has its own file

`--sight-file /run/lampos-eyes/sight.jpg` (product unit) is written by the
look (`main.rs`, the `kept.keep` calls in the look), mode 0600, at most
64 KiB: every 250 ms with a face in view, 500 ms while one sits still
(`--steady-rate on`), 600 ms with nobody there. In the product it is a
320-across JPEG encoded from the look's own picture (`--sight-from-look on`
with `--full-look 1280x960`); without a full look it is the camera's own
320 by 240 frame; with a full look and without that flag, `full_look::working`
decodes, shrinks and encodes again. It is removed when the camera closes.
600 ms misses the topic's 500 ms, and it is the voice's private file, so the
stream writes the camera's raw frame to a file of its own instead: no encode
at all, so nothing is encoded twice.

## What builds and passes (Mac, x86_64, `CARGO_TARGET_DIR=$HOME/lamp-tools/targets/kit-camera`)

- `cargo fmt -p lamp-eyes -- --check`, `cargo build -p lamp-eyes`,
  `cargo clippy -p lamp-eyes --all-targets -- -D warnings`: pass.
- `cargo test -p lamp-eyes`: the 4 new tests pass (`camera_image::tests`: a
  frame said on a temporary bus root with its file renamed into place at
  0640 and decodable, the next held 250 ms, a cut frame not said, the file
  gone at a close and at drop; switch off, `ON`, `1`, bus off: nothing
  declared, written or said; the SOF size read; the stamp). Two failures on
  this Mac are not from this change: `tests::app_forget_trial_socket_regression`
  binds a socket under macOS's long `TMPDIR` ("path must be shorter than
  SUN_LEN"; passes with `TMPDIR=/tmp`), and
  `required_face::runtime::tests::app_forget_socket_first_repeated_and_delayed_storage`
  once missed its 1 s bound under the full parallel run (passes alone, 3 of 3).
- Linux ARM64 type-check: `cargo clippy --target aarch64-unknown-linux-gnu
  -p lamp-eyes --all-targets -- -D warnings` passes on the host with a
  stand-in C compiler and archiver (tract-linalg's kernels are not built) and
  the cross image's `/usr/include` copied out for v4l2r's bindgen. A planted
  type error in the Linux path failed it, so that path is checked. It is a
  type-check, not a build: no aarch64 binary was made (zig and cargo-zigbuild
  are not installed here).

## What is left, in order

1. A real ARM64 build and the workspace gates: the pull request's ARM64 and
   clippy runs (or the podman cross image).
2. The pull request. It is a privacy change (camera frames readable by the
   `lampos` group when on), so AGENTS.md asks for TWO READS; say in its body
   which of the five checks were read, and that the default is off.
3. A lamp check on a builder's own lamp, with a drop-in
   `Environment=LAMP_EYES_CAMERA_IMAGE=on` on `lamp-eyes.service`:
   `lamp-bus tap camera/image` shows a message at least every 500 ms; the file
   at its path decodes as a JPEG of that moment (1280 by 960 in the product);
   `ls -l` shows `-rw-r----- lampos lampos`; a mute removes it at once; the
   eyes' ten-second line shows the same ms a look as without the switch.
4. If the journal says `camera/image: a frame not said: not a whole JPEG`,
   the camera's 1280 by 960 frames carry no Huffman tables (at 320 by 240 they
   do, eyes.md): then insert the standard tables (JPEG Annex K.3) before the
   scan, a byte splice, still no encode.
5. The developer bridge reads the path from `camera/image` instead of
   `sight.jpg`.

## Risks on a real lamp

- **CPU:** not measured. Per frame: a header scan, one write of the frame
  (about 100 to 250 KB at 1280 by 960, a guess) into tmpfs, an `fchmod`, a
  rename and one ~150-byte bus message, at most 4 a second; no decode or
  encode, and the looks are untouched.
- **The camera's owner:** unchanged. The eyes stay its only owner; the
  stream runs only while the voice permits the camera (the microphone may
  listen), so a mute or sleep ends it, and no reader can open the camera.
- **File modes:** 0640 in `/run/lampos-eyes` (0755): readable by the eyes'
  user and group (`lampos:lampos` in the product; `orangepi` on the old
  lamp-4ace and lamp-52e6 units), by nobody else. Any process in that group
  can read every frame while the switch is on.
- **One file, replaced:** a reader that reads it more than 250 ms after its
  message gets a newer frame than the message's stamp says.
- **Huffman tables at 1280 by 960** are not verified (item 4 above): if
  missing, nothing is published, and the journal says why once.
