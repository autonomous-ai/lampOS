# Audio device seam

Scope: `crates/audio/src/{device,alsa_device,testing,capture}.rs` and the
capture loop in `crates/voice/src/audio_workers.rs`. **The capture half is
done. The speaker half is not started.**

## Why

The microphone and speaker boundaries decide whether audio may be read or
written: permission, privacy generations, epochs, sequence numbers, deadlines,
what counts as a discontinuity. Until now they called ALSA directly, so every
one of those decisions could only be exercised on Linux against ALSA's `null`
plugin, which never stalls, never underruns and never disappears. The capture
and speaker loops built on them had no tests at all off the board.

A trait between the boundary and the device changes that. The boundary and
the worker loop are unchanged above it. Below it is ALSA on the board and
anything a test scripts elsewhere.

## Shape

```rust
// crates/audio/src/device.rs, every unix target
pub struct DeviceFault { pub errno: i32, pub call: &'static str }
pub enum DeviceState { Setup, Prepared, Running, XRun, Draining, Suspended, Disconnected, Other }
pub struct CaptureStatus { state, monotonic_us: Option<u64>, available: i64, delayed: i64 }
pub enum ConfigureError { Fault(DeviceFault), Unsupported(CaptureFormat) }

pub trait CaptureDevice: Sized {
    fn open(name: &str) -> Result<Self, DeviceFault>;
    fn configure(&mut self, config: CaptureConfig) -> Result<CaptureFormat, ConfigureError>;
    fn start(&mut self) -> Result<(), DeviceFault>;
    fn read(&mut self, into: &mut [i16]) -> Result<usize, DeviceFault>;   // one nonblocking read
    fn status(&mut self) -> Result<CaptureStatus, DeviceFault>;
    fn discard(&mut self) -> Result<(), DeviceFault>;
}
```

- `MicrophoneOn<D: CaptureDevice>` is the boundary. `Microphone` is still the
  name of the ALSA one (`MicrophoneOn<AlsaCapture>`, Linux only), so no call
  site changed.
- `AlsaCapture` makes exactly the calls the boundary made before, in the same
  order, including the same negotiation and the same acceptance of a format.
  It is the only code that mentions ALSA on the capture side.
- The boundary checks the reported format against its own bounds as well. A
  device cannot talk it into a rate, channel count or buffer it would not
  have accepted from ALSA.
- `CaptureError` carries a `DeviceFault` (call name and `errno`) where it
  carried an `alsa::Error`. The fields are `device_error` and `close_error`.
  Nothing outside the audio crate read the old field.
- `errno` values are named in `device::errno`. Two that the boundary acts on,
  the suspended-stream and bad-state codes, exist only on Linux; elsewhere
  they keep their Linux numbers so a scripted device can still produce them.
- `capture_on::<D>` in `audio_workers.rs` is the capture worker over any
  device. `capture` and `capture_with_noise_suppression` call it with
  `AlsaCapture` and are otherwise as they were.

## The scripted device

`lamp_audio::testing::{CaptureControl, ScriptedCapture}`. A test registers a
name, opens a `MicrophoneOn<ScriptedCapture>` on it through the same `open`
the boundary always uses, and then decides what the device holds and when it
fails: push samples, fail the next call of a given name with a given `errno`,
change the reported stream state, stall the next read, change the format it
configures to. It counts opens, starts, discards and reads.

It has no clock and no rate. A room or a real-time model belongs on top of
it; Agent 2's simulation harness is the intended user. Nothing in it is used
by the runtime.

## Tested

On the macOS host, `crates/audio/src/capture.rs` unit tests, 12 in all. The
last eight are new behavior coverage that did not exist off Linux:

