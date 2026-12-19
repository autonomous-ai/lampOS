# Camera and inference services

Each row gives the service, the type stem under `pai_msgs/`, the kernel
unit and user allowed to call, and the JSON body inside a service request.

| Service | Stem | Caller | Body |
|---|---|---|---|
| eyes/who | EyesWho | pai-voice.service as root | `{"who":true}` |
| eyes/permit | EyesPermit | pai-voice.service as root | `{"camera":true}`, `{"camera":false}` or `{"allowed":false,"close_receipt":7}` |
| npu/app | NpuApp | pai-control.service as pai | `{"op":"status"}`, `{"op":"pose","client":"app"}` with the JPEG attached, or `{"op":"pose","client":"app","image":REF}` |
| npu/look | NpuLook | pai-eyes.service as pai | a look's `faces`, `mesh` or `print` line, the gaze's `gaze` or `gaze_mesh` line, or the hands' `palm` or `hand` line, with its bytes attached, or `{"op":"faces","image":REF}` |
| npu/asd | NpuAsd | pai-eyes.service as pai | Light-ASD's `asd_visual` or `asd_audio` line with its bytes attached |
| npu/body | NpuBody | pai-eyes.service as pai | `pose`, the 192×192 picture attached |

With the eyes bus enabled, the private who service runs when the identity
socket does. A directed reply gives who and likeness for a match under
three seconds old while permitted, otherwise `{"who":null}`. The public
receipt carries no identity. Enrollment, lists and deletion use the socket.
A permit renews the same 1.5 second hold as `voice/camera_permit`. Give each renewal a
fresh call_id and reuse it only for a retry. A delayed grant cannot reopen
a newer close. Acceptance only queues a close receipt. Wait for the existing
camera closed notification to confirm shutdown.

`npu/app`, `npu/look`, `npu/asd` and `npu/body` are private calls (bus.md, "Private
calls"): a request reaches only pai-npu and its reply only the caller,
which takes it only from `pai-npu.service` as `pai`. pai-control's
`pose` attaches the app's JPEG, and the eyes' asks attach their picture,
crop, aligned face, second of crops or MFCCs, or body input, the tensors
coming back attached (bus.md, "Attachments"). pai-npu has no socket of its own
(#10152). Each reply's body is the line pai-npu's sockets answered: `ok`
true, or false with its `code`. The calls have names of their own:
released builds serve `npu/infer` and `npu/faces` public (#10823), and
the bus refuses a public server on a call made private, so a private
`npu/infer` or `npu/faces` would keep a released lamp-npu from starting
after a rollback (lamp-9e5f, 17 Dec). This build serves neither; their
by-reference asks are on `npu/app` and `npu/look`. pai-npu declares each
call on its own: one the bus refuses is said, tried again every 10 s,
and the others serve meanwhile.

When the NPU serves, REF is, for example,
`{"topic":"camera/image","boot":"0123456789abcdef","seq":42}`. Copy all
three fields from one live header. The eyes add a lowercase sha256 hex
digest of the JPEG to ImageRef. The NPU has read-only access to the whole
camera folder and reads only the fixed camera.jpg. A missing digest, replaced
file, stale sequence or closed camera requires a fresh reference. A request
that references a frame cannot also supply a file path, bytes or a crop. Privacy and thermal limits still
apply. Pose answers as `npu.md` says, `ok` true or false with its code. A
referenced `faces` runs only with the detector served and returns `ok`
true with score and x, y, width, height per box on the 320 by 256 detector
canvas.
