//! Whether a face is speaking, from the five landmarks YuNet already gives
//! (#720): the eyes, the nose tip and the two corners of the mouth. No new
//! model, no picture kept: one number a look per face.
//!
//! The mouth's shape is its width over the distance between the eyes.
//! Moving, coming closer, turning, tilting and nodding leave it as it is
//! (a nod shortens what is up and down, and both are across); a speaking
//! mouth widens and narrows as the jaw opens and the lips round. The score
//! is how much it changes from one look to the next over the last
//! [`WINDOW_US`], less what the marks' own jitter explains, read from how much
//! the eye line bends from look to look, which neither head motion nor
//! speaking does.
//!
//! The mouth's drop below the eye line is not used: with these five points
//! a nod shortens it as the jaw opening lengthens it, and the nose tip,
//! which stands out from the face, barely moves under a nod at the tilt of
//! someone looking down at a lamp (about 25 degrees). YuNet has no lip
//! points, so the opening itself is not seen. On a small face the width's
//! change is about as much as the marks jitter, so a face whose eyes are
//! less than [`LEAST_EYES_PX`] apart, turned more than [`MOST_TURN_DEG`]
//! ([`STEADY_MOST_TURN_DEG`] for a meshed window with the switch),
//! too new, or with jittering marks is `unknown`, never `no`.
use lamp_msgs::{Speaking, SpeakingFrom, SpeakingState};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};

/// Where the eyes read whether to judge speaking. `on` only; with
/// `LAMP_BUS=on`, since it is published there.
pub const ENVIRONMENT: &str = "LAMP_EYES_SPEAKING";
/// With `LAMP_EYES_SPEAKING=on` too, `on` drops from a face's window the one
/// look whose eye distance is off its window's median by more than
/// [`OUTLIER_SHARE`] (a landmark misread, as one look at 14 px among 28 to
/// 33 px on lamp-52e6), instead of letting it void the window. Off: as before.
pub const OUTLIER_ENVIRONMENT: &str = "LAMP_EYES_SPEAKING_DROP_OUTLIER";
/// A look whose eye distance is this share or more off the window's median
/// is an outlier.
pub const OUTLIER_SHARE: f32 = 0.3;
/// The outliers a window may drop; one more and it is `unknown`.
pub const MOST_OUTLIERS: usize = 1;
/// With `LAMP_EYES_SPEAKING=on` too, `on` leaves out of the mesh's score every
/// look-to-look pair across which the lamp's head moved ([`Mouths::set_head_moved`])
/// or the eye distance jumped ([`MOST_EYES_STEP`]), and holds a window meshed on every look to [`LEAST_MESHED_EYES_PX`]
/// instead of [`LEAST_EYES_PX`] (#4558). Off: as before.
pub const STEADY_ENVIRONMENT: &str = "LAMP_EYES_SPEAKING_STEADY";
/// The camera's aim turning faster than this, in radians a second
/// (`full_look::aim_speeds`), is the head moving for the mesh's score. It is
/// the full look's own bar for a still head (25 counts a second, about 2
/// degrees a second, half a degree between two looks 250 ms apart): a still
/// taken under it is sharp, so the face in it is where it was.
pub const HEAD_MOVED_RADIANS_A_SECOND: f64 = crate::full_look::STILL_RADIANS_A_SECOND;
/// With [`STEADY_ENVIRONMENT`], the eye floor of a window the mesh read on
/// every look: the 24 px of [`LEAST_EYES_PX`] was set for the corners'
/// jitter, not the mesh's inner lips. To be confirmed by the 52e6 size
/// ladder on #4558.
pub const LEAST_MESHED_EYES_PX: f32 = 16.0;
/// With [`STEADY_ENVIRONMENT`], a look-to-look pair whose eye distance (in
/// the mesh's pixels) changes by more than this share of the smaller one is
/// left out of the mesh's score like a pair the head moved in: the detector's
/// box flipping between two fits on a still frame (about 8% of its width at
/// 17 px between the eyes, #4585) moves the mesh's crop and reads as lips. A
/// still large face varies about 1.2% look to look, and a face walking closer
/// less than 2%, so 5% leaves both in.
pub const MOST_EYES_STEP: f32 = 0.05;
/// With [`STEADY_ENVIRONMENT`] too, `on` skips a single still look whose eye
/// distance jumps past [`MOST_EYES_STEP`] from both its neighbours, they
/// agreeing within it, and pairs those two across it, instead of leaving
/// out both its pairs. A talking face at the desk steps its eye distance
/// past 5% on 61 to 71% of steps (lamp-52e6, 2 Nov, 17 to 28 px), mostly
/// one look at a time, so its window read `unknown` (`few_steady_pairs`,
/// 84 of 117 unread looks at about 19 px, #5522). A box that flips for one
/// look on a still face then pairs its fit with itself (#4585). Off: as before.
pub const SKIP_JUMP_ENVIRONMENT: &str = "LAMP_EYES_SPEAKING_SKIP_JUMP";
/// With [`STEADY_ENVIRONMENT`], the steady pairs a window with any pair left
/// out still needs to be judged; fewer and it is `unknown`. A talking face's
/// own landmarks step its eye distance past [`MOST_EYES_STEP`] on about 53% of
/// steps at 20 px between the eyes (median 1.0 px), a still face's on 5%, so
/// the earlier four (`LEAST_LOOKS - 1`) read most talking windows `unknown`.
/// In an offline replay of a lamp-52e6 run at about 20 px, two raised talking
/// windows read `yes` from 3 to 10 of 24 and 28 to 31 of 36 (one face), 7 to 56
/// and 39 to 66 (a mirror), and left 0 `yes` on all four still sets; one pair
/// let three single still pairs score above 0.015 (#4585).
pub const LEAST_HELD_PAIRS: usize = 2;
/// With [`STEADY_ENVIRONMENT`], the fewest pairs a window with pairs left out
/// scores `yes` over: its held pairs' squared steps are divided by at least
/// this many, so one jumpy pair of two held cannot carry the window (a lip
/// step of 0.022 scores 0.022 / sqrt(4) = 0.011, under [`MESH_SPEAKING_AT`]).
/// In an offline replay of the lamp-52e6 logs (matching the lamp's calls on
/// 133 of 133 fully logged looks), the whole window's pair count cost talking
/// windows (36 to 34 of 37, 38 to 35 of 74, 42 to 37 of 77); 4 kept the
/// held-pair counts and no still face read `yes` on any set. 3 gave the same
/// counts with a margin of only 0.0127 on that step (#4585).
pub const LEAST_HELD_PAIRS_YES: usize = 4;
/// With `LAMP_EYES_SPEAKING=on` too, `on` judges a window the mesh read on
/// every look by whether its lips opened and shut ([`lips`]) instead of the
/// look-to-look score: `yes` when at least [`LIPS_LEAST_OPEN`] fit looks read
/// `mouth_open` at [`LIPS_OPEN_AT`] or more and the lips crossed at least
/// once between that and [`LIPS_SHUT_AT`]; `no` otherwise; fewer than
/// [`LEAST_LOOKS`] fit looks `unknown` (`few_fit_looks`). A look is fit when
/// the face is turned no further than [`MOST_TURN_DEG`], its eyes are at least
/// [`LIPS_EYES_SHARE`] of the window's widest (a face turning or leaning away
/// shrinks them, and the mesh then misreads the lips), and, with
/// [`STEADY_ENVIRONMENT`], the head was still at it. The eye distance's steps
/// are not read: in the identity recordings of 2 to 4 Dec they stepped past
/// [`MOST_EYES_STEP`] on 30% of a talking face's steps and 41% of a silent
/// one's, so leaving those pairs out lost the lips' moves (by eye, 15 of 31
/// two-second stretches of talking read `yes`). A still face's lips stay on
/// one side, shut or resting open (a held smile, the #4585 box flipping
/// between two open readings), so they never cross. Off: as before
/// (scholes-P3, local; an offline replay only).
pub const LIPS_ENVIRONMENT: &str = "LAMP_EYES_SPEAKING_LIPS";
/// With [`LIPS_ENVIRONMENT`], the `mouth_open` at or under which the lips are
/// shut: closed lips read 0.001 to 0.005 on seated faces in the identity
/// recordings, open ones (teeth showing) 0.02 to 0.06.
pub const LIPS_SHUT_AT: f32 = 0.008;
/// With [`LIPS_ENVIRONMENT`], the `mouth_open` at or over which the lips are
/// open (teeth showing): a look's own reading, not the look-to-look score
/// [`MESH_SPEAKING_AT`] bars, so the two are tuned apart. The same 0.015 today:
/// open lips read 0.02 to 0.06 on seated faces, and a mouth resting at
/// 0.010 with the NPU mesh's drift against the CPU's (0.0011 to 0.0036,
/// docs/npu.md) stays under it.
pub const LIPS_OPEN_AT: f32 = 0.015;
/// With [`LIPS_ENVIRONMENT`], the fit looks that must read open for `yes`:
/// one alone is a single misread as often as a word.
pub const LIPS_LEAST_OPEN: usize = 2;
/// With [`LIPS_ENVIRONMENT`], the share of the window's widest eye distance a
/// look's must reach to be fit.
pub const LIPS_EYES_SHARE: f32 = 0.8;
/// With `LAMP_EYES_SPEAKING=on` too, `on` reads a face speaking only while
/// the voice hears a line (`voice/heard`, from its first words until
/// [`crate::mesh::AFTER_LINE_US`] after it is finished; the eyes are told by
/// [`Mouths::set_line_heard`]): with no line heard, a `yes` is `no`
/// ([`Reason::NotHeard`]). While one is heard, the mesh window is `yes` when
/// the look-to-look score says so or the lips opened and shut ([`lips`],
/// whether or not [`LIPS_ENVIRONMENT`] is on). A face that moves its mouth
/// in a quiet room (chewing, a smile, reading under its breath) is never
/// read speaking; a face speaking is caught by either read. Development
/// numbers on the downloaded sets, not the goal's live measure (#9157,
/// lamp-vision-evals `data/attention-climb-20261208`, counted in
/// `docs/verification/attention-20261208-10/heard-oneface/`): on the 2 to 4 Dec
/// desk recordings, talk caught 16 of 31 two-second stretches today, 28 of
/// 31 with this, and silent stretches read speaking 3 of 377 today, 0 with
/// this (the gate simulated 0.7 s late, as the voice's first words come). It
/// does not tell a listener's nods from talking while someone else speaks:
/// on AMI's held-out meetings silent stretches read speaking 334 of 3687
/// (9.1%) today, 595 (16.1%) with this. Off: as before.
pub const HEARD_ENVIRONMENT: &str = "LAMP_EYES_SPEAKING_HEARD";
/// With [`HEARD_ENVIRONMENT`] too (alone it is said once and changes
/// nothing), `on`: while the voice hears a line and exactly one face is near
/// enough to be someone at the lamp (`who::NEAR_ENOUGH`, 0.10 of the
/// picture tall; [`Mouths::set_alone`]), that face is read speaking
/// ([`Reason::OneFace`], `from` [`SpeakingFrom::Heard`]) when its window
/// passed every refusal the mesh read makes (turned, small, jitter, too few
/// looks, and with `LAMP_EYES_SPEAKING_STEADY` the head moving: the window
/// was judged on the mesh), its turn was measured and is at most
/// [`ONE_FACE_MOST_TURN_DEG`], and its mouth moved at least
/// [`ONE_FACE_LEAST_MOVEMENT`]. With two or more near faces, or none,
/// [`HEARD_ENVIRONMENT`]'s reading stands. It is made for a person's own
/// quiet room, where a line heard is most often the one person at the lamp.
/// Its `yes` is a guess from the voice, not a read of the lips, so it never
/// anchors `LAMP_REMEMBER_SPEAKER` (`bus_out`).
/// Development numbers (#9157, lamp-vision-evals
/// `data/attention-climb-20261208/oneface-v2.txt`, the replays as recorded,
/// counted in `docs/verification/attention-20261208-10/heard-oneface/`): on
/// the 2 to 4 Dec desk recordings, talk caught 30 of 31 two-second stretches
/// (28 of 31 with HEARD alone) and silent ones read speaking 0 of 377. **Its
/// risk is speech the lamp hears that is not the visible face's:** a TV, a
/// call on speaker, someone off camera. On AMI's held-out meetings, the
/// stand-in for it, a seated face silent while others speak is read
/// speaking in 1759 of its 3687 silent stretches (47.7%), against 595
/// (16.1%) with HEARD alone. An audio-visual speaker model (Light-ASD, #9827)
/// is the route for that case. Off: as before.
pub const ONE_FACE_ENVIRONMENT: &str = "LAMP_EYES_SPEAKING_ONE_FACE";
/// `on` exactly, with [`HEARD_ENVIRONMENT`] (development, the live attention
/// check, #9157): the climb's best rule so far, HEARD_SPAN exact with the
/// Light-ASD running-mean veto, live. While its line is open
/// ([`Mouths::set_span`], `mesh::Heard::span`: the voice's own line by its
/// speech marks, joined with the eyes' own spans with
/// `LAMP_EYES_SPEECH_OWN`), the one face
/// near enough to be at the lamp ([`Mouths::set_alone`]) is read speaking
/// (`from: heard`); with two or more, [`HEARD_ENVIRONMENT`]'s reading; with
/// no line open, `no`. A `yes` is `no` when that face's Light-ASD reads since
/// the line began average under [`SPAN_ASD_VETO`] (a face with no read yet is
/// not vetoed). It replaces Light-ASD's own verdict while on; the reads need
/// `LAMP_EYES_SPEAKING_ASD`'s parts all the same. With
/// `LAMP_EYES_SPEAKING_ASD=on` and no read to veto by, nothing would stop a
/// TV or a call reading as the one face: with no Light-ASD read started (no
/// head, a part missing), or its reads lost (`crate::asd::READS_LOST_AFTER_US`
/// of failing ones, none landing: lamp-npu without `asd_visual` or
/// `asd_audio`, or no sound for them while the voice's MFCC socket is not
/// connected), a look is read as without SPAN,
/// [`HEARD_ENVIRONMENT`]'s reading, and counted on the read's minute line;
/// SPAN reads again from the next read that lands.
pub const SPAN_ENVIRONMENT: &str = "LAMP_EYES_SPEAKING_SPAN";
/// [`SPAN_ENVIRONMENT`]'s veto: lossAV's logit for "speaking", the mean over
/// every frame of a face's reads since the line began. -1.75 is the bar the
/// climb picked on AMI's validation meetings (lamp-vision-evals
/// `attention-climb-20261208/RESULTS.md`, the veto's running mean).
pub const SPAN_ASD_VETO: f32 = -1.75;
/// `on` exactly, with [`SPAN_ENVIRONMENT`] (development, the live attention
/// check, #9157): once the line open at a look is more than
/// [`LONG_SPAN_AFTER_US`] old, a `yes` is also `no` when the face's last
/// Light-ASD read since the line began (its latest second, by this look,
/// at most `asd::LAST_READ_FRESH_US` old; none fresh, no such veto) averages under
/// [`LONG_SPAN_ASD_VETO`], beside the running mean's veto.
/// Office babble holds a line open for minutes, and the mean since it began
/// then stops vetoing. Re-scored offline on 9 Dec's two monitor runs (the
/// played wav standing in for the microphone, the spans before those in
/// force) with the reads as live (landing 0.5 to 1.5 s after their second,
/// at most `asd::LAST_READ_FRESH_US` old): with babble 10 dB under the talk,
/// the person's silent seconds read speaking 89-90% of the time without this
/// (295-299 of 332) and 17.5-23.2% with it (58-77), talk caught 82.5-87.7%
/// (188-200 of 228); with nothing mixed in, talk caught 192-199 of 228
/// seconds, against 195-200 without it (lamp-vision-evals
/// `attention-own-vad-20261209/causal/live-delay-fresh2.5.txt`; with the
/// spans in force, 59-78 of 332 against 328-329, counted in
/// `docs/verification/attention-20261208-10/span/`).
/// That re-score judges each second once, at its end, and its Light-ASD reads
/// are of the played sound, which has no babble: its false numbers are likely
/// optimistic. Off: as before.
pub const LONG_SPAN_ENVIRONMENT: &str = "LAMP_EYES_ASD_LONG_SPAN";
/// [`LONG_SPAN_ENVIRONMENT`]: a line older than this is a long one.
pub const LONG_SPAN_AFTER_US: u64 = 10_000_000;
/// [`LONG_SPAN_ENVIRONMENT`]'s bar on the last read's mean frame score.
pub const LONG_SPAN_ASD_VETO: f32 = -1.0;
/// `on` exactly, with [`SPAN_ENVIRONMENT`] (development, the live attention
/// check, #9157): while a line has no Light-ASD read of its own yet (a read
/// lands 0.5 to 1.5 s after its second), the one near face is judged on the
/// evidence of its own reads as it stood at its last look judged on reads
/// ([`crate::asd::Verdicts::evidence`]): when the newest of those reads ended
/// at most [`CARRY_US`] ago and they read at least [`CARRY_SOUND_US`] of its
/// sound, a mean under [`SPAN_ASD_VETO`] makes a `yes` `no` (reason
/// `asd_carried_veto`) until the line's own first read lands. Only that face's:
/// the evidence goes when the lone face changes, a second near face comes or
/// none is near, and when the camera closes (Light-ASD's verdicts cleared).
/// Speech the face was just vetoed for (a TV, a call on speaker, someone else
/// in the room) pauses and comes back as a new line, which without this reads
/// speaking until its first read lands. Re-scored offline on the monitor runs
/// with the lamp's own microphone (lamp-vision-evals
/// `data/attention-next-20261210/cv/carry-p3.txt`, kept in
/// `docs/verification/attention-20261208-10/carry/`), reads landing 1.0 s after
/// their second: in
/// 9 Dec's quiet room the silent face read speaking while others talk 4 of
/// 183 seconds against 12, talk caught 199 of 221 and the person's silent
/// seconds 24 of 324, both as without it; in the two office runs others' talk
/// 16 of 187 and 15 of 178 against 22 and 17, talk caught 169 and 189 of 222
/// against 169 and 190; on 10 Dec's quiet run, held out, others' talk 5 of 196 against
/// 11, talk caught 208 of 228 against 209. Off: as before.
pub const CARRY_ENVIRONMENT: &str = "LAMP_EYES_ASD_CARRY";
/// [`CARRY_ENVIRONMENT`]: how long after the end of the newest read behind
/// the face's evidence it still stands for a line with none; reads that
/// stop (lamp-npu gone) let it lapse, however many looks are made.
pub const CARRY_US: u64 = 8_000_000;
/// [`CARRY_ENVIRONMENT`]: how much of the face's sound the carried evidence
/// must have read: two seconds, the union of its reads' seconds; a short
/// line of the person's own is often vetoed on its one second.
pub const CARRY_SOUND_US: u64 = 2_000_000;
/// With [`ONE_FACE_ENVIRONMENT`], a mouth that moved less than this over its
/// window (the root mean square of its `mouth_open` steps between looks
/// whose eye distance did not jump past [`MOST_EYES_STEP`]) is not read
/// speaking. **It is not a test of a still mouth:** the mesh's own jitter at
/// the desk moves a silent face's mouth by 0.0023 at the median and 0.0138
/// at the 95th percentile, while a talking face's moves by only 0.0038 at
/// the median (the 2 to 4 Dec desk recordings, fit windows), and the NPU
/// mesh adds up to 0.0036 of drift. 0.002, just under the silent face's
/// median, leaves out 259 of 615 silent windows (42%) and 155 of 435
/// talking ones, and talk is still caught in 30 of 31 two-second stretches
/// (0.014, the silent face's 95th percentile, 28 of 31, no better than
/// HEARD alone; counted in `docs/verification/attention-20261208-10/heard-oneface/`).
pub const ONE_FACE_LEAST_MOVEMENT: f32 = 0.002;
/// With [`ONE_FACE_ENVIRONMENT`], a face turned further than this, or whose
/// turn was not measured, is not taken for the one speaking: the mesh read's
/// own limit with `LAMP_EYES_SPEAKING_STEADY` (`STEADY_MOST_TURN_DEG`).
pub const ONE_FACE_MOST_TURN_DEG: f32 = 40.0;
/// How far back a face's mouth is read: five to eight looks at the eyes'
/// pace while they follow a face (250 ms, up to 350 ms on a 10 fps camera,
/// `main.rs`). With `--steady-rate` a still face is looked at 500 to 600 ms
/// apart, four looks a window, under `LEAST_LOOKS`: in practice `unknown`
/// (docs/eyes.md).
pub const WINDOW_US: u64 = 2_000_000;
/// The looks a window needs before it says anything.
pub const LEAST_LOOKS: usize = 5;
/// Eyes closer than this, in the detector's pixels, have mouth corners whose
/// jitter is as large as the lips' movement. A window the mesh read on every
/// look counts it in the pixels the mesh saw ([`Mouths::set_mesh_scale`]):
/// with `--full-look` the frame at its own size, four times the detector's
/// at 1280 by 960, so a face seated at the desk (eyes about 20 detector
/// pixels apart, `unknown (small)` on every look before) is read.
pub const LEAST_EYES_PX: f32 = 24.0;
/// A face turned further than this hides one corner behind the other.
pub const MOST_TURN_DEG: f32 = 30.0;
/// With [`STEADY_ENVIRONMENT`], the turn a face in a window the mesh read on
/// every look may have and still be judged, instead of [`MOST_TURN_DEG`]
/// (a corners-only window keeps that): at 30 to 40 degrees the mesh still sees both
/// mouth corners well enough. In an offline replay of a lamp-52e6 run, talking
/// looks turned 32.5 to 38.7 degrees were lost to the 30, and five still looks
/// turned 32 to 39 degrees stayed `no` or `unknown` under 40 (#4585).
pub const STEADY_MOST_TURN_DEG: f32 = 40.0;
/// The eye line bending by more than this, in radians from one look to the
/// next (root mean square), is landmarks jittering, not a head.
pub const MOST_JITTER: f32 = 0.1;
/// The score, in eye distances a look, from which a mouth is speaking.
pub const SPEAKING_AT: f32 = 0.02;
/// With Face Mesh V2 read on every look of the window (`--mouth-model`,
/// #720): the score is how much `mouth_open` (the inner lips' gap over the
/// face's height) changes from one look to the next, and from this it is
/// speaking. On a recorded talking face cut as the lamp sees it (#1470,
/// 4 looks a second), 95% of 2 s windows of talk scored 0.015 or more, at
/// 26 and at 51 px between the eyes alike. A still silent face on the
/// lamp's camera is not measured yet: this bar is to be checked against it.
/// On lamp-52e6 (#3699) with the mouth cut from the 1280 by 960 look, a
/// screen face 110 px between the eyes (in the mesh's pixels) scored at most
/// 0.0123 still (233 looks) and over 0.015 in 237 of 257 looks talking, so the
/// bar is 0.015.
pub const MESH_SPEAKING_AT: f32 = 0.015;
/// The marks' own jitter moves the mouth's width, look to look, this share
/// of how much it bends the eye line (squared, from the geometry of the
/// four points: (4 + 4 x 0.8^2) / 12, with the mouth 0.8 eye distances wide).
const JITTER_TO_SHAPE: f32 = 0.55;
/// A face not seen for this long is forgotten.
const FORGET_US: u64 = 3_000_000;