| Test | What it pins |
|---|---|
| `blocks_are_assembled_across_short_reads_in_order_from_sequence_one` | 100 + 60 samples make block 1 exactly; the next 160 make block 2; an empty device is neither an error nor a frame; no status clock is invented |
| `an_xrun_closes_the_device_destroys_the_partial_block_and_restarts_as_a_new_epoch` | The partial block is erased; nothing reopens before `reset`; the restart is epoch 2, sequence 1, and carries nothing the old handle held |
| `a_device_that_vanishes_or_stops_running_is_a_discontinuity_never_silence` | Four stream states and four `errno` values, on read and on status, each mapped to its discontinuity; a whole block read just before is not handed over |
| `a_read_that_blocks_past_its_budget_is_a_discontinuity_not_late_audio` | A read that returns after 15 ms: `ReadBudgetExceeded`, device closed, the late block never delivered |
| `a_block_left_incomplete_for_a_buffer_length_is_dropped_not_finished_late` | Ten samples, then 42 ms: `PartialTimeout` instead of a block assembled across the gap |
| `open_and_configuration_failures_leave_nothing_open` | A missing device; a failing configure, with the opened handle discarded; four out-of-bounds formats refused |
| `privacy_lineage_change_discards_an_incomplete_block` | Denied and allowed again inside one snapshot: closed, 40 samples erased |
| `a_failed_discard_is_reported_and_the_handle_is_still_gone` | The close error is returned and the device is closed regardless |
| `after_a_stall_a_muted_authority_keeps_the_microphone_closed` | After an overrun, a fresh snapshot that mutes the microphone: `prepare` refuses with `NotPermitted` and the device is not opened again |

The existing Linux tests against ALSA's `null` plugin
(`crates/audio/tests/it/capture_linux.rs`) still run through `AlsaCapture`.

