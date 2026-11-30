//! Invalidation must reach a real process, including when its stdin pipe is full.
use super::*;
use crate::same_voice::Prints;
use crate::second_provider::Did;
use rustix::process::{Pid, test_kill_process};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    thread,
    time::{Duration, Instant},
};

fn until(within: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + within;
    while !done() {
        if Instant::now() >= end {
            return false;
        }
        thread::sleep(Duration::from_millis(5));
    }
    true
}

// A deterministic child on the production wire. It can stall before draining
// stdin or after receiving all the PCM. Only the first child gets the hold.
const CHILD: &str = r#"#!/bin/sh
set -eu
test "$1" = serve-caller
cd "$2"
printf '%s\n' '{"ready":true}'
hold() {
    echo "$$" > arriving
    mv arriving processing
    while test -e hold; do sleep 0.02; done
    echo resumed > completed-old
}
while :; do
    dd bs=1 count=12 of=header 2>/dev/null
    test "$(wc -c < header)" -eq 12 || exit 0
    id=$(od -An -tu8 -N8 header | tr -d '[:space:]')
    len=$(od -An -tu4 -j8 header | tr -d '[:space:]')
    if test -e hold && test -e stall-input; then hold; fi
    head -c "$((2 * len))" >/dev/null
    if test -e hold; then hold; fi
    printf '{"request":%d,"print":[0,1]}\n' "$id"
done
"#;

fn ready(printer: &mut dyn Printer) {
    let mut sent = false;
    assert!(until(Duration::from_secs(12), || {
        // A startup or restart may still be underway. A usable answer is
        // the readiness barrier, including after the first child is reaped.
        if let Some((0, answer)) = printer.answer() {
            if answer.is_ok() {
                return true;
            }
            sent = false;
        }
        if !sent {
            sent = printer.ask(0, &[1; 160]);
        }
        false
    }));
}

fn child_for(dir: &Path) -> Prints {
    let program = dir.join("child");
    fs::write(&program, CHILD).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    Prints::caller_at(program, dir.to_owned())
}

#[derive(Clone, Copy, Debug)]
enum End {
    Forget,
    Privacy,
    Stop,
    Expiry,
}

fn ends_processing(end: End) {
    let _serial = crate::provider_worker::tests::one_thread();
    let dir = crate::process::SessionDirectory::create().unwrap();
    let mut printer = child_for(&dir.path);
    ready(&mut printer);
    fs::write(dir.path.join("hold"), []).unwrap();
    if matches!(end, End::Privacy) {
        fs::write(dir.path.join("stall-input"), []).unwrap();
    }
    let mut rule = super::super::Heeding::new(true, false, None, None);
    rule.caller_voiceprint = Some(CallerVoiceprint::new(Some(Box::new(printer))));
    let now = super::super::monotonic_us();
    let caller = rule.caller_voiceprint.as_mut().unwrap();
    caller.hear(
        1,
        &Heard::Began {
            over_the_lamps_voice: false,
        },
        now,
    );
    caller.hear(1, &Heard::Samples(&[0; PRE_ROLL_SAMPLES]), now);
    caller.hear(1, &Heard::Samples(&vec![1000; CAPTURE]), now);
    caller.hear(1, &Heard::Ended, now);
    let called = Verdict::Play(super::super::SIMPLE_CALLED);
    caller.judge(1, now, called);
    rule.lamp_did(Did::Said(1, now));
    let marker = dir.path.join("processing");
    assert!(until(Duration::from_secs(5), || marker.exists()));
    let pid = Pid::from_raw(fs::read_to_string(marker).unwrap().trim().parse().unwrap()).unwrap();
    let before = Instant::now();
    match end {
        End::Forget => {
            crate::agent_asks::forget();
            rule.caller_voiceprint.as_mut().unwrap().maintain(now);
        }
        End::Privacy => rule.privacy_changed(),
        End::Stop => rule.lamp_did(Did::Stopped),
        End::Expiry => rule
            .caller_voiceprint
            .as_mut()
            .unwrap()
            .maintain(now + WINDOW + 1),
    }
    let returned = before.elapsed();
    let reaped = until(Duration::from_secs(2), || {
        test_kill_process(pid) == Err(rustix::io::Errno::SRCH)
    });
    // Release the fixture on a regression as well, before asserting.
    fs::remove_file(dir.path.join("hold")).unwrap();
    assert!(reaped, "{end:?}: the old child still owns the job");
    assert!(
        returned < Duration::from_secs(1),
        "{end:?}: clearing took {returned:?}"
    );
    assert!(!dir.path.join("completed-old").exists());
    let caller = rule.caller_voiceprint.as_mut().unwrap();
    assert!(caller.conversation.is_none() && caller.lines.is_empty());
    ready(caller.printer.as_mut().unwrap().as_mut());
    // The new child may see reused request IDs. Only its own print counts.
    let now = super::super::monotonic_us();
    let fresh = vec![2000; MOST_SAMPLES];
    for id in [1, 2] {
        caller.hear(
            id,
            &Heard::Began {
                over_the_lamps_voice: false,
            },
            now,
        );
        caller.hear(id, &Heard::Samples(&[0; PRE_ROLL_SAMPLES]), now);
        caller.hear(id, &Heard::Samples(&fresh), now);
        caller.hear(id, &Heard::Ended, now);
        if id == 1 {
            caller.judge(id, now, called);
            caller.said(id, now);
        }
        assert!(until(Duration::from_secs(2), || !caller.pending(id, now, now)));
    }
    let follow = Verdict::Play(super::super::SIMPLE_GOING_ON);
    assert_eq!(caller.judge(2, now, follow), follow);
}

#[test]
fn follow_up_voiceprint_forget_reaps_a_working_child() {
    ends_processing(End::Forget);
}
#[test]
fn follow_up_voiceprint_privacy_interrupts_a_blocked_write() {
    ends_processing(End::Privacy);
}
#[test]
fn follow_up_voiceprint_stop_reaps_a_working_child() {
    ends_processing(End::Stop);
}
#[test]
fn follow_up_voiceprint_expiry_reaps_a_working_child() {
    ends_processing(End::Expiry);
}

#[test]
fn follow_up_voiceprint_cancellation_discards_an_unread_answer() {
    let dir = crate::process::SessionDirectory::create().unwrap();
    let mut printer = child_for(&dir.path);
    ready(&mut printer);
    for job in [17, 18] {
        assert!(until(Duration::from_secs(5), || printer.ask(job, &[1; 160])));
    }
    // The second rendezvous is possible only after the first answer was sent.
    printer.cancel();
    assert!(printer.answer().is_none());
    let mut sent = false;
    assert!(until(Duration::from_secs(8), || {
        if let Some((job, answer)) = printer.answer() {
            assert_eq!(job, 19, "a cancelled job replied in the new conversation");
            if answer.is_ok() {
                return true;
            }
            sent = false;
        }
        if !sent {
            sent = printer.ask(19, &[2; 160]);
        }
        false
    }));
}
