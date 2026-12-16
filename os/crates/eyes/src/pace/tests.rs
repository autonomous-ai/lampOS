use super::*;

const FRAME_US: u64 = 40_000;

/// The main loop as it paces itself, on a made-up clock: frames captured
/// every `interval_us`, each readable `delivery_us` later; each turn reads
/// every frame readable by then, makes a look when one is held and the
/// look is due (`every_us` after the last, taking `look_us`), and sleeps
/// as [`Pace::wait`] says, woken for the look while a frame is held.
struct Run {
    turns: u64,
    looks: u64,
    delays_us: Vec<u64>,
}

fn run(interval_us: u64, delivery_us: u64, every_us: u64, look_us: u64, seconds: u64) -> Run {
    run_mode(
        interval_us,
        interval_us,
        delivery_us,
        every_us,
        look_us,
        seconds,
    )
}

/// The `p` share's read delay (`delays_us`), less the `delivery_us` every
/// frame takes to become readable.
fn after_readable(out: &mut Run, delivery_us: u64, p: f64) -> u64 {
    out.delays_us.sort_unstable();
    out.delays_us[((out.delays_us.len() - 1) as f64 * p) as usize] - delivery_us
}

/// [`run`] with the camera's mode saying `mode_us` while its frames come
/// every `interval_us`; each turn costs `TURN_US` of the loop's own work,
/// and a look counts from [`look_start`] as the loop's does.
fn run_mode(
    mode_us: u64,
    interval_us: u64,
    delivery_us: u64,
    every_us: u64,
    look_us: u64,
    seconds: u64,
) -> Run {
    run_late(
        mode_us,
        interval_us,
        delivery_us,
        every_us,
        look_us,
        seconds,
        0,
    )
}

/// A turn's own work in [`run_late`].
const TURN_US: u64 = 300;

/// [`run_mode`] with the loop's first turn `first_us` after the first
/// frame's capture: a slow first read.
fn run_late(
    mode_us: u64,
    interval_us: u64,
    delivery_us: u64,
    every_us: u64,
    look_us: u64,
    seconds: u64,
    first_us: u64,
) -> Run {
    let mut pace = Pace::new(Duration::from_micros(mode_us));
    let start = 1_000_000u64;
    let end = start + seconds * 1_000_000;
    // The made-up clock's instants, from one real one.
    let epoch = Instant::now();
    let at = |us: u64| epoch + Duration::from_micros(us);
    let (mut now, mut frame, mut held, mut looked_at) =
        (start + first_us, 0u64, false, None::<u64>);
    let mut out = Run {
        turns: 0,
        looks: 0,
        delays_us: Vec::new(),
    };
    while now < end {
        out.turns += 1;
        now += TURN_US;
        while start + frame * interval_us + delivery_us <= now {
            let captured = start + frame * interval_us;
            pace.framed(captured, now);
            out.delays_us.push(now - captured);
            held = true;
            frame += 1;
        }
        if held && looked_at.is_none_or(|last| now - last >= every_us) {
            held = false;
            let began = match looked_at {
                Some(last) => look_start(at(last), Duration::from_micros(every_us), at(now)),
                None => at(now),
            };
            looked_at = Some(u64::try_from(began.duration_since(epoch).as_micros()).unwrap());
            out.looks += 1;
            now += look_us;
        }
        let due = looked_at.filter(|_| held).map(|last| last + every_us);
        now += u64::try_from(pace.wait(now, due).as_micros()).unwrap();
    }
    out
}

fn p50(values: &mut [u64]) -> u64 {
    values.sort_unstable();
    values[values.len() / 2]
}

#[test]
fn after_a_frame_the_loop_wakes_when_the_next_can_be_read() {
    let mut pace = Pace::new(Duration::from_millis(40));
    // No frame yet: the old pace.
    assert_eq!(pace.wait(1_000_000, None), POLL);
    // Captured at 1 s, read 3 ms later: the next can be read at 1.043 s.
    // The first frame after an opening: the next is looked for 5 ms early.
    pace.framed(1_000_000, 1_003_000);
    assert_eq!(pace.next_frame_us(), Some(1_043_000));
    assert_eq!(pace.wait(1_003_000, None), Duration::from_millis(35));
    assert_eq!(pace.wait(1_020_000, None), Duration::from_millis(18));
    // Read no sooner: from now on, when the next can be read.
    pace.framed(1_040_000, 1_043_000);
    assert_eq!(pace.wait(1_043_000, None), Duration::from_millis(40));
    assert_eq!(pace.wait(1_060_000, None), Duration::from_millis(23));
    // Due or late: every 5 ms, as before.
    assert_eq!(pace.wait(1_079_000, None), POLL);
    assert_eq!(pace.wait(1_200_000, None), POLL);
}