Results are in [Agent 1's status](https://github.com/autonomous-ai/physical-ai/blob/8647c45149ddf732292903ab9e720438c9a486c5/lampOS/coordination/agent-1.md).

## After a stall (#784)

A capture worker held up for a few hundred milliseconds (on lamp-4ace, the
kernel re-tuning its SD/MMC hosts) comes back to a lapsed authority or an
overrun buffer: `AuthorityExpired`, `XRun`, `PartialTimeout` or
`ReadBudgetExceeded` closes the device as before. Once the microphone has
started, the worker (`audio_workers.rs`) no longer ends on these: it says
`CaptureGap` with the closed epoch, keeps the microphone closed, and opens it
again only through `reset` and `prepare` under the coordinator's next fresh
snapshot, which checks the privacy switch and the mute before the device is
touched (the test above). It then starts it without waiting for the speaker
clock, which is already running, and reports `CaptureStarted` with the new
epoch. A changed privacy generation in the gap, any other discontinuity, or
no reopen within 1.5 s still ends the worker. The coordinator drops the
closed epoch's frames still in flight, and an utterance the gap cut into is
abandoned as a hand Stop abandons it; what is still said of it after the gap
is dropped until its speaker pauses, so it is not a new question.

**The speaker** (#1178). At midnight on lamp-4ace the voice ended on a bare
"authority snapshot has expired": a worker held up past its lease (a turn's
is 100 ms) while the log sync loaded the eMMC, with nothing fresher in its
queue, found its installed authority lapsed. In the speaker that is the
check of its queued silence (`check_silence` under `maintain`), and minting
or writing the next zeros (`zero_authority`, `try_write_silence`,
`start_clock`, the prime): each returned the lapse as an error, the worker
ended, and the voice with it. Now, as the provider workers skip a lapsed
snapshot, the speaker worker (`audio_workers.rs`, `lapse`) stops the device
once, reports the reset as after any discard (`PlaybackClockReset`), says so
in one journal line ("its authority lapsed while it was held up; silent
until a fresh one"), and writes and primes nothing until a fresh authority
is installed; then it primes and starts its clock again, as after any
reset, and says how long it was silent. A lapse that lasts past the
capture worker's own bound (1.5 s, `REOPEN_US`) still ends the worker: the
voice has ended by then anyway, and a speaker whose coordinator is gone must
not keep the device.

A speaker held up while the coordinator kept renewing its authority finds
those renewals queued when it comes back (#7804: lamp-0c89 in an update's
restart, 18 Nov). Its tick read at most 8 control messages, so the ninth
ended the worker ("speaker control tick bound"), lamp-voice with it, and the
update's watch rolled the update back. A tick held up more than 50 ms,
since the last tick or within itself (an install's look at the device), now
reads up to 256, as a held-up capture worker has since #784
(`control_bound`, `HELD_UP_CONTROL`: a renewal a capture block leaves at
most 150 in 1.5 s), so the newest renewal is the fresh authority and the
speaker goes on (`a_speaker_held_up_past_its_authority_goes_on_with_the_renewals_queued_meanwhile`).
A tick that was not held up keeps the bound of 8.

What the lamp was saying when its speaker lapsed is lost, and that costs
the answer, never the voice (the reviewer on #1214). Queued speech is
dropped by its own ownership check, which names its owner and the lapse
(`PlaybackDiscarded`, `ExpiredState`), and the chunk not yet written in full
is refused as lapsed (`PlaybackRejected`, `lapsed`), so it is never written
under its old permit after the fresh authority. The coordinator took either
as a failed voice ("unexpected playback discard", "current reply rejected
at speaker"); now it cuts that answer, as a reminder's lapsed lease cuts
one, with what the provider had queued for it (`cut_after_speaker_lapse`,
outcome `speaker_lapsed`), and goes on. The capture side's late answer to a
prime the lapse reset is dropped with one journal line, where it ended the
worker (`InvalidStart`; Ten on #1214).

Tests: `tests/speaker_lapse_worker.rs`, the worker's own loop on ALSA's
`null` device (Linux only, so the ARM64 run): its turn's 100 ms lease left
unrenewed for 200 ms and then the capture side ready, so that its next
prime needs the lapsed authority, it stays up and stops cleanly, where the
prime's `zero_authority` ended it before; and after a lapse and a fresh
authority, the late answer to the prime of the reset epoch is dropped.
`coordinator::tests::speaker_lapse`: a lapse discard or a lapsed refusal of
the current answer cuts it and goes on, and any other refusal still fails.
`endpoint_session::a_speaker_lapse_mid_answer_cuts_it_and_the_next_question_is_answered`:
through the coordinator's own loop, the speaker reports a lapse after the
first answer's second chunk; that answer ends `speaker_lapsed`, nothing more
of it is sent, and the next question is answered (with the cut taken out of
the loop the session ends in an error).
`null` plays every frame as it is written, so the clock never starts there
(the prime needs 480 frames queued): the lapse with speech or silence
queued on the device, and the prime again after it, are shown on a lamp
only.

**The speaker underrunning** (#3697). On lamp-52e6 at 09:18:44 on 29
October, 0.39 s into a plain start, as the models loaded, ALSA's
`snd_pcm_avail_delay` failed with "Broken pipe (32)": the speaker worker was
held up past its 40 ms queue. Outside a declared drain every EPIPE was a
fault (`pcm.rs`, `discontinuity`), so the worker exited 1, the voice with it
("verified cleanup failed: speaker worker exited abnormally"), and the
restart guard muted its next start. Now an EPIPE (no retiring tail, no
unreported discard or underrun receipt) is stopped and prepared as by
`stop`, the guard kept, and returned as `pcm::Underrun`. The worker
(`audio_workers.rs`, `underrun`) reports the reset as after any discard and
primes the clock again through the barrier.
- With only zeros queued, nothing said is lost, and the journal says "it
  underran while held up with only zeros queued; priming again".
- With an answer under way (speech in the ledger, its speech begun, or a
  chunk part-written), it is cut as after a lapse (#1178): the speech the
  ledger held is reported dropped (`PlaybackDiscarded`, reason `underran`,
  its oldest owner and frames from `Speaker::take_underran`), and that
  answer's waiting or part-written chunk is refused as lapsed, so nothing is
  written again under its old permit. The coordinator cuts the answer
  (`cut_after_speaker_lapse`), and the voice goes on. Another owner's chunk,
  never begun, waits for the prime. The person hears the answer stop
  mid-word, with no line of its own, as after a lapse. The journal says "it
  underran while held up mid-answer; the answer is cut, priming again", and
  the coordinator "the speaker was held up (its authority lapsed, or it
  underran); its answer is cut, the voice goes on".

Still faults, as before:
- a retiring tail, or an underrun before the last one's receipt is reported;
- `ENODEV`, `EBADFD` and `ESTRPIPE`: a disconnect, a bad state or a
  suspend. The guard stays latched; since #8269 the worker no longer ends
  on it but waits up to 10 s for the device and goes on with a fresh
  speaker (`Speaker::drop_gone`, `Speaker::follow`), as
  [pilot-faults.md](pilot-faults.md) says under "A microphone or speaker
  gone mid-run";
- more than `MAX_UNDERRUNS` (3) within `UNDERRUN_WINDOW_US` (10 s), in
  `crates/audio/src/underrun.rs`: a speaker that keeps underrunning is
  failing, not held up, and the restart guard should see it.

Tests:
- `underrun::tests` (any host): three in the window are recovered and a
  fourth refused, underruns spaced wider than the window are recovered each
  time, and a refused one is not counted.
- `pcm::underrun_tests` (Linux only, so the ARM64 run), with ALSA's errno
  injected on the `null` device:
  - an EPIPE with only zeros queued stops, counts a discard, keeps the guard
    and primes and starts again;
  - the fourth within the window closes the guard;
  - `ENODEV`, `EBADFD` and `ESTRPIPE` close it;
  - with speech queued, `ENODEV` keeps it as the gone receipt, and a fresh
    speaker follows from the next epoch with its own guard and nothing to
    replay (#8269);
  - an EPIPE with speech queued drops it into the underrun receipt, keeps
    the guard, and the clock starts again only once the receipt is taken;
  - an EPIPE before the last receipt is taken closes the guard.
- `queued_ownership.rs` (any host): the speech owner is the oldest queued
  speech's, and a mixed queue is named.
- `coordinator::tests` (any host): an `underran` discard of the current
  answer leaves the voice up, and `cut_after_speaker_lapse` cuts that answer
  and drops what the provider had queued for it.

The worker's own underrun branch has no test: `null` never underruns. A
software queue can now fail a call with an errno a test asks for
(`SoftPcm::faults`, #8269), and the worker loop's test over one
(`tests/speaker_lapse_worker.rs`) covers a device gone mid-run.

**A speaker held up, with recovery off** (#1178, lamp-cb94 at 04:53:53 UTC
on 17 October, 4 h 34 min into Thirteen's soak). The journal had a bare
"Connection refused (os error 111)", then `reference ReferenceLate`, then
the voice's own "Connection refused (os error 111); verified cleanup failed:
capture worker exited abnormally: exit status: 1". Nothing there connects.
Read from the code and the session's own record, the chain was:
1. cb94 ran `--reference-clock capture --reference-recovery off`. With
   those, the capture worker ends on `ReferenceLate` when, at a capture
   block:
   - the speaker's newest reference is more than 40 ms old
     (`MAX_REFERENCE_AGE_US`);
   - or the queue the speaker last reported has run out at the nominal
     rate (`before_capture`, "nominal starvation");
   - or its ring runs dry.

   cb94's fault (Thirteen, from the session's `events-1.jsonl`): the last
   reference was accepted 20.0 ms before it, with 456 frames (19 ms)
   queued, and nothing received since. So it was the queue running out,
   not the 40 ms. The speaker had sent nothing for as long as its queue
   held. In that same second the kernel logged the SD controller retuning
   with "wait dma hold bit clear timeout", and the USB capture's callbacks
   suppressed: the processes held up together for a moment.
2. Its datagram sockets close. On Linux the next send to a closed peer is
   refused. The first bare refusal is most likely the speaker's next
   reference to it: a worker's last line, since each worker prints its
   error and exits 1, and the log relay doesn't keep order across
   processes. The voice's own is the coordinator's next `publish`
   (authority to every worker), which ended it.
3. That refused send also drops what the gone worker had sent and not yet
   been read, its fault among it
   (`transport::tests::a_refused_send_drops_what_the_gone_peer_had_sent`).
   So the voice ends on the refusal and not on the fault.

A refused send now names its socket (`capture.c.p: Connection refused …`,
`ref.d.speaker: …`), as a refused receive does. A full queue is still a
plain `WouldBlock`.

What keeps the voice up is `--reference-recovery bounded`
(`reference/recovery.rs`), which already exists. A speaker held up past its
queue, or a dry ring, makes the reference **untrusted** instead of a fault:
the canceller isn't run and no echo evidence is given, for at most 1 s,
then it reseeds from fresh reference. It allows three reseeds a minute and
warms for 3 s. That costs the canceller for a moment, not the voice. Since 17 October
the product unit has it on too (#1332); lamp-4ace has run it from a
drop-in since the morning of 17 October and hadn't ended on `ReferenceLate`
by 13:21 that day (the first builder on #1178). lamp-cb94 took it at 07:21 UTC,
with Twelve watching an hour of `NRestarts`, the reference statuses, run
ends, mute and the kernel's mmc and usb lines.

Starting a stream is not recovered, with one narrow exception (#7420). On a
loaded lamp the capture worker was held up about 67 ms and took the
speaker's clock-start notice late; its stamps were past the 40 ms
(`MAX_REFERENCE_AGE_US`), the worker ended on `InvalidStart`, and the voice
with it. Capture-clocked, the reference is paired with the capture by count
through the ring the prime filled; the start's stamps feed only the delay
hint. So with `--reference-clock capture --reference-recovery bounded` a
start taken late is used and counted (`late_starts` in the recovery counts,
and one `lamp-voice:` stderr line saying how late), up to the policy's 1 s
untrusted bound. Every other start check stands: wrong or zero epoch, a
second start, a request before the prime, a request after its completion,
and a completion later than the notice was taken. With the fixed margin the
start sets the count's origin, and with recovery off any doubt is a fault:
there it is 40 ms, as before.

Tests: `tests/capture_hold_worker.rs`'s
`a_speaker_held_up_ends_the_capture_worker_unless_recovery_is_bounded`
(Linux only, so the ARM64 run), the worker's own loop and sockets:
- **Off:** after 1 s of stream the speaker accepts nothing while the
  microphone goes on. The worker ends on `ReferenceLate` once the queue its
  packets report (40 ms in this rig) has run out, and the speaker's next
  reference and the controller's next authority are refused, each naming
  its socket.
- **Bounded:** the same 100 ms pause; every block is handed on through it
  and after it, and the worker stops cleanly.

The rig sends the worker nothing after what ends it (`Stop`, or authority
that closes the microphone). Until #1359 it went on renewing authority while
it waited for `CaptureStopped`. When a renewal fell due just after the
worker had gone, it was refused, and on Linux the refusal dropped the
`CaptureStopped` waiting unread
(`transport::tests::a_refused_send_drops_what_the_gone_peer_had_sent`). The
bounded half failed that way about one run in six to ten (Tests, Linux
x86_64 in podman). `a_stop_is_read_though_the_worker_has_gone_when_authority_falls_due`
makes that order certain.

`transport::tests::a_send_to_a_peer_that_has_gone_is_refused_with_the_sockets_name`
checks the name. The hold was most likely the kernel's, from the same
second (cb94 kept no stalls trail): the SD/MMC host's retune, which #784 found holding the voice's processes for about 0.3 s
some eleven times a day on lamp-4ace. On cb94 the ring's slow SPI write
(its third in 4.5 h) came in the same second.

## The speaker half (`bus:speaker1`)

The speaker's privacy guard, ownership ledger, authority and underrun logic
live in `Speaker` (`crates/audio/src/pcm.rs`) and do not know ALSA: it writes
to a `Box<dyn PlaybackPcm>` (`avail_delay`, `start`, `writei`, `drain`,
`prepare`, `state`, `discard`). ALSA's `PCM` implements the trait.
`Speaker::with_pcm(pcm, format, boot, clock_mode)` builds a speaker over any
other implementation and refuses the same formats `open` refuses (rate
24 kHz, period at most 240 frames, buffer at most 960, and at least 480 in
clock mode).

`--speaker-device bus:speaker1` (the only `bus:` name the option takes)
makes the speaker worker play into `SoftPcm` (`crates/audio/src/soft_pcm.rs`)
instead of ALSA:

- `SoftPcm` is a queue of at most 960 frames (40 ms) that drains at the
  rendering rate once started, as a codec would. A write takes what fits and
  the rest is `EAGAIN`, so the speaker's own pacing, underrun and drain code
  runs unchanged. It never reports an xrun. `discard` and `prepare` empty it.
- What a write accepts is handed once to a sink that
  (`crates/voice/src/bus_speaker.rs`) publishes it on `Audio::PLAY_TOPIC`
  (`speaker1/play`) as one `lamp_msgs::Audio` message: 24 kHz mono S16LE,
  up to 10 ms a block (shorter if the queue had room for only part), the
  sequence rising by one a block. It is paced by the voice's clock; the
  subscriber gets no back-pressure.
- A block the bus refuses is counted, its sequence still spent, and logged on
  the first and every hundredth ("lamp-voice speaker: the bus refused a block").
- `LAMP_BUS_ROOT` is passed to the speaker worker as it is to the capture
  worker, as an absolute path only.
- Cutting a say (`discard`) loses at most the 40 ms already published; the
  subscriber's own queue is not told.
- Between answers the speaker's clock writes one zero block every 10 ms tick
  (`audio_workers.rs`), so `speaker1/play` carries silence at the voice's pace
  while nothing is said, not only during speech.
- The device is off unless the flag is given: the lamp's units do not pass it
  and nothing changes on a lamp. `audio_workers` and `bus_speaker` build on
  any unix (macOS included): the ALSA arms (`AlsaCapture`, the speaker's
  `open_alsa_speaker`, the busy-device wait) are Linux only, and off Linux the
  capture worker takes only `bus:` devices (`BusCapture`) and the speaker only
  `bus:speaker1`; a card name there is refused with "this build has no sound
  card". The `sim-macos` job runs clippy for `lamp-voice` and the lib tests of
  `bus_speaker`, `bus_capture`, `audio_workers`, `peer_stop` and `process::ring_startup_tests`, and one `transport` test of the
  receive side. The workflow's `os/crates/voice/**` path also runs the Linux `sim` job on
  every voice change.

**The ring worker is Linux only.** Every `worker ring` entry of the binary
(`--caps`, `--continuous`, `--privacy --bus-root`, and the plain one) is
compiled on Linux only. Off Linux `Worker::spawn_optional_ring_with_tick`
therefore starts nothing: no child, no sockets, no `ring` directory. It runs
the caller's mandatory supervision once (`on_wait`, so a privacy fault is
still returned first) and answers `RingStartup::Unavailable { worker: None }`
("the ring worker runs on Linux only"), the answer for a ring that never
started: the coordinator latches it off with no restart, and the muted wait
goes on without its light. The ring is a light, never a gate: nothing here
touches the privacy worker, the gate or `state.allowed`. Until the Mac's
privacy gate is settled (#6811), the real voice on a Mac is for `bus:`
devices only, with no host microphone.

Latency: the first block is published in the call that wrote it, with no
thread, wait or copy beyond the one into the message. The sound the
subscriber hears is the voice's pace plus its own buffering; the queue adds at
most its 40 ms of depth.

## `directed-fixture` on a Mac takes no host sound (C5a)

`lamp-voice directed-fixture` is the one voice entry a Mac has (`main.rs`, `cfg(unix)`; `serve`,
`directed`, `camera-inspect` and the camera and sleep workers stay Linux only). Off Linux it takes **no
host sound**, refused by name before any worker starts (`FixtureOptions::refuse_host_sound_off_linux`,
called first in `run_fixture`): the microphone is `--microphone-device silent` (`silent_capture.rs`:
zeros at the 16 kHz real-time pace, no bus, no card; not even `bus:mic1`, which a host microphone
could be published on) and the speaker is `--speaker-device bus:speaker1`. Only `directed-fixture`'s
parser takes the word `silent`; `serve` and `directed` refuse it, and on Linux nothing is refused.

The privacy gate is not skipped: a finite run spawns the `privacy` worker too, and on a Mac it is the
bus one. `LAMP_PRIVACY_CONTROLS=no-slide` with `LAMP_BUS_ROOT` is the route a lamp with no slide runs;
`refuse_no_slide_without_mute` then needs the software mute's record, so `FixtureOptions::parse` takes
`--controls-mute RECORD` and no other hand-controls flag (`--controls-stop`, `--controls-bus-root` and
the head pads are still refused). That route needs lamp-controls' no-slide `controls/state` fresh on
the bus; with no publisher the privacy worker reports its source expired and the run ends closed (run
on a Linux laptop: "privacy switch unreadable: physical privacy source expired", exit 1). Off Linux
`lamp_controls::runtime::clock_id(None)` is the macOS boot session uuid (`kern.bootsessionuuid`, the
id lamp-sim and lamp-body use there), where it read `/proc` before and ended the start with a bare
"No such file or directory"; it and the bus's own boot id (`lamp_bus::kernel_boot_id`) are now the
one read, so on a Mac the Controls state is judged by CLOCK_MONOTONIC, not by the wall clock, which
on a slow runner had lost its 50 ms freshness ("privacy switch unreadable") after `listening_ready`
([privacy-switch.md](privacy-switch.md)).

**A Mac start is not proven yet.** The `sim-macos` job's step proves the four refusals (a host
microphone, the bus microphone, a missing speaker, a host card are each refused by name, with no
output folder made). A full start was tried four times on a Mac: the fourth run reached
`listening_ready` with lamp-sim `--controls` beside it and then ended on a reference fault
(`ReferenceLate` after 17 capture blocks), and its cleanup read ECONNRESET (os error 54) from the
gone workers as failures (`coordinator.rs`, the cleanup's control receive). Those are C5b's. Until
then a Mac fixture run ends with exit 1 after `listening_ready`, and the real voice with a host
microphone on a Mac waits for the Mac privacy rule (#6811).

## Not done

- **The speaker worker on a non-Linux host.** `pcm.rs` is still Linux only
  (it names `alsa` types in the trait). The bus speaker works where the voice
  builds today; the trait gate split and the worker's un-gating are later PRs.
  The speaker loop's one test runs on ALSA's `null` device on Linux
  (`tests/speaker_lapse_worker.rs`), where its clock can never start.
- **The capture loop itself has no test yet.** `capture_on` exists and
  compiles for the board; nothing drives it. `audio_workers` is compiled only
  on Linux (`crates/voice/src/lib.rs`, the integrator's file), so a test of it
  runs in a Linux container or needs that gate opened.
- **Nothing here is evidence about a device.** A scripted stall is a sleep; a
  scripted xrun is a number. They prove what the boundary does when the
  device says so, not when or how a real codec says it.
- Restart remains a new worker incarnation, which is the integrator's. The
  boundary's own `reset` then `start` is tested above and gives a new epoch.
