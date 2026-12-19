# Camera and inference services

The eyes' who socket is gone: its callers ask `eyes/who` and `eyes/known` (#10152).
Each row gives the service, the type stem under `pai_msgs/`, the kernel
unit and user allowed to call, and the JSON body inside a service request.

| Service | Stem | Caller | Body |
|---|---|---|---|
| eyes/who | EyesWho | pai-voice.service as root; pai-cloud, pai-skills and pai-bridge as pai; root by hand | any ask that was a who socket line, each from the parts that ask it |
| eyes/known | EyesKnown | pai-voice.service as root; pai-skills as pai; root by hand | `{"known_wait":REV}` alone |
| eyes/photo | EyesPhoto | pai-cloud.service as pai | `{"part":{"at":N,"of":TOTAL,"data":BASE64}}`, `{"remember":NAME}` or `{"cancel":true}` (eyes.md, "A face from a photo") |
| eyes/permit | EyesPermit | pai-voice.service as root | `{"camera":true}`, `{"camera":false}` or `{"allowed":false,"close_receipt":7}` |
| npu/app | NpuApp | pai-control.service as pai | `{"op":"status"}`, `{"op":"pose","client":"app"}` with the JPEG attached, or `{"op":"pose","client":"app","image":REF}` |
| npu/faces | NpuFaces | pai-eyes.service as pai | `{"op":"faces","image":REF}` |

With the eyes bus enabled, the private who service runs when the identity
socket does, and answers every ask the socket does, each taken only from
the parts that ask it (eyes.md, "Who is asked on the bus"); the waits for
who is known have their own service, eyes/known, so a part's asks never
queue behind its wait, and a reader learns the eyes stopped only at a
wait's 1.5 second bound. A directed reply
to `{"who":true}` gives who and likeness for a match under three seconds old
while permitted, otherwise `{"who":null}`. The public receipt carries no
identity.
A permit renews the same 1.5 second hold as `voice/camera_permit`. Give each renewal a
fresh call_id and reuse it only for a retry. A delayed grant cannot reopen
a newer close. Acceptance only queues a close receipt. Wait for the existing
camera closed notification to confirm shutdown.

`npu/app` is a private call (bus.md, "Private calls"): its request
reaches only pai-npu and its reply only the caller, which takes it only
from `pai-npu.service` as `pai`. pai-control's `pose` attaches the
app's JPEG (bus.md, "Attachments"); pai-npu has no socket for it
(#10152). It has a name of its own: released builds serve `npu/infer`
public (#10823), and the bus refuses a public server on a call made
private, so a private `npu/infer` would keep a released lamp-npu from
starting after a rollback. This build does not serve `npu/infer`; its
by-reference `pose` is on `npu/app`.

When the NPU serves, REF is, for example,
`{"topic":"camera/image","boot":"0123456789abcdef","seq":42}`. Copy all
three fields from one live header. The eyes add a lowercase sha256 hex
digest of the JPEG to ImageRef. The NPU has read-only access to the whole
camera folder and reads only the fixed camera.jpg. A missing digest, replaced
file, stale sequence or closed camera requires a fresh reference. A request
that references a frame cannot also supply a file path, bytes or a crop. Privacy and thermal limits still
apply. Pose answers as `npu.md` says, `ok` true or false with its code. Faces runs only with the detector
socket and returns score and x, y, width, height per box on the 320 by 256
detector canvas. Raw tensors, mesh, prints and audio stay on the socket.