#[test]
fn a_look_due_on_a_frame_held_wakes_the_loop_for_it() {
    let mut pace = Pace::new(Duration::from_millis(40));
    pace.framed(960_000, 963_000);
    pace.framed(1_000_000, 1_003_000);
    // The look is due 10 ms from now, before the next frame: then.
    assert_eq!(
        pace.wait(1_003_000, Some(1_013_000)),
        Duration::from_millis(10)
    );
    // Due already (a look waiting for Light-ASD's read): the old pace.
    assert_eq!(pace.wait(1_003_000, Some(1_000_000)), POLL);
    // Due after the next frame: the frame first.
    assert_eq!(
        pace.wait(1_003_000, Some(1_100_000)),
        Duration::from_millis(40)
    );
}

/// The looks keep their cadence: four a second while following
/// (`LOOK_EVERY`, 250 ms), at a look's lamp time of 57 ms, against the
/// review's 3.58 to 3.82 when looks waited for a frame's turn.
#[test]
fn the_looks_keep_their_cadence() {
    for look_us in [10_000, 57_000, 86_000] {
        let out = run(FRAME_US, 3_000, 250_000, look_us, 20);
        let rate = out.looks as f64 / 20.0;
        assert!(
            (3.95..=4.05).contains(&rate),
            "{rate} looks a second at {look_us} us a look"
        );
        // About a turn a frame: with no early wake (`EARLY`) but the one
        // early look in each `DELAYS` frames, 28.55, 26.05 and 23.05 a second
        // (a long look's frames read in one turn after it).
        let want = match look_us {
            10_000 => 28.55,
            57_000 => 26.05,
            _ => 23.05,
        };
        let turns = out.turns as f64 / 20.0;
        assert!(
            (turns - want).abs() <= 1.0,
            "{turns} turns a second at {look_us} us a look"
        );
        // A frame is read within a poll of becoming readable, or once the
        // look it came during is over.
        let mut out = out;
        let p95 = after_readable(&mut out, 3_000, 0.95);
        assert!(
            p95 <= look_us + POLL.as_micros() as u64 + TURN_US,
            "read p95 {p95} us after readable at {look_us} us a look"
        );
    }
    // Nobody there (`GLANCE_EVERY`, 600 ms): five every three seconds.
    let out = run(FRAME_US, 3_000, 600_000, 40_000, 30);
    let rate = out.looks as f64 / 30.0;
    assert!((1.6..=1.7).contains(&rate), "{rate} glances a second");
}

/// A long turn (a look of 60 to 90 ms) does not make the frames after it
/// late: the pace counts from each frame's capture, so the frames queued
/// behind the look are read together and the next on time: the median
/// read delay stays under 10 ms (3 of them the delivery, the rest the
/// wake's and the turns'). Counted from the read, as first written, they
/// stayed late and it rose to 19 ms (the review).
#[test]
fn a_long_turn_does_not_make_the_frames_after_it_late() {
    for look_us in [60_000, 90_000] {
        let mut out = run(FRAME_US, 3_000, 250_000, look_us, 20);
        let median = p50(&mut out.delays_us);
        assert!(
            median <= 10_000,
            "read p50 {median} us at {look_us} us a look"
        );
    }
}

/// The who socket and the bus wait for a turn at most [`MOST`], whatever
/// the camera's rate or the looks' cadence: never more.
#[test]
fn the_loop_never_sleeps_past_the_most() {
    for interval in [10u64, 33, 40, 100, 1_000] {
        let mut pace = Pace::new(Duration::from_millis(interval));
        pace.framed(1_000_000, 1_000_500);
        for now in [1_000_500u64, 1_010_000, 1_500_000] {
            for due in [None, Some(now + 5_000_000)] {
                let wait = pace.wait(now, due);
                assert!(wait <= MOST && wait >= POLL, "{wait:?} at {interval} ms");
            }
        }
    }
    let out = run(1_000_000, 3_000, 250_000, 10_000, 10);
    assert!(
        out.turns >= 10 * 25 - 5,
        "{} turns in 10 s with a frame a second",
        out.turns
    );
}