/// Whether the environment asks for it.
pub fn from_environment() -> Option<Mouths> {
    (std::env::var(ENVIRONMENT).ok().as_deref() == Some("on")).then(|| Mouths {
        drop_outliers: std::env::var(OUTLIER_ENVIRONMENT).ok().as_deref() == Some("on"),
        steady: std::env::var(STEADY_ENVIRONMENT).ok().as_deref() == Some("on"),
        skip_jump: std::env::var(SKIP_JUMP_ENVIRONMENT).ok().as_deref() == Some("on"),
        lips: std::env::var(LIPS_ENVIRONMENT).ok().as_deref() == Some("on"),
        heard: std::env::var(HEARD_ENVIRONMENT).ok().as_deref() == Some("on"),
        one_face: std::env::var(HEARD_ENVIRONMENT).ok().as_deref() == Some("on")
            && std::env::var(ONE_FACE_ENVIRONMENT).ok().as_deref() == Some("on"),
        span: std::env::var(HEARD_ENVIRONMENT).ok().as_deref() == Some("on")
            && std::env::var(SPAN_ENVIRONMENT).ok().as_deref() == Some("on"),
        long_span: std::env::var(LONG_SPAN_ENVIRONMENT).ok().as_deref() == Some("on"),
        carry: std::env::var(CARRY_ENVIRONMENT).ok().as_deref() == Some("on"),
        span_needs_asd: crate::asd::on(),
        ..Mouths::default()
    })
}

/// Whether `body/joint_states` says the camera's aim is turning faster than
/// [`HEAD_MOVED_RADIANS_A_SECOND`]; a joint whose speed is not said is still.
pub fn head_moved(joints: &lamp_msgs::JointState) -> bool {
    crate::full_look::aim_speeds(joints)
        .iter()
        .any(|turning| turning.abs() > HEAD_MOVED_RADIANS_A_SECOND)
}

/// How long [`JointHistory`] keeps the body's joint readings: well past
/// [`crate::full_look::FRESH_MS`] on either side of a frame's capture, with
/// a frame up to a few hundred ms old at its look.
pub const JOINT_HISTORY_MS: u64 = 1_000;

/// How often the loop reads `body/joint_states` for [`JointHistory`]: half
/// the body's 80 ms period, so every reading is still caught, rather than
/// on each loop pass (about every 5 ms, 47 to 70% of a core on lamp-52e6).
pub const JOINT_READ_EVERY_US: u64 = 40_000;

/// The body's recent `body/joint_states` readings, each its bus stamp and
/// whether the head moved ([`head_moved`]), filled at most every
/// [`JOINT_READ_EVERY_US`] ([`JointHistory::read_due`]), so a look
/// judges motion at its frame's capture from the reading nearest it, not
/// only the newest one (#4558).
#[derive(Debug, Default)]
pub struct JointHistory {
    readings: VecDeque<(u64, bool)>,
    read_at_us: Option<u64>,
}

impl JointHistory {
    /// Whether the loop should read the joints now, at monotonic `now_us`:
    /// at most once every [`JOINT_READ_EVERY_US`].
    pub fn read_due(&mut self, now_us: u64) -> bool {
        if self
            .read_at_us
            .is_some_and(|at| now_us.saturating_sub(at) < JOINT_READ_EVERY_US)
        {
            return false;
        }
        self.read_at_us = Some(now_us);
        true
    }

    /// Keeps a reading stamped `at_unix_ms` (an expired one says nothing and
    /// is not kept; the same stamp again is the same reading; one older than
    /// the newest means the clock went back, and starts again), and lets go
    /// of those more than [`JOINT_HISTORY_MS`] older than the newest.
    pub fn push(&mut self, joints: &lamp_msgs::JointState, at_unix_ms: u64, expired: bool) {
        match self.readings.back() {
            _ if expired => return,
            Some(last) if last.0 == at_unix_ms => return,
            Some(last) if last.0 > at_unix_ms => self.readings.clear(),
            _ => {}
        }
        self.readings.push_back((at_unix_ms, head_moved(joints)));
        while self
            .readings
            .front()
            .is_some_and(|first| at_unix_ms - first.0 > JOINT_HISTORY_MS)
        {
            self.readings.pop_front();
        }
    }

    /// [`head_moved`] at a frame captured at `frame_unix_ms`, from the
    /// reading nearest the capture, before or after it. None within
    /// [`crate::full_look::FRESH_MS`] of the capture says nothing of that
    /// frame: `None`, the head's motion unknown.
    pub fn head_moved_at(&self, frame_unix_ms: u64) -> Option<bool> {
        self.readings
            .iter()
            .map(|(at, moved)| (at.abs_diff(frame_unix_ms), *moved))
            .filter(|(off, _)| *off <= crate::full_look::FRESH_MS)
            .min_by_key(|(off, _)| *off)
            .map(|(_, moved)| moved)
    }
}

/// The mouth's width over the distance between the eyes, that distance in
/// pixels, and the eye line's angle. `None` if the eyes sit on one point.
pub fn shape(marks: &[(f32, f32); 5]) -> Option<(f32, f32, f32)> {
    let (eye, other, left, right) = (marks[0], marks[1], marks[3], marks[4]);
    let eyes = (other.0 - eye.0).hypot(other.1 - eye.1);
    if !eyes.is_finite() || eyes < 1e-3 {
        return None;
    }
    let width = (right.0 - left.0).hypot(right.1 - left.1) / eyes;
    Some((width, eyes, (other.1 - eye.1).atan2(other.0 - eye.0)))
}

/// [`LIPS_ENVIRONMENT`]: over a meshed window's fit looks, whether the lips
/// opened and shut, and how far apart its widest and narrowest `mouth_open`
/// were (the score); `None` with fewer than [`LEAST_LOOKS`] fit looks.
fn lips(looks: &[Look], steady: bool) -> Option<(SpeakingState, f32)> {
    let widest = looks.iter().map(|look| look.5).fold(0.0, f32::max);
    let gaps: Vec<f32> = looks
        .iter()
        .filter(|look| {
            look.7.is_some_and(|turn| turn <= MOST_TURN_DEG)
                && look.5 >= LIPS_EYES_SHARE * widest
                && !(steady && look.6)
        })
        .filter_map(|look| look.4)
        .collect();
    if gaps.len() < LEAST_LOOKS {
        return None;
    }
    let opened = gaps.iter().filter(|&&gap| gap >= LIPS_OPEN_AT).count();
    // Each change between open and shut, in the order seen; a reading
    // between the two bars leaves the side as it was.
    let mut side = None;
    let mut crossed = 0;
    for &gap in &gaps {
        let open = if gap >= LIPS_OPEN_AT {
            Some(true)
        } else if gap <= LIPS_SHUT_AT {
            Some(false)
        } else {
            None
        };
        if let Some(open) = open {
            crossed += usize::from(side.is_some_and(|was| was != open));
            side = Some(open);
        }
    }
    let (least, most) = gaps
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(least, most), &gap| {
            (least.min(gap), most.max(gap))
        });
    let state = if opened >= LIPS_LEAST_OPEN && crossed >= 1 {
        SpeakingState::Yes
    } else {
        SpeakingState::No
    };
    Some((state, most - least))
}

/// One look of a face, as [`Mouth::looks`] holds it.
type Look = (u64, f32, f32, f32, Option<f32>, f32, bool, Option<f32>);

#[derive(Debug)]
struct Mouth {
    /// When, the shape, the eye distance in pixels, the eye line's angle,
    /// the mesh's `mouth_open`, if it was read, and the eye distance in the
    /// pixels the mesh saw (the detector's when it was not read), whether
    /// the head moved at that look ([`Mouths::set_head_moved`]), and how far
    /// the face was turned, if that was measured.
    looks: VecDeque<Look>,
    /// The eye line's squared bend, averaged over this face's looks (about
    /// the last ten): its jitter at rest, steadier than one window's.
    rest: Option<f32>,
}

/// Each face's recent mouth, by its passing id.
#[derive(Debug, Default)]
pub struct Mouths {
    faces: HashMap<u32, Mouth>,
    /// [`OUTLIER_ENVIRONMENT`].
    drop_outliers: bool,
    /// [`Mouths::set_mesh_scale`]; `None` is 1.
    mesh_scale: Option<f32>,
    /// [`STEADY_ENVIRONMENT`].
    steady: bool,
    /// [`SKIP_JUMP_ENVIRONMENT`], read only with `steady`.
    skip_jump: bool,
    /// [`LIPS_ENVIRONMENT`].
    lips: bool,
    /// [`HEARD_ENVIRONMENT`].
    heard: bool,
    /// [`Mouths::set_line_heard`]: whether the voice hears a line at this look.
    line_heard: bool,
    /// [`ONE_FACE_ENVIRONMENT`], only with `heard`.
    one_face: bool,
    /// [`Mouths::set_alone`]: the one face near enough to be someone at the
    /// lamp at this look, if exactly one is.
    alone: Option<u32>,
    /// [`Mouths::set_asd`]: Light-ASD's verdicts (`LAMP_EYES_SPEAKING_ASD`,
    /// [`crate::asd`]), read only with `heard` while a line is heard.
    asd: Option<std::sync::Arc<crate::asd::Verdicts>>,
    /// [`SPAN_ENVIRONMENT`], only with `heard`.
    span: bool,
    /// `LAMP_EYES_SPEAKING_ASD=on`: SPAN needs Light-ASD's reads, and is
    /// read as without it with none ([`Mouths::span_reads_lost`]).
    span_needs_asd: bool,
    /// [`LONG_SPAN_ENVIRONMENT`], read only with `span`.
    long_span: bool,
    /// [`CARRY_ENVIRONMENT`], read only with `span`.
    carry: bool,
    /// With [`CARRY_ENVIRONMENT`]: the lone face's own Light-ASD evidence at
    /// its last look judged on reads, with its id and how many times the
    /// verdicts had been cleared then ([`crate::asd::Verdicts::cleared`]).
    judged: Option<(u32, crate::asd::Evidence, u64)>,
    /// [`Mouths::set_span`]: when the voice's line open at this look began.
    span_began: Option<u64>,
    /// [`Mouths::set_head_moved`].
    head_moved: bool,
    /// [`Mouths::set_head_moved`]: the head as read at this look's frame and
    /// that frame's age at the look, for the diagnostic; `None` until set.
    head_at_frame: Option<(HeadAtFrame, u64)>,
}

/// The head at a look's frame, as [`Mouths::set_head_moved`] was told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HeadAtFrame {
    Moving,
    Still,
    /// No joint reading within [`crate::full_look::FRESH_MS`] of the capture:
    /// taken as moving.
    Unknown,
}

const UNKNOWN: Speaking = Speaking {
    state: SpeakingState::Unknown,
    score: 0.0,
    from: None,
};

/// The branch that returned this decision. Earlier gates take precedence;
/// a metric that was not reached remains null rather than being recomputed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    InvalidEyes,
    TurnUnavailable,
    Turned,
    Small,
    /// More looks off the window's median eye distance than it may drop
    /// (`LAMP_EYES_SPEAKING_DROP_OUTLIER`).
    Outliers,
    TooFewLooks,
    Jitter,
    /// With `LAMP_EYES_SPEAKING_STEADY`: too few steady pairs left in a
    /// window with pairs left out to judge it, or to say `yes`
    /// ([`LEAST_HELD_PAIRS`]).
    FewSteadyPairs,
    /// With `LAMP_EYES_SPEAKING_LIPS`: fewer than [`LEAST_LOOKS`] looks in
    /// the window fit to read the lips by ([`LIPS_ENVIRONMENT`]).
    FewFitLooks,
    Mesh,
    Corners,
    /// With `LAMP_EYES_SPEAKING_HEARD`: the window read `yes`, but the voice
    /// heard no line ([`HEARD_ENVIRONMENT`]), so it is `no`.
    NotHeard,
    /// With `LAMP_EYES_SPEAKING_ONE_FACE`: the one face near enough to be at
    /// the lamp while a line is heard, its mouth not still and it not turned
    /// away, is read `yes` ([`ONE_FACE_ENVIRONMENT`]).
    OneFace,
    /// With `LAMP_EYES_SPEAKING_ASD`: while a line is heard, Light-ASD's
    /// verdict for this face's last second decides ([`crate::asd`]).
    Asd,
    /// With `LAMP_EYES_SPEAKING_SPAN`: the one face near enough to be at the
    /// lamp while the voice's line is open is read `yes` ([`SPAN_ENVIRONMENT`]).
    Span,
    /// With `LAMP_EYES_SPEAKING_SPAN`: a `yes` the face's Light-ASD reads since
    /// the line began vetoed ([`SPAN_ASD_VETO`]).
    AsdVeto,
    /// With `LAMP_EYES_ASD_LONG_SPAN` too: a `yes` in a line over
    /// [`LONG_SPAN_AFTER_US`] old that the face's last read vetoed
    /// ([`LONG_SPAN_ASD_VETO`]).
    AsdLongSpanVeto,
    /// With `LAMP_EYES_ASD_CARRY` too: a `yes` in a line with no read of its
    /// own yet that the one near face's mean at its last look judged on
    /// reads vetoed ([`CARRY_ENVIRONMENT`]).
    AsdCarriedVeto,
}

/// Numeric, ephemeral diagnostics only: no face id, marks, image or name.
#[derive(Clone, Debug, Serialize)]
pub struct MouthDiagnostic {
    /// This look's, in the detector's pixels.
    pub eyes_px: Option<f32>,
    /// What [`LEAST_EYES_PX`] was held to: in the mesh's pixels for a window
    /// meshed on every look, else the detector's.
    pub window_mean_eyes_px: Option<f32>,
    pub window_looks: Option<usize>,
    pub window_span_us: Option<u64>,
    pub turn_deg: Option<f32>,
    pub jitter_rad: Option<f32>,
    pub reason: Reason,
    pub mesh_current: bool,
    pub mesh_window_looks: Option<usize>,
    pub mouth_open: Option<f32>,
    /// This valid look begins a new window; invalid looks never claim a reset.
    pub window_reset: bool,
    pub speaking: Speaking,
    /// With [`STEADY_ENVIRONMENT`], how old this look's frame was at the
    /// look, and the head as read at its capture; absent without it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_age_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<HeadAtFrame>,
}

/// A look's diagnostic before the judge fills it in.
fn blank_diagnostic(
    turn_deg: Option<f32>,
    open: Option<f32>,
    head_at_frame: Option<(HeadAtFrame, u64)>,
) -> MouthDiagnostic {
    MouthDiagnostic {
        eyes_px: None,
        window_mean_eyes_px: None,
        window_looks: None,
        window_span_us: None,
        turn_deg,
        jitter_rad: None,
        reason: Reason::InvalidEyes,
        mesh_current: open.is_some(),
        mesh_window_looks: None,
        mouth_open: open,
        window_reset: false,
        speaking: UNKNOWN,
        frame_age_ms: head_at_frame.map(|(_, age)| age),
        head: head_at_frame.map(|(head, _)| head),
    }
}

impl Mouths {
    /// The frame's pixels the mesh read this look's mouths from, per
    /// detector pixel: 1 (as without it) unless the mouth is cut from the
    /// frame at its own size (`--full-look`, `mesh::crop_full`), then the
    /// frame's width over the picture's. Set once a look, before its faces
    /// are judged.
    pub fn set_mesh_scale(&mut self, scale: f32) {
        self.mesh_scale = Some(scale);
    }

    /// Whether the lamp's head was moving at this look ([`head_moved_at`]).
    /// Set once a look, before its faces are judged; read only with
    /// [`STEADY_ENVIRONMENT`]. Unknown (`None`) is taken as moving, so that
    /// look's pairs are left out: a stalled joint stream or a frame older
    /// than its reading may hide a blurred look.
    /// `frame_age_ms` is how old the frame was at the look, for the
    /// diagnostic only.
    /// For other modules' tests: HEARD on (and ONE_FACE if asked), STEADY on.
    #[cfg(test)]
    pub(crate) fn heard_for_tests(one_face: bool) -> Self {
        Self {
            steady: true,
            heard: true,
            one_face,
            ..Self::default()
        }
    }

    /// [`HEARD_ENVIRONMENT`] and [`ONE_FACE_ENVIRONMENT`] off: the eyes
    /// could not read `voice/heard`, so the read is as without them.
    pub fn drop_heard(&mut self) {
        self.heard = false;
        self.one_face = false;
        self.span = false;
    }

    /// [`SPAN_ENVIRONMENT`] off: its line can't be read (`voice/activity`), so
    /// [`HEARD_ENVIRONMENT`]'s reading stands, never `no` for want of a line.
    pub fn drop_span(&mut self) {
        self.span = false;
    }

    /// [`HEARD_ENVIRONMENT`]: whether the voice hears a line at this look
    /// (`mesh::Heard::speech`). Read only with the switch on.
    pub fn set_line_heard(&mut self, heard: bool) {
        self.line_heard = heard;
    }

    /// [`ONE_FACE_ENVIRONMENT`]: the id of the one face near enough to be
    /// someone at the lamp at this look (`who::NEAR_ENOUGH` tall), or `None`
    /// when there is none or more than one. Set once a look, before its
    /// faces are judged; read only with the switch on.
    /// [`SPAN_ENVIRONMENT`]: when the voice's line open at this look began, if
    /// one is (`mesh::Heard::span`).
    pub fn set_span(&mut self, began: Option<u64>) {
        self.span_began = began;
    }

    pub fn set_alone(&mut self, id: Option<u32>) {
        // CARRY's evidence is the lone face's only: it goes when that face
        // changes, a second near face comes or none is near.
        if id.is_none() || id != self.alone {
            self.judged = None;
        }
        self.alone = id;
    }

    /// `LAMP_EYES_SPEAKING_ASD`: Light-ASD's verdicts, which decide a face
    /// while a line is heard and its last second's verdict stands
    /// ([`crate::asd::FRESH_US`]); with none, [`HEARD_ENVIRONMENT`]'s
    /// reading (and [`ONE_FACE_ENVIRONMENT`]'s) as without it. Read only
    /// with [`HEARD_ENVIRONMENT`] on.
    pub fn set_asd(&mut self, verdicts: std::sync::Arc<crate::asd::Verdicts>) {
        self.asd = Some(verdicts);
    }

    /// How much the face `id`'s mouth moved over its window: the root mean
    /// square of `mouth_open`'s steps between looks next to each other whose
    /// eye distance did not jump past [`MOST_EYES_STEP`], 0 with no such
    /// pair. `None` unless the mesh read every look of the window.
    fn movement(&self, id: u32) -> Option<f32> {
        let looks = &self.faces.get(&id)?.looks;
        if looks.is_empty() || looks.iter().any(|look| look.4.is_none()) {
            return None;
        }
        let steps: Vec<f32> = looks
            .iter()
            .zip(looks.iter().skip(1))
            .filter(|(a, b)| (b.2 - a.2).abs() <= MOST_EYES_STEP * a.2.min(b.2))
            .filter_map(|(a, b)| Some(b.4? - a.4?))
            .collect();
        if steps.is_empty() {
            return Some(0.0);
        }
        Some((steps.iter().map(|step| step.powi(2)).sum::<f32>() / steps.len() as f32).sqrt())
    }

    pub fn set_head_moved(&mut self, moved: Option<bool>, frame_age_ms: u64) {
        self.head_moved = moved.unwrap_or(true);
        let head = match moved {
            Some(true) => HeadAtFrame::Moving,
            Some(false) => HeadAtFrame::Still,
            None => HeadAtFrame::Unknown,
        };
        self.head_at_frame = Some((head, frame_age_ms));
    }

    /// This look of the face `id`: its marks in the detector's pixels, how
    /// far it is turned, in degrees, if that was measured, and how open the
    /// mesh read its mouth, if it was read ([`MESH_SPEAKING_AT`]).
    pub fn judge(
        &mut self,
        id: u32,
        marks: &[(f32, f32); 5],
        turn_deg: Option<f32>,
        open: Option<f32>,
        now_us: u64,
    ) -> Speaking {
        self.judge_observed(id, marks, turn_deg, open, now_us, None)
    }

    /// The same state transition and gates as `judge`, with an opt-in record.
    pub fn judge_with_diagnostics(
        &mut self,
        id: u32,
        marks: &[(f32, f32); 5],
        turn_deg: Option<f32>,
        open: Option<f32>,
        now_us: u64,
    ) -> (Speaking, MouthDiagnostic) {
        let mut diagnostic = blank_diagnostic(turn_deg, open, self.head_at_frame);
        let result = self.judge_observed(id, marks, turn_deg, open, now_us, Some(&mut diagnostic));
        diagnostic.speaking = result;
        (result, diagnostic)
    }

