# Handoff: the eyes publish `camera/image` (#9416)

> **11 Dec: the switch is gone.** The owner: "Why is there an option for it
> on and off? It should always be on." `LAMP_EYES_CAMERA_IMAGE` was removed;
> the eyes publish `camera/image` whenever the bus is on (every product
> lamp). What follows is the history of the switch as it was handed off.

For the builder who owns the pull request and its upkeep from here. Branch
`first/kit-camera`, cut from `lamp-voice` at `6ec9b1353`; pull request #9426.
Its two HOLDs at `621c91233` (Reviewer-three, the Reviewer) are answered at
`9c28367f6`, and the Reviewer's HOLD at `9c28367f6` in the commit after it:
"The HOLDs on #9426" below.

## What is done

- `LAMP_EYES_CAMERA_IMAGE`, `on` exactly, off unless set, and set in no unit
  under `deploy/`. It also needs `LAMP_BUS=on` (every eyes unit sets it);
  without the bus the journal says so once and nothing is written.
- `src/camera_image.rs` (new): while the camera is open, the camera's own
  newest frame (MJPEG as the camera made it, never decoded or encoded for
  this) replaces `/run/lampos-eyes/camera.jpg` (since 12 Dec `/run/lampos-eyes-image/camera.jpg`) at most every 250 ms, written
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
  with `fchmod` after the open; the sight file and the still stay 0600 with
  no extra call. Since the HOLDs, for every kept file: a frame not written
  whole or not put in place is removed from beside the file at once,
  `forget()` removes what is beside the file as well as what is in place,
  a removal that fails is tried again at the next `forget()` (`pending()`
  says whether one is owed), and `keep_while(frame, still)` asks `still()`
  before the write and before the rename.
- `src/main.rs` (Linux `run` only): the stream is made after `bus_out`; each
  frame read carries the permission's hold from its dequeue
  (`frame_dequeue_hold`, the same on both sides, as the required-face trial
  does), and the newest is offered with that
  hold and `permit.held()` to ask; `closed()` sits beside each of the four
  sight file's forgets (not permitted, failed, full-size retry, fast
  reader's reopen; `kept::forget_all` until the still went, #10152); `alive(permit.held())` beside `bus.tick`. Usage text
  updated.
- Docs: `docs/switches.md` (a row in "The other parts", counted `off`),
  `docs/msgs.md` (the `ImageRef` row and the "nothing publishes" line),
  `docs/eyes.md` ("The camera stream: `camera/image`" under "On the bus", and
  the "no frame is written" line), `docs/skills.md` (one stale line).

## The HOLDs on #9426, and what answers them

- **P1, a frame left beside the file** (Reviewer-three's probe, and the
  Reviewer's test through `CameraImage::closed`): a failed write or rename
  left `camera.jpg.new` (0640) after the close. Now it is removed at once on
  every error, `closed()` removes it too, and a failed removal is tried again
  at every turn (`alive`). Tests: `camera_image::tests::closed_removes_a_frame_left_after_failed_rename`
  (the Reviewer's case, no frame said before, with the stronger check that
  nothing is beside the file even before the close),
  `a_removal_that_fails_at_the_close_is_tried_again_each_turn`, and
  `kept::tests::a_failed_rename_leaves_nothing_beside_the_file`,
  `a_removal_that_fails_is_tried_again_at_the_next_forget`. The folder is
  made unwritable for a while to fail a removal; as root that part is
  skipped, since root removes it anyway.
- **P2, the grant race** (Reviewer-three): `permit.holds()` once before the
  write let a frame of an ended or changed hold be put in place or said. Now
  `frame_at` asks the hold before the write, before the rename and before
  the message; at any no it removes that frame and the one before it and
  says nothing, and `alive` removes a frame kept under a hold that has since
  ended or changed. Tests: `a_frame_goes_only_while_the_hold_it_was_read_under_stands`
  (ended or given again as another, at each of the three asks) and
  `a_turn_takes_away_a_frame_kept_under_a_hold_that_ended`. What can't be
  undone, said in eyes.md: a reader that opened the file before keeps what it
  read, and a hold that ends between the last ask and the message lets that
  one message out, naming a file the next turn removes.
- **P2 again, at `9c28367f6`: a failed first write's debt** (the Reviewer,
  with a real permission socket): the stream's first write whose rename and
  removal both fail left the whole frame beside the file with no hold and no
  close recorded, so a turn after the permission was taken back and given
  again as another hold forgot it. Now the hold is recorded before the
  write, so whatever is on the disk is that hold's, said or not, and goes at
  the first turn under another hold or none; and every turn under the same
  hold tries again to remove a leftover beside the file, leaving the frame
  in place. Test: `a_failed_first_writes_frame_goes_at_the_next_turn_once_the_hold_changes`
  (their sequence with `permit::Permit` on a socket pair, then the same-hold
  leftover beside a frame in place, then a revoke; skipped as root).
