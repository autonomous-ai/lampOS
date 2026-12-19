# Microphone privacy switch (#755)

This route is selected by `PAI_PRIVACY_CONTROLS=on` in **Controls, Voice and
Ears together**. It is initially off for First's comparison minute. Once First
accepts it on lamp-4ace, the default promotion belongs to First under
[joining.md](joining.md#the-ready-line). Unset/off preserves the existing
direct-GPIO Voice path and original Ears loop; that older Ears loop does **not**
close MIC1 in response to the physical switch. Updating only Voice therefore
does not implement privacy for both microphones. Only the exact value `on`
selects the route, in all three, or `no-slide` for a lamp with no slide (see
[A lamp with no slide](#a-lamp-with-no-slide-no-slide)); any other value, an
empty one included, is off. Without `on`, a pins file that has a `privacy`
section is refused, as it was before the section existed.

**The product selects it.** Its lamps have the switch on chip 1, line 9 (the
lead on #1711, 20 Oct 09:33; on lamp-52e6 Fifth saw the line follow it, with
the camera and the microphone closing). So `deploy/product`'s pins file has
the `privacy` section, and its Controls, Voice and Ears units set
`PAI_PRIVACY_CONTROLS=on`. With the route off, the switch closes only the
voice's microphone, and pai-ears keeps reading the room microphone for
`ears/levels` and `ears/sudden`. With it on, Ears captures only under the
voice's lease, which a closed switch withdraws. The first builder turns it on
by default once lamp-52e6 has run it for an hour. A lamp's own pins file
(the factory's head pads, a calibration), which an update keeps, gains the
build's `privacy` section when it has none, with everything else in it kept
(`install::own_pins_follow_build`; the reviewer's P1 on #2143). Without it the
units would select the route with no switch evidence, and the lamp would
never hear. New lamps keep the section through the factory's steps, which
change only the head pads or calibrate through the typed profile. The voice
starts after Controls and so, at a shutdown or reboot, stops before it
(`After=pai-controls.service` and `Wants=` in the voice's unit; #3697:
with the old order, Controls after the voice, every reboot stopped Controls
first, the voice saw the switch go unreadable, ended with 1, and the lamp
came back muted by the restart guard). An update's round still restarts
Controls before the voice, in startup order, so the old voice closes on the
unreadable switch just before its own stop; that close, then the stop, no
longer leaves the guard (lamp-06c1, 29 Oct 08:33; "A switch unreadable,
then the stop" in controls.md). A voice still holding the line on
its direct route is no obstacle: Controls asks for the line again each
second (below), so the microphones stay closed meanwhile.

Controls takes the single GPIO request for `/dev/gpiochip1`, line 9, pull-up,
electrical LOW = muted. A line it cannot take (another process still holds
it, as the voice's direct path does on a lamp moving to this route, or this
user may not open it) is asked for again each second, with the reason said
once in its log; until then every acquisition is unknown with a fault. Its
start line says whether the route is on (`privacy route on: /dev/gpiochip1
line 9`), or that the switch is on and the pins file has no privacy section. Header pin 11 is the task's hardware-team mapping,
not a measurement made by Third. The explicit pins-profile addition is:

```json
"privacy": {"chip":"/dev/gpiochip1","line":9,"active_low":true,"pull":"up"}
```

It is independent of button/head GPIO and the optional I²C strip. Selecting
the route without valid switch evidence leaves Voice and Ears closed. Shadow
gesture mode does not hide electrical privacy evidence. Controls reads and
publishes evidence; it cannot open microphones or clear a software mute. It
reads the switch in the same loop as the hand, so it runs at real-time priority
30, above the voice. Both the touch and privacy-only loops rest for at least
their thread CPU work, without sleeping again for time spent blocked, and
their health counts elapsed steps and gaps (#2602, [controls.md](controls.md)).

The selected Voice privacy child reads `controls/state` instead of requesting
GPIO. Each accepted observation retains the actual acquisition clock, time,
sequence and reader identity. Hand faults do not become microphone permission.
The selected publishers and subscribers rescan Bus registrations and retained
state every 5 ms; the ordinary 200 ms discovery interval exceeds this route's
50 ms freshness limit. Unselected services retain their existing cadence.
The state's header lifespan (300 ms) and its refusal of a stamp from ahead
are judged by the clock the header names: Controls says its `clock`, the
kernel boot id, whenever its stamp clock is this boot's, and then the bus
and the worker judge both by `at_us` (CLOCK_MONOTONIC), so chrony stepping
the wall clock neither expires a state in flight, nor makes a silence, nor
keeps an old state live longer. A header of another clock has expired. A
state without `clock`, from a Controls build before it, is still read by
the wall clock and is said once in the journal (`pai-voice: privacy: the
Controls state of publisher … says no clock`), not refused, since an update
round can mix builds (queue #3997, C; [bus.md](bus.md)). The boot id is Linux's
`/proc/sys/kernel/random/boot_id`, and on a Mac the boot session uuid
(`kern.bootsessionuuid`, read once through `/usr/sbin/sysctl`): one id, from
`pai_bus::kernel_boot_id`, that Controls' stamp (`pai_controls::runtime::clock_id`)
and the bus both use, so on a Mac the state is judged by CLOCK_MONOTONIC too, and
a clock step or a sleep cannot make an old state look fresh. The "says no clock"
line is said on a Mac only when that read failed (then the wall clock judges, as
on any build without the id), never with a made-up id.
Invalid types, publisher or reader changes, future/stale evidence, reordered
messages, skipped Bus publications and receive overflow end this worker,
with one allowance: until Controls' publisher finds the worker's new socket
(the 5 ms rescan), the worker reads the topic's kept value, and a publication
in between reaches only that file. So each message up to and including the
worker's first datagram, within the worker's first second, resyncs the order
rather than continuing it; the publisher, its clock and the order going
forward are still checked. From the second datagram on, or after that first
second, datagrams or not, a skipped publication ends the worker (#1569 row
45). One that hears no datagram at all ends sooner: after twice
`controls/state`'s declared 100 ms the bus says Controls is late.
The worker subscribes to `controls/state` only once its own setup is done
(its lease's publisher, gates and guard), just before its Ready and first
read, so that setup does not age what Controls queues for it. Subscribed
first, a start slowed past 50 ms read a state already that old, and the
worker ended on it (`privacy Controls publisher/clock/order changed`) before
its first reading, with fresh states queued right behind it (the
`privacy_bus` real-worker tests, 1 or 2 runs in 30 on a loaded Mac).
(That fault names the check that refused the state after its words, for
example `privacy Controls publisher/clock/order changed: already aged when
read`.) It ends cleanly, telling the voice the switch is unreadable (a fault
beginning `privacy switch unreadable: `), and the voice keeps the microphones
closed and
reads again with a fresh worker each second instead of exiting (#795). So
it does when the worker ends cleanly before the voice has read its start, as
it does at once while Controls restarts (an update round that switches the
voice before Controls, #1396), and the health says the microphones are off
until the switch can be read. So it does too while Controls' publisher is
not yet up, as at a cold boot where the voice starts first (#3697): the
worker closes its socket as it ends, so the voice's Stop to it is refused
before its exit can be read. That refusal is no cleanup failure by itself:
the worker's clean exit within the wait's 300 ms grace is the verification,
and only a worker still running then is forced and ends the service. Before
the fix lamp-52e6's cold boot of 27 Oct logged `privacy switch unreadable:
privacy publisher unavailable; verified cleanup failed: privacy.c.p:
Connection refused (os error 111)`, exited 1, and came back muted by the
restart guard. The unit's order (above) only orders the starts, not
Controls' publisher being up, so this wait is what holds. Likewise in a
conversation: a privacy worker that closed its socket and has not yet
exited (a refused authority send, a receive on its closed socket at the
run's shutdown) is the switch unreadable, never a fault by itself, its exit
still verified within the shutdown's 300 ms (lamp-52e6's reboot of 27 Oct
16:37: `privacy.c.p: Connection refused; verified cleanup failed: ...
Transport endpoint is not connected`). With a stop already asked for, the
voice then ends with 0. A worker that ends so fast that its sockets are
gone before the voice connects to them (Controls stopped under a running
voice: lamp-52e6, 27 Oct 17:16:43, `No such file or directory (os error
2)`, exit 1) is told by its exit, read within 100 ms, not by that error:
a clean end is the switch unreadable, read again. Any other
failure of the worker, a crash at its start included, is still an abnormal
exit that ends the service.
Source acquisition sequence can advance several times between publications;
it must advance, but need not be consecutive at the consumer.

In a continuous conversation the worker has one bounded
exception after it published an allowed capture lease: its own missing-acquisition
expiry becomes `PrivacyUnavailable`, and it keeps reading while publishing
only denied/unknown privacy leases. A state that holds but carries a stale or
level-less acquisition is that expiry too (`SwitchFence::accept_riding`,
#7224), its envelope kept for the order and its acquisition not taken. So is
a state whose only fault is its own age, 50 ms or more when the worker reads
it (#8466: a worker starved past 50 ms while Controls kept publishing finds
its queue that old; on train 1198 it ended on the first, and with it the
voice's session): an open or level-less reading in it is never taken,
capture's gate closes as for a lapsed reading, and a switch closed meanwhile
is read closed in the first fresh state. A closed reading in an aged state is
never passed over: it ends the worker, as before, so a slide closed and opened
again inside one stall is never missed (the first builder's P2 on #8489). Its publisher, clock, session, order and envelope must all
hold, as for any state; a state past its 300 ms header life still ends the
worker, and so does age without the ride or before capture was allowed. The deadline is one second from the last
accepted acquisition's 50 ms expiry, including the fresh-open gate's 60 ms
stabilization. A late-publication notice may be ridden inside that deadline;
publisher loss/replacement, invalid evidence and sequence discontinuity still
end the worker. The muted wait and switch-off behavior are unchanged. See
[service-privacy.md](service-privacy.md) for the conversation's cut, held input,
recovery and the capture authority's existing lease tail.

The existing physical gate still requires observations younger than 50 ms and
60 ms of continuously fresh open-switch evidence before reopening. In the
selected route's wait, an observation already 50 ms old when a look reads it
only closes that gate; the look goes on to the fresher ones queued behind it,
and only a look that ends its read with no fresh observation ends the wait as
unreadable (#5224: lamp-06c1's muted boot read one queued since its worker's
Ready, and its first look ended the wait although fresh ones were behind it).
A later look held past 50 ms is judged the same way, after its read, not on
the reading it already holds (lamp-e82d: the muted ring light's start held a
look that long, and every retry ended `Controls privacy freshness lost while
waiting` while the slide stayed closed).
Voice's
durable software mute remains a separate inhibit. A closed switch cancels the
active serve cycle; verified cleanup precedes the next observation-only wait
and a fresh full runtime. Opening the switch never restores old PCM, replies
or capture permissions. The worker processes every LOW before later HIGH
values, and a worker which has observed LOW cannot issue another Ears capture
grant. A new worker and current owner authority are required.

**While the voice waits, it says so (#1371).** With the switch closed, or a
mute set, the voice runs no session and opens no audio; until #1371 nothing
said how it was, so `pai-health` took it for a voice gone quiet (lamp-06c1
read `stale` for 2 h 25 min on 17 Oct). Every look of the wait now says its
health on `diagnostics` (with `PAI_BUS=on`), a little more often than once
a second and at once when why changes (`bus_out::WaitHealth`), the worst
reason first:
- `ok` "the microphones are off (the privacy switch)": closed, or open but
  not yet steady (a flap stays this one line, not "off" and "well" by turns),
  whatever the mute says;
- `warn` "the microphones are off until the privacy switch can be read",
  only once it has gone unread for 1 s (`WAIT_UNREADABLE_AFTER_US`, the
  wait's own grace), even beside a person's mute; before the worker's first
  reading it is `ok` "(reading the privacy switch)", so a wait never opens
  on a fault that is not there (the reviewer and Jarvis on #1376);
- `ok` "(asleep: a hand held on the head)", then "(muted)";
- the switch read open and nothing holding it: an empty `ok`, `link`
  `connecting`, said once more as the wait ends, until the session's own
  report.

While a due reminder waits for the microphones to open, each of these
adds "; a reminder is owed, to be said when they open" and the fact
`reminder` `owed`, at the same level; the reading and opening reports never
do, since every start of the voice passes through them. It is said at once
when one comes due or is cancelled (#1545, schedule.md).

`pai-health show` says it on its first line, `The lamp is well; the
microphones are off (the privacy switch).` A muted voice is no longer stale,
so `pai-keeper --act` (error or stale for 30 s) no longer restarts a voice
that was only muted.

## The second microphone

Ears owns MIC1; Voice normally owns MIC2. `voice/privacy`
(`pai_msgs/MicrophonePrivacy`, version 1) is Voice's short permission lease
for Ears, with this structure:

| Field | Meaning |
|---|---|
| `stamp` | Kernel boot clock, publication time and nonzero publication sequence |
| `session_id` | Sixteen-hex-character Bus publisher boot; matches the envelope |
| `controller_boot` | 32-hex-character private IPC owner boot |
| `microphone_generation` | Owner's nonzero microphone generation |
| `observed_us` | Original physical acquisition (with `no_slide`, the Controls publication); zero only for unknown state |
| `expires_at_us` | Monotonic deadline bounded by both acquisition and owner |
| `permitted` | Fresh physical open (or fresh `no_slide` publication) and current Voice permission both allow capture |
| `physical_muted` | Observed LOW/HIGH, or unknown; never an inferred user action |
| `no_slide` | Only with `no-slide`, and left out otherwise: the lamp has no slide and `physical_muted` is unknown |

The topic is Latest, renewed on changes and at a 10 ms scheduling interval,
with a 50 ms declared lifetime. A permit expires no later than 50 ms after its
original acquisition or the current controller deadline, whichever comes first.
The controller's existing maximum authority lease is 250 ms: if the main owner
stalls but this child and Controls continue, that controller deadline still
limits renewal. A blocked/dead privacy child cannot renew the shorter Bus lease.
The muted wait (`service_privacy_controls`) sends the worker its first
authority as soon as it has read the worker's Ready, with no rate holding it
back, and then in each look (`Waiting::step`) before its gate and between the
gate's checks (the reminders, the say socket's refusal, the light, the
controls, the owed reminder and the health), at most every 50 ms, as well as
after the gate as before (#4332). A refused renewal says which it was at the
end of its line: `(renewal after Ready)`, `(renewal before the gate)`,
`(renewal in the gate after <check>)` or `(renewal after the gate)`.
That authority is always the wait's microphone and camera **Denied**, so a
renewal grants nothing.

The privacy worker rides a lapse of a lease that grants nothing
(`DeniedLapse` in `privacy_bus.rs`, #4332): when the authority it holds has
expired, or one comes already expired from its queue, and that snapshot has
the microphones and the camera both Denied and no turn, the worker skips it
and publishes nothing until a fresh authority comes. The journal then says
`pai-voice: privacy worker re-armed its denied lease after <N> ms lapsed
(microphones and camera stayed closed)`, once per lapse. Each pass looks at
its authority twice: before its Bus I/O, and again after it at the stamp the
lease would take, and it publishes only on that second look, so a lease that
lapsed while the board stalled in the I/O is ridden too, not published with
its lapsed expiry (which its own check refuses). A lapse ridden
1.5 s from its expiry (`DENIED_LAPSE_MOST_US`) still ends the worker with
`privacy controller lease expired`, and so does a lapse of any lease that
grants the microphones or the camera, or leaves either Unknown. No authority
at all by 250 ms after the worker's start (`FIRST_AUTHORITY_US`) grants
nothing either, so it is ridden the same way from that point, with nothing
published, for at most 1.5 s more, and the journal says once
`pai-voice: privacy worker has had no authority 250 ms after its start,
riding it up to 1500 ms (microphones and camera stay closed)`. On lamp-06c1's
cold boot (boot 6) the voice's main thread stalled about 0.67 s before the
first authority reached the worker, the worker ended at 250 ms, and the
voice's renewal after the gate then found it gone and the voice exited. A
Denied authority that comes during that ride re-arms the worker at once, as
Denied; with none by 1.75 s after the start the worker ends as before. The
voice does not retry a worker that ended. The switch's own checks run
on every look, ride or not: a stale or missing reading, or the publisher
gone or late, ends the worker as before, unless the gap ride takes it
(above). A worker that ended abnormally
still ends the wait with an error that is not an unreadable switch, so the
voice exits and the restart guard counts it.

With `PAI_PRIVACY_RIDES_STALL=on` (#5611; off unless set, only exactly `on`,
on in the product unit (#5611),
passed to the privacy worker and the second worker in their cleared
environments) a lapse of a lease that grants the microphones or the camera is
ridden the same way, so the voice stays up and unmuted through a short stall
of its own. On lamp-06c1 at 21:30:02 on 6 Nov the voice's capture, ring and
coordinator stalled 120-132 ms together during an SD log flush, one major
page fault each, past the 100 ms a held turn's lease lasts during playback;
the voice ended on `service privacy freshness lost`, its workers with exit 1,
the cleanup failed, and the restart guard muted the next start. With the
switch on:

- The privacy worker skips a granting authority that lapsed in its queue and
  rides a granting lease that lapsed while it held it, at both looks of a
  pass, publishing nothing until a fresh authority comes, for at most 1.5 s
  from the expiry (`DENIED_LAPSE_MOST_US`). Ears and capture expire what they
  hold on their own monotonic clocks meanwhile: every `voice/privacy` lease
  ends 50 ms after its stamp at the latest, capture closes on
  `AuthorityExpired`, and the speaker goes silent on its own lapse. The
  journal says `pai-voice: privacy worker re-armed its lease after <N> ms
  lapsed in a stall (nothing was published meanwhile; microphones and camera
  stayed closed)`. The re-armed lease is judged on the switch and the mute as
  they are then: a slide closed or a software mute in the stall grants
  nothing after it.
  The worker reads its whole control queue before any lease (#8466). A
  stall of the privacy worker alone, the voice still running, leaves one
  renewal queued every 20 ms (`AUTHORITY_RENEW_US`) plus the voice's own
  event publishes; each is installed in order, or ridden as above if it
  lapsed in the queue, so a mute or a Stop queued behind them lands before
  anything is published, and the newest is the one held. A drain reads up
  to 352 (`AUTHORITY_DRAIN_MOST`, 4 × (1.5 s + 250 ms) / 20 ms, a named
  backstop, the first builder's yes on 26 Nov); a queue longer than that
  is the switch unreadable (the microphones closed, a fresh worker), never an exit.
  The control socket holds fewer than that (117-119 authorities in a Mac
  test, its 64 KiB buffer; not measured on a lamp), and past what it holds
  the voice skips renewals (#8204), so the bound is a backstop.
  Before, a drain read 16 and ended the worker on `privacy authority drain
  overflow` with exit 1, and the voice with it, restarted muted by the
  guard: lamp-06c1 on 25 Nov, the #8608 row's 300 ms `SIGSTOP` of the
  privacy worker, the microphones closed throughout. A stall of the
  privacy worker alone over about 350 ms finds its Controls reading
  expired on the Bus (`controls/state` lasts 300 ms, plus 50 ms grace):
  `invalid Controls message discarded`, the switch unreadable, which ends
  the conversation cleanly with the microphones closed, not the voice.
  One over about 1.75 s, the lease and the whole 1.5 s lapse bound, still
  ends the worker on `privacy controller lease expired`, as above.
- The second worker holds closed while its lease lapsed by time and the
  controller has been silent under 1.5 s (`STALLED_CONTROL_US`): it takes no
  input, drops what was queued under the lapsed authority, sends nothing and
  stops listening. The controller's next fresh authority ends the hold.
  Whether the switch is on or off, input of a turn already retired (by a
  newer owner or an ownerless snapshot, such as the gap snapshot queued
  during a stall of the whole board) is dropped unread before any
  listening or generation check, so a line queued before the stall no
  longer ends the route; the journal says `pai-voice second: input of
  retired turn <N> dropped unread` once per turn (#7224). Input of a live
  turn keeps every check.
- The coordinator treats a freshness loss seen in a pass held up by its own
  stall as a ridden privacy gap (`privacy_gap::GapRide`, as
  the gap ride rides one): a pass more than 20 ms after the one
  before, or one already running more than 20 ms since its own top, as a page
  fault in running code holds it (`HELD_UP_PASS_US`; passes take 2-5 ms, and
  the reading is up to 20 ms old when a stall starts). It rides for at most
  1.5 s from where the stall began (`STALL_RIDE_US`): the answer is cut,
  nothing is played, capture and the camera are given no authority, and a
  fresh, steady open reading reopens it and the conversation goes on. The
  one exception is a snapshot that grants nothing (`privacy_bus::denied_only`:
  the microphones and the camera Denied, no turn), such as a mute's or a
  hand's revocation: it still reaches capture (`Rig::publish`,
  `Rig::publish_hand_revocation`, #7224). It is no lease, so the hold's
  point stands, and capture then knows the slide closed when the speaker it
  answers ends on its own copy and refuses the reference link. A snapshot
  with the microphone Denied but the camera Allowed or unread stays held. The
  reopen waits for the gate's 60 ms steady time (`REOPEN_STABLE_US`), and
  that wait counts inside the 1.5 s, so a stall under about 1.44 s is
  ridden; a longer one ends the voice as before, failing closed. Its
  trace's `privacy_gap` `began` row then carries `"stall":true`. On
  lamp-06c1 at 14:32:11 on 12 Nov (12226), with the switch off, a 274 ms
  coordinator stall as the first session after a five-minute muted wait
  began ended both workers with exit 1 and the voice on `privacy.c.p:
  Connection refused; verified cleanup failed` (#5224). A session after
  the wait is a new one, so its stall lands early in it. In the loop
  harness a 275 ms stall 60 ms or more into a session ends the voice off
  and is ridden on; one in its first 40 ms ends nothing either way, as no
  reading has gone stale yet. Seeding the first pass from the prologue's
  last keep (`GapRide::last_pass_us`) was proposed and dropped: no stall
  position (0, 2, 6, 10, 20, 40, 60, 100, 200, 400 ms) was misjudged with
  the switch on.
- A ridden gap that ends read closed (the slide moved to mute in it) ends
  the speaker on its denied authority, and it closes the reference link.
  Capture, held through the gap, may then find its next send on that link
  refused; that is a clean end, not a fault, when the speaker's own
  `Stopped` or a denied authority is queued for capture, as it is at the
  voice's Stop (`peer_stop.rs`, #7224), or when the last authority capture
  took denied the microphone. In the gap the denial closes nothing, so
  capture takes it and goes on, and on Linux the refused send drops the
  `Stopped` queued on the link: the denial taken is what is left. A refused
  link with none of those (the speaker crashed with the slide open) still
  ends the voice as a fault. A speaker that crashes while the slide is
  closed ends capture cleanly, but the coordinator still sees the speaker's
  own exit: `running` checks each worker's process (`coordinator.rs`,
  `Worker::check_running` in `process.rs`), and shutdown reaps the speaker
  and takes any exit but status 0 as a failed cleanup that ends the voice
  (`worker_exit_failed`, `Worker::exit_result`).

Past that bound (a stall over about 1.44 s, whose open reading is not
steady within 1.5 s of its start) everything ends exactly as without the
switch: the privacy worker on `privacy controller lease expired` (exit 1),
the second worker on its heartbeat, the coordinator on the freshness lost,
the cleanup as failed, and the voice exits for the restart guard to count.
Not yet run on a lamp.

### A reading only late

The privacy worker handles timing faults directly (#9142). If an authority
expires outside the allowed recovery window, the worker reports
`privacy switch unreadable: privacy_late: <what was late>` and ends cleanly.
The voice closes the microphones, records `privacy_late` as the cycle reason
and starts a fresh worker. No separate setting is needed. The three cases
below require intact publisher, clock, session and ordering.

- **A granting authority lapsed in the worker's queue** that the rides leave
  (`PAI_PRIVACY_RIDES_STALL` off): before, `authority snapshot has expired`,
  a plain error, and the voice exited. Now
  `privacy_late: authority snapshot has expired`. The lapsed authority is
  never installed.
- **A lease lapse the worker does not ride, or one past its 1.5 s bound**
  (`DENIED_LAPSE_MOST_US`): before, `privacy controller lease expired`, the
  worker's exit 1 and the voice's. Now
  `privacy_late: privacy controller lease expired`. Nothing is published
  from the lapsed lease either way.
- **On the no-slide route, in a continuous conversation with capture
  granted, a Controls state that is 50 ms old or more when the worker reads
  it:** before, the first one ended the worker on
  `privacy Controls publisher/clock/order changed`, since the no-slide fence
  never rode. Now it is ridden as the slide's aged state is (#8466): its
  envelope kept so the order goes on, the publication not taken, the
  worker says unavailable once, and capture's gate closes. Nothing grants
  once the last fresh publication is 50 ms old, until a fresh one, steady
  for the gate's 60 ms. The ride's 1 s bound (`RIDE_US`) is unchanged.

A closed reading in an aged state (`AGED_CLOSED`), a publisher restart,
another clock, a broken or discontinuous envelope and a state past its
300 ms header life still follow their existing failure paths. The timing
change has host coverage. Verification under load in the simulator and
on a lamp remains open.

The coordinator keeps renewing every worker's authority through its startup
prologue too, from its last start-up pulse to its loop's first publish, at
least every 50 ms between its setup steps (#4332); the lease and its expiry
are unchanged, so one setup step held past 250 ms still lapses it, and the
privacy worker then ends closed unless it rides that lapse as above. The
privacy worker's observations queue up through that prologue, so the voice's
one second of waiting past one read stale before the microphone is first
allowed (`PRIVACY_START_STALE_US`) counts from its loop's start, after the
prologue, with the gate closed until then.

While a turn is held, the controller clips every worker's lease to the input
leases: the last kept capture frame's read time + 100 ms. Renewing it does not
move that expiry until a newer frame is kept, so when frames stop, a lease
that grants the microphone would lapse at the workers, and the privacy
worker would end on it, as it must. The coordinator therefore cuts a held
turn as a capture gap once its lease ends within 40 ms
(`HELD_TURN_LEASE_MARGIN_US` in `coordinator.rs`, #4332), judged on the
frames its last capture drain kept, so a slow pass with frames waiting cuts
nothing, through the same
cancel and publish a lapsed capture lease already took, so the workers hold
its revocation, a lease of the full 250 ms with no turn, before that expiry.
Nothing is extended: the capture lease still ends at the last kept frame +
100 ms, and nothing is heard after it until a fresh frame is kept.

A physical mute during a held turn is revoked the same way, at the mute
itself (`revoke_for_mute` in `coordinator.rs`, #4332): at both places the
loop reads the slide closed (a fresh privacy event and the gate), before the
camera is told no, before any record and before the cycle's teardown, the
coordinator cancels the reply's turn, Denies the microphones and the camera,
and publishes that snapshot, with no turn and a full 250 ms lease. The
reply is then recorded as `privacy_muted`, and the cleanup's own cancel
finds no reply and its publish is again Denied with no turn. On lamp-e82d on
4 Nov the slide closed while a turn was held, the cleanup's revocation came
88 ms after it, the held turn's clipped lease had lapsed by then, and the
privacy and second workers ended on it, so the run ended as a cleanup
failure and the restart guard muted the voice. The workers now hold a
Denied lease with no turn through the teardown, and a lapse of it is ridden
as above. A publish that fails at the mute does not end the run: the
controller is Denied either way, the journal says
`pai-voice: the mute's Denied authority was not published (<error>); the
microphones stay closed and the cleanup revokes again`, the trace records
`mute_revocation_unpublished`, and the run is still the mute, whose cleanup
publishes and stops every worker as before. The mute's snapshot is published
only if it grants nothing (`privacy_bus::denied_only`: both Denied, no turn).
Were a permission setter ever to refuse, the snapshot that still grants is
not sent, and why is recorded the same way, naming the setter that refused
(`publish_denied_only`).

A privacy worker that does not stop within the wait's 300 ms grace is killed,
and a killed worker cannot unlink its own sockets. Once it is reaped, the
wait's cleanup removes its `privacy.c.w` and `privacy.d.w`, each only while
it is a socket (never through a symlink), so the session directory goes too,
and the kill is the switch unreadable, read again after 1 s (lamp-06c1's cold
boot on stock 9528, `Directory not empty`, #4332). Anything else at those
paths stays, and stays a cleanup failure that ends the service.

Ears also holds Voice to its latch: once a `voice/privacy` session has reported
the switch closed, Ears refuses any later permit from that session, and only a
new worker's session can reopen MIC1.

Ears has one capture owner and one bounded Bus pump. Its selected capture reads
are nonblocking; it checks permission before opening, before and after reading,
and before handing on derived sound metadata. Revocation, expiry, generation
change and queue loss discard held samples and drop the actual PCM handle.
Driver discard failure still drops that handle. No PCM is queued to the Bus
pump. Slow Bus I/O cannot keep that handle alive; native ALSA open/configure,
read/discard and process scheduling still require device timing measurements.
Derived metadata already inside a Bus send cannot be retracted; its original
timestamp is retained. See [Ears](ears.md) for that boundary.

## The slide's wiring (#9865)

The factory's pins file says how the slide is wired, and Controls reads it as
written (`privacy` in [controls.md](controls.md)): the slide's active level is
muted. v1's slide is active-low chip 1 line 9, pulled up; HAT v2's is chip 1
line 9, not active-low, pulled up (slide position 2 is muted). The line must
rest at its muted level when nothing drives it: a section with no pull, or not
active-low and pulled down, is refused.

The voice's own reader (without `PAI_PRIVACY_CONTROLS=on`,
`crates/voice/src/physical_privacy.rs`) reads v1's slide only, and only once
the board is positively v1 (`crates/voice/src/slide_wiring.rs`): v1's speaker
(C-Media `0d8c:0014`) among the board's USB devices, no HAT v2 speaker
(ReSpeaker Lite `2886:0019`), and the lamp's own pins file
(`/etc/pai/controls/controls-pins.json`) absent or with v1's privacy
section. Until then it opens no line, reports muted every 5 ms and asks again
every second. On a HAT v2 speaker, a privacy section other than v1's, or a
pins file that does not parse, it settles: no line is ever read, the journal
says why once, and the voice stays muted until Controls owns the slide.

## A lamp with no slide (`no-slide`)

On a board with no slide fitted, the pins file has no `privacy` section, so
with `on` the voice fails closed for good ("Controls has no selected privacy
source") and the microphones never open. Every lamp built to the hardware
contract has the slide (chip 1 line 9), and an update gives its own pins file
the section (#2143), so this is for a board without one. `PAI_PRIVACY_CONTROLS=no-slide`, set in Controls,
Voice and Ears together, runs the same route on a lamp with no slide.

**What grants.** Controls reads no line, and its start line says `privacy
route on, no slide: the voice grants from its mute alone`. It refuses to
start if the pins file has a `privacy` section (a slide is wired: that lamp
is `on`); its replay under `no-slide` is as off. Each
`controls/state` it publishes carries `no_privacy_slide: true` and no
`privacy`, at the route's cadence: every 20 ms, with the selected bus's 5 ms
rescan and 1 ms step, as with a slide reader. The voice's privacy worker,
told by its `--no-slide` argument (its environment is cleared), takes each
fresh, ordered publication from the same Controls session as one observation,
read as not muted, with every envelope, session, order and 50 ms freshness
check a slide's state has. Its gate needs 60 ms of such steady observations,
as for a slide read open. The lease then needs Voice's controller to allow
the microphone. It says `no_slide: true`, `physical_muted` unknown,
`observed_us` the publication's time, and expires no later than 50 ms after
it. Ears captures only under that lease, with the same lineage, generation
(`microphone_generation`), epoch and fence as with a slide; its observation
regression check now applies to any lease with a nonzero `observed_us`.

**What closes it.** The software mute: a long press, or a hand held on the
head for sleep, sets Voice's controller to Denied, which revokes the lease and
ends the cycle exactly as with a slide. Without a slide **the software mute
is the only gate**. [controls/src/mute.rs](../crates/controls/src/mute.rs)
says its record "never grants permission to open a worker", and this page
calls the mute "a separate inhibit" beside the slide. Both stay true (a grant
still needs the fresh Controls marker and the controller's own permission),
but on a no-slide lamp nothing else can close the microphones. So the voice
refuses to start with `no-slide` and no `--controls-mute` (the persisted
record): a restart would forget a mute. Losing Controls, a
stale, skipped (past the first datagram, as above) or reordered publication, a publisher restart, or a state with
slide evidence or without the marker ends the worker as unreadable, and the
microphones stay closed until a fresh worker reads fresh markers again.

**Both must agree, or it fails closed.** A missing `privacy` section is never
read as "no slide": only `no-slide` in the voice together with the marker from
Controls grants. A voice with `no-slide` refuses a state with `privacy` or
without the marker; a voice with `on` refuses a state with the marker. A state
with both is invalid (`ControlsState::check`). `physical_muted` is never
inferred and no `PrivacySwitch` is ever made up: on a no-slide lamp
`physical_muted` stays unknown, and `PrivacySwitch` stays an electrical
observation only.

**The ring.** Only a verified physical LOW paints the red breath, and a
no-slide lamp has none, so its ring is as with the route off: the asleep face
(`PAI_RING_ASLEEP=on`) and the tap face are allowed, and
the wait never starts the muted indicator worker (`worker ring --privacy`), so
the ring keeps one writer. With a slide, a hand's sleep still shows the
asleep face while the slide is open, and gives the ring to the red breath
when the slide closes ([ring-choreography.md](ring-choreography.md), "A
hand's sleep", #1362). Controls never opens microphones or clears a
software mute.

**Expression's head touch.** `pai-expression serve --head-touch` reads
`voice/privacy` and counts a valid lease as the switch open when it says
`physical_muted: false`, or `no_slide` (`runtime::privacy_muted_in`): a lamp
with no slide has no switch to close, so a head tap looks up as on a lamp
without the route, muted by software or not. The unknown lease, with the
Controls word stale, still counts as closed.

**The yeses come on `consent/state`.** No part that acts on a yes reads the
consent folder (`/var/lib/pai/consent`): it is the store of its two
writers, pai-voice (a spoken yes or no, setup's walk, a forget) and root's
one-shot helper (`pai-setup change`, the app's `consent.set`). The voice,
the one of them that always runs, says every yes there on the bus's
`consent/state` (`pai_msgs::ConsentState`, [msgs.md](msgs.md)), each as
`pai_msgs::consent::allowed` reads its file: at once on a change, again
twice 10 ms later, and every second, each message good for 3 s. It sees
the helper's changes by an inotify watch on the folder (`consent_out`, read
again before each second's message too), so the helper asks nothing of the
voice. The readers (the eyes' seems read, pai-ears' classes, pai-seen and
pai-skills) take the topic only from `pai-voice.service` run as root, as
the kernel names each datagram's sender, never from its kept file, and
hold it on a thread of their own (`pai_msgs::ConsentFollow`: a look or the
classes worker reads one atomic word, never the bus). They fail closed: no
message yet, one that has run out, or one that can't be read is no to
every yes. A no reaches them within a second (the change said at once, a
reader's loop asking within 100 ms), a yes within two, and a stopped voice
is no to every yes within 3 s of its last message. pai-cloud still reads
the folder to answer the app's `consent.get` with its revisions (the
compare-and-set), and its skills list, which is why it stays `root:pai`
0750; no reader of a yes does, and the four readers' units hide it
(`InaccessiblePaths=-/var/lib/pai/consent`). A voice restart (4 s) outlasts a
message (3 s), so every gate closes for that moment and opens again with
the new voice's first message ([onboarding.md](onboarding.md), "The yeses on
the bus").

**Classes stay off without a yes.** pai-ears' room sound classes (#1923)
start on `on`, a lamp with a slide, as built. With
`no-slide` they run only while the person's yes to room sounds holds on
`consent/state`, from setup or from the app (#5500) (the
lead's decision, #1711, 07:33 on #1722, `classes::Start::OnYes`). With
none, no model is loaded and capture's blocks are refused before anything
is copied (`Intake::admit`), whatever the switch says, and the journal says
so once. The classifier asks the yes again every 100 ms (`YES_EVERY_US`):
a no (a forget, a redo of setup, the app's off) drops the window,
`ears/classes` says `privacy` and the journal says so once; a later yes
starts it again, the first loading the model, with no restart of
pai-ears.

**Face reads stay off without a yes.** pai-eyes' read of how the near
face seems (`--seems-blendshapes` in the product's unit, `--seems` for our
own lamps' measure; `humans/seems`, eyes.md) is gated the same way, on every
lamp, slide or not (the reviewer-lead's P2 on #2872): when a read is due,
`seems::due` asks the face-expressions yes as `consent/state` holds it now.
None heard, run out or a no: no face is read and nothing goes on
`humans/seems`, and a Blendshape V2 read begun before the no and done after
it is dropped. A due read asks again 2 s later, so a no stops the reads
within a second of the voice saying it. With PAI_EYES_NPU's `,expression`,
the mood is judged over the sitting's reads (`friend.rs`, eyes.md): a few
numbers of each read, in memory only and never written, which the eyes drop
as soon as they find no yes and when the camera closes; a sitting that ended
(no read for 15 s, or someone else) is dropped by the next read, which comes
only with the yes and a near face. The journal says once each time the yes
comes or goes. The
eyes still look: the camera, the gaze, presence, who is there and the
speaking read are unchanged. Current eyes omit gaze and pitch estimates. Skills, which
can send what they read off the lamp, see neither `looking` nor `pitch`
without the yes: `pai-skills` takes both out of `humans/faces/tracked`
before any skill sees it unless `consent/state` holds the yes
(`Faces::for_skills`, the Reviewer-lead's P2 on #7450), and takes `felt`,
what Mood felt, out of `mood/state` the same way (`MoodState::for_skills`,
#1671): a smile or someone low starts it, and no
skill reads `humans/seems` at all (`NEVER_READ`). Neither `humans/seems` nor
`felt` is sent to a client of the developer kit's bridge, yes or no
(`pai_msgs::STAYS_ON_THE_LAMP`, `FIELDS_STAY_ON_THE_LAMP`). A skill that
reads either, in a trigger or a `[[while]]`, either's `sooner` included
(`Skill::reads_what_stays_on_the_lamp`, which also counts the other topics of
`STAYS_ON_THE_LAMP`, such as `ears/body`; today only the feelings skill), says
less on the topics the bridge serves too (#1671). On `skills/events` it
never names a trigger, what held one back or why a watch was reset, and a
run one of its triggers held says only `made: what it did stays on the
lamp` when it is done; the run's whole line goes to the journal and
`robot/did`, which stay on the lamp. That run's moves reach the body, and so
`body/gesture`, as `unnamed`, and its light is asked on `light/request`, and
said on `light/reached`, as `skill:unnamed`. Still told to a client: the
skill's name on `skills/events` and its counts on `skills/holds`, and on
`body/gesture` as a move's source with `PAI_BODY_REQUESTS=on`; the breath's
period on `light/request`; and the timing (when a run's moves and light
begin and end, and when it is done), which can tell one feeling from
another. A
program deployed through the bridge (`apps/deploy`) runs on the lamp as `pai` with
the bus folder (`/run/pai-bus`, `pai-bridge.service`), so it can still read either, as it can a person's body sounds
and what the lamp did; hiding the bus from those programs is still to do.
The lamp's own parts, such as the voice deciding whether a line was said
to it, read them on the lamp. [Onboarding](onboarding.md) skips the face
expression question. The lamp still reads the choice saved by an earlier
walk or the app. The setting covers everyone at that lamp.
The owner can change this choice
in the app through `consent.set` ([cloud.md](cloud.md), "The two yeses from
the app"). Existing revocation and reset paths still apply.

**The eyes' activity read stays off without seen activity's yes
(#10529).** pai-eyes' activity read (`PAI_EYES_NPU`'s `,activity` in the
product's unit; `humans/doing_now`, eyes.md, "The activity read") offers
the look's picture to pai-npu only while a face is in view and seen
activity's yes holds: when a read is due (at most every 5.25 s),
`doing_now::due` asks the seen-activity yes as `consent/state` holds it
now (the eyes' one follower, the face reads' own; none heard, run out or a
no is no), and with no yes no picture goes and the embeddings kept are
dropped at once. The journal says once each time the yes comes or goes.
Nothing of a read is kept but the last 4 embeddings, in memory, dropped
after 30 s with no face or when the camera closes; no picture outlives its
read. The yes is read at each due look even while the op's breaker is open
(no picture copied then), so a yes gone drops them within 5.25 s. `humans/doing_now`
is never sent to a client of the developer kit's bridge
(`pai_msgs::STAYS_ON_THE_LAMP`) and no skill reads it (`NEVER_READ`); a
program deployed through the bridge can still read it on the lamp, as it can
`humans/seems`.

**One rule for the yeses, and the default (#7767).** The face-expressions
and room-sounds files above and seen activity's (seen.md) are all read by
one rule, `pai_msgs::consent::allowed`, now by the voice alone for
`consent/state` (and by pai-cloud for the app): exactly `"yes"` is on, exactly
`"no"` is off, a file that can't be read, over 4096 bytes or not JSON is
off, and a missing file is off unless `PAI_NOTICING_BY_DEFAULT=on`
(switches.md, off unless set, on in the product units; the voice's own
reading is what every reader is told). Health and crash reports'
`share` (cloud.md) keeps the same rule with its own default: no record is
on (the product owner, 25 Nov 2026). With the switch on, a missing
face-expressions or room-sounds file reads as a yes, so faces are read and room sounds
classified by default, while a kept `{"face_expressions":"no",...}` or
`{"room_sounds":"no",...}` (`consent::no_bytes`) stays no. Off, each reader
answers exactly as described above. With the switch on, the voice's "stop
looking" (`stop_looking_at_my_desk`) keeps a face-expressions no as well as
seen activity's (`"by":"voice"`), and "start looking again" turns both back
to a yes for the owner's own line (with both on already, anyone's ask is
told it is on already, nothing written); forget everything removes only a kept
yes, so a kept face-expressions or room-sounds no stays (told to the model
as `"kept as a no"`) and the forget never turns either on. The voice's
start and every progress write of setup's walk leave a kept no in place,
and a "no" in the walk keeps one where it would remove the file
([onboarding.md](onboarding.md), "Room sounds"). A no from before
the switch, whose file was removed (a walk's "no", or for seen activity
the app's mark beside no yes), is kept as a no once by pai-voice's start
with the switch on, and until its done mark `noticing-old-nos.done` is in
the consent folder every reader reads a missing file as no, so a person
who declined face expressions, room sounds or seen activity never reads as
on afterwards (the first builder's c7002724376 and c7003588081;
[onboarding.md](onboarding.md), "Room sounds"). The reset still removes
both files, a no too. The app's `consent.set` off keeps a no too, `"by":"app"`
(slice 6 of #7767), with the switch on and,
once the old nos are kept, with it off, as the app's desk noticing off
does; `consent.get` says a missing file as `true`, and `system.info`'s
`can` carries `defaults_on` only with both switches on
([cloud.md](cloud.md), "The two yeses from the app"). Body sounds are not under it.

**Only for a board with no slide.** Controls refuses `no-slide` only when the
pins file has a `privacy` section, and no pins file has one today. A slide
that is fitted but not declared (the product's hardware contract gives it
one on chip 1, line 9, `hardware-contract.md`) can't be detected here, and
`no-slide` on such a lamp ignores it. Set it only on a lamp with none fitted,
as lamp-4ace (`creature.md`).

**Ears doesn't check its own route.** An Ears set to `on` takes a `no_slide`
lease. That's safe: the voice makes one only on Controls' marker, which
needs `no-slide` in Controls and no `privacy` section.

**Rollback.** Builds before `no-slide` read it as off, in all three services.
Rolling back the binaries with the units unchanged is today's behaviour
exactly: the direct GPIO privacy worker, the original Ears loop (which does
not close MIC1 for privacy) and Controls with no privacy route. An older Ears
reading a no-slide lease finds it invalid (a permit with unknown physical
state, or an acquisition with no level) and stays closed.

Tests: `crates/controls/tests/it/no_slide.rs`, the no-slide tests in
`crates/voice/tests/it/privacy_controls.rs` and `privacy_pipeline.rs`,
`crates/msgs/tests/it/privacy.rs` and `controls.rs`, and Ears'
`a_no_slide_lease_opens_capture_and_expires_at_its_observation` and
`a_no_slide_observation_regression_is_refused`. The real worker's
`the_real_worker_with_no_slide_grants_from_its_controller_alone`
(`privacy_worker.rs`) runs on Linux only. No lamp was used.

## The switch in the lamp's health

With the switch attached, Controls sends a second item on `diagnostics`
beside its own report, once a second: `privacy switch`, from the switch's
own fresh reading (`privacy::Source::health`, the first builder on #2143).
Its message is `open` or `closed`. Until the switch has changed since
Controls started, it adds `, not moved since Controls started`, and
`changes` counts each change of the level read, so a lamp whose switch
never moves is noticed on `robot/health` and in `pai-health show`. Either
is well (`ok`): a still switch is not a fault, and a warning would mark the
whole lamp all day. A reading that can't be had is `warn`, `unknown:` with
its fault; Controls' own item already says the route is closed then.

## The switch's edges in the journal

Each change of the level Controls reads writes one journal line
(`privacy::EdgeLog`, #6543), so a slide test can tell a slide that never
closed from one that chattered:

```text
pai-controls: privacy slide closed, at_us 3500000, change 1, open for 2500 ms
```

The new level, the reading's `at_us`, the change's number since Controls
started (the same count as health's `changes`) and how long the level
before it lasted. Nothing else: no identity, no other data. The first
reading is no edge, a reading at the same level writes nothing, and an
unreadable reading leaves the last level as it was. A bouncing slide writes
a burst of lines a few ms apart. The burst is bounded: past 20 edge lines in
one second the rest are only counted, and once that second is over the next
reading writes `pai-controls: privacy slide: N more edges in the last
second, at_us …`. So chatter writes at most 20 edge lines and one count line
a second. The line changes nothing the switch does. Tests: `edge_log_tests`
in `crates/controls/src/privacy.rs`.

## Muted appearance and timing

During the quiet physical-mute wait a separate ring worker may show the V1
dark-red indication: a four-second breath with red 2–10 and green/blue zero.
It requires fresh physical LOW and matching denied owner authority. Software
mute alone, missing evidence and an open switch do not authorize that light.
It neither paints a listening cue nor grants capture. It shows only a verified
LOW: while the switch cannot be read (#795), as when Controls is lost, the
voice stays up with its microphones closed and the ring is dark, not red, as
the ring crate requires of unknown evidence. That is the decision: the first
builder's 13:50 on #795 took "stays up, closed" as the answer to their 10:08
ask, and the red breath means only a switch read closed. The existing active
ring
must have stopped first; a shutdown black-write receipt **and** process exit
are required before its replacement starts. SPI stays outside the privacy and
audio owner loops. See [service privacy](service-privacy.md).

**The person's look (#8696).** With `PAI_PRIVACY_LIGHT=on` the indication
is red (this breath, the default), a dimmer red (the same breath at red 1–4)
or off (dark), as the person chose in the app; see
[ring choreography](ring-choreography.md#the-persons-look-8696) for the frames,
the store and the fail safe to red. **Off changes only the light: the
microphones and the camera close the same.** The look is read only by the
indicator worker, after the ring's own guards; nothing on the mute's path
(Controls, the privacy worker and its lease, the capture gates, the
controller) reads it, which a source scan tests
(`nothing_on_the_mute_path_reads_the_privacy_look`). With Off the worker keeps
running dark, so its handoff to the next ring owner is the same in all three
looks, and the "microphone off at the switch" notice is still told.

The indicator never reads the bus itself (#795 review). One receive from the
bus passes over any number of messages it refuses, so a flood of them on
`voice/privacy` must not stand between the writer's Stop and expiry checks.
- A thread of its own, `LeaseWatch` (`privacy_bus.rs`), reads the lease every
  2 ms.
- The writer takes the last lease found, if still fresh at that moment, or
  the reader's failure. Its own Stop, Authority and expiry checks come first,
  as before.
- A refused message ends the reader once its receive returns: the receive
  itself passes over any number of refused messages before it does, so this
  is not at once, and that is why it runs on the watch's own thread. The
  writer then blanks and exits on that failure.
- Tests: `the_lease_watch_answers_at_once_through_refused_input_and_lets_a_lease_expire`
  (each answer under 5 ms during the flood, no lease past its freshness, the
  failure kept) and
  `stop_during_refused_input_on_the_lease_topic_is_served_at_once` (the
  writer's real step, Stop served in under 10 ms, nothing red written).
- **At its start the reader resyncs as the worker's fence does** (#1569 row
  45, Third's note on #2244). Until the voice's publisher finds its new
  socket, it reads the topic's kept lease, and a lease published in between
  reaches only that file. So before its first datagram, in its first second
  (`resyncs`), a lease may follow a gap and skip sequence numbers. Its
  session, controller, order, time and generation are checked as ever, and
  after either bound a gap ends it as before. Before this, the first
  datagram's gap ended it, so the writer blanked and the red was lost at the
  start. Tests:
  `the_lease_reader_resyncs_on_kept_leases_only_before_its_first_datagram_in_its_first_second`
  and, once a lease has come as a datagram, a gap ending it inside its first
  second: `after_a_datagram_a_gap_ends_the_lease_reader_inside_its_first_second`.

Design targets, not measured lamp results: actual line read to Controls
publication within 50 ms; accepted mute to both capture gates closed within
100 ms. Controls schedules line reads every 5 ms, publication at most every
20 ms or immediately on a level/fault change, and its selected owner loop at
1 ms. Ears and Voice privacy workers poll at 2 ms. Ordinary mute indication
also targets 100 ms, but follows verified active-runtime cleanup and process
startup. A look set with the slide closed (#8696) is followed within the
worker's 100 ms look at the file and one 2 ms step after the change helper
answers; the target from the app is about 1 s, the rest being the cloud's. A stalled writer can exhaust the shared 300 ms wait-cleanup grace;
incomplete indicator startup retains the existing three-second startup bound.
Forced exit or an unverified black write is a failure, never permission to
resume. In the muted wait an indicator failure with its black write verified
and its writer reaped keeps the wait muted and starts the writer once more,
then goes on with no light; one that comes with the service's stop, or at most
1 s before it, is the stop's, and the voice ends with 0 (#4332,
[pilot faults](pilot-faults.md)). The writer's last words, its black write and its Fault, are read
before each renewal is sent to it, and before a failed writer's Stop: on Linux
a send refused by its gone socket
empties the wait's own queue, so they are held first and the wait reads them
in order (`hold_events`, #5224). These bounds can exceed the normal indication target. Kernel I/O and
kill/wait are not hard realtime deadlines.

## First's lamp handoff

Third does not access or operate a lamp. The qualification PR and its log must
name the exact native ARM64 run, commit and Controls/Voice/Ears binary hashes.
Use those three artifacts together; Ring and Msgs are linked libraries. This
document does not itself authorize a deployment or claim a gate passed.

1. Run the new binaries for the off minute with the feature unset and the
   existing pins profile. Compare the ordinary voice, button, Ears topics and
   ring behavior with the installed baseline.
2. Stop Voice and Ears before enabling the Controls privacy reader, so Voice's
   old exclusive GPIO request is released. Add the explicit privacy section,
   select the switch in all three services, start Controls, then Voice and
   Ears. Keep First's rollback binaries/profile/unit copies.
3. At startup with LOW, observe `controls/state.privacy.muted=true`,
   `voice/privacy.permitted=false`, no MIC1/MIC2 capture handles and a red
   muted indication. HIGH requires new stable evidence, then a fresh runtime;
   neither software mute nor old held audio may be restored as permission.
4. While listening, thinking and speaking, toggle LOW. Record the physical
   switch edge, original acquisition, Voice receipt, MIC1 and MIC2 discard/drop,
   last newly forwarded capture sample, speaker silence and indicator write
   separately. Repeat cold, warm and rapid flips. Driver return/handle release
   is not an acoustic or optical measurement.
5. Stop Controls, withdraw its switch evidence, restart its publisher and
   interrupt the lease path. Both capture paths must close. Faults remain
   faults; recovery uses a fresh supervised runtime, not a cached HIGH.
   Confirm physical opening cannot clear a restored software mute.
6. Exercise missing/failed SPI and interrupted shutdown. No second ring writer
   may overlap the first; no listening readiness may appear from red/black
   presentation alone. Check that later normal capture starts with no old
   queued samples. Retain failures as well as successful repetitions.

The most likely lamp gaps are actual line polarity/wiring, the selected ALSA
device ownership, cold-process scheduling against the 50 ms freshness budget,
and indicator startup/cleanup latency. Pull-up means a disconnected switch
wire may resemble HIGH; this software does not establish electrical
fail-closed wiring or microphone power removal. First must establish those
physical facts separately. No lamp or acoustic result is asserted here.

## Faces kept with nothing asked

This switch closes the microphones and the camera; it does not decide whose face is kept. A face kept with nothing
asked (`PAI_FACE_NO_ASK=on`, off unless set) is biometric, and at the lamp is kept only with the speaker's own "I'm X"
proof, the face the eyes saw saying that line ([eyes.md](eyes.md), "A new face with nothing asked").