    fn judge_observed(
        &mut self,
        id: u32,
        marks: &[(f32, f32); 5],
        turn_deg: Option<f32>,
        open: Option<f32>,
        now_us: u64,
        diagnostic: Option<&mut MouthDiagnostic>,
    ) -> Speaking {
        // The window's own verdict, and why: ONE_FACE needs the reason even
        // when no diagnostic is asked for.
        let mut scratch = None;
        let detail: &mut MouthDiagnostic = match diagnostic {
            Some(detail) => detail,
            None => scratch.insert(blank_diagnostic(turn_deg, open, None)),
        };
        let speaking = self.judge_window(id, marks, turn_deg, open, now_us, Some(&mut *detail));
        // With SPAN (and HEARD): the voice's line by its speech marks, the one
        // near face, and Light-ASD's running mean as a veto, before any other;
        // with Light-ASD asked and no read to veto by, as without SPAN.
        if self.span && self.heard {
            if !self.span_reads_lost() {
                return self.judge_span(id, speaking, now_us, detail);
            }
            if let Some(asd) = self.asd.as_ref() {
                asd.span_fell_back();
            }
        }
        // With ASD (and HEARD), while a line is heard Light-ASD's verdict for
        // this face's last read decides, when it has one that stands.
        if self.heard
            && self.line_heard
            && let Some(verdict) = self.asd.as_ref().and_then(|asd| asd.of(id, now_us))
        {
            detail.reason = Reason::Asd;
            return Speaking {
                state: if verdict.yes {
                    SpeakingState::Yes
                } else {
                    SpeakingState::No
                },
                score: verdict.share,
                from: None,
            };
        }
        // With ONE_FACE (and HEARD), while a line is heard the one face near
        // enough to be at the lamp is the one speaking, when its window was
        // judged on the mesh (every refusal passed), its turn was measured
        // and is within the limit, and its mouth moved; with two or more,
        // HEARD's reading stands. Its `yes` comes from the voice
        // (`SpeakingFrom::Heard`), never from the lips.
        if self.one_face
            && self.heard
            && self.line_heard
            && speaking.state != SpeakingState::Yes
            && detail.reason == Reason::Mesh
            && self.alone == Some(id)
            && turn_deg.is_some_and(|degrees| degrees <= ONE_FACE_MOST_TURN_DEG)
            && let Some(moved) = self.movement(id)
            && moved >= ONE_FACE_LEAST_MOVEMENT
        {
            detail.reason = Reason::OneFace;
            return Speaking {
                state: SpeakingState::Yes,
                score: moved,
                from: Some(SpeakingFrom::Heard),
            };
        }
        // With HEARD, a face is read speaking only while the voice hears a
        // line: with none heard, a `yes` is `no`, whichever read gave it.
        if self.heard && !self.line_heard && speaking.state == SpeakingState::Yes {
            detail.reason = Reason::NotHeard;
            return Speaking {
                state: SpeakingState::No,
                ..speaking
            };
        }
        speaking
    }

    /// Whether SPAN has no Light-ASD read to veto by, with
    /// `LAMP_EYES_SPEAKING_ASD=on`: none started (no head, a part missing)
    /// or its reads lost (`crate::asd::Verdicts::reads_lost`).
    fn span_reads_lost(&self) -> bool {
        match self.asd.as_ref() {
            Some(asd) => asd.reads_lost(),
            None => self.span_needs_asd,
        }
    }

    /// [`SPAN_ENVIRONMENT`]'s reading of face `id`, `window` being its window's
    /// own verdict.
    fn judge_span(
        &mut self,
        id: u32,
        window: Speaking,
        now_us: u64,
        detail: &mut MouthDiagnostic,
    ) -> Speaking {
        let Some(began) = self.span_began else {
            detail.reason = Reason::NotHeard;
            return Speaking {
                state: SpeakingState::No,
                ..window
            };
        };
        let mut said = if self.alone == Some(id) {
            detail.reason = Reason::Span;
            Speaking {
                state: SpeakingState::Yes,
                from: Some(SpeakingFrom::Heard),
                ..window
            }
        } else if !self.line_heard && window.state == SpeakingState::Yes {
            detail.reason = Reason::NotHeard;
            Speaking {
                state: SpeakingState::No,
                ..window
            }
        } else {
            window
        };
        // The one near face's veto pools every id's reads since the line
        // began (a track lost and found again mid-line keeps the line's
        // mean, as the climb's mirror read one near face whatever its id);
        // with two or more, the face's own.
        let alone = self.alone == Some(id);
        let mean = self.asd.as_ref().and_then(|asd| {
            if alone {
                asd.running_mean_any(began, now_us)
            } else {
                asd.running_mean(id, began, now_us)
            }
        });
        if said.state == SpeakingState::Yes
            && let Some(mean) = mean
            && mean < SPAN_ASD_VETO
        {
            detail.reason = Reason::AsdVeto;
            said.state = SpeakingState::No;
        }
        // With CARRY: a line with no read of its own yet (others' speech that
        // paused and came back) is judged on the lone face's own evidence at
        // its last look judged on reads, if its newest read is recent, it read
        // enough of the face's sound, and nothing was cleared since.
        if self.carry
            && alone
            && let Some(asd) = self.asd.as_ref()
        {
            let cleared = asd.cleared();
            if self.judged.is_some_and(|(_, _, then)| then != cleared) {
                self.judged = None;
            }
            if mean.is_some() {
                self.judged = asd
                    .evidence(id, began, now_us)
                    .map(|evidence| (id, evidence, cleared));
            } else if said.state == SpeakingState::Yes
                && let Some((face, evidence, _)) = self.judged
                && face == id
                && now_us.saturating_sub(evidence.newest_us) <= CARRY_US
                && evidence.sound_us >= CARRY_SOUND_US
                && evidence.mean < SPAN_ASD_VETO
            {
                detail.reason = Reason::AsdCarriedVeto;
                said.state = SpeakingState::No;
            }
        }
        // With LONG_SPAN: a line held open past 10 s (babble keeps it open,
        // and the mean since it began then stops vetoing) is also judged on
        // the face's last read, pooled for the one near face as the mean is.
        if self.long_span
            && said.state == SpeakingState::Yes
            && now_us.saturating_sub(began) > LONG_SPAN_AFTER_US
            && let Some(last) = self.asd.as_ref().and_then(|asd| {
                if self.alone == Some(id) {
                    asd.last_read_any(began, now_us)
                } else {
                    asd.last_read(id, began, now_us)
                }
            })
            && last < LONG_SPAN_ASD_VETO
        {
            detail.reason = Reason::AsdLongSpanVeto;
            said.state = SpeakingState::No;
        }
        said
    }

    fn judge_window(
        &mut self,
        id: u32,
        marks: &[(f32, f32); 5],
        turn_deg: Option<f32>,
        open: Option<f32>,
        now_us: u64,
        mut diagnostic: Option<&mut MouthDiagnostic>,
    ) -> Speaking {
        self.faces.retain(|_, mouth| {
            mouth
                .looks
                .back()
                .is_some_and(|last| now_us.saturating_sub(last.0) <= FORGET_US)
        });
        let Some((shape, eyes, angle)) = shape(marks) else {
            return UNKNOWN;
        };
        let mouth = self.faces.entry(id).or_insert(Mouth {
            looks: VecDeque::new(),
            rest: None,
        });
        let mesh_eyes = open.map_or(eyes, |_| eyes * self.mesh_scale.unwrap_or(1.0));
        mouth.looks.push_back((
            now_us,
            shape,
            eyes,
            angle,
            open,
            mesh_eyes,
            self.head_moved,
            turn_deg,
        ));
        while mouth
            .looks
            .front()
            .is_some_and(|first| now_us.saturating_sub(first.0) > WINDOW_US)
        {
            mouth.looks.pop_front();
        }
        // With the switch, a look whose eye distance is off the window's
        // median by OUTLIER_SHARE or more is left out; off, none is.
        let median = self.drop_outliers.then(|| {
            let mut eyes: Vec<f32> = mouth.looks.iter().map(|look| look.2).collect();
            eyes.sort_by(f32::total_cmp);
            eyes[eyes.len() / 2]
        });
        // In window order, a dropped look left as a gap: movement is only
        // measured between looks that were next to each other, never joined
        // across a dropped one as if 500 ms were one 250 ms step.
        let kept: Vec<_> = mouth
            .looks
            .iter()
            .map(|&look| {
                median
                    .is_none_or(|m| (look.2 - m).abs() < OUTLIER_SHARE * m)
                    .then_some(look)
            })
            .collect();
        let looks: Vec<_> = kept.iter().flatten().copied().collect();
        let outliers = mouth.looks.len() - looks.len();
        // A window the mesh read on every look is judged by the mesh, so
        // its eyes are counted in the pixels the mesh saw; any other, by the
        // corners, in the detector's.
        let all_meshed = looks.iter().all(|look| look.4.is_some());
        // The mesh sees both mouth corners further round than the corners
        // themselves do, so only a meshed window takes the wider turn.
        let most_turn = if self.steady && all_meshed {
            STEADY_MOST_TURN_DEG
        } else {
            MOST_TURN_DEG
        };
        let turned = turn_deg.is_none_or(|degrees| degrees > most_turn);
        let mean_eyes = looks
            .iter()
            .map(|look| if all_meshed { look.5 } else { look.2 })
            .sum::<f32>()
            / (looks.len().max(1) as f32);
        let least_eyes = if self.steady && all_meshed {
            LEAST_MESHED_EYES_PX
        } else {
            LEAST_EYES_PX
        };
        let small = mean_eyes < least_eyes;
        if let Some(detail) = diagnostic.as_deref_mut() {
            detail.eyes_px = Some(eyes);
            detail.window_mean_eyes_px = Some(mean_eyes);
            detail.window_looks = Some(mouth.looks.len());
            detail.window_span_us =
                Some(now_us.saturating_sub(mouth.looks.front().map_or(now_us, |look| look.0)));
            detail.window_reset = mouth.looks.len() == 1;
            detail.mesh_window_looks = Some(looks.iter().filter(|look| look.4.is_some()).count());
        }
        let refusal = if turned {
            Some(if turn_deg.is_none() {
                Reason::TurnUnavailable
            } else {
                Reason::Turned
            })
        } else if small {
            Some(Reason::Small)
        } else if outliers > MOST_OUTLIERS {
            Some(Reason::Outliers)
        } else if looks.len() < LEAST_LOOKS {
            Some(Reason::TooFewLooks)
        } else {
            None
        };
        if let Some(reason) = refusal {
            if let Some(detail) = diagnostic {
                detail.reason = reason;
            }
            return UNKNOWN;
        }
        let pairs: Vec<_> = kept
            .windows(2)
            .filter_map(|two| Some((two[0]?, two[1]?)))
            .collect();
        let steps = pairs.len().max(1) as f32;
        // How much the eye line bends from look to look: turning, nodding
        // and coming closer leave its angle as it is, a tilting head bends
        // it only slowly, and speaking does not move the eyes, so this is
        // the marks' own jitter, in this window.
        let bends: Vec<_> = kept
            .windows(3)
            .filter_map(|three| Some((three[0]?, three[1]?, three[2]?)))
            .collect();
        let jitter = (bends
            .iter()
            .map(|(a, b, c)| (a.3 - 2.0 * b.3 + c.3).powi(2))
            .sum::<f32>()
            / bends.len().max(1) as f32)
            .sqrt();
        if let Some(detail) = diagnostic.as_deref_mut() {
            detail.jitter_rad = Some(jitter);
        }
        if jitter > MOST_JITTER {
            if let Some(detail) = diagnostic {
                detail.reason = Reason::Jitter;
            }
            return UNKNOWN;
        }
        // The eye line's jitter at rest, fed on every judged look, so the
        // corners taking back over after the mesh have it up to date.
        let rest = mouth
            .rest
            .map_or(jitter.powi(2), |rest| rest + 0.1 * (jitter.powi(2) - rest));
        mouth.rest = Some(rest);
        // The mesh read every look of the window: its inner lips, not the
        // corners, and its own steadiness is not the eye line's.
        if all_meshed {
            if let Some(detail) = diagnostic.as_deref_mut() {
                detail.reason = Reason::Mesh;
            }
            // With HEARD, while the voice hears a line, the lips opening and
            // shutting is `yes` on its own; otherwise the look-to-look score
            // below decides, as it does with the switch off.
            let inside = self.heard && self.line_heard;
            if inside && let Some((SpeakingState::Yes, score)) = lips(&looks, self.steady) {
                return Speaking {
                    state: SpeakingState::Yes,
                    score,
                    from: Some(SpeakingFrom::Mesh),
                };
            }
            // With LIPS (and no line heard, or HEARD off), whether the lips
            // opened and shut over the fit looks decides, not the
            // look-to-look score.
            if self.lips && !inside {
                let Some((state, score)) = lips(&looks, self.steady) else {
                    if let Some(detail) = diagnostic {
                        detail.reason = Reason::FewFitLooks;
                    }
                    return UNKNOWN;
                };
                return Speaking {
                    state,
                    score,
                    from: Some(SpeakingFrom::Mesh),
                };
            }
            // With the switch, a pair across which the head moved, or the
            // eye distance jumped by more than MOST_EYES_STEP, is left out:
            // the head's own motion, or the box flipping on a still frame,
            // moves the crop and reads as lips moving (#4558, #4585). The pairs kept are still, so they score the
            // mouth as well as a still window does; only too few of them
            // leave nothing to judge (#4585: counting such a pair as a gap
            // read a talking face `unknown` for 2 s after every head move).
            // With SKIP_JUMP too, a still look whose eye distance jumps
            // away from both its neighbours, they agreeing with each other,
            // is skipped and its neighbours are paired across it: a talking
            // face's own landmark jitter at the desk then costs one pair,
            // not two (#5522), and a box flipping for one look on a still
            // face pairs one fit with itself (#4585).
            let jumped = |a: &Look, b: &Look| (b.5 - a.5).abs() > MOST_EYES_STEP * a.5.min(b.5);
            let mut held = Vec::new();
            let mut at = 0;
            while at + 1 < kept.len() {
                let next = match kept.get(at..at + 3) {
                    Some([Some(a), Some(b), Some(c)])
                        if self.steady
                            && self.skip_jump
                            && !b.6
                            && !jumped(a, c)
                            && jumped(a, b)
                            && jumped(b, c) =>
                    {
                        at + 2
                    }
                    _ => at + 1,
                };
                if let (Some(a), Some(b)) = (kept[at], kept[next])
                    && !(self.steady && (a.6 || b.6 || jumped(&a, &b)))
                {
                    held.push((a, b));
                }
                at = next;
            }
            // Only a window with pairs left out is held to that count, so a
            // still one, and every window with the switch off, is judged as
            // before.
            let dropped = held.len() < pairs.len();
            if dropped && held.len() < LEAST_HELD_PAIRS {
                if let Some(detail) = diagnostic {
                    detail.reason = Reason::FewSteadyPairs;
                }
                return UNKNOWN;
            }
            let squares = held
                .iter()
                .filter_map(|(a, b)| Some((b.4? - a.4?).powi(2)))
                .sum::<f32>();
            let score = (squares / held.len().max(1) as f32).sqrt();
            // With pairs left out, `yes` is scored over at least
            // LEAST_HELD_PAIRS_YES pairs: one jumpy pair of two held would
            // otherwise carry half the window (0.022 scores 0.0156 over two,
            // 0.011 over four, #4585). `no` stands on the held pairs; a
            // window between the two is `unknown`.
            let whole = (squares / held.len().max(LEAST_HELD_PAIRS_YES) as f32).sqrt();
            let state =
                if !dropped && score >= MESH_SPEAKING_AT || dropped && whole >= MESH_SPEAKING_AT {
                    SpeakingState::Yes
                } else if score < MESH_SPEAKING_AT {
                    SpeakingState::No
                } else {
                    if let Some(detail) = diagnostic {
                        detail.reason = Reason::FewSteadyPairs;
                    }
                    return UNKNOWN;
                };
            return Speaking {
                state,
                score,
                from: Some(SpeakingFrom::Mesh),
            };
        }
        if let Some(detail) = diagnostic {
            detail.reason = Reason::Corners;
        }
        let change = pairs.iter().map(|(a, b)| (b.1 - a.1).powi(2)).sum::<f32>() / steps;
        // What the jitter explains of the width's change is taken off.
        let score = (change - JITTER_TO_SHAPE * rest).max(0.0).sqrt();
        // A window the mesh read on some looks but not all is the mesh
        // missing a look, not a face it cannot read: the corners may say
        // `no` there but never `yes` (#3699: on lamp-52e6 a still face's
        // corners scored 0.08 across such a gap).
        let gapped = looks.iter().any(|look| look.4.is_some());
        let state = if score >= SPEAKING_AT && !gapped {
            SpeakingState::Yes
        } else if score >= SPEAKING_AT {
            return UNKNOWN;
        } else {
            SpeakingState::No
        };
        Speaking {
            state,
            score,
            from: Some(SpeakingFrom::Corners),
        }
    }
}

#[cfg(test)]
mod tests {
    //! Synthetic faces: five points of a head in millimetres, turned,
    //! nodded, moved and scaled, seen every 250 to 350 ms (the eyes' pace while
    //! they follow a face, `main.rs`), with the marks jittering as a detector's
    //! do, and a mouth that is no pure tone.
    use super::*;
    use crate::facing;
    use std::f32::consts::TAU;

    /// Eye distance of an adult, millimetres.
    const EYES_MM: f32 = 63.0;
    const LOOK_US: u64 = 300_000;

