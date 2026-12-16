# Private helper services

These are additional entry points for a virtual lamp. No installed unit or
caller changes. Run each server alongside the existing socket handler, with
the same account, state directories, settings and restrictions. The server
needs write access to the bus root (`PAI_BUS_ROOT`, default
`/run/pai-bus`). Setup also accepts `--bus-root`.

| Service | Type stem | Command | Allowed callers |
| --- | --- | --- | --- |
| `setup/change` | `pai_msgs/SetupChange` | `pai-setup change-service --config FILE` | pai-cloud, pai-skills for shutdown only, pai-voice for language or voice only |
| `skills/manage` | `pai_msgs/SkillsManage` | `pai-skills manage-service` | pai-cloud, pai-voice, pai-control, pai-bridge with the kit on |
| `apps/manage` | `pai_msgs/AppsManage` | `pai-apps-manage service` | pai-cloud, pai-voice, pai-control for pushed apps only |

Use a private client. Send the same JSON object as the socket line, up to
4,096 bytes. Keep the same call ID on retries. A helper refusal remains a
JSON answer. A bus error means no helper answer was received. The bus checks
the system unit and user of the sender (root for pai-voice, pai for the
others). A caller cannot select its role in the message.

Setup changes require `--enable`. The response precedes deferred restart
work, which may continue after the caller has its answer. The server bounds
concurrent work at four jobs. Keys and Wi-Fi credentials stay on separate
sockets. Skills accepts the folder and key options of `asked` and checks the
kit setting for each call. Apps retains the sweep lock and Store switch.

When pai-control serves its admin socket with a bus, it also offers
`control/admin` (`pai_msgs/ControlAdmin`) privately to pai-cloud running
as pai. Each request contains one of `features`, `clients`, `set_grants`,
`revoke`, `cancel_code` or `take_back`. Only `take_back` may also specify a
`client`. Pairing codes, run credentials and SDK sessions stay on their
existing connections.

## Phonon speech

On a virtual lamp with a voice selected, add `--bus-root DIR` to
`pai-phonon serve` to run the private `phonon/speak` action
(`pai_msgs/PhononSpeak`). Only pai-voice running as root can submit a
goal. Send the socket's `say` and `voice` object. Both paths share the
speaker. A busy socket turn causes a refusal. Cancellation stops synthesis
at a frame boundary and is acknowledged after synthesis returns.

Subscribe before sending a goal. The bus under `audio-bus` inside the
Phonon socket's private directory carries `phonon/audio` events
(`pai_msgs/PhononAudio`, mono signed 16-bit little-endian PCM at 24 kHz).
Match the topic, publisher boot ID and sequence in feedback. Missing or
dropped audio fails the goal. The shared bus receives no audio or sentence
in feedback, status or results. The parent directory must exclude group
and other access. Processes with Phonon's own user ID can access that
directory just as they can access its socket.
