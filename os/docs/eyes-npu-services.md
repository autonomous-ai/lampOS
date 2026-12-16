# Camera and inference services

The sockets stay available. No client switches transport automatically.
Each row gives the service, the type stem under `lamp_msgs/`, the kernel
unit and user allowed to call, and the JSON body inside a service request.

| Service | Stem | Caller | Body |
|---|---|---|---|
| eyes/who | EyesWho | lamp-voice.service as root | `{"who":true}` |
| eyes/permit | EyesPermit | lamp-voice.service as root | `{"camera":true}`, `{"camera":false}` or `{"allowed":false,"close_receipt":7}` |
| npu/infer | NpuInfer | lamp-control.service as lampos | `{"op":"status"}` or `{"op":"pose","client":"app","image":REF}` |
| npu/faces | NpuFaces | lamp-eyes.service as lampos | `{"op":"faces","image":REF}` |

With the eyes bus enabled, the private who service runs when the identity
socket does. A directed reply gives who and likeness for a match under
three seconds old while permitted, otherwise `{"who":null}`. The public
receipt carries no identity. Enrollment, lists and deletion use the socket.
A permit renews the same 1.5 second hold as `voice/camera_permit`. Give each renewal a
fresh call_id and reuse it only for a retry. A delayed grant cannot reopen
a newer close. Acceptance only queues a close receipt. Wait for the existing
camera closed notification to confirm shutdown.

When the NPU serves, REF is, for example,
`{"topic":"camera/image","boot":"0123456789abcdef","seq":42}`. Copy all
three fields from one live header. The eyes add a lowercase sha256 hex
digest of the JPEG to ImageRef. The NPU has read-only access to the whole
camera folder and reads only the fixed camera.jpg. A missing digest, replaced
file, stale sequence or closed camera requires a fresh reference. A request
cannot supply a file path, bytes or a crop. Privacy and thermal limits still
apply. Pose returns the socket result. Faces runs only with the detector
socket and returns score and x, y, width, height per box on the 320 by 256
detector canvas. Raw tensors, mesh, prints and audio stay on the socket.