    struct Noise(u64);
    impl Noise {
        fn uniform(&mut self) -> f32 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 40) as f32 + 0.5) / (1u64 << 24) as f32
        }
        fn gauss(&mut self) -> f32 {
            (-2.0 * self.uniform().ln()).sqrt() * (TAU * self.uniform()).cos()
        }
    }

    #[derive(Clone, Copy)]
    struct Scene {
        /// Eye distance in detector pixels, and its growth a second.
        eyes_px: f32,
        grow: f32,
        /// Turn and nod, amplitude in degrees and frequency.
        yaw: (f32, f32),
        pitch: (f32, f32),
        /// The head tipped down this far, degrees, as at a lamp below the eyes.
        tilt: f32,
        /// Sideways drift, pixels a second.
        drift: f32,
        /// Whether the mouth speaks: syllables at 3 to 6.5 Hz, louder and
        /// softer, the lips rounding at about 3 Hz.
        talk: bool,
        /// Marks' jitter, pixels, one standard deviation.
        jitter: f32,
        /// Time between looks, microseconds, drawn evenly from this range.
        pace: (u64, u64),
    }

    const STILL: Scene = Scene {
        eyes_px: 60.0,
        grow: 0.0,
        yaw: (0.0, 0.0),
        pitch: (0.0, 0.0),
        drift: 0.0,
        talk: false,
        jitter: 0.3,
        tilt: 0.0,
        pace: (250_000, 350_000),
    };

    fn marks(scene: &Scene, t: f32, noise: &mut Noise) -> [(f32, f32); 5] {
        let open = if scene.talk {
            let syllables = TAU * 4.7 * t + 2.0 * (TAU * 0.9 * t).sin();
            5.0 * (0.6 + 0.4 * (TAU * 1.3 * t).sin()) * (1.0 - syllables.cos())
        } else {
            0.0
        };
        let round = if scene.talk {
            2.5 * (TAU * 3.1 * t + (TAU * 0.6 * t).sin()).sin() - 0.15 * open
        } else {
            0.0
        };
        let half = EYES_MM / 2.0;
        let head = [
            [-half, 0.0, 0.0],
            [half, 0.0, 0.0],
            [0.0, 38.0, -18.0],
            [-25.0 + round, 70.0 + 0.3 * open, -2.0],
            [25.0 - round, 70.0 + 0.3 * open, -2.0],
        ];
        let yaw = (scene.yaw.0 * (TAU * scene.yaw.1 * t).sin()
            + if scene.yaw.1 == 0.0 { scene.yaw.0 } else { 0.0 })
        .to_radians();
        let pitch = (scene.tilt + scene.pitch.0 * (TAU * scene.pitch.1 * t).sin()).to_radians();
        let scale = (scene.eyes_px + scene.grow * t) / EYES_MM;
        let (cx, cy) = (160.0 + scene.drift * t, 110.0);
        head.map(|[x, y, z]| {
            let (x, z) = (
                x * yaw.cos() + z * yaw.sin(),
                -x * yaw.sin() + z * yaw.cos(),
            );
            let y = y * pitch.cos() - z * pitch.sin();
            (
                cx + scale * x + scene.jitter * noise.gauss(),
                cy + scale * y + scene.jitter * noise.gauss(),
            )
        })
    }

    /// The states judged over 12 s, after the first window.
    fn run(scene: Scene, seed: u64) -> Vec<Speaking> {
        let (mut mouths, mut noise) = (Mouths::default(), Noise(seed));
        let (least, most) = scene.pace;
        let mut times = vec![0u64];
        while let Some(&last) = times.last().filter(|&&last| last < 12_000_000) {
            times.push(last + least + ((most - least) as f32 * noise.uniform()) as u64);
        }
        times
            .into_iter()
            .map(|at| {
                let seen = marks(&scene, at as f32 / 1e6, &mut noise);
                (at, mouths.judge(1, &seen, facing::yaw_deg(&seen), None, at))
            })
            .filter(|(at, _)| *at >= WINDOW_US)
            .map(|(_, judged)| judged)
            .collect()
    }

    fn share(scene: Scene, state: SpeakingState) -> f32 {
        let judged: Vec<Speaking> = (1..=5).flat_map(|seed| run(scene, seed)).collect();
        judged.iter().filter(|said| said.state == state).count() as f32 / judged.len() as f32
    }

    fn mostly(scene: Scene, state: SpeakingState, what: &str) {
        let right = share(scene, state);
        assert!(
            right >= 0.9,
            "{what}: {state:?} in {:.0}% of looks",
            right * 100.0
        );
    }

    #[test]
    fn a_still_face_is_not_speaking() {
        mostly(STILL, SpeakingState::No, "still");
    }

    #[test]
    fn a_nodding_face_is_not_speaking() {
        mostly(
            Scene {
                pitch: (12.0, 0.8),
                ..STILL
            },
            SpeakingState::No,
            "nodding",
        );
    }

    /// Someone looking down at the lamp, nodding as they listen.
    #[test]
    fn a_face_nodding_at_a_tilt_is_not_speaking() {
        mostly(
            Scene {
                tilt: 20.0,
                pitch: (12.0, 0.8),
                ..STILL
            },
            SpeakingState::No,
            "nodding at a tilt",
        );
    }

    #[test]
    fn a_face_turning_from_side_to_side_is_not_speaking() {
        mostly(
            Scene {
                yaw: (20.0, 0.4),
                ..STILL
            },
            SpeakingState::No,
            "turning",
        );
    }

    #[test]
    fn a_talking_face_is_speaking() {
        mostly(
            Scene {
                talk: true,
                ..STILL
            },
            SpeakingState::Yes,
            "talking",
        );
    }

    #[test]
    fn a_face_talking_while_it_moves_is_speaking() {
        let moving = Scene {
            talk: true,
            yaw: (10.0, 0.3),
            pitch: (5.0, 0.5),
            drift: 30.0,
            ..STILL
        };
        mostly(moving, SpeakingState::Yes, "talking and moving");
    }

    /// Fails if the shape is not taken over the eye distance: a still face
    /// coming closer and drifting across changes every distance in pixels.
    #[test]
    fn a_face_coming_closer_is_not_speaking() {
        mostly(
            Scene {
                grow: 10.0,
                drift: 40.0,
                ..STILL
            },
            SpeakingState::No,
            "coming closer",
        );
    }

    #[test]
    fn a_small_turned_or_jittering_face_is_unknown() {
        mostly(
            Scene {
                eyes_px: 18.0,
                talk: true,
                ..STILL
            },
            SpeakingState::Unknown,
            "small",
        );
        mostly(
            Scene {
                yaw: (55.0, 0.0),
                talk: true,
                ..STILL
            },
            SpeakingState::Unknown,
            "turned",
        );
        mostly(
            Scene {
                jitter: 5.0,
                ..STILL
            },
            SpeakingState::Unknown,
            "jittering",
        );
    }

    /// A face too narrow to measure a turn on, or with its marks off the
    /// picture, has no turn from `bus_out`: it is `unknown`, even talking.
    #[test]
    fn a_face_whose_turn_was_not_measured_is_unknown() {
        let (mut mouths, mut noise) = (Mouths::default(), Noise(1));
        let talking = Scene {
            talk: true,
            ..STILL
        };
        for look in 0..20u64 {
            let seen = marks(&talking, look as f32 * 0.3, &mut noise);
            let said = mouths.judge(3, &seen, None, None, look * LOOK_US);
            assert_eq!(said.state, SpeakingState::Unknown, "look {look}");
        }
    }

    #[test]
    fn a_new_face_is_unknown_until_its_window_fills() {
        let (mut mouths, mut noise) = (Mouths::default(), Noise(1));
        for look in 0..(LEAST_LOOKS as u64 - 1) {
            let seen = marks(&STILL, look as f32 * 0.3, &mut noise);
            let said = mouths.judge(7, &seen, Some(0.0), None, look * LOOK_US);
            assert_eq!(said.state, SpeakingState::Unknown);
        }
    }

    /// With the mesh read on every look (#720): a mouth whose inner-lip gap
    /// opens and shuts is speaking, one that holds still (the mesh's own
    /// jitter, a few thousandths) is not, whatever the corners do; and a
    /// window with one look the mesh missed is judged by the corners.
    #[test]
    fn with_the_mesh_the_inner_lips_decide() {
        let (mut talking, mut still, mut noise) = (Mouths::default(), Mouths::default(), Noise(5));
        for look in 0..20u64 {
            // The corners of a talking face, for both: only the mesh differs.
            let seen = marks(
                &Scene {
                    talk: true,
                    ..STILL
                },
                look as f32 * 0.3,
                &mut noise,
            );
            let gap = 0.04 + 0.03 * (look as f32 * 1.7).sin();
            let held = 0.01 + 0.003 * (noise.uniform() - 0.5);
            let said = talking.judge(1, &seen, Some(0.0), Some(gap), look * LOOK_US);
            let quiet = still.judge(2, &seen, Some(0.0), Some(held), look * LOOK_US);
            if look + 1 >= LEAST_LOOKS as u64 {
                assert_eq!(
                    said.state,
                    SpeakingState::Yes,
                    "talking, look {look}: {said:?}"
                );
                assert_eq!(
                    quiet.state,
                    SpeakingState::No,
                    "still, look {look}: {quiet:?}"
                );
            }
        }
        // One look in the window without the mesh: the corners judge, but
        // a window the mesh read on its other looks never says yes by them
        // (#3699): the talking corners give unknown, not yes.
        let mut mixed = Mouths::default();
        let mut last = None;
        for look in 0..8u64 {
            let seen = marks(
                &Scene {
                    talk: true,
                    ..STILL
                },
                look as f32 * 0.3,
                &mut noise,
            );
            let open = (look != 5).then_some(0.01);
            last = Some(mixed.judge(3, &seen, Some(0.0), open, look * LOOK_US));
        }
        let last = last.unwrap();
        assert_eq!(last.state, SpeakingState::Unknown, "{last:?}");
        // Without the mesh on any look, the same talking corners say yes.
        let mut corners = Mouths::default();
        let mut last = None;
        for look in 0..8u64 {
            let seen = marks(
                &Scene {
                    talk: true,
                    ..STILL
                },
                look as f32 * 0.3,
                &mut noise,
            );
            last = Some(corners.judge(4, &seen, Some(0.0), None, look * LOOK_US));
        }
        let last = last.unwrap();
        assert_eq!(last.state, SpeakingState::Yes, "{last:?}");
        assert_eq!(last.from, Some(SpeakingFrom::Corners));
    }

    /// The margins, by face size and jitter: `cargo test -p lamp-eyes
    /// speaking::tests::margins -- --nocapture` prints the share of looks
    /// judged right for a still face and a talking one.
    #[test]
    fn margins() {
        for pace in [(250_000, 350_000), (500_000, 600_000)] {
            for jitter in [0.3, 0.5, 1.0] {
                for eyes_px in [24.0, 30.0, 40.0, 60.0] {
                    let still = share(
                        Scene {
                            eyes_px,
                            jitter,
                            pace,
                            ..STILL
                        },
                        SpeakingState::No,
                    );
                    let talk = share(
                        Scene {
                            eyes_px,
                            jitter,
                            pace,
                            talk: true,
                            ..STILL
                        },
                        SpeakingState::Yes,
                    );
                    eprintln!(
                        "pace {pace:?} us, jitter {jitter} px, eyes {eyes_px} px: still no {still:.2}, talking yes {talk:.2}"
                    );
                    // What docs/eyes.md rests on: at the eyes' pace while they
                    // follow a face it holds (both at least 0.9) only at 0.3 px of
                    // jitter and 60 px between the eyes; 0.3 px at 40 px and 0.5 px
                    // at 60 px fall just short; at --steady-rate's 500 to 600 ms
                    // it is never wrong, only `unknown`.
                    if pace.0 >= 500_000 {
                        for talk in [false, true] {
                            let scene = Scene {
                                eyes_px,
                                jitter,
                                pace,
                                talk,
                                ..STILL
                            };
                            assert_eq!(share(scene, SpeakingState::Unknown), 1.0);
                        }
                    }
                    let holds = still >= 0.9 && talk >= 0.9;
                    let expected = pace.0 < 300_000 && (jitter, eyes_px as u32) == (0.3, 60);
                    assert_eq!(
                        holds, expected,
                        "pace {pace:?}, jitter {jitter} px, eyes {eyes_px} px"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod diagnostic_tests {
    use super::*;

    fn marks(eyes: f32, angle: f32) -> [(f32, f32); 5] {
        let (sin, cos) = angle.sin_cos();
        [
            (0.0, 0.0),
            (eyes * cos, eyes * sin),
            (eyes / 2.0, 10.0),
            (0.0, 20.0),
            (eyes, 20.0),
        ]
    }

    #[test]
    fn diagnostic_names_the_branch_that_actually_returned_the_verdict() {
        for (turn, eyes, expected) in [
            (None, 30.0, Reason::TurnUnavailable),
            (Some(31.0), 30.0, Reason::Turned),
            (Some(0.0), 23.75, Reason::Small),
            (Some(0.0), 30.0, Reason::TooFewLooks),
        ] {
            let (said, detail) =
                Mouths::default().judge_with_diagnostics(1, &marks(eyes, 0.0), turn, Some(0.0), 0);
            assert_eq!(said, UNKNOWN);
            assert_eq!(detail.reason, expected);
            assert_eq!(detail.eyes_px, Some(eyes));
            assert_eq!(detail.jitter_rad, None, "later gates are not evaluated");
            assert!(detail.window_reset);
        }
        for (mesh, changing, expected, state) in [
            (true, false, Reason::Mesh, SpeakingState::No),
            (true, true, Reason::Mesh, SpeakingState::Yes),
            (false, false, Reason::Corners, SpeakingState::No),
        ] {
            let mut judge = Mouths::default();
            for look in 0..5 {
                let open = mesh.then_some(if changing && look % 2 == 1 { 0.04 } else { 0.0 });
                let (said, detail) = judge.judge_with_diagnostics(
                    1,
                    &marks(30.0, 0.0),
                    Some(0.0),
                    open,
                    look * 250_000,
                );
                if look == 4 {
                    assert_eq!(detail.reason, expected);
                    assert_eq!(said.state, state);
                    assert_eq!(detail.speaking, said);
                    assert_eq!(detail.jitter_rad, Some(0.0));
                    assert_eq!(detail.window_span_us, Some(1_000_000));
                }
            }
        }
        let mut judge = Mouths::default();
        for look in 0..5 {
            let (_, detail) = judge.judge_with_diagnostics(
                1,
                &marks(30.0, if look % 2 == 0 { 0.2 } else { -0.2 }),
                Some(0.0),
                Some(0.0),
                look * 250_000,
            );
            if look == 4 {
                assert_eq!(detail.reason, Reason::Jitter);
                assert!(detail.jitter_rad.unwrap() > MOST_JITTER);
            }
        }
    }

    /// A face seated at the desk in a 1280 by 960 frame (#3126's lamp-52e6):
    /// its box 0.22 of the height, 53 of the picture's 240 rows, its eyes
    /// about 21 picture pixels apart. Meshed from the picture it is `small`
    /// on every look; meshed from the frame at its own size (four of its
    /// pixels a picture pixel) it is read, and a talking mouth is `yes`. A
    /// window the mesh missed a look of stays on the detector's pixels.
    #[test]
    fn a_seated_face_meshed_from_the_full_frame_passes_the_eye_distance_gate() {
        let tall = 0.22 * 240.0;
        let eyes = 0.4 * tall;
        assert!(
            eyes < LEAST_EYES_PX && eyes * 4.0 >= LEAST_EYES_PX,
            "{eyes}"
        );
        let run = |scale: Option<f32>, missed: Option<u64>| {
            let mut judge = Mouths::default();
            if let Some(scale) = scale {
                judge.set_mesh_scale(scale);
            }
            let mut last = None;
            for look in 0..6u64 {
                let open = (Some(look) != missed).then_some(0.04 * (look % 2) as f32);
                last = Some(judge.judge_with_diagnostics(
                    1,
                    &marks(eyes, 0.0),
                    Some(0.0),
                    open,
                    look * 250_000,
                ));
            }
            last.unwrap()
        };
        for scale in [None, Some(1.0)] {
            let (said, detail) = run(scale, None);
            assert_eq!((said, detail.reason), (UNKNOWN, Reason::Small));
        }
        let (said, detail) = run(Some(1_280.0 / 320.0), None);
        assert_eq!(detail.reason, Reason::Mesh);
        assert_eq!(said.state, SpeakingState::Yes);
        assert_eq!(detail.eyes_px, Some(eyes));
        assert!((detail.window_mean_eyes_px.unwrap() - 4.0 * eyes).abs() < 1e-3);
        let (said, detail) = run(Some(4.0), Some(3));
        assert_eq!((said, detail.reason), (UNKNOWN, Reason::Small));
    }

    #[test]
    fn window_mean_and_mesh_coverage_are_not_current_sample_or_rounded_values() {
        let mut judge = Mouths::default();
        for look in 0..4 {
            judge.judge(1, &marks(23.0, 0.0), Some(0.0), Some(0.0), look * 250_000);
        }
        let (said, detail) =
            judge.judge_with_diagnostics(1, &marks(28.0, 0.0), Some(0.0), None, 1_000_000);
        assert_eq!(detail.window_mean_eyes_px, Some(24.0));
        assert_eq!(detail.eyes_px, Some(28.0));
        assert_eq!(detail.window_looks, Some(5));
        assert_eq!(detail.mesh_window_looks, Some(4));
        assert!(!detail.mesh_current);
        assert_eq!(detail.reason, Reason::Corners);
        assert_eq!(said.from, Some(SpeakingFrom::Corners));
    }

    #[test]
    fn invalid_eyes_do_not_report_empty_history_and_reset_means_new_valid_window() {
        let mut judge = Mouths::default();
        for look in 0..5 {
            judge.judge(1, &marks(30.0, 0.0), Some(0.0), Some(0.0), look * 250_000);
        }
        let (_, invalid) =
            judge.judge_with_diagnostics(1, &[(0.0, 0.0); 5], Some(0.0), Some(0.0), 1_250_000);
        assert_eq!(invalid.reason, Reason::InvalidEyes);
        assert_eq!(invalid.window_looks, None);
        assert_eq!(invalid.window_span_us, None);
        assert_eq!(invalid.mesh_window_looks, None);
        assert!(!invalid.window_reset);
        let (_, next) =
            judge.judge_with_diagnostics(1, &marks(30.0, 0.0), Some(0.0), Some(0.0), 1_500_000);
        assert_eq!(
            next.window_looks,
            Some(6),
            "invalid look left history untouched"
        );
        assert!(!next.window_reset);
        let (_, gap) =
            judge.judge_with_diagnostics(1, &marks(30.0, 0.0), Some(0.0), Some(0.0), 3_750_000);
        assert_eq!(gap.window_looks, Some(1));
        assert!(
            gap.window_reset,
            "expired window, even before the face is forgotten"
        );
        let (_, other) =
            judge.judge_with_diagnostics(2, &marks(30.0, 0.0), Some(0.0), Some(0.0), 4_000_000);
        assert!(
            other.window_reset,
            "a new passing track begins its own window"
        );
    }
}

#[cfg(test)]
mod outlier_tests {
    //! One misread look (eyes 14 px among 30 px looks, its eye line bent) in
    //! a speaking face's window, as on lamp-52e6 (#3296).
    use super::*;

    fn marks(eyes: f32, angle: f32) -> [(f32, f32); 5] {
        let (sin, cos) = angle.sin_cos();
        [
            (0.0, 0.0),
            (eyes * cos, eyes * sin),
            (eyes / 2.0, 10.0),
            (0.0, 20.0),
            (eyes, 20.0),
        ]
    }

    /// The last verdict over `looks` looks 250 ms apart, the misread ones at
    /// `bad`; the mesh's gap opens and shuts when `talking`.
    fn last(drop_outliers: bool, talking: bool, looks: u64, bad: &[u64]) -> Speaking {
        let mut mouths = Mouths {
            drop_outliers,
            ..Mouths::default()
        };
        let mut said = UNKNOWN;
        for look in 0..looks {
            let seen = if bad.contains(&look) {
                marks(14.0, 0.3)
            } else {
                marks(30.0 + (look % 3) as f32, 0.0)
            };
            let open = if talking {
                if look % 2 == 0 { 0.04 } else { 0.08 }
            } else {
                0.002
            };
            said = mouths.judge(1, &seen, Some(0.0), Some(open), look * 250_000);
        }
        said
    }

    #[test]
    fn one_outlier_is_dropped_only_with_the_switch() {
        assert_eq!(last(true, true, 9, &[6]).state, SpeakingState::Yes);
        assert_eq!(last(false, true, 9, &[6]).state, SpeakingState::Unknown);
    }

    #[test]
    fn two_outliers_or_too_few_good_looks_stay_unknown() {
        assert_eq!(last(true, true, 9, &[3, 6]).state, SpeakingState::Unknown);
        assert_eq!(last(true, true, 5, &[3]).state, SpeakingState::Unknown);
    }

    #[test]
    fn a_still_face_with_one_outlier_is_not_speaking() {
        assert_eq!(last(true, false, 9, &[6]).state, SpeakingState::No);
    }

    #[test]
    fn without_an_outlier_the_switch_changes_nothing() {
        for talking in [false, true] {
            for looks in 1..12 {
                assert_eq!(
                    last(true, talking, looks, &[]),
                    last(false, talking, looks, &[])
                );
            }
        }
    }
}

#[cfg(test)]
mod third_review_outlier {
    use super::*;

    fn marks(eyes: f32, angle: f32, width: f32) -> [(f32, f32); 5] {
        [
            (0.0, 0.0),
            (eyes * angle.cos(), eyes * angle.sin()),
            (eyes / 2.0, 10.0),
            (0.0, 20.0),
            (eyes * width, 20.0),
        ]
    }

    fn run(
        drop_outliers: bool,
        looks: impl IntoIterator<Item = (f32, f32, f32, Option<f32>)>,
    ) -> Vec<(Speaking, MouthDiagnostic)> {
        let mut mouths = Mouths {
            drop_outliers,
            ..Mouths::default()
        };
        looks
            .into_iter()
            .enumerate()
            .map(|(i, (eyes, angle, width, mesh))| {
                mouths.judge_with_diagnostics(
                    1,
                    &marks(eyes, angle, width),
                    Some(0.0),
                    mesh,
                    i as u64 * 250_000,
                )
            })
            .collect()
    }

    #[test]
    fn corners_and_high_outliers_retain_talking_and_still_answers() {
        for mesh in [false, true] {
            for talking in [false, true] {
                for bad_eyes in [14.0, 50.0] {
                    let input: Vec<_> = (0..9)
                        .map(|i| {
                            let (eyes, angle) = if i == 4 { (bad_eyes, 0.3) } else { (30.0, 0.0) };
                            let change = if talking && i % 2 == 0 { 0.04 } else { 0.0 };
                            (eyes, angle, 0.8 + change, mesh.then_some(0.02 + change))
                        })
                        .collect();
                    let on = run(true, input.clone());
                    let off = run(false, input);
                    assert_eq!(off.last().unwrap().1.reason, Reason::Jitter);
                    assert_eq!(
                        on.last().unwrap().0.state,
                        if talking {
                            SpeakingState::Yes
                        } else {
                            SpeakingState::No
                        }
                    );
                    assert_eq!(
                        on.last().unwrap().1.reason,
                        if mesh { Reason::Mesh } else { Reason::Corners }
                    );
                }
            }
        }
    }

    #[test]
    fn distance_alone_and_one_missing_mesh_do_not_prove_unknown() {
        for missing_mesh in [false, true] {
            let input = (0..9).map(|i| {
                let eyes = if i == 4 { 14.0 } else { 30.0 };
                let open = if i % 2 == 0 { 0.04 } else { 0.08 };
                (eyes, 0.0, 0.8, (!(missing_mesh && i == 4)).then_some(open))
            });
            let answers = run(false, input);
            let (answer, diagnostic) = answers.last().unwrap();
            assert_eq!(diagnostic.jitter_rad, Some(0.0));
            assert_eq!(
                answer.state,
                if missing_mesh {
                    SpeakingState::No
                } else {
                    SpeakingState::Yes
                }
            );
            assert_eq!(
                diagnostic.reason,
                if missing_mesh {
                    Reason::Corners
                } else {
                    Reason::Mesh
                }
            );
        }
    }

    #[test]
    fn an_angular_outlier_at_constant_distance_is_still_refused() {
        let input = (0..9).map(|i| {
            (
                30.0,
                if i == 4 { 0.3 } else { 0.0 },
                0.8,
                Some(if i % 2 == 0 { 0.04 } else { 0.08 }),
            )
        });
        let answers = run(true, input);
        assert_eq!(answers.last().unwrap().0.state, SpeakingState::Unknown);
        assert_eq!(answers.last().unwrap().1.reason, Reason::Jitter);
    }

    #[test]
    fn two_outliers_report_outliers_and_real_scale_change_never_speaks() {
        let input = (0..9).map(|i| {
            (
                if i == 3 || i == 6 { 14.0 } else { 30.0 },
                0.0,
                0.8,
                Some(0.002),
            )
        });
        let answers = run(true, input);
        let (answer, diagnostic) = answers.last().unwrap();
        assert_eq!(answer.state, SpeakingState::Unknown);
        assert_eq!(diagnostic.reason, Reason::Outliers);
        assert_eq!(diagnostic.window_looks, Some(9));
        assert_eq!(diagnostic.mesh_window_looks, Some(7));
        assert_eq!(
            serde_json::to_value(diagnostic).unwrap()["reason"],
            "outliers"
        );
        for mesh in [false, true] {
            let input = (0..24).map(|i| {
                (
                    if i < 9 { 30.0 } else { 45.0 },
                    0.0,
                    0.8,
                    mesh.then_some(0.002),
                )
            });
            let answers = run(true, input);
            assert!(
                answers
                    .iter()
                    .all(|(answer, _)| answer.state != SpeakingState::Yes)
            );
            assert_eq!(answers[8].0.state, SpeakingState::No);
            assert_eq!(answers[10].1.reason, Reason::Outliers);
            assert_eq!(answers.last().unwrap().0.state, SpeakingState::No);
        }
    }

    #[test]
    fn a_far_face_with_two_outliers_reports_small_first() {
        let input = (0..9).map(|i| {
            (
                if i == 3 || i == 6 { 10.0 } else { 20.0 },
                0.0,
                0.8,
                Some(0.002),
            )
        });
        let answers = run(true, input);
        let (answer, diagnostic) = answers.last().unwrap();
        assert_eq!(answer.state, SpeakingState::Unknown);
        assert_eq!(diagnostic.reason, Reason::Small);
    }

    #[test]
    fn dropping_a_look_does_not_accelerate_a_subthreshold_mesh_change() {
        // The mesh itself remains regular: each 250 ms change is 0.0101,
        // below MESH_SPEAKING_AT. Only one detector eye-distance is high.
        let input: Vec<_> = (0..9)
            .map(|i| {
                (
                    if i == 4 { 42.0 } else { 30.0 },
                    0.0,
                    0.8,
                    Some(0.02 + i as f32 * 0.0101),
                )
            })
            .collect();
        let off = run(false, input.clone());
        let on = run(true, input);
        let off = off.last().unwrap();
        let on = on.last().unwrap();
        eprintln!("third_review mesh: off={:?} on={:?}", off.0, on.0);
        assert_eq!(off.0.state, SpeakingState::No);
        assert_eq!(
            on.0.state,
            SpeakingState::No,
            "dropping a middle sample must not treat a 500 ms change as one 250 ms step: {:?}",
            on.0
        );
    }

    #[test]
    fn dropping_a_look_does_not_accelerate_a_subthreshold_corner_change() {
        // The normalized width changes by 0.018 every 250 ms; the same
        // temporal-gap issue applies without mesh or angular jitter.
        let input: Vec<_> = (0..9)
            .map(|i| {
                (
                    if i == 4 { 42.0 } else { 30.0 },
                    0.0,
                    0.65 + i as f32 * 0.018,
                    None,
                )
            })
            .collect();
        let off = run(false, input.clone());
        let on = run(true, input);
        let off = off.last().unwrap();
        let on = on.last().unwrap();
        eprintln!("third_review corners: off={:?} on={:?}", off.0, on.0);
        assert_eq!(off.0.state, SpeakingState::No);
        assert_eq!(
            on.0.state,
            SpeakingState::No,
            "dropping a middle sample must not treat a 500 ms change as one 250 ms step: {:?}",
            on.0
        );
    }
}

#[cfg(test)]
mod steady_tests {
    //! `LAMP_EYES_SPEAKING_STEADY` (#4558): a still face whose mouth reads
    //! open only while the lamp's head moves, and faces 18 px between the eyes.
    use super::*;

    fn marks(eyes: f32) -> [(f32, f32); 5] {
        [
            (0.0, 0.0),
            (eyes, 0.0),
            (eyes / 2.0, 10.0),
            (0.0, 20.0),
            (eyes, 20.0),
        ]
    }

    /// The last verdict over ten looks 250 ms apart, the head moving at
    /// `moving`, the mouth read open (0.06 from 0.002) at `open`, meshed on
    /// every look unless `corners`.
    fn last(steady: bool, eyes: f32, moving: &[u64], open: &[u64], corners: bool) -> Speaking {
        let mut mouths = Mouths {
            steady,
            ..Mouths::default()
        };
        let mut said = UNKNOWN;
        for look in 0..10 {
            mouths.set_head_moved(Some(moving.contains(&look)), 0);
            let gap = (!corners).then_some(if open.contains(&look) { 0.06 } else { 0.002 });
            said = mouths.judge(1, &marks(eyes), Some(0.0), gap, look * 250_000);
        }
        said
    }

    #[test]
    fn a_mouth_that_jumps_only_while_the_head_moves_is_not_speaking_with_the_switch() {
        let at = [3, 7];
        assert_eq!(last(false, 30.0, &at, &at, false).state, SpeakingState::Yes);
        assert_eq!(last(true, 30.0, &at, &at, false).state, SpeakingState::No);
    }

    #[test]
    fn the_same_jumps_on_a_still_head_are_speaking_either_way() {
        for steady in [false, true] {
            assert_eq!(
                last(steady, 30.0, &[], &[3, 7], false).state,
                SpeakingState::Yes
            );
        }
    }

    #[test]
    fn a_meshed_face_18_px_apart_is_judged_only_with_the_switch() {
        assert_eq!(
            last(false, 18.0, &[], &[3, 7], false).state,
            SpeakingState::Unknown
        );
        assert_eq!(
            last(true, 18.0, &[], &[3, 7], false).state,
            SpeakingState::Yes
        );
        assert_eq!(last(true, 18.0, &[], &[], false).state, SpeakingState::No);
        assert_eq!(
            last(true, 15.0, &[], &[3, 7], false).state,
            SpeakingState::Unknown
        );
    }

    #[test]
    fn a_corners_only_face_18_px_apart_stays_unknown() {
        for steady in [false, true] {
            assert_eq!(
                last(steady, 18.0, &[], &[], true).state,
                SpeakingState::Unknown
            );
        }
    }

    #[test]
    fn a_talking_window_with_one_moving_look_says_yes() {
        // Talking on every look, the head moving once: the pairs left are
        // still and score as speech (lamp-52e6 read such windows `unknown`
        // for 2 s after every head move, #4585).
        let every: Vec<u64> = (0..10).filter(|look| look % 2 == 1).collect();
        for steady in [false, true] {
            assert_eq!(
                last(steady, 30.0, &[6], &every, false).state,
                SpeakingState::Yes
            );
        }
    }

    #[test]
    fn a_window_the_head_moved_through_is_unknown() {
        // Every pair but one touches a move: too few still pairs to judge.
        let every: Vec<u64> = (0..10).filter(|look| look % 2 == 1).collect();
        assert_eq!(
            last(true, 30.0, &[1, 3, 6, 8], &every, false).state,
            SpeakingState::Unknown
        );
    }

    /// Every verdict over ten meshed looks 250 ms apart, the head still,
    /// with each look's eye distance and `mouth_open`.
    fn each(steady: bool, eyes: &[f32], open: &[f32]) -> Vec<SpeakingState> {
        let mut mouths = Mouths {
            steady,
            ..Mouths::default()
        };
        (0..eyes.len())
            .map(|look| {
                mouths
                    .judge(
                        1,
                        &marks(eyes[look]),
                        Some(0.0),
                        Some(open[look]),
                        look as u64 * 250_000,
                    )
                    .state
            })
            .collect()
    }

    /// A still screen face about 17 px between the eyes whose detector box
    /// flips between two fits (#4585), the mouth crop's `mouth_open` jumping
    /// with it.
    fn flipping() -> (Vec<f32>, Vec<f32>) {
        let eyes = vec![18.2, 16.8, 18.2, 18.2, 16.8, 18.2, 16.8, 16.8, 18.2, 16.8];
        let open = eyes
            .iter()
            .enumerate()
            .map(|(look, &e)| {
                0.040 + if e > 17.5 { 0.020 } else { 0.0 } + 0.0005 * ((look * 7 % 3) as f32 - 1.0)
            })
            .collect();
        (eyes, open)
    }

    #[test]
    fn a_still_face_whose_box_flips_is_not_speaking() {
        let (eyes, open) = flipping();
        let said = each(true, &eyes, &open);
        // Its two steady pairs, once the window holds them, read `no`.
        assert!(
            said[4..7]
                .iter()
                .all(|state| *state == SpeakingState::Unknown),
            "{said:?}"
        );
        assert!(
            said[7..].iter().all(|state| *state == SpeakingState::No),
            "{said:?}"
        );
    }

    #[test]
    fn a_still_face_whose_box_flips_stays_unknown_without_the_switch() {
        let (eyes, open) = flipping();
        let said = each(false, &eyes, &open);
        assert!(
            said.iter().all(|state| *state == SpeakingState::Unknown),
            "{said:?}"
        );
    }

    #[test]
    fn a_talking_face_with_steady_eyes_is_speaking() {
        let eyes: Vec<f32> = (0..10)
            .map(|look| 18.0 * if look % 2 == 0 { 1.01 } else { 0.99 })
            .collect();
        let open: Vec<f32> = (0..10)
            .map(|look| if look % 2 == 0 { 0.002 } else { 0.06 })
            .collect();
        let said = each(true, &eyes, &open);
        assert!(
            said[4..].iter().all(|state| *state == SpeakingState::Yes),
            "{said:?}"
        );
    }

    /// A talking face about 20 px between the eyes whose own landmarks move
    /// its eye distance past MOST_EYES_STEP on most steps (as on lamp-52e6),
    /// the mouth open on every odd look.
    fn jittering(eyes: &[f32]) -> Vec<SpeakingState> {
        let open: Vec<f32> = (0..eyes.len())
            .map(|look| if look % 2 == 0 { 0.002 } else { 0.06 })
            .collect();
        each(true, eyes, &open)
    }

    #[test]
    fn a_talking_face_whose_eyes_jitter_past_the_step_is_speaking() {
        // Windows 0..8 and 1..9 keep two and three steady pairs.
        let said = jittering(&[20.0, 21.5, 20.0, 20.0, 21.5, 20.0, 20.0, 21.5, 20.0, 20.0]);
        assert!(
            said[8..].iter().all(|state| *state == SpeakingState::Yes),
            "{said:?}"
        );
    }

    #[test]
    fn a_window_with_one_steady_pair_left_is_unknown() {
        let said = jittering(&[20.0, 21.5, 20.0, 21.5, 20.0, 20.0, 21.5, 20.0, 21.5, 20.0]);
        assert_eq!(said[9], SpeakingState::Unknown, "{said:?}");
    }

    /// Every verdict over meshed looks of one face, the head still and the
    /// face turned 7 degrees, with `LAMP_EYES_SPEAKING_SKIP_JUMP` as
    /// `skip_jump`: (ms since the first look, eye distance, `mouth_open`).
    fn timed(skip_jump: bool, looks: &[(u64, f32, f32)]) -> Vec<SpeakingState> {
        let mut mouths = Mouths {
            steady: true,
            skip_jump,
            ..Mouths::default()
        };
        looks
            .iter()
            .map(|&(ms, eyes, open)| {
                mouths.set_head_moved(Some(false), 0);
                mouths
                    .judge(1, &marks(eyes), Some(7.0), Some(open), ms * 1000)
                    .state
            })
            .collect()
    }

    /// A window of lamp-52e6's `--mouth-diagnostics` (row turntalk, 2 Nov
    /// 23:2x, #4558): a talking face at the desk, about 19 to 21 px between
    /// the eyes. 20.02 and 19.49 px each jump past 5% from neighbours that
    /// agree, so both their pairs were left out and the window read
    /// `unknown` (`few_steady_pairs`).
    const DESK_TALK: [(u64, f32, f32); 8] = [
        (0, 19.02, 0.0328),
        (264, 20.02, 0.0785),
        (517, 18.47, 0.1131),
        (760, 20.31, 0.1073),
        (1024, 20.95, 0.0904),
        (1277, 20.71, 0.1076),
        (1612, 19.49, 0.0017),
        (1862, 20.75, 0.0844),
    ];

    #[test]
    fn a_talking_face_at_the_desk_whose_eyes_jump_one_look_at_a_time_is_speaking_with_skip_jump() {
        assert_eq!(timed(true, &DESK_TALK)[7], SpeakingState::Yes);
        // Without it, as on the lamp: unread.
        assert_eq!(timed(false, &DESK_TALK)[7], SpeakingState::Unknown);
    }

    #[test]
    fn a_still_face_whose_box_flips_for_one_look_is_never_speaking_with_skip_jump() {
        // The smaller still face of #4585 (lamp-52e6, 2 Nov 09:15, row both):
        // its eye distance from its box's width at the looks around the three
        // it read `yes` without the step check, the mouth crop's `mouth_open`
        // 0.020 higher on the wider fit.
        let looks: Vec<(u64, f32, f32)> = [
            (0, 17.37),
            (243, 17.39),
            (675, 17.41),
            (950, 17.32),
            (1227, 18.45),
            (1502, 18.69),
            (1777, 17.29),
            (2053, 17.44),
            (2329, 18.91),
            (2760, 17.41),
            (3033, 18.84),
            (3308, 18.70),
            (3584, 18.71),
        ]
        .iter()
        .enumerate()
        .map(|(look, &(ms, eyes))| {
            let wide = if eyes > 18.0 { 0.020 } else { 0.0 };
            (
                ms,
                eyes,
                0.040 + wide + 0.0005 * ((look * 7 % 3) as f32 - 1.0),
            )
        })
        .collect();
        for skip_jump in [false, true] {
            let said = timed(skip_jump, &looks);
            assert!(!said.contains(&SpeakingState::Yes), "{skip_jump}: {said:?}");
        }
        // The flipping box of #4585, ten looks 250 ms apart.
        let (eyes, open) = flipping();
        let looks: Vec<_> = (0..eyes.len())
            .map(|look| (look as u64 * 250, eyes[look], open[look]))
            .collect();
        let said = timed(true, &looks);
        assert!(!said.contains(&SpeakingState::Yes), "{said:?}");
    }

    #[test]
    fn a_still_face_at_the_desk_is_never_speaking_with_skip_jump() {
        // DESK_TALK's own eye distances, the mouth shut (the mesh's own
        // jitter, about 0.002), over two windows.
        let looks: Vec<_> = DESK_TALK
            .iter()
            .chain(DESK_TALK.iter())
            .enumerate()
            .map(|(look, &(_, eyes, _))| {
                let open = 0.030 + 0.002 * ((look * 5 % 3) as f32 - 1.0);
                (look as u64 * 250, eyes, open)
            })
            .collect();
        let said = timed(true, &looks);
        assert!(!said.contains(&SpeakingState::Yes), "{said:?}");
    }

    /// Every verdict over ten meshed looks 250 ms apart of a face 30 px
    /// between the eyes turned `degrees`, the mouth's `mouth_open` per look.
    fn turned(steady: bool, degrees: f32, open: impl Fn(usize) -> f32) -> Vec<SpeakingState> {
        let mut mouths = Mouths {
            steady,
            ..Mouths::default()
        };
        (0..10)
            .map(|look| {
                mouths
                    .judge(
                        1,
                        &marks(30.0),
                        Some(degrees),
                        Some(open(look)),
                        look as u64 * 250_000,
                    )
                    .state
            })
            .collect()
    }

    #[test]
    fn a_talking_face_turned_35_degrees_is_speaking_only_with_the_switch() {
        let talking = |look: usize| if look.is_multiple_of(2) { 0.002 } else { 0.06 };
        let on = turned(true, 35.0, talking);
        assert!(
            on[4..].iter().all(|state| *state == SpeakingState::Yes),
            "{on:?}"
        );
        let off = turned(false, 35.0, talking);
        assert!(
            off.iter().all(|state| *state == SpeakingState::Unknown),
            "{off:?}"
        );
        assert!(
            turned(true, 41.0, talking)
                .iter()
                .all(|state| *state == SpeakingState::Unknown)
        );
    }

    #[test]
    fn a_still_face_turned_35_degrees_is_never_speaking() {
        let still = |look: usize| 0.002 + 0.0005 * ((look * 7 % 3) as f32 - 1.0);
        let on = turned(true, 35.0, still);
        assert!(
            on.iter().all(|state| *state != SpeakingState::Yes),
            "{on:?}"
        );
        assert!(on[4..].contains(&SpeakingState::No), "{on:?}");
    }

    #[test]
    fn a_corners_only_face_turned_35_degrees_stays_unknown_with_the_switch() {
        let mut mouths = Mouths {
            steady: true,
            ..Mouths::default()
        };
        let said: Vec<_> = (0..10)
            .map(|look| {
                mouths
                    .judge(1, &marks(30.0), Some(35.0), None, look * 250_000)
                    .state
            })
            .collect();
        assert!(
            said.iter().all(|state| *state == SpeakingState::Unknown),
            "{said:?}"
        );
    }

    #[test]
    fn a_gapped_window_never_says_yes() {
        let every: Vec<u64> = (0..10).filter(|look| look % 2 == 1).collect();
        // The head moving through the whole window leaves nothing to judge.
        let all: Vec<u64> = (0..10).collect();
        assert_eq!(
            last(true, 30.0, &all, &every, false).state,
            SpeakingState::Unknown
        );
    }

    /// Every verdict over meshed looks 250 ms apart with the switch on, each
    /// look's eye distance and `mouth_open`, the head moving at `moving`.
    fn moving_each(eyes: &[f32], moving: &[usize], open: &[f32]) -> Vec<SpeakingState> {
        let mut mouths = Mouths {
            steady: true,
            ..Mouths::default()
        };
        (0..eyes.len())
            .map(|look| {
                mouths.set_head_moved(Some(moving.contains(&look)), 0);
                mouths
                    .judge(
                        1,
                        &marks(eyes[look]),
                        Some(0.0),
                        Some(open[look]),
                        look as u64 * 250_000,
                    )
                    .state
            })
            .collect()
    }

    /// One lip step of 0.022 on the last look, every earlier look 0.002.
    fn one_step() -> Vec<f32> {
        (0..10)
            .map(|look| if look == 9 { 0.024 } else { 0.002 })
            .collect()
    }

    #[test]
    fn two_held_pairs_with_one_lip_step_in_a_moved_window_are_not_yes() {
        // The review's case: the head moves at looks 1 to 6, so of the
        // window's eight pairs only (7,8) and (8,9) are held, one stepping
        // 0.022: sqrt(0.022^2 / 2) = 0.0156 over two pairs, 0.0078 over eight.
        let said = moving_each(&[30.0; 10], &[1, 2, 3, 4, 5, 6], &one_step());
        assert_ne!(said[9], SpeakingState::Yes, "{said:?}");
    }

    #[test]
    fn two_held_pairs_with_one_lip_step_after_eye_steps_are_not_yes() {
        // The same two held pairs, the others left out by the eye step alone,
        // the head still.
        let eyes = [20.0, 21.5, 20.0, 21.5, 20.0, 21.5, 20.0, 21.5, 21.5, 21.5];
        let said = moving_each(&eyes, &[], &one_step());
        assert_ne!(said[9], SpeakingState::Yes, "{said:?}");
    }

    #[test]
    fn three_held_pairs_of_talking_in_a_moved_window_are_yes() {
        // The head moves at looks 1 to 5, leaving (6,7), (7,8) and (8,9),
        // each a lip step of 0.02: sqrt(3 * 0.02^2 / 4) = 0.0173. Over the
        // window's eight pairs it would be 0.0122, `unknown`.
        let open: Vec<f32> = (0..10)
            .map(|look| if look % 2 == 0 { 0.002 } else { 0.022 })
            .collect();
        let said = moving_each(&[30.0; 10], &[1, 2, 3, 4, 5], &open);
        assert_eq!(said[9], SpeakingState::Yes, "{said:?}");
    }

    #[test]
    fn a_still_face_while_the_head_moves_is_never_speaking() {
        // The mouth reads open only on moving looks, which come in bursts;
        // the still looks between jitter by 0.0005.
        let moving = [2, 3, 7, 8, 9, 13, 16, 17, 18, 19];
        let open: Vec<f32> = (0..24)
            .map(|look| {
                if moving.contains(&look) {
                    0.06
                } else {
                    0.002 + 0.0005 * ((look * 7 % 3) as f32 - 1.0)
                }
            })
            .collect();
        let said = moving_each(&[30.0; 24], &moving, &open);
        assert!(!said.contains(&SpeakingState::Yes), "{said:?}");
        assert!(said.contains(&SpeakingState::No), "{said:?}");
    }

    fn turning(yaw: f64) -> lamp_msgs::JointState {
        lamp_msgs::JointState {
            name: ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"]
                .map(str::to_owned)
                .to_vec(),
            position: vec![0.0; 5],
            velocity: vec![yaw, 0.0, 0.0, 0.0, 0.0],
            effort: vec![],
            commanded: vec![],
        }
    }

    #[test]
    fn the_head_moves_only_when_the_aim_turns_past_the_still_bar() {
        let bar = HEAD_MOVED_RADIANS_A_SECOND;
        assert!(head_moved(&turning(bar * 1.5)));
        assert!(head_moved(&turning(-bar * 1.5)));
        assert!(!head_moved(&turning(bar * 0.5)));
        // A reading without speeds says nothing of turning.
        let mut unsaid = turning(bar * 2.0);
        unsaid.velocity.clear();
        assert!(!head_moved(&unsaid));
    }

    /// A history holding these readings: each its offset from the capture
    /// in ms, and whether the head was turning.
    fn history(capture: u64, readings: &[(i64, bool)]) -> JointHistory {
        let mut history = JointHistory::default();
        for (off, moving) in readings {
            let speed = if *moving {
                HEAD_MOVED_RADIANS_A_SECOND * 2.0
            } else {
                0.0
            };
            history.push(&turning(speed), capture.saturating_add_signed(*off), false);
        }
        history
    }

    #[test]
    fn a_reading_missing_expired_or_not_fresh_at_the_capture_is_unknown() {
        let fresh = crate::full_look::FRESH_MS as i64;
        let frame = 10_000;
        assert_eq!(JointHistory::default().head_moved_at(frame), None);
        let mut expired = JointHistory::default();
        expired.push(&turning(HEAD_MOVED_RADIANS_A_SECOND * 2.0), frame, true);
        assert_eq!(expired.head_moved_at(frame), None);
        // Older than the capture, or newer (judged after a slow mesh).
        assert_eq!(
            history(frame, &[(-fresh - 1, false)]).head_moved_at(frame),
            None
        );
        assert_eq!(
            history(frame, &[(fresh + 1, false)]).head_moved_at(frame),
            None
        );
        assert_eq!(
            history(frame, &[(-fresh, false)]).head_moved_at(frame),
            Some(false)
        );
        assert_eq!(
            history(frame, &[(fresh, true)]).head_moved_at(frame),
            Some(true)
        );
    }

    #[test]
    fn a_still_reading_after_the_capture_counts_though_the_newest_is_stale() {
        // Joints every 80 ms, but the loop kept only what it read between
        // slow looks: one 200 ms before the capture, then 100 and 180 ms
        // after it, a frame 200 ms old at its look (lamp-52e6, #4558). The
        // newest is past FRESH_MS; the one 100 ms after the capture is not.
        let frame = 50_000;
        let joints = history(frame, &[(-200, false), (100, false), (180, false)]);
        assert_eq!(joints.head_moved_at(frame), Some(false));
    }

    #[test]
    fn the_reading_nearest_the_capture_says_whether_the_head_moved() {
        let frame = 50_000;
        let joints = history(frame, &[(-120, false), (30, true), (150, false)]);
        assert_eq!(joints.head_moved_at(frame), Some(true));
        let joints = history(frame, &[(-120, true), (-20, false), (60, true)]);
        assert_eq!(joints.head_moved_at(frame), Some(false));
    }

    #[test]
    fn no_reading_near_the_capture_either_side_is_unknown_and_its_pairs_drop() {
        let frame = 50_000;
        let joints = history(frame, &[(-200, false), (170, false), (250, false)]);
        let moved = joints.head_moved_at(frame);
        assert_eq!(moved, None);
        // Unknown is taken as moving: a stale still never counts.
        let mut mouths = Mouths {
            steady: true,
            ..Mouths::default()
        };
        mouths.set_head_moved(moved, 200);
        assert!(mouths.head_moved);
    }

    #[test]
    fn the_joints_are_read_at_most_every_40_ms_not_each_pass() {
        // 1000 loop passes in one second, one every millisecond.
        let mut joints = JointHistory::default();
        let reads = (0..1_000u64)
            .filter(|pass| joints.read_due(7_000_000 + pass * 1_000))
            .count();
        assert!(reads <= 25, "{reads} reads in a second");
        // Still often enough to catch each 80 ms reading.
        assert!(reads >= 20, "{reads} reads in a second");
    }

    #[test]
    fn the_joint_history_keeps_about_a_second() {
        let mut joints = JointHistory::default();
        let still = turning(0.0);
        for at in (0..100_000).step_by(80) {
            joints.push(&still, at, false);
            // The same reading read again on the next pass is not kept twice.
            joints.push(&still, at, false);
        }
        assert!(
            joints.readings.len() as u64 <= JOINT_HISTORY_MS / 80 + 1,
            "{}",
            joints.readings.len()
        );
        assert_eq!(joints.head_moved_at(99_920 - JOINT_HISTORY_MS - 200), None);
        assert_eq!(joints.head_moved_at(99_920), Some(false));
        // A clock gone back starts again rather than refusing every reading.
        joints.push(&still, 5_000, false);
        assert_eq!(joints.readings.len(), 1);
        assert_eq!(joints.head_moved_at(5_000), Some(false));
    }

    #[test]
    fn the_mouth_diagnostic_says_the_frames_age_and_the_head_at_it() {
        let line = |head: Option<Option<bool>>| {
            let mut mouths = Mouths {
                steady: true,
                ..Mouths::default()
            };
            if let Some(moved) = head {
                mouths.set_head_moved(moved, 230);
            }
            let (_, diagnostic) =
                mouths.judge_with_diagnostics(1, &marks(30.0), Some(0.0), Some(0.01), 0);
            serde_json::to_string(&diagnostic).unwrap()
        };
        for (moved, word) in [
            (Some(true), "moving"),
            (Some(false), "still"),
            (None, "unknown"),
        ] {
            let said = line(Some(moved));
            assert!(said.contains("\"frame_age_ms\":230"), "{said}");
            assert!(said.contains(&format!("\"head\":\"{word}\"")), "{said}");
        }
        // Never told (the switch off): the line is as it was.
        let said = line(None);
        assert!(
            !said.contains("frame_age_ms") && !said.contains("\"head\""),
            "{said}"
        );
    }

    #[test]
    fn a_look_whose_head_motion_is_unknown_has_its_pairs_left_out() {
        // The mouth reads open only at looks with no fresh reading: left out
        // as moving looks are, so `no`; read as still they would be `yes`.
        let at = [3, 7];
        let said = |unknown_moves: bool| {
            let mut mouths = Mouths {
                steady: true,
                ..Mouths::default()
            };
            let mut said = UNKNOWN;
            for look in 0..10 {
                let blind = at.contains(&look);
                mouths.set_head_moved(
                    if blind && unknown_moves {
                        None
                    } else {
                        Some(false)
                    },
                    0,
                );
                let gap = if blind { 0.06 } else { 0.002 };
                said = mouths.judge(1, &marks(30.0), Some(0.0), Some(gap), look * 250_000);
            }
            said.state
        };
        assert_eq!(said(true), SpeakingState::No);
        assert_eq!(said(false), SpeakingState::Yes);
    }

    #[test]
    fn too_few_steady_pairs_name_their_own_reason() {
        let mut mouths = Mouths {
            steady: true,
            ..Mouths::default()
        };
        let mut reason = Reason::Mesh;
        for look in 0..10 {
            mouths.set_head_moved(Some((1..=7).contains(&look)), 0);
            let (_, detail) = mouths.judge_with_diagnostics(
                1,
                &marks(30.0),
                Some(0.0),
                Some(0.002),
                look * 250_000,
            );
            reason = detail.reason;
        }
        assert_eq!(reason, Reason::FewSteadyPairs);
    }
}

#[cfg(test)]
mod lips_tests {
    //! `LAMP_EYES_SPEAKING_LIPS` (scholes-P3): the lips opening and shutting
    //! over a window's fit looks, not the look-to-look score.
    use super::*;

    fn marks(eyes: f32) -> [(f32, f32); 5] {
        [
            (0.0, 0.0),
            (eyes, 0.0),
            (eyes / 2.0, 10.0),
            (0.0, 20.0),
            (eyes, 20.0),
        ]
    }

    /// Every verdict over meshed looks 250 ms apart, with each look's eye
    /// distance, turn, `mouth_open` and whether the head moved.
    fn each(lips: bool, looks: &[(f32, f32, f32, bool)]) -> Vec<(SpeakingState, Reason)> {
        let mut mouths = Mouths {
            steady: true,
            lips,
            ..Mouths::default()
        };
        looks
            .iter()
            .enumerate()
            .map(|(at, &(eyes, turn, open, moved))| {
                mouths.set_head_moved(Some(moved), 0);
                let (said, detail) = mouths.judge_with_diagnostics(
                    1,
                    &marks(eyes),
                    Some(turn),
                    Some(open),
                    at as u64 * 250_000,
                );
                (said.state, detail.reason)
            })
            .collect()
    }

    fn states(said: &[(SpeakingState, Reason)]) -> Vec<SpeakingState> {
        said.iter().map(|(state, _)| *state).collect()
    }

    /// Talking: the lips open and shut look to look while the detector's
    /// eye distance steps 7.5% on every step, as a talking face's own marks
    /// do at the desk (30% of steps in the identity recordings, more here).
    fn talking() -> Vec<(f32, f32, f32, bool)> {
        (0..12)
            .map(|look| {
                let eyes = if look % 2 == 0 { 20.0 } else { 21.5 };
                let open = [0.003, 0.03, 0.004, 0.022, 0.002, 0.035][look % 6];
                (eyes, 5.0, open, false)
            })
            .collect()
    }

    #[test]
    fn a_talking_face_whose_eyes_step_is_speaking_only_with_the_switch() {
        let without = states(&each(false, &talking()));
        assert!(
            without[4..]
                .iter()
                .all(|state| *state == SpeakingState::Unknown),
            "{without:?}"
        );
        let with = states(&each(true, &talking()));
        assert!(
            with[4..].iter().all(|state| *state == SpeakingState::Yes),
            "{with:?}"
        );
    }

    #[test]
    fn a_still_face_is_not_speaking_shut_or_resting_open() {
        for open in [0.002, 0.004, 0.04] {
            let still: Vec<_> = (0..12).map(|_| (20.0, 5.0, open, false)).collect();
            let said = states(&each(true, &still));
            assert!(
                said[4..].iter().all(|state| *state == SpeakingState::No),
                "{open}: {said:?}"
            );
        }
    }

    #[test]
    fn a_still_face_resting_near_0_01_with_the_meshes_jitter_is_not_speaking() {
        // A seated face resting with its lips just apart: `mouth_open` about
        // 0.010, moving look to look by the mesh's own jitter and the NPU
        // mesh's drift against the CPU's (0.0011 to 0.0036, docs/npu.md), so
        // between 0.0064 and 0.0136. It crosses the shut bar (0.008) but never
        // reaches the open one, so it is never read speaking.
        let drift = [
            0.0, 0.0036, -0.0036, 0.0011, -0.0011, 0.0024, -0.0024, 0.0036, -0.0036, 0.0,
        ];
        let still: Vec<_> = (0..20)
            .map(|look| (20.0, 5.0, 0.010 + drift[look % drift.len()], false))
            .collect();
        let said = states(&each(true, &still));
        assert!(!said.contains(&SpeakingState::Yes), "{said:?}");
        assert!(
            said[4..].iter().all(|state| *state == SpeakingState::No),
            "{said:?}"
        );
    }

    #[test]
    fn talking_lips_still_cross_with_the_npu_meshes_drift() {
        // The NPU mesh reads `mouth_open` up to 0.0036 off the CPU's. A talking
        // face's shut lips (0.002 to 0.004) read up to 0.0076 with it, still
        // under the shut bar (0.008), and its open ones (0.022 to 0.035) down
        // to 0.0184, still over the open bar: it is read speaking either way.
        const NPU_DRIFT: f32 = 0.0036;
        let talking = [0.004, 0.035, 0.002, 0.022, 0.003, 0.03];
        let looks: Vec<_> = (0..12)
            .map(|look| {
                let open = talking[look % talking.len()];
                // Shut lips drift up, open ones down: the worst case.
                let drifted = if open < LIPS_SHUT_AT {
                    open + NPU_DRIFT
                } else {
                    open - NPU_DRIFT
                };
                (20.0, 5.0, drifted, false)
            })
            .collect();
        let said = states(&each(true, &looks));
        assert!(
            said[4..].iter().all(|state| *state == SpeakingState::Yes),
            "{said:?}"
        );
    }

    #[test]
    fn a_reading_at_a_bar_is_on_its_side_and_one_just_inside_is_between() {
        // Exactly `LIPS_OPEN_AT` is open and exactly `LIPS_SHUT_AT` shut: a
        // mouth moving between the two opens and shuts.
        let at_bars: Vec<_> = (0..12)
            .map(|look| {
                let open = if look % 2 == 0 {
                    LIPS_SHUT_AT
                } else {
                    LIPS_OPEN_AT
                };
                (20.0, 5.0, open, false)
            })
            .collect();
        let said = states(&each(true, &at_bars));
        assert!(
            said[4..].iter().all(|state| *state == SpeakingState::Yes),
            "{said:?}"
        );
        // Just inside both bars every reading is between them: no side, so
        // no crossing.
        let inside: Vec<_> = (0..12)
            .map(|look| {
                let open = if look % 2 == 0 {
                    LIPS_SHUT_AT + 0.0001
                } else {
                    LIPS_OPEN_AT - 0.0001
                };
                (20.0, 5.0, open, false)
            })
            .collect();
        let said = states(&each(true, &inside));
        assert!(
            said[4..].iter().all(|state| *state == SpeakingState::No),
            "{said:?}"
        );
    }

    #[test]
    fn a_still_face_whose_box_flips_between_two_open_readings_is_not_speaking() {
        // #4585's flipping screen face: the crop moves with the box and
        // `mouth_open` jumps 0.04 to 0.06, never shut.
        let looks: Vec<_> = [18.2, 16.8, 18.2, 18.2, 16.8, 18.2, 16.8, 16.8, 18.2, 16.8]
            .iter()
            .map(|&eyes| (eyes, 0.0, if eyes > 17.5 { 0.06 } else { 0.04 }, false))
            .collect();
        let said = states(&each(true, &looks));
        assert!(!said.contains(&SpeakingState::Yes), "{said:?}");
    }

    /// #9638's HOLD P3-3, the two-person route: a still face whose box flips
    /// so that `mouth_open` crosses both bars (0.006 to 0.02, the eye
    /// distance stepping 8%, over `MOST_EYES_STEP`). The lips keep every fit
    /// look, so they read it opening and shutting: `yes` with LIPS, and with
    /// HEARD while a line is heard whatever LIPS is (with two near faces SPAN
    /// gives HEARD's reading). STEADY alone drops each pair across a flip and
    /// never reads it `yes`. Pinned as it is, so a change to it is seen.
    #[test]
    fn a_still_face_whose_box_flips_across_both_bars_reads_yes_on_the_lips() {
        let flips = [18.2, 16.8, 18.2, 18.2, 16.8, 18.2, 16.8, 16.8, 18.2, 16.8];
        let looks: Vec<_> = flips
            .iter()
            .map(|&eyes| (eyes, 0.0, if eyes > 17.5 { 0.02 } else { 0.006 }, false))
            .collect();
        let lips = states(&each(true, &looks));
        assert!(lips.contains(&SpeakingState::Yes), "{lips:?}");
        let steady = states(&each(false, &looks));
        assert!(!steady.contains(&SpeakingState::Yes), "{steady:?}");
        for line in [false, true] {
            let mut mouths = Mouths {
                steady: true,
                heard: true,
                ..Mouths::default()
            };
            let said: Vec<_> = looks
                .iter()
                .enumerate()
                .map(|(at, &(eyes, turn, open, moved))| {
                    mouths.set_head_moved(Some(moved), 0);
                    mouths.set_line_heard(line);
                    mouths
                        .judge(1, &marks(eyes), Some(turn), Some(open), at as u64 * 250_000)
                        .state
                })
                .collect();
            assert_eq!(said.contains(&SpeakingState::Yes), line, "{line}: {said:?}");
        }
    }

    #[test]
    fn one_opening_that_stays_open_is_speaking_only_while_the_shut_looks_last() {
        // A mouth that opens and stays open (a smile, a yawn) crosses once:
        // `yes` until the shut looks leave the 2 s window, then `no`. The
        // identity recordings' one held smile read so (scholes-P3).
        let looks: Vec<_> = (0..16)
            .map(|look| (20.0, 5.0, if look < 6 { 0.002 } else { 0.05 }, false))
            .collect();
        let said = states(&each(true, &looks));
        // One open look and one crossing: under `LIPS_LEAST_OPEN` (#9638's
        // HOLD P2-1: this fails with the bar at 1).
        assert_eq!(said[6], SpeakingState::No, "{said:?}");
        assert_eq!(said[7], SpeakingState::Yes, "{said:?}");
        assert!(
            said[14..].iter().all(|state| *state == SpeakingState::No),
            "{said:?}"
        );
    }

    #[test]
    fn looks_turned_past_30_degrees_or_shrunk_are_not_fit() {
        let turned: Vec<_> = talking()
            .into_iter()
            .map(|(eyes, _, open, moved)| (eyes, 35.0, open, moved))
            .collect();
        let said = each(true, &turned);
        assert!(
            said[4..]
                .iter()
                .all(|look| *look == (SpeakingState::Unknown, Reason::FewFitLooks)),
            "{said:?}"
        );
        // A face leaning away: its eyes at 15 px of the window's 20 read the
        // lips open on every other look, while the near looks stay shut.
        let leaning: Vec<_> = (0..12)
            .map(|look| {
                if look % 2 == 0 {
                    (20.0, 5.0, 0.002, false)
                } else {
                    (15.0, 5.0, 0.04, false)
                }
            })
            .collect();
        let said = each(true, &leaning);
        assert!(
            said[4..]
                .iter()
                .all(|(state, _)| *state != SpeakingState::Yes),
            "{said:?}"
        );
    }

    #[test]
    fn looks_taken_while_the_head_moved_are_not_fit() {
        let moving: Vec<_> = talking()
            .into_iter()
            .enumerate()
            .map(|(look, (eyes, turn, open, _))| (eyes, turn, open, look % 3 != 0))
            .collect();
        let said = each(true, &moving);
        assert!(
            said[4..]
                .iter()
                .all(|look| *look == (SpeakingState::Unknown, Reason::FewFitLooks)),
            "{said:?}"
        );
    }
}

#[cfg(test)]
mod heard_tests {
    //! `LAMP_EYES_SPEAKING_HEARD` (#9157): a face is read speaking only while
    //! the voice hears a line, and while one is, by the score or the lips.
    use super::*;

    fn marks(eyes: f32) -> [(f32, f32); 5] {
        [
            (0.0, 0.0),
            (eyes, 0.0),
            (eyes / 2.0, 10.0),
            (0.0, 20.0),
            (eyes, 20.0),
        ]
    }

    /// Every verdict over meshed looks 250 ms apart, the head still, a face
    /// turned 5 degrees with its eyes 20 px apart: each look's `mouth_open`
    /// and whether the voice heard a line at it.
    fn each(heard: bool, lips: bool, looks: &[(f32, bool)]) -> Vec<(SpeakingState, Reason)> {
        let mut mouths = Mouths {
            steady: true,
            lips,
            heard,
            ..Mouths::default()
        };
        looks
            .iter()
            .enumerate()
            .map(|(at, &(open, line))| {
                mouths.set_head_moved(Some(false), 0);
                mouths.set_line_heard(line);
                let (said, detail) = mouths.judge_with_diagnostics(
                    1,
                    &marks(20.0),
                    Some(5.0),
                    Some(open),
                    at as u64 * 250_000,
                );
                (said.state, detail.reason)
            })
            .collect()
    }

    fn states(said: &[(SpeakingState, Reason)]) -> Vec<SpeakingState> {
        said.iter().map(|(state, _)| *state).collect()
    }

    /// Talking: the mouth opens and shuts every look, which the look-to-look
    /// score and the lips both read.
    fn talking(line: bool) -> Vec<(f32, bool)> {
        (0..12)
            .map(|look| ([0.003, 0.03, 0.004, 0.022, 0.002, 0.035][look % 6], line))
            .collect()
    }

    /// One word: the lips open for two looks and shut, which the score
    /// (0.0096 over the window) misses and the lips read.
    fn one_word(line: bool) -> Vec<(f32, bool)> {
        (0..12)
            .map(|look| (if (5..7).contains(&look) { 0.021 } else { 0.003 }, line))
            .collect()
    }

    #[test]
    fn off_the_line_heard_changes_nothing() {
        for line in [false, true] {
            let said = states(&each(false, false, &talking(line)));
            assert!(
                said[4..].iter().all(|state| *state == SpeakingState::Yes),
                "{line}: {said:?}"
            );
        }
    }

    #[test]
    fn with_no_line_heard_a_talking_face_is_not_speaking() {
        for lips in [false, true] {
            let said = each(true, lips, &talking(false));
            assert!(
                said[4..]
                    .iter()
                    .all(|said| *said == (SpeakingState::No, Reason::NotHeard)),
                "{lips}: {said:?}"
            );
        }
    }

    #[test]
    fn while_a_line_is_heard_a_talking_face_is_speaking() {
        for lips in [false, true] {
            let said = states(&each(true, lips, &talking(true)));
            assert!(
                said[4..].iter().all(|state| *state == SpeakingState::Yes),
                "{lips}: {said:?}"
            );
        }
    }

    #[test]
    fn while_a_line_is_heard_the_lips_catch_what_the_score_misses() {
        // Off, the score alone reads the one word `no`; with the switch and
        // a line heard, the lips read it `yes` whether or not LIPS is on.
        let off = states(&each(false, false, &one_word(true)));
        assert!(!off.contains(&SpeakingState::Yes), "{off:?}");
        for lips in [false, true] {
            let said = states(&each(true, lips, &one_word(true)));
            assert_eq!(said[7], SpeakingState::Yes, "{lips}: {said:?}");
            let quiet = states(&each(true, lips, &one_word(false)));
            assert!(!quiet.contains(&SpeakingState::Yes), "{lips}: {quiet:?}");
        }
    }

    #[test]
    fn while_a_line_is_heard_with_lips_on_the_score_still_reads_speaking() {
        // LIPS alone reads a mouth that never shuts `no`; with a line heard
        // the look-to-look score, which reads it, still says `yes`.
        let wide: Vec<_> = (0..12)
            .map(|look| ([0.03, 0.06, 0.032, 0.058, 0.03, 0.06][look % 6], true))
            .collect();
        let lips_alone = states(&each(false, true, &wide));
        assert!(!lips_alone.contains(&SpeakingState::Yes), "{lips_alone:?}");
        let said = states(&each(true, true, &wide));
        assert!(
            said[4..].iter().all(|state| *state == SpeakingState::Yes),
            "{said:?}"
        );
    }

    #[test]
    fn a_still_face_stays_not_speaking_while_a_line_is_heard() {
        for open in [0.002, 0.04] {
            let still: Vec<_> = (0..12).map(|_| (open, true)).collect();
            let said = states(&each(true, true, &still));
            assert!(
                said[4..].iter().all(|state| *state == SpeakingState::No),
                "{open}: {said:?}"
            );
        }
    }
}

#[cfg(test)]
mod span_tests {
    //! `LAMP_EYES_SPEAKING_SPAN` (#9157): HEARD_SPAN exact with the Light-ASD
    //! running-mean veto, live.
    use super::*;

    fn marks(eyes: f32) -> [(f32, f32); 5] {
        [
            (0.0, 0.0),
            (eyes, 0.0),
            (eyes / 2.0, 10.0),
            (0.0, 20.0),
            (eyes, 20.0),
        ]
    }

    /// Face 1's verdicts at looks 250 ms apart from 0, its mouth still: the
    /// line open from `began` (none: closed), `alone` the one near face.
    fn each(
        span: bool,
        began: Option<u64>,
        alone: Option<u32>,
        verdicts: Option<std::sync::Arc<crate::asd::Verdicts>>,
    ) -> Vec<(SpeakingState, Reason, Option<SpeakingFrom>)> {
        let mut mouths = Mouths {
            steady: true,
            heard: true,
            span,
            ..Mouths::default()
        };
        if let Some(verdicts) = verdicts {
            mouths.set_asd(verdicts);
        }
        (0..8u64)
            .map(|look| {
                mouths.set_head_moved(Some(false), 0);
                mouths.set_line_heard(began.is_some());
                mouths.set_span(began);
                mouths.set_alone(alone);
                let (said, detail) = mouths.judge_with_diagnostics(
                    1,
                    &marks(20.0),
                    Some(5.0),
                    Some(0.004),
                    look * 250_000,
                );
                (said.state, detail.reason, said.from)
            })
            .collect()
    }

    /// [`each`] with `LAMP_EYES_SPEAKING_ASD=on` asked, and these verdicts if
    /// the read started.
    fn each_asd_asked(
        began: Option<u64>,
        verdicts: Option<std::sync::Arc<crate::asd::Verdicts>>,
    ) -> Vec<(SpeakingState, Reason, Option<SpeakingFrom>)> {
        let mut mouths = Mouths {
            steady: true,
            heard: true,
            span: true,
            span_needs_asd: true,
            ..Mouths::default()
        };
        if let Some(verdicts) = verdicts {
            mouths.set_asd(verdicts);
        }
        (0..8u64)
            .map(|look| {
                mouths.set_head_moved(Some(false), 0);
                mouths.set_line_heard(began.is_some());
                mouths.set_span(began);
                mouths.set_alone(Some(1));
                let (said, detail) = mouths.judge_with_diagnostics(
                    1,
                    &marks(20.0),
                    Some(5.0),
                    Some(0.004),
                    look * 250_000,
                );
                (said.state, detail.reason, said.from)
            })
            .collect()
    }

    /// Reads failing from 0 to `READS_LOST_AFTER_US`, none landing.
    fn lost_reads() -> std::sync::Arc<crate::asd::Verdicts> {
        let verdicts = std::sync::Arc::new(crate::asd::Verdicts::default());
        assert!(!verdicts.read_failed(0));
        assert!(verdicts.read_failed(crate::asd::READS_LOST_AFTER_US));
        verdicts
    }

    /// #10092's HOLD P2: a face at the desk through a minute of quiet, the
    /// voice's MFCC socket connected and sending nothing (it sends heard
    /// lines' sound only). No due second is a failed read, so the line that
    /// follows is read with SPAN from its first look. With the socket gone
    /// the sound's source is missing: the reads are lost and SPAN falls back,
    /// as before.
    #[test]
    fn a_face_through_a_minute_of_quiet_has_span_from_the_next_lines_first_look() {
        use crate::asd::{Counts, Cropper, FRAME_US, FaceBox, Grey, Sound};
        let picture = vec![128u8; 160 * 120];
        let grey = Grey {
            width: 160,
            height: 120,
            bytes: &picture,
        };
        let faces = [(
            1u32,
            FaceBox {
                x1: 50.0,
                y1: 30.0,
                x2: 110.0,
                y2: 90.0,
            },
        )];
        let minute = 60_000_000u64;
        for connected in [true, false] {
            let verdicts = std::sync::Arc::new(crate::asd::Verdicts::default());
            let counts = std::sync::Arc::new(std::sync::Mutex::new(Counts::default()));
            let mut cropper = Cropper::new(counts.clone()).with_verdicts(verdicts.clone());
            let mut quiet = Sound::default();
            quiet.set_voice_connected(connected);
            for frame in 0..minute / FRAME_US {
                let at_us = frame * FRAME_US;
                cropper.frame(
                    at_us,
                    &grey,
                    (0, 0),
                    (160, 120),
                    &faces,
                    true,
                    at_us,
                    &quiet,
                );
            }
            let no_sound = counts.lock().unwrap().no_sound;
            assert!(
                no_sound >= 50,
                "{connected}: {no_sound} seconds with no sound"
            );
            assert_eq!(verdicts.reads_lost(), !connected, "{connected}");
            let mut mouths = Mouths {
                steady: true,
                heard: true,
                span: true,
                span_needs_asd: true,
                ..Mouths::default()
            };
            mouths.set_asd(verdicts);
            mouths.set_head_moved(Some(false), 0);
            mouths.set_line_heard(true);
            mouths.set_span(Some(minute));
            mouths.set_alone(Some(1));
            let (said, detail) = mouths.judge_with_diagnostics(
                1,
                &marks(20.0),
                Some(5.0),
                Some(0.004),
                minute + 250_000,
            );
            if connected {
                assert_eq!(
                    (said.state, detail.reason, said.from),
                    (SpeakingState::Yes, Reason::Span, Some(SpeakingFrom::Heard))
                );
            } else {
                assert_ne!(detail.reason, Reason::Span);
                assert_ne!(said.state, SpeakingState::Yes);
            }
        }
    }

    /// The review's P2 on the switch-on: a lamp without Light-ASD's head reads
    /// the one near face as without SPAN, never speaking for any line heard.
    #[test]
    fn with_light_asd_asked_and_no_head_span_reads_as_without_it() {
        let without = each(false, Some(0), Some(1), None);
        assert!(
            without
                .iter()
                .all(|(state, _, _)| *state != SpeakingState::Yes)
        );
        assert_eq!(each_asd_asked(Some(0), None), without);
        // Light-ASD not asked (development): SPAN as before, nothing to veto.
        assert!(
            each(true, Some(0), Some(1), None)
                .iter()
                .all(|(state, reason, _)| *state == SpeakingState::Yes && *reason == Reason::Span)
        );
    }

    /// lamp-npu without `asd_visual` or `asd_audio`, or no sound for the reads:
    /// failing for half a minute, the reads are lost and SPAN reads as without
    /// it, each such look counted; until then, SPAN as before.
    #[test]
    fn with_the_npu_lacking_light_asd_span_reads_as_without_it_and_counts_it() {
        let without = each(false, Some(0), Some(1), None);
        let verdicts = lost_reads();
        assert_eq!(each_asd_asked(Some(0), Some(verdicts.clone())), without);
        assert_eq!(verdicts.take_span_fell_back(), 8);
        // Failing, but not yet for half a minute: SPAN reads.
        let failing = std::sync::Arc::new(crate::asd::Verdicts::default());
        assert!(!failing.read_failed(0));
        assert!(!failing.read_failed(crate::asd::READS_LOST_AFTER_US - 1));
        assert!(
            each_asd_asked(Some(0), Some(failing.clone()))
                .iter()
                .all(|(state, reason, _)| *state == SpeakingState::Yes && *reason == Reason::Span)
        );
        assert_eq!(failing.take_span_fell_back(), 0);
    }

    /// A read landing again brings SPAN back.
    #[test]
    fn a_read_landing_again_brings_span_back() {
        let verdicts = lost_reads();
        assert!(verdicts.read_landed());
        assert!(!verdicts.reads_lost());
        assert!(
            each_asd_asked(Some(0), Some(verdicts.clone()))
                .iter()
                .all(|(state, reason, _)| *state == SpeakingState::Yes && *reason == Reason::Span)
        );
        assert_eq!(verdicts.take_span_fell_back(), 0);
    }

    #[test]
    fn the_one_near_face_is_speaking_while_the_line_is_open() {
        let said = each(true, Some(0), Some(1), None);
        assert!(
            said.iter()
                .all(|said| *said == (SpeakingState::Yes, Reason::Span, Some(SpeakingFrom::Heard))),
            "{said:?}"
        );
        // With no line open, no.
        let said = each(true, None, Some(1), None);
        assert!(
            said.iter().all(
                |(state, reason, _)| *state == SpeakingState::No && *reason == Reason::NotHeard
            )
        );
        // Off, the still mouth is never yes.
        let said = each(false, Some(0), Some(1), None);
        assert!(
            said.iter()
                .all(|(state, _, _)| *state != SpeakingState::Yes)
        );
    }

    #[test]
    fn with_two_near_faces_the_heard_reading_stands() {
        let said = each(true, Some(0), None, None);
        assert!(
            said.iter()
                .all(|(state, reason, _)| *state != SpeakingState::Yes && *reason != Reason::Span),
            "{said:?}"
        );
    }

    #[test]
    fn the_faces_light_asd_reads_since_the_line_began_veto_it() {
        let verdicts = std::sync::Arc::new(crate::asd::Verdicts::default());
        // A read before the line began does not count: under the bar.
        verdicts.record(1, 100, &[-5.0; 25]);
        // Since it began, one read well over the bar: not vetoed.
        verdicts.record(1, 300_000, &[0.5; 25]);
        let said = each(true, Some(200), Some(1), Some(verdicts.clone()));
        assert!(
            said[2..]
                .iter()
                .all(|(state, reason, _)| *state == SpeakingState::Yes && *reason == Reason::Span),
            "{said:?}"
        );
        // A second read far under: the mean since the line began is under
        // the bar from its end on.
        verdicts.record(1, 1_100_000, &[-6.0; 25]);
        let said = each(true, Some(200), Some(1), Some(verdicts));
        assert_eq!(
            said[4],
            (SpeakingState::Yes, Reason::Span, Some(SpeakingFrom::Heard))
        );
        assert!(
            said[5..]
                .iter()
                .all(|(state, reason, _)| *state == SpeakingState::No && *reason == Reason::AsdVeto),
            "{said:?}"
        );
    }

    #[test]
    fn the_running_mean_counts_every_frame_since_the_line_began() {
        let verdicts = crate::asd::Verdicts::default();
        assert_eq!(verdicts.running_mean(1, 0, 10), None);
        verdicts.record(1, 1_000, &[1.0, 3.0]);
        verdicts.record(1, 2_000, &[-1.0]);
        verdicts.record(2, 2_000, &[9.0]);
        assert_eq!(verdicts.running_mean(1, 0, 2_000), Some(1.0));
        assert_eq!(verdicts.running_mean(1, 1_000, 2_000), Some(-1.0));
        assert_eq!(verdicts.running_mean(1, 0, 1_500), Some(2.0));
        // The one near face's veto pools every id's reads.
        assert_eq!(verdicts.running_mean_any(0, 2_000), Some(3.0));
        assert_eq!(verdicts.running_mean_any(1_000, 2_000), Some(4.0));
        verdicts.clear();
        assert_eq!(verdicts.running_mean(1, 0, 2_000), None);
    }

    /// Face 1, the one near face, judged once at `now_us` in a line open since
    /// 0, with LONG_SPAN `long` and these reads: its state and reason.
    fn in_a_long_line(
        long: bool,
        verdicts: std::sync::Arc<crate::asd::Verdicts>,
        now_us: u64,
    ) -> (SpeakingState, Reason) {
        let mut mouths = Mouths {
            steady: true,
            heard: true,
            span: true,
            long_span: long,
            ..Mouths::default()
        };
        mouths.set_asd(verdicts);
        mouths.set_head_moved(Some(false), 0);
        mouths.set_line_heard(true);
        mouths.set_span(Some(0));
        mouths.set_alone(Some(1));
        let (said, detail) =
            mouths.judge_with_diagnostics(1, &marks(20.0), Some(5.0), Some(0.004), now_us);
        (said.state, detail.reason)
    }

    /// Reads a second apart from 1 s to 9 s well over both bars, so the mean
    /// since the line began stays over -1.75 whatever comes after.
    fn talking_reads() -> std::sync::Arc<crate::asd::Verdicts> {
        let verdicts = std::sync::Arc::new(crate::asd::Verdicts::default());
        for second in 1..=9u64 {
            verdicts.record(1, second * 1_000_000, &[2.0; 25]);
        }
        verdicts
    }

    #[test]
    fn once_the_line_is_over_ten_seconds_old_a_last_read_under_minus_one_vetoes_it() {
        let verdicts = talking_reads();
        // A read under -1.0 ending at 10.6 s; the running mean stays at 1.65.
        verdicts.record(1, 10_600_000, &[-1.5; 25]);
        assert!(verdicts.running_mean_any(0, 10_750_000).unwrap() > SPAN_ASD_VETO);
        // Before it ends, the last read is 9 s's: speaking.
        assert_eq!(
            in_a_long_line(true, verdicts.clone(), 10_500_000),
            (SpeakingState::Yes, Reason::Span)
        );
        // After it: vetoed by the last read alone.
        assert_eq!(
            in_a_long_line(true, verdicts.clone(), 10_750_000),
            (SpeakingState::No, Reason::AsdLongSpanVeto)
        );
        // A last read over -1.0 vetoes nothing.
        let verdicts = talking_reads();
        verdicts.record(1, 10_600_000, &[-0.5; 25]);
        assert_eq!(
            in_a_long_line(true, verdicts, 10_750_000),
            (SpeakingState::Yes, Reason::Span)
        );
    }

    #[test]
    fn a_line_ten_seconds_old_or_younger_is_judged_on_its_running_mean_alone() {
        let verdicts = talking_reads();
        verdicts.record(1, 9_600_000, &[-1.5; 25]);
        assert_eq!(
            in_a_long_line(true, verdicts.clone(), 9_750_000),
            (SpeakingState::Yes, Reason::Span)
        );
        // At exactly 10 s, not yet a long line.
        verdicts.record(1, 10_000_000, &[-1.5; 25]);
        assert_eq!(
            in_a_long_line(true, verdicts, 10_000_000),
            (SpeakingState::Yes, Reason::Span)
        );
    }

    #[test]
    fn with_long_span_off_a_long_lines_last_read_vetoes_nothing() {
        let verdicts = talking_reads();
        verdicts.record(1, 10_600_000, &[-1.5; 25]);
        for now_us in [10_750_000, 30_000_000] {
            assert_eq!(
                in_a_long_line(false, verdicts.clone(), now_us),
                (SpeakingState::Yes, Reason::Span)
            );
        }
        // The running mean's veto is as before with it on or off.
        let verdicts = std::sync::Arc::new(crate::asd::Verdicts::default());
        verdicts.record(1, 11_000_000, &[-3.0; 25]);
        for long in [false, true] {
            assert_eq!(
                in_a_long_line(long, verdicts.clone(), 11_250_000).0,
                SpeakingState::No
            );
        }
        assert_eq!(
            in_a_long_line(true, verdicts, 11_250_000).1,
            Reason::AsdVeto
        );
    }

    #[test]
    fn a_last_read_older_than_a_verdict_stands_vetoes_nothing() {
        // The review's probe: reads at 2.0 from 1 to 9 s, one at -1.5 ending
        // at 10.6 s, then none (lamp-npu down, no sound, too few frames).
        let verdicts = talking_reads();
        verdicts.record(1, 10_600_000, &[-1.5; 25]);
        // 2.5 s after it, still fresh (a read lands up to 1.5 s late): vetoed.
        assert_eq!(
            in_a_long_line(true, verdicts.clone(), 13_100_000),
            (SpeakingState::No, Reason::AsdLongSpanVeto)
        );
        // Older: the reads stopped, no evidence of this second, so no veto.
        for now_us in [13_200_000, 40_000_000] {
            assert_eq!(
                in_a_long_line(true, verdicts.clone(), now_us),
                (SpeakingState::Yes, Reason::Span),
                "{now_us}"
            );
        }
    }

    /// Face 1 talking (its mouth opening and shutting) at 12 looks 250 ms
    /// apart from `from_us`, with two near faces (none alone), the line open
    /// since 0: each look's time, state and reason.
    fn two_faces_talking(
        long: bool,
        verdicts: std::sync::Arc<crate::asd::Verdicts>,
        from_us: u64,
    ) -> Vec<(u64, SpeakingState, Reason)> {
        let mut mouths = Mouths {
            steady: true,
            heard: true,
            span: true,
            long_span: long,
            ..Mouths::default()
        };
        mouths.set_asd(verdicts);
        (0..12u64)
            .map(|look| {
                let at = from_us + look * 250_000;
                mouths.set_head_moved(Some(false), 0);
                mouths.set_line_heard(true);
                mouths.set_span(Some(0));
                mouths.set_alone(None);
                let open = [0.003, 0.03, 0.004, 0.022, 0.002, 0.035][look as usize % 6];
                let (said, detail) =
                    mouths.judge_with_diagnostics(1, &marks(20.0), Some(5.0), Some(open), at);
                (at, said.state, detail.reason)
            })
            .collect()
    }

    #[test]
    fn with_two_near_faces_only_the_faces_own_fresh_last_read_vetoes_it() {
        let verdicts = talking_reads();
        // Its own read under -1.0 at 9.5 s is stale by its looks from 13 s
        // (over 2.5 s old): no evidence of those seconds.
        verdicts.record(1, 9_500_000, &[-1.5; 25]);
        // Another face's read far under the bar is not this face's.
        verdicts.record(2, 13_000_000, &[-3.0; 25]);
        let said = two_faces_talking(true, verdicts.clone(), 12_000_000);
        assert!(
            said[4..]
                .iter()
                .all(|(_, state, _)| *state == SpeakingState::Yes),
            "{said:?}"
        );
        // Its own fresh read under -1.0, ending at 13.6 s, vetoes it from then on.
        verdicts.record(1, 13_600_000, &[-1.5; 25]);
        let said = two_faces_talking(true, verdicts.clone(), 12_000_000);
        for (at, state, reason) in &said[4..] {
            if *at >= 13_600_000 {
                assert_eq!(
                    (*state, *reason),
                    (SpeakingState::No, Reason::AsdLongSpanVeto),
                    "{at}"
                );
            } else {
                assert_eq!(*state, SpeakingState::Yes, "{at}");
            }
        }
        // Off, the same reads veto nothing.
        let said = two_faces_talking(false, verdicts, 12_000_000);
        assert!(
            said[4..]
                .iter()
                .all(|(_, state, _)| *state == SpeakingState::Yes),
            "{said:?}"
        );
    }

    #[test]
    fn the_last_read_is_the_latest_since_the_line_began_and_pools_ids_for_any() {
        let verdicts = crate::asd::Verdicts::default();
        assert_eq!(verdicts.last_read(1, 0, 10), None);
        verdicts.record(1, 1_000, &[1.0, 3.0]);
        verdicts.record(1, 2_000, &[-1.0]);
        verdicts.record(2, 1_500, &[9.0]);
        assert_eq!(verdicts.last_read(1, 0, 2_000), Some(-1.0));
        assert_eq!(verdicts.last_read(1, 0, 1_999), Some(2.0));
        assert_eq!(verdicts.last_read(1, 2_000, 3_000), None);
        assert_eq!(verdicts.last_read_any(0, 1_600), Some(9.0));
        assert_eq!(verdicts.last_read_any(0, 2_000), Some(-1.0));
        assert_eq!(verdicts.last_read_any(1_500, 1_999), None);
        // Only a fresh read counts: 2.5 s after its end, then no more.
        assert_eq!(verdicts.last_read(1, 0, 2_502_000), Some(-1.0));
        assert_eq!(verdicts.last_read(1, 0, 3_502_000), None);
        assert_eq!(verdicts.last_read_any(0, 3_502_000), None);
    }

    /// Mouths with SPAN, and CARRY as `carry`, reading these verdicts.
    fn carrying(carry: bool, verdicts: std::sync::Arc<crate::asd::Verdicts>) -> Mouths {
        let mut mouths = Mouths {
            steady: true,
            heard: true,
            span: true,
            carry,
            ..Mouths::default()
        };
        mouths.set_asd(verdicts);
        mouths
    }

    /// Face `id` judged at `now_us` in a line open since `began`, `alone` the
    /// one near face, its mouth `open`, on `mouths` kept from look to look:
    /// its state and reason.
    fn look_at(
        mouths: &mut Mouths,
        id: u32,
        began: u64,
        alone: Option<u32>,
        open: f32,
        now_us: u64,
    ) -> (SpeakingState, Reason) {
        mouths.set_head_moved(Some(false), 0);
        mouths.set_line_heard(true);
        mouths.set_span(Some(began));
        mouths.set_alone(alone);
        let (said, detail) =
            mouths.judge_with_diagnostics(id, &marks(20.0), Some(5.0), Some(open), now_us);
        (said.state, detail.reason)
    }

    /// Face 1, the one near face, its mouth still: [`look_at`].
    fn look_in_line(mouths: &mut Mouths, began: u64, now_us: u64) -> (SpeakingState, Reason) {
        look_at(mouths, 1, began, Some(1), 0.004, now_us)
    }

    /// Others talk in a line open from 0 while face 1 is silent: two reads
    /// far under the bar, ending at 1 s and 2 s (two seconds of its sound).
    fn others_talking() -> std::sync::Arc<crate::asd::Verdicts> {
        let verdicts = std::sync::Arc::new(crate::asd::Verdicts::default());
        verdicts.record(1, 1_000_000, &[-3.0; 25]);
        verdicts.record(1, 2_000_000, &[-3.0; 25]);
        verdicts
    }

    /// Mouths with CARRY on that judged face 1 vetoed in the line from 0 at
    /// 2.25 s, on [`others_talking`]'s reads.
    fn vetoed_once() -> (Mouths, std::sync::Arc<crate::asd::Verdicts>) {
        let verdicts = others_talking();
        let mut mouths = carrying(true, verdicts.clone());
        assert_eq!(
            look_in_line(&mut mouths, 0, 2_250_000),
            (SpeakingState::No, Reason::AsdVeto)
        );
        (mouths, verdicts)
    }

    /// With Light-ASD's reads lost, SPAN reads as without it, so the carry has
    /// nothing to act on: the new line that would keep the face's last veto
    /// reads as LAMP_EYES_SPEAKING_HEARD does.
    #[test]
    fn with_light_asds_reads_lost_the_carry_cannot_act() {
        let (mut mouths, verdicts) = vetoed_once();
        assert!(!verdicts.read_failed(0));
        assert!(verdicts.read_failed(crate::asd::READS_LOST_AFTER_US));
        let (state, reason) = look_in_line(&mut mouths, 4_000_000, 4_250_000);
        assert_ne!(reason, Reason::AsdCarriedVeto);
        assert_ne!(reason, Reason::Span);
        assert_ne!(
            state,
            SpeakingState::Yes,
            "a still mouth, by HEARD's reading"
        );
        assert_eq!(verdicts.take_span_fell_back(), 1);
        // A read landing again: the carry as before.
        assert!(verdicts.read_landed());
        assert_eq!(
            look_in_line(&mut mouths, 4_000_000, 4_500_000),
            (SpeakingState::No, Reason::AsdCarriedVeto)
        );
    }

    #[test]
    fn a_new_line_with_no_read_yet_keeps_the_faces_last_veto_until_its_own_read_lands() {
        let (mut mouths, verdicts) = vetoed_once();
        // The talk pauses and comes back as a new line at 4 s, with no read
        // of its own yet: the face's last veto stands.
        assert_eq!(
            look_in_line(&mut mouths, 4_000_000, 4_250_000),
            (SpeakingState::No, Reason::AsdCarriedVeto)
        );
        // Its own first read lands, the face talking: the line's own mean
        // decides.
        verdicts.record(1, 5_000_000, &[1.0; 25]);
        assert_eq!(
            look_in_line(&mut mouths, 4_000_000, 5_250_000),
            (SpeakingState::Yes, Reason::Span)
        );
        // Off, the new line reads speaking until its own read lands.
        let mut mouths = carrying(false, others_talking());
        assert_eq!(
            look_in_line(&mut mouths, 0, 2_250_000),
            (SpeakingState::No, Reason::AsdVeto)
        );
        assert_eq!(
            look_in_line(&mut mouths, 4_000_000, 4_250_000),
            (SpeakingState::Yes, Reason::Span)
        );
    }

    /// #10077's HOLD P3-2, the bar's edge: reads averaging exactly
    /// `SPAN_ASD_VETO` veto nothing, the line's own or carried to the next
    /// line; just under it, both.
    #[test]
    fn a_mean_exactly_at_the_veto_bar_vetoes_nothing_and_just_under_it_both() {
        for (score, vetoed) in [(SPAN_ASD_VETO, false), (SPAN_ASD_VETO - 0.01, true)] {
            let verdicts = std::sync::Arc::new(crate::asd::Verdicts::default());
            verdicts.record(1, 1_000_000, &[score; 25]);
            verdicts.record(1, 2_000_000, &[score; 25]);
            let mut mouths = carrying(true, verdicts);
            let (own, carried) = if vetoed {
                (
                    (SpeakingState::No, Reason::AsdVeto),
                    (SpeakingState::No, Reason::AsdCarriedVeto),
                )
            } else {
                (
                    (SpeakingState::Yes, Reason::Span),
                    (SpeakingState::Yes, Reason::Span),
                )
            };
            assert_eq!(look_in_line(&mut mouths, 0, 2_250_000), own, "{score}");
            assert_eq!(
                look_in_line(&mut mouths, 4_000_000, 4_250_000),
                carried,
                "{score}"
            );
        }
    }

    /// Review P3 1: the carry lapses CARRY_US after its newest read's second
    /// ended, however many looks judge the line meanwhile (lamp-npu gone).
    #[test]
    fn a_carry_lapses_after_its_newest_read_however_many_looks_are_made() {
        let (mut mouths, _verdicts) = vetoed_once();
        // No read lands after 2 s; the line goes on, a look every 250 ms.
        for look in 0..30u64 {
            assert_eq!(
                look_in_line(&mut mouths, 0, 2_500_000 + look * 250_000),
                (SpeakingState::No, Reason::AsdVeto)
            );
        }
        // A new line at 9.9 s: up to CARRY_US after the newest read's end,
        // carried...
        assert_eq!(
            look_in_line(&mut mouths, 9_900_000, 2_000_000 + CARRY_US),
            (SpeakingState::No, Reason::AsdCarriedVeto)
        );
        // ...and not past it, though a look judged on reads came at 9.75 s.
        assert_eq!(
            look_in_line(&mut mouths, 9_900_000, 2_000_001 + CARRY_US),
            (SpeakingState::Yes, Reason::Span)
        );
    }

    /// Review P3 2: the evidence is the lone face's: it goes when that face
    /// changes, a second near face comes, none is near, or the camera closes.
    #[test]
    fn the_carry_is_the_lone_faces_and_goes_with_it_or_a_closed_camera() {
        // Another face alone for a look: face 1's evidence is gone.
        let (mut mouths, _verdicts) = vetoed_once();
        look_at(&mut mouths, 2, 3_000_000, Some(2), 0.004, 3_000_000);
        assert_eq!(
            look_in_line(&mut mouths, 4_000_000, 4_250_000),
            (SpeakingState::Yes, Reason::Span)
        );
        // A second near face comes and goes: gone too.
        let (mut mouths, _verdicts) = vetoed_once();
        look_at(&mut mouths, 1, 3_000_000, None, 0.004, 3_000_000);
        assert_eq!(
            look_in_line(&mut mouths, 4_000_000, 4_250_000),
            (SpeakingState::Yes, Reason::Span)
        );
        // The camera closes (Light-ASD's verdicts cleared): nothing kept.
        let (mut mouths, verdicts) = vetoed_once();
        verdicts.clear();
        assert_eq!(
            look_in_line(&mut mouths, 4_000_000, 4_250_000),
            (SpeakingState::Yes, Reason::Span)
        );
        assert!(mouths.judged.is_none());
        // A face the line has no read of its own for keeps nothing either:
        // the one near face's evidence is its own reads.
        let verdicts = std::sync::Arc::new(crate::asd::Verdicts::default());
        verdicts.record(2, 1_000_000, &[-3.0; 25]);
        verdicts.record(2, 2_000_000, &[-3.0; 25]);
        let mut mouths = carrying(true, verdicts);
        assert_eq!(
            look_in_line(&mut mouths, 0, 2_250_000),
            (SpeakingState::No, Reason::AsdVeto)
        );
        assert_eq!(
            look_in_line(&mut mouths, 4_000_000, 4_250_000),
            (SpeakingState::Yes, Reason::Span)
        );
    }

    /// Review P3 3: the evidence must have read CARRY_SOUND_US of the face's
    /// sound, the same with reads that overlap: three of them, not two.
    #[test]
    fn a_carry_needs_two_seconds_of_sound_from_one_second_or_half_second_reads() {
        for (ends, carried) in [
            (&[2_000_000u64][..], false),
            (&[1_500_000, 2_000_000][..], false),
            (&[1_000_000, 1_500_000, 2_000_000][..], true),
            (&[1_000_000, 2_000_000][..], true),
        ] {
            let verdicts = std::sync::Arc::new(crate::asd::Verdicts::default());
            for end in ends {
                verdicts.record(1, *end, &[-3.0; 25]);
            }
            let mut mouths = carrying(true, verdicts);
            look_in_line(&mut mouths, 0, 2_250_000);
            let said = look_in_line(&mut mouths, 4_000_000, 4_250_000);
            assert_eq!(
                said.1 == Reason::AsdCarriedVeto,
                carried,
                "{ends:?}: {said:?}"
            );
        }
    }

    /// Review P3 4: with two near faces nothing is carried, the face's own
    /// window reading yes (its mouth opening and shutting) as without CARRY.
    #[test]
    fn with_two_near_faces_nothing_is_carried() {
        let (mut mouths, _verdicts) = vetoed_once();
        let said: Vec<(SpeakingState, Reason)> = (0..12u64)
            .map(|look| {
                let open = [0.003, 0.03, 0.004, 0.022, 0.002, 0.035][look as usize % 6];
                look_at(
                    &mut mouths,
                    1,
                    4_000_000,
                    None,
                    open,
                    4_000_000 + look * 250_000,
                )
            })
            .collect();
        assert!(
            said.iter()
                .all(|(_, reason)| *reason != Reason::AsdCarriedVeto),
            "{said:?}"
        );
        assert!(
            said[4..]
                .iter()
                .all(|(state, _)| *state == SpeakingState::Yes),
            "{said:?}"
        );
    }

    #[test]
    fn the_evidence_is_the_faces_own_reads_each_second_of_sound_once() {
        let verdicts = crate::asd::Verdicts::default();
        assert_eq!(verdicts.evidence(1, 0, 10), None);
        verdicts.record(1, 1_000_000, &[1.0, 3.0]);
        verdicts.record(1, 1_500_000, &[-1.0]);
        verdicts.record(2, 2_000_000, &[9.0]);
        let evidence = verdicts.evidence(1, 0, 2_000_000).unwrap();
        assert_eq!(evidence.mean, 1.0);
        assert_eq!(evidence.sound_us, 1_500_000);
        assert_eq!(evidence.newest_us, 1_500_000);
        // Since 1 s: the half-second read alone, a whole second of sound.
        let evidence = verdicts.evidence(1, 1_000_000, 2_000_000).unwrap();
        assert_eq!((evidence.mean, evidence.sound_us), (-1.0, 1_000_000));
        // Reads a gap apart count each its own second.
        verdicts.record(1, 4_000_000, &[0.0]);
        assert_eq!(
            verdicts.evidence(1, 0, 4_000_000).unwrap().sound_us,
            2_500_000
        );
        // The verdicts cleared: none, and counted.
        assert_eq!(verdicts.cleared(), 0);
        verdicts.clear();
        assert_eq!(verdicts.evidence(1, 0, 4_000_000), None);
        assert_eq!(verdicts.cleared(), 1);
    }
}

#[cfg(test)]
mod one_face_tests {
    //! `LAMP_EYES_SPEAKING_ONE_FACE` (#9157): with HEARD, while a line is
    //! heard the one face near enough to be at the lamp is read speaking,
    //! unless its mouth is still or it is turned away; with two or more near
    //! faces, HEARD's reading stands.
    use super::*;

    fn marks(eyes: f32) -> [(f32, f32); 5] {
        [
            (0.0, 0.0),
            (eyes, 0.0),
            (eyes / 2.0, 10.0),
            (0.0, 20.0),
            (eyes, 20.0),
        ]
    }

    /// Face 1's verdicts over meshed looks 250 ms apart, the head still and
    /// a line heard at every look, its eyes 20 px apart: `alone` is the look's
    /// one near face, if any, and `turn` how far face 1 is turned.
    fn each(
        one_face: bool,
        alone: Option<u32>,
        turn: f32,
        opens: &[f32],
    ) -> Vec<(SpeakingState, Reason)> {
        let mut mouths = Mouths {
            steady: true,
            heard: true,
            one_face,
            ..Mouths::default()
        };
        opens
            .iter()
            .enumerate()
            .map(|(at, &open)| {
                mouths.set_head_moved(Some(false), 0);
                mouths.set_line_heard(true);
                mouths.set_alone(alone);
                let (said, detail) = mouths.judge_with_diagnostics(
                    1,
                    &marks(20.0),
                    Some(turn),
                    Some(open),
                    at as u64 * 250_000,
                );
                (said.state, detail.reason)
            })
            .collect()
    }

    /// Talking softly: the mouth moves a little every look, under the
    /// look-to-look score's bar and never open enough for the lips (2 Dec's
    /// solo miss).
    fn barely() -> Vec<f32> {
        (0..12)
            .map(|look| if look % 2 == 0 { 0.003 } else { 0.006 })
            .collect()
    }

    /// A shut mouth that does not move: someone silent while a TV talks.
    fn still() -> Vec<f32> {
        vec![0.004; 12]
    }

    fn yes(said: &[(SpeakingState, Reason)]) -> usize {
        said.iter()
            .filter(|(state, _)| *state == SpeakingState::Yes)
            .count()
    }

    #[test]
    fn the_one_face_with_a_line_heard_is_speaking_from_the_voice() {
        let said = each(true, Some(1), 5.0, &barely());
        assert!(
            said[4..]
                .iter()
                .all(|said| *said == (SpeakingState::Yes, Reason::OneFace)),
            "{said:?}"
        );
        // HEARD alone misses it.
        assert_eq!(yes(&each(false, Some(1), 5.0, &barely())), 0);
        // Its `yes` says it came from the voice, never from the lips.
        let mut mouths = Mouths::heard_for_tests(true);
        let mut last = None;
        for (at, open) in barely().into_iter().enumerate() {
            mouths.set_head_moved(Some(false), 0);
            mouths.set_line_heard(true);
            mouths.set_alone(Some(1));
            last = Some(mouths.judge(1, &marks(20.0), Some(5.0), Some(open), at as u64 * 250_000));
        }
        assert_eq!(last.unwrap().from, Some(SpeakingFrom::Heard));
    }

    #[test]
    fn with_two_faces_near_heards_reading_stands() {
        for alone in [None, Some(2)] {
            let on = each(true, alone, 5.0, &barely());
            assert_eq!(on, each(false, alone, 5.0, &barely()), "{alone:?}");
            assert_eq!(yes(&on), 0, "{alone:?}: {on:?}");
        }
    }

    #[test]
    fn a_mouth_moving_less_than_the_floor_stays_no() {
        // Shut and still, and resting with the mesh's jitter under the floor
        // (steps of 0.0015). A silent face jittering more than the floor is
        // read speaking: the floor is the desk's median, not a still test
        // (`ONE_FACE_LEAST_MOVEMENT`).
        let jittering: Vec<f32> = (0..12)
            .map(|look| if look % 2 == 0 { 0.004 } else { 0.0055 })
            .collect();
        for opens in [still(), jittering] {
            let said = each(true, Some(1), 5.0, &opens);
            assert_eq!(yes(&said), 0, "{said:?}");
            assert!(
                said[4..]
                    .iter()
                    .all(|(state, _)| *state == SpeakingState::No),
                "{said:?}"
            );
        }
    }

    #[test]
    fn a_face_turned_past_the_limit_or_with_no_turn_measured_is_not_taken() {
        let said = each(true, Some(1), ONE_FACE_MOST_TURN_DEG + 1.0, &barely());
        assert_eq!(yes(&said), 0, "{said:?}");
        assert_eq!(
            said,
            each(false, Some(1), ONE_FACE_MOST_TURN_DEG + 1.0, &barely())
        );
        // No turn reading: never taken.
        let mut mouths = Mouths::heard_for_tests(true);
        for (at, open) in barely().into_iter().enumerate() {
            mouths.set_head_moved(Some(false), 0);
            mouths.set_line_heard(true);
            mouths.set_alone(Some(1));
            let said = mouths.judge(1, &marks(20.0), None, Some(open), at as u64 * 250_000);
            assert_ne!(said.state, SpeakingState::Yes, "{at}");
        }
    }

    #[test]
    fn the_mesh_reads_refusals_stand() {
        // A face too small to read (8 px between the eyes) or a head moving
        // at every look: the window is refused, and ONE_FACE takes none of it.
        let mut small = Mouths::heard_for_tests(true);
        let mut moving = Mouths::heard_for_tests(true);
        for (at, open) in barely().into_iter().enumerate() {
            let at = at as u64 * 250_000;
            small.set_head_moved(Some(false), 0);
            small.set_line_heard(true);
            small.set_alone(Some(1));
            let (said, detail) =
                small.judge_with_diagnostics(1, &marks(8.0), Some(5.0), Some(open), at);
            assert_ne!(said.state, SpeakingState::Yes, "small {at}");
            assert_ne!(detail.reason, Reason::OneFace, "small {at}");
            moving.set_head_moved(Some(true), 0);
            moving.set_line_heard(true);
            moving.set_alone(Some(1));
            let (said, detail) =
                moving.judge_with_diagnostics(1, &marks(20.0), Some(5.0), Some(open), at);
            assert_ne!(said.state, SpeakingState::Yes, "moving {at}");
            assert_ne!(detail.reason, Reason::OneFace, "moving {at}");
        }
    }

    #[test]
    fn the_switch_off_changes_nothing() {
        for opens in [barely(), still()] {
            for alone in [None, Some(1), Some(2)] {
                let off = each(false, alone, 5.0, &opens);
                assert_eq!(yes(&off), 0, "{alone:?}: {off:?}");
                assert!(off.iter().all(|(_, reason)| *reason != Reason::OneFace));
            }
        }
    }

    #[test]
    fn with_no_line_heard_it_reads_nothing() {
        let mut mouths = Mouths {
            steady: true,
            heard: true,
            one_face: true,
            ..Mouths::default()
        };
        for (at, open) in barely().into_iter().enumerate() {
            mouths.set_head_moved(Some(false), 0);
            mouths.set_line_heard(false);
            mouths.set_alone(Some(1));
            let said = mouths.judge(1, &marks(20.0), Some(5.0), Some(open), at as u64 * 250_000);
            assert_ne!(said.state, SpeakingState::Yes, "{at}");
        }
    }
}

#[cfg(test)]
mod asd_tests {
    //! `LAMP_EYES_SPEAKING_ASD` (#9157; #9827's HOLD P2-2): with HEARD on and
    //! a line heard, Light-ASD's verdict for the face's last read decides
    //! while it stands (`asd::FRESH_US`); stale, missing or with no line
    //! heard, HEARD's (and ONE_FACE's) reading, and with HEARD off nothing
    //! changes.
    use super::*;
    use crate::asd::{FRESH_US, Verdict, Verdicts};
    use std::sync::Arc;

    const LOOK_US: u64 = 250_000;

    fn marks(eyes: f32) -> [(f32, f32); 5] {
        [
            (0.0, 0.0),
            (eyes, 0.0),
            (eyes / 2.0, 10.0),
            (0.0, 20.0),
            (eyes, 20.0),
        ]
    }

    /// Face 1's verdicts over meshed looks 250 ms apart, the head still, a
    /// face turned 5 degrees with its eyes 20 px apart and the one near face:
    /// its mouth `opens`, HEARD and ONE_FACE as given, a line heard at every
    /// look or at none, and Light-ASD's verdict for face 1 (`yes` or not)
    /// ending `age_us` before the last look, or none.
    fn each(
        heard: bool,
        one_face: bool,
        line: bool,
        verdict: Option<(bool, u64)>,
        opens: &[f32],
    ) -> Vec<(SpeakingState, Reason, Option<SpeakingFrom>, f32)> {
        let verdicts = Arc::new(Verdicts::default());
        let last_us = (opens.len() as u64 - 1) * LOOK_US;
        if let Some((yes, age_us)) = verdict {
            verdicts.set(
                1,
                Verdict {
                    yes,
                    share: if yes { 0.8 } else { 0.1 },
                    at_us: last_us - age_us,
                },
            );
        }
        let mut mouths = Mouths {
            steady: true,
            heard,
            one_face,
            ..Mouths::default()
        };
        mouths.set_asd(verdicts);
        opens
            .iter()
            .enumerate()
            .map(|(at, &open)| {
                mouths.set_head_moved(Some(false), 0);
                mouths.set_line_heard(line);
                mouths.set_alone(Some(1));
                let (said, detail) = mouths.judge_with_diagnostics(
                    1,
                    &marks(20.0),
                    Some(5.0),
                    Some(open),
                    at as u64 * LOOK_US,
                );
                (said.state, detail.reason, said.from, said.score)
            })
            .collect()
    }

    fn last(
        said: &[(SpeakingState, Reason, Option<SpeakingFrom>, f32)],
    ) -> (SpeakingState, Reason) {
        let (state, reason, _, _) = *said.last().expect("looks");
        (state, reason)
    }

    /// Talking: the mouth opens and shuts every look, HEARD's `yes`.
    fn talking() -> Vec<f32> {
        (0..12)
            .map(|look| [0.003, 0.03, 0.004, 0.022, 0.002, 0.035][look % 6])
            .collect()
    }

    /// A shut mouth that does not move, HEARD's `no`.
    fn still() -> Vec<f32> {
        vec![0.004; 12]
    }

    /// Talking softly: under the score's bar and the lips', ONE_FACE's `yes`.
    fn barely() -> Vec<f32> {
        (0..12)
            .map(|look| if look % 2 == 0 { 0.003 } else { 0.006 })
            .collect()
    }

    #[test]
    fn with_a_line_heard_a_fresh_verdict_decides_either_way() {
        // Without a verdict, HEARD's reading: still `no`, talking `yes`.
        assert_eq!(
            last(&each(true, false, true, None, &still())).0,
            SpeakingState::No
        );
        assert_eq!(
            last(&each(true, false, true, None, &talking())).0,
            SpeakingState::Yes
        );
        // A fresh `yes` makes the still face speaking, a fresh `no` the
        // talking one not, both from Light-ASD, its share the score.
        for age_us in [0, FRESH_US] {
            let yes = each(true, false, true, Some((true, age_us)), &still());
            assert_eq!(last(&yes), (SpeakingState::Yes, Reason::Asd), "{age_us}");
            let (_, _, from, score) = *yes.last().unwrap();
            assert_eq!((from, score), (None, 0.8));
            let no = each(true, false, true, Some((false, age_us)), &talking());
            assert_eq!(last(&no), (SpeakingState::No, Reason::Asd), "{age_us}");
        }
    }

    #[test]
    fn a_verdict_past_a_second_and_a_half_falls_back_to_the_heard_reading() {
        // At the last look; a verdict stands 1.5 s either side of its end,
        // so the earlier looks still read it.
        let stale = FRESH_US + 1;
        for (yes, opens) in [(true, still()), (false, talking())] {
            assert_eq!(
                each(true, false, true, Some((yes, stale)), &opens).last(),
                each(true, false, true, None, &opens).last(),
                "{yes}"
            );
        }
        // And to ONE_FACE's: the one near face talking softly is its `yes`
        // once Light-ASD's `no` is stale, never while it stands.
        let fresh = each(true, true, true, Some((false, 0)), &barely());
        assert_eq!(last(&fresh), (SpeakingState::No, Reason::Asd));
        let fallen = each(true, true, true, Some((false, stale)), &barely());
        assert_eq!(last(&fallen), (SpeakingState::Yes, Reason::OneFace));
        assert_eq!(
            fallen.last(),
            each(true, true, true, None, &barely()).last()
        );
    }

    #[test]
    fn with_no_line_heard_a_fresh_verdict_decides_nothing() {
        for opens in [still(), talking()] {
            let said = each(true, false, false, Some((true, 0)), &opens);
            assert_eq!(said, each(true, false, false, None, &opens));
            assert!(said.iter().all(|(_, reason, _, _)| *reason != Reason::Asd));
        }
        // The talking face Light-ASD reads `yes` is still `no` with no line.
        let said = each(true, false, false, Some((true, 0)), &talking());
        assert_eq!(last(&said), (SpeakingState::No, Reason::NotHeard));
    }

    #[test]
    fn with_heard_off_the_verdicts_change_nothing() {
        for (yes, opens) in [(true, still()), (false, talking())] {
            for line in [false, true] {
                let said = each(false, false, line, Some((yes, 0)), &opens);
                assert_eq!(said, each(false, false, line, None, &opens), "{yes} {line}");
                assert!(said.iter().all(|(_, reason, _, _)| *reason != Reason::Asd));
            }
        }
    }
}