/// A slow first read (the loop's first turn 10 to 38 ms after the first
/// frame's capture) does not stay the delay the loop learns: the early look
/// on the first of each `DELAYS` frames, repeated while it finds the frame
/// sooner, brings it down to the camera's own, so the frames are read
/// within a poll of becoming readable (and the turn's own work). Without it,
/// waking only at its own estimate, the loop read them about 27 ms late for
/// as long as it ran (the review).
#[test]
fn a_slow_first_read_does_not_stay_the_delay_learned() {
    for first_us in [10_000, 20_000, 30_000, 38_000] {
        let mut out = run_late(FRAME_US, FRAME_US, 3_000, 250_000, 10_000, 120, first_us);
        let p95 = after_readable(&mut out, 3_000, 0.95);
        assert!(
            p95 <= POLL.as_micros() as u64 + TURN_US,
            "read p95 {p95} us after readable with a first read {first_us} us late"
        );
    }
}

#[test]
fn a_frame_with_no_capture_time_is_timed_by_its_read() {
    let mut pace = Pace::new(Duration::from_millis(40));
    pace.framed(0, 2_000_000);
    assert_eq!(pace.next_frame_us(), Some(2_040_000));
}

/// The interval is the camera's own mode's: at 30 a second the next frame
/// is 33.3 ms on, not 40 (which drifted reads up to 36 ms late).
#[test]
fn an_opening_takes_its_modes_interval_and_forgets_the_last() {
    let mut pace = Pace::new(Duration::from_millis(40));
    pace.framed(1_000_000, 1_003_000);
    pace.opened(Some(Duration::from_nanos(33_333_333)));
    assert_eq!(pace.next_frame_us(), None);
    assert_eq!(pace.wait(1_003_000, None), POLL);
    pace.framed(2_000_000, 2_002_000);
    assert_eq!(pace.next_frame_us(), Some(2_035_333));
    // At 30 a second, read as the loop reads: on time.
    let mut out_30 = run(33_333, 3_000, 250_000, 57_000, 10);
    assert!(p50(&mut out_30.delays_us) <= 8_000);
    // No interval said: the one before stands.
    pace.opened(None);
    pace.framed(3_000_000, 3_002_000);
    assert_eq!(pace.next_frame_us(), Some(3_035_333));
}

#[test]
fn a_look_begun_just_after_its_due_time_counts_from_it() {
    let last = Instant::now();
    let every = Duration::from_millis(250);
    let due = last + every;
    assert_eq!(look_start(last, every, due), due);
    assert_eq!(look_start(last, every, due + Duration::from_millis(3)), due);
    assert_eq!(look_start(last, every, due + POLL), due);
    // Later than one of the old turns (a look that waited for Light-ASD's
    // read): from when it began.
    let late = due + Duration::from_millis(6);
    assert_eq!(look_start(last, every, late), late);
}

/// A camera slower than its mode (a dim room: 15 a second in a mode of 25)
/// is not polled for the frames that are not coming: the frames' own gap
/// stands for the mode's once five are known. With the mode's 40 ms the
/// loop turned about 94 times a second (the review).
#[test]
fn a_camera_slower_than_its_mode_is_not_polled_for_frames_not_coming() {
    let out = run_mode(40_000, 66_667, 3_000, 250_000, 57_000, 20);
    let turns = out.turns as f64 / 20.0;
    assert!(turns <= 50.0, "{turns} turns a second");
    assert!((80..=81).contains(&out.looks), "{} looks", out.looks);
}

/// A mode that says a longer interval than the camera keeps (25 a second in
/// a mode of 10) still reads the frames on time: the frames' own gap stands
/// for it.
#[test]
fn a_camera_faster_than_its_mode_is_read_on_time() {
    let mut out = run_mode(100_000, FRAME_US, 3_000, 250_000, 57_000, 20);
    let median = p50(&mut out.delays_us);
    assert!(median <= 8_000, "read p50 {median} us");
}

#[test]
fn the_frames_own_interval_needs_five_gaps_and_forgets_a_close() {
    let mut pace = Pace::new(Duration::from_millis(40));
    for k in 0..5u64 {
        pace.framed(1_000_000 + k * 66_000, 1_003_000 + k * 66_000);
        let want = if k >= 5 { 66_000 } else { 40_000 };
        assert_eq!(pace.interval_us(), want, "after {} frames", k + 1);
    }
    pace.framed(1_330_000, 1_333_000);
    assert_eq!(pace.interval_us(), 66_000);
    // A frame with no capture time gives no gap, and breaks the run.
    pace.framed(0, 1_400_000);
    pace.framed(1_462_000, 1_465_000);
    assert_eq!(pace.interval_us(), 66_000);
    pace.opened(None);
    assert_eq!(pace.interval_us(), 40_000);
}