- Each of these was checked to fail with its fix taken out: no cleanup on an
  error, no cleanup of what is beside the file at a forget, no retry of a
  failed removal, and no hold check each made the named tests fail; with
  `9c28367f6`'s logic put back, the debt test fails at "the failed first
  write's frame stayed beside the file".

## Where `sight.jpg` came from, and why the stream has its own file

> **15 Dec: the sight file is gone (#10152).** Every reader takes
> `camera/image` now, and the eyes write no `sight.jpg`: `--sight-file` and
> `--sight-from-look` are taken once and ignored, and no unit in
> `deploy/product` or `deploy/units` passes them (docs/eyes.md, "What the
> model sees"). What follows is how it was at the handoff.

`--sight-file /run/lampos-eyes/sight.jpg` (product unit) was written by the
look (`main.rs`, the `kept.keep` calls in the look), mode 0600, at most
64 KiB: every 250 ms with a face in view, 600 ms with nobody there. In the product it was a
320-across JPEG encoded from the look's own picture (`--sight-from-look on`
with `--full-look 1280x960`); without a full look it was the camera's own
320 by 240 frame; with a full look and without that flag, `full_look::working`
decoded, shrank and encoded again. It was removed when the camera closed.
600 ms misses the topic's 500 ms, and it was the voice's private file, so the
stream writes the camera's raw frame to a file of its own instead: no encode
at all, so nothing is encoded twice.

## What builds and passes (Mac, x86_64, `CARGO_TARGET_DIR=$HOME/lamp-tools/targets/kit-camera`)

- `cargo fmt -p lamp-eyes -- --check`, `cargo build -p lamp-eyes`,
  `cargo clippy -p lamp-eyes --all-targets -- -D warnings`: pass.
- `cargo test -p lamp-eyes`: the new tests pass (`camera_image::tests`, 9: a
  frame said on a temporary bus root with its file renamed into place at
  0640 and decodable, the next held 250 ms, a cut frame not said, the file
  gone at a close and at drop; switch off, `ON`, `1`, bus off: nothing
  declared, written or said; the SOF size read; the stamp; and the five for
  the HOLDs above; `kept::tests`, 3 more for them). Failures on this Mac
  that are not from this change: `tests::app_forget_trial_socket_regression`
  binds a socket under macOS's long `TMPDIR` ("path must be shorter than
  SUN_LEN"; passes with `TMPDIR=/tmp`), and two `required_face::runtime`
  tests (`app_forget_socket_first_repeated_and_delayed_storage`,
  `app_forget_socket_storage_error_is_not_missing_or_success`) miss their
  1 s bound under the full parallel run at load averages of 15 to 30; the
  whole suite passes with `--test-threads=1`.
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
2. The reads on #9426. It is a privacy change (camera frames readable by
   the `lampos` group when on), so AGENTS.md asks for TWO READS; both
   readers' HOLDs are answered above, and the default is off.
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
   `sight.jpg`: done with #10152, which retired the sight file (lamp-bridge's
   `camera/jpeg` sends `camera/image`'s frame as the camera made it).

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
- **What a removal can't undo:** a reader that opened the file before a
  close or a revoked hold keeps what it read; and one message can still go
  out when a hold ends between the last ask and the message itself.
- **Huffman tables at 1280 by 960** are not verified (item 4 above): if
  missing, nothing is published, and the journal says why once.
