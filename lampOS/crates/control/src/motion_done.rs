//! A computer's motion told back (#4209): each `gesture`, `move` and
//! feeling's move the door hands the body gets a `done` once the body says
//! on `body/gesture` what became of it, so an SDK's `wait` ends when the
//! motion has, and a motion the body drops (the person using the lamp, a
//! move it can't play) is told to its computer, never only in the journal.
//!
//! The product body says `{"name", "state"}` with no asker (`--arbitration`
//! is off), so a motion is matched by its name, oldest first, within
//! [`BEGIN_WITHIN`] of being sent: `nod` as asked, `control` for a move, the
//! scaled feeling's name for an express. A skill's same gesture begun in
//! that window could be taken for the computer's; the body plays one at a
//! time, so at most one of the two is told wrong.

use std::collections::VecDeque;

use serde_json::{Value, json};

/// How long a motion handed to the body may wait for it to begin: the body
/// stands a folded lamp up first, which took more than 4 s on lamp-75c9
/// (9 Nov, run3: a nod asked 11 s after lamp-body's start was still waiting
/// at 4 s), so past a stand-up with room to spare.
pub const BEGIN_WITHIN_US: u64 = 10_000_000;
/// The same, for the docs.
pub const BEGIN_WITHIN: &str = "10 s";
/// How long a queued move (`move` with `queue`) may wait to begin: the move
/// it waits for may play up to 10 s first, then the stand-up's room.
pub const QUEUED_BEGIN_WITHIN_US: u64 = 20_000_000;
/// The same, for the docs.
pub const QUEUED_BEGIN_WITHIN: &str = "20 s";
/// The why of a playing motion the body ended with no why of its own while
/// a newer motion of that name waits: the door's own `replace`. The
/// product body names no why for it on `body/gesture` (lamp-75c9, 9 Nov).
pub const REPLACED: &str = "replaced by a newer motion";
/// The why of a playing motion the body ended with no why and nothing
/// newer waiting.
pub const ENDED: &str = "the body ended it";
/// How long a begun motion may play with no word of its end: past every
/// clip and move (a move is 10 s at most), and its `done` says it was not
/// heard to end.
pub const END_WITHIN_US: u64 = 60_000_000;
/// The field a `done` for one connection carries inside the door, taken
/// off by the server before it is sent (`Shared::send_to`).
pub const CONNECTION: &str = "_connection";
/// A computer's motions waiting for their `done`, across every computer;
/// past this the oldest is told as not heard.
pub const MOST_PENDING: usize = 32;

/// One motion handed to the body and not yet told.
#[derive(Clone, Debug, PartialEq)]
struct Pending {
    client: String,
    /// The connection that asked: its `done` goes there alone.
    connection: Option<u64>,
    re: u64,
    name: String,
    sent_us: u64,
    began_us: Option<u64>,
    /// A queued move: it may wait [`QUEUED_BEGIN_WITHIN_US`] to begin.
    queued: bool,
}

/// The door's motions waiting for the body's word.
#[derive(Debug, Default)]
pub struct Motions {
    pending: VecDeque<Pending>,
}

/// A `done` for one computer.
pub type Told = (String, Value);

fn done(connection: Option<u64>, re: u64, how: &str, why: Option<String>) -> Value {
    let mut done = json!({"ev": "done", "re": re, "how": how});
    if let Some(why) = why {
        done["why"] = json!(why);
    }
    if let Some(connection) = connection {
        done[CONNECTION] = json!(connection);
    }
    done
}

impl Motions {
    /// `client`'s request `re`, a motion named `name` the body took at
    /// `now_us`. Past [`MOST_PENDING`], the oldest is told now.
    pub fn sent(
        &mut self,
        client: &str,
        connection: Option<u64>,
        re: u64,
        name: &str,
        now_us: u64,
    ) -> Vec<Told> {
        self.sent_as(client, connection, re, name, false, now_us)
    }

    /// As [`Self::sent`], `queued` for a move that waits for this computer's
    /// own move playing: it may take [`QUEUED_BEGIN_WITHIN_US`] to begin.
    pub fn sent_as(
        &mut self,
        client: &str,
        connection: Option<u64>,
        re: u64,
        name: &str,
        queued: bool,
        now_us: u64,
    ) -> Vec<Told> {
        let mut told = Vec::new();
        while self.pending.len() >= MOST_PENDING {
            if let Some(old) = self.pending.pop_front() {
                told.push(Self::unheard(old));
            }
        }
        self.pending.push_back(Pending {
            client: client.to_owned(),
            connection,
            re,
            name: name.to_owned(),
            sent_us: now_us,
            began_us: None,
            queued,
        });
        told
    }

    /// What `body/gesture` said (`{"name", "state", "why"?}`) at `now_us`:
    /// the `done`s it ends.
    pub fn said(&mut self, message: &Value, now_us: u64) -> Vec<Told> {
        let mut told = self.lapse(now_us);
        let (Some(name), Some(state)) = (
            message.get("name").and_then(Value::as_str),
            message.get("state").and_then(Value::as_str),
        ) else {
            return told;
        };
        let why = message
            .get("why")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let waiting = |p: &Pending| p.name == name && p.began_us.is_none();
        let playing = |p: &Pending| p.name == name && p.began_us.is_some();
        match state {
            "began" => {
                if let Some(motion) = self.pending.iter_mut().find(|p| waiting(p)) {
                    motion.began_us = Some(now_us);
                }
            }
            "over" => {
                if let Some(at) = self.pending.iter().position(playing) {
                    let motion = self.pending.remove(at).expect("found");
                    told.push((
                        motion.client,
                        done(motion.connection, motion.re, "finished", None),
                    ));
                }
            }
            "dropped" => {
                // One playing that is ended (replaced, or for the person)
                // was cut short; one still waiting was dropped. The body's
                // why says which: "ended: …" for one playing, "dropped: …"
                // for one that never began; with none, the playing one.
                let ended = why.as_deref().is_none_or(|why| why.starts_with("ended"));
                let playing_at = self.pending.iter().position(playing);
                // A move the body refused as it read it is the newest of
                // that name sent, never an older one queued (#8999).
                let refused = why.as_deref().is_some_and(|why| {
                    why.strip_prefix("dropped: ")
                        .is_some_and(|why| why.starts_with(lamp_body::moves::REFUSED))
                });
                let waiting_at = if refused {
                    self.pending.iter().rposition(waiting)
                } else {
                    self.pending.iter().position(waiting)
                };
                if let (false, Some(at)) = (ended, waiting_at) {
                    let motion = self.pending.remove(at).expect("found");
                    let why = why.unwrap_or_else(|| "the body dropped it".to_owned());
                    told.push((
                        motion.client,
                        done(motion.connection, motion.re, "dropped", Some(why)),
                    ));
                } else if refused {
                    // None of its name waiting: another app's datagram of
                    // that name, never the playing move's own news (Seventh's
                    // P2 on #9044).
                } else if let Some(at) = playing_at {
                    let motion = self.pending.remove(at).expect("found");
                    // A newer one of the same name waiting: the door's own
                    // replace, which the body says with no why.
                    let replaced = waiting_at.is_some();
                    let why =
                        why.unwrap_or_else(|| if replaced { REPLACED } else { ENDED }.to_owned());
                    told.push((
                        motion.client,
                        done(motion.connection, motion.re, "cut_short", Some(why)),
                    ));
                } else if let Some(at) = waiting_at {
                    let motion = self.pending.remove(at).expect("found");
                    let why = why.unwrap_or_else(|| "the body dropped it".to_owned());
                    told.push((
                        motion.client,
                        done(motion.connection, motion.re, "dropped", Some(why)),
                    ));
                }
            }
            _ => {}
        }
        told
    }

    /// The motions the body never began, or never said the end of, by
    /// `now_us`.
    pub fn lapse(&mut self, now_us: u64) -> Vec<Told> {
        let mut told = Vec::new();
        let mut kept = VecDeque::with_capacity(self.pending.len());
        for motion in self.pending.drain(..) {
            let late = match motion.began_us {
                None => {
                    now_us.saturating_sub(motion.sent_us)
                        >= if motion.queued {
                            QUEUED_BEGIN_WITHIN_US
                        } else {
                            BEGIN_WITHIN_US
                        }
                }
                Some(began) => now_us.saturating_sub(began) >= END_WITHIN_US,
            };
            if late {
                told.push(Self::unheard(motion));
            } else {
                kept.push_back(motion);
            }
        }
        self.pending = kept;
        told
    }

    /// Takes back `client`'s request `re`, never sent: the body did not
    /// take it (registered first, so the body's word can't come before).
    pub fn withdraw(&mut self, client: &str, re: u64) {
        if let Some(at) = self
            .pending
            .iter()
            .rposition(|motion| motion.client == client && motion.re == re)
        {
            self.pending.remove(at);
        }
    }

    /// Forgets `client`'s motions: it went, nobody to tell.
    pub fn gone(&mut self, client: &str) {
        self.pending.retain(|motion| motion.client != client);
    }

    /// Whether any motion waits for the body's word.
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    fn unheard(motion: Pending) -> Told {
        let (how, why) = match motion.began_us {
            None => (
                "dropped",
                format!(
                    "the body did not begin it within {}",
                    if motion.queued {
                        QUEUED_BEGIN_WITHIN
                    } else {
                        BEGIN_WITHIN
                    }
                ),
            ),
            Some(_) => (
                "cut_short",
                "the body did not say it ended within 60 s".to_owned(),
            ),
        };
        (
            motion.client,
            done(motion.connection, motion.re, how, Some(why)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;

    fn said(name: &str, state: &str) -> Value {
        json!({"name": name, "state": state})
    }

    /// A queued move behind the same computer's move (both named `control`): at the join the body says the first `over`
    /// and the second `began` on one step; the first is finished, the second plays on to its own `over`. Waiting for the
    /// first, it may take 20 s to begin, not 10.
    #[test]
    fn a_queued_move_is_told_after_the_one_it_waited_for_and_may_wait_longer_to_begin() {
        let mut motions = Motions::default();
        motions.sent("c_1", None, 1, "control", 0);
        motions.said(&said("control", "began"), S / 10);
        assert!(
            motions
                .sent_as("c_1", None, 2, "control", true, S)
                .is_empty()
        );
        // 12 s after it was sent it has not begun (the first plays on): not lapsed, as a plain motion would be at 10 s.
        assert!(motions.lapse(12 * S).is_empty());
        let join = 9 * S;
        assert_eq!(
            motions.said(&said("control", "over"), join),
            [(
                "c_1".to_owned(),
                json!({"ev": "done", "re": 1, "how": "finished"})
            )]
        );
        assert!(motions.said(&said("control", "began"), join).is_empty());
        assert_eq!(
            motions.said(&said("control", "over"), join + 5 * S),
            [(
                "c_1".to_owned(),
                json!({"ev": "done", "re": 2, "how": "finished"})
            )]
        );
        // One never begun is dropped after 20 s, said so.
        motions.sent_as("c_1", None, 3, "control", true, 30 * S);
        assert!(motions.lapse(49 * S).is_empty());
        assert_eq!(
            motions.lapse(50 * S),
            [(
                "c_1".to_owned(),
                json!({"ev": "done", "re": 3, "how": "dropped", "why": "the body did not begin it within 20 s"})
            )]
        );
        // The body dropping the one waiting (the first ended early) tells it dropped, with the body's why.
        motions.sent("c_1", None, 4, "control", 60 * S);
        motions.said(&said("control", "began"), 60 * S);
        motions.sent_as("c_1", None, 5, "control", true, 61 * S);
        let told = motions.said(
            &json!({"name": "control", "state": "dropped", "why": "dropped: the move it waited for did not play out"}),
            62 * S,
        );
        assert_eq!(
            told,
            [(
                "c_1".to_owned(),
                json!({"ev": "done", "re": 5, "how": "dropped", "why": "dropped: the move it waited for did not play out"})
            )]
        );
    }

    #[test]
    fn a_gesture_played_out_is_finished_at_its_over() {
        let mut motions = Motions::default();
        assert!(motions.sent("c_1", None, 4, "nod", 0).is_empty());
        assert!(motions.said(&said("nod", "began"), S / 10).is_empty());
        assert!(motions.said(&said("idle", "over"), S / 10).is_empty());
        assert_eq!(
            motions.said(&said("nod", "over"), 3 * S),
            [(
                "c_1".to_owned(),
                json!({"ev": "done", "re": 4, "how": "finished"})
            )]
        );
        assert!(motions.is_empty());
    }

    #[test]
    fn a_motion_replaced_by_a_newer_one_is_cut_short_and_the_newer_finishes() {
        let mut motions = Motions::default();
        motions.sent("c_1", None, 1, "control", 0);
        motions.said(&said("control", "began"), S / 10);
        motions.sent("c_1", None, 2, "control", S);
        let cut = json!({"name": "control", "state": "dropped",
            "why": "ended: replaced by a newer motion"});
        assert_eq!(
            motions.said(&cut, S + S / 10),
            [(
                "c_1".to_owned(),
                json!({"ev": "done", "re": 1, "how": "cut_short",
                    "why": "ended: replaced by a newer motion"})
            )]
        );
        motions.said(&said("control", "began"), S + S / 10);
        assert_eq!(
            motions.said(&said("control", "over"), 3 * S),
            [(
                "c_1".to_owned(),
                json!({"ev": "done", "re": 2, "how": "finished"})
            )]
        );
    }

    /// #4209: the body's drop reaches the computer with the body's why.
    #[test]
    fn a_motion_the_body_drops_is_told_dropped_with_its_why() {
        let mut motions = Motions::default();
        motions.sent("c_2", None, 7, "control", 0);
        let drop = json!({"name": "control", "state": "dropped",
            "why": "dropped: the person is using the lamp"});
        assert_eq!(
            motions.said(&drop, S / 5),
            [(
                "c_2".to_owned(),
                json!({"ev": "done", "re": 7, "how": "dropped",
                    "why": "dropped: the person is using the lamp"})
            )]
        );
    }

    /// #8999 (Seventh): with two moves of a name waiting (queued), the
    /// body's refusal at its socket is the newer one's; the older still
    /// waits for its own word.
    #[test]
    fn a_refusal_at_the_socket_drops_the_newest_waiting_of_its_name() {
        let mut motions = Motions::default();
        motions.sent("c_4", None, 1, "control", 0);
        assert!(
            motions
                .sent_as("c_4", None, 2, "control", true, S / 10)
                .is_empty()
        );
        let why = "dropped: a move this body cannot play: move \"control\": too far";
        let refused = json!({"name": "control", "state": "dropped", "why": why});
        assert_eq!(
            motions.said(&refused, S / 5),
            [(
                "c_4".to_owned(),
                json!({"ev": "done", "re": 2, "how": "dropped", "why": why})
            )]
        );
        assert_eq!(
            motions.said(&said("control", "began"), S / 4),
            Vec::<Told>::new()
        );
        assert_eq!(
            motions.said(&said("control", "over"), S),
            [(
                "c_4".to_owned(),
                json!({"ev": "done", "re": 1, "how": "finished"})
            )]
        );
    }

    /// A refusal with nothing of its name waiting (another app's datagram
    /// of that name) leaves the playing move to its own end (Seventh's P2
    /// on #9044).
    #[test]
    fn a_refusal_with_none_of_its_name_waiting_leaves_the_playing_one() {
        let mut motions = Motions::default();
        motions.sent("c_4", None, 1, "control", 0);
        motions.said(&said("control", "began"), S / 10);
        let why = "dropped: a move this body cannot play: move \"control\": too far";
        let refused = json!({"name": "control", "state": "dropped", "why": why});
        assert_eq!(motions.said(&refused, S / 5), Vec::<Told>::new());
        assert_eq!(
            motions.said(&said("control", "over"), S),
            [(
                "c_4".to_owned(),
                json!({"ev": "done", "re": 1, "how": "finished"})
            )]
        );
    }

    /// #8999: a move the body refused as it read it is told dropped with
    /// the body's own why, at once, not after the lapse's 10 s.
    #[test]
    fn a_move_the_body_refuses_at_its_socket_is_told_with_the_bodys_why() {
        let mut motions = Motions::default();
        motions.sent("c_3", None, 9, "sway", 0);
        let why = "dropped: a move this body cannot play: move \"sway\": sent moves were changed 64 times already, none changed again until the body restarts";
        let refused = json!({"name": "sway", "state": "dropped", "why": why});
        assert_eq!(
            motions.said(&refused, S / 10),
            [(
                "c_3".to_owned(),
                json!({"ev": "done", "re": 9, "how": "dropped", "why": why})
            )]
        );
        assert!(motions.lapse(BEGIN_WITHIN_US).is_empty());
    }

    /// lamp-75c9, 9 Nov: the product body ends a replaced motion on
    /// `body/gesture` with no why; the door names it as its replace, and an
    /// end with nothing newer waiting as the body's.
    #[test]
    fn an_end_with_no_why_is_the_replace_when_a_newer_one_waits() {
        let mut motions = Motions::default();
        motions.sent("c_1", None, 5, "control", 0);
        motions.said(&said("control", "began"), S / 10);
        motions.sent("c_1", None, 6, "control", S);
        let told = motions.said(&said("control", "dropped"), S + S / 10);
        assert_eq!(
            told[0].1,
            json!({"ev": "done", "re": 5, "how": "cut_short", "why": REPLACED})
        );
        motions.said(&said("control", "began"), S + S / 5);
        let told = motions.said(&said("control", "dropped"), 2 * S);
        assert_eq!(
            told[0].1,
            json!({"ev": "done", "re": 6, "how": "cut_short", "why": ENDED})
        );
    }

    /// Ten's second case on #4209: one asked while its own name plays is
    /// dropped before it began, and the one playing goes on to finish.
    #[test]
    fn a_drop_of_one_waiting_leaves_the_one_playing_of_that_name() {
        let mut motions = Motions::default();
        motions.sent("c_1", None, 1, "nod", 0);
        motions.said(&said("nod", "began"), S / 10);
        motions.sent("c_1", None, 2, "nod", S);
        let drop = json!({"name": "nod", "state": "dropped",
            "why": "dropped: another gesture plays"});
        let told = motions.said(&drop, S + S / 10);
        assert_eq!(
            (&told[0].1["re"], &told[0].1["how"]),
            (&json!(2), &json!("dropped"))
        );
        let told = motions.said(&said("nod", "over"), 3 * S);
        assert_eq!(
            (&told[0].1["re"], &told[0].1["how"]),
            (&json!(1), &json!("finished"))
        );
    }

    #[test]
    fn a_motion_never_begun_is_dropped_after_ten_seconds() {
        let mut motions = Motions::default();
        motions.sent("c_1", None, 3, "shy", 0);
        assert!(motions.lapse(BEGIN_WITHIN_US - 1).is_empty());
        let told = motions.lapse(BEGIN_WITHIN_US);
        assert_eq!(told[0].1["how"], "dropped");
        assert_eq!(told[0].1["why"], "the body did not begin it within 10 s");
        assert!(motions.is_empty());
    }

    #[test]
    fn a_begun_motion_with_no_end_is_cut_short_after_sixty_seconds() {
        let mut motions = Motions::default();
        motions.sent("c_1", None, 3, "dance_hype", 0);
        motions.said(&said("dance_hype", "began"), S);
        assert!(motions.lapse(S + END_WITHIN_US - 1).is_empty());
        let told = motions.lapse(S + END_WITHIN_US);
        assert_eq!(told[0].1["how"], "cut_short");
    }

    #[test]
    fn the_oldest_waiting_of_a_name_is_matched_and_each_computer_told_its_own() {
        let mut motions = Motions::default();
        motions.sent("c_1", None, 1, "nod", 0);
        motions.sent("c_2", None, 9, "nod", S / 10);
        motions.said(&said("nod", "began"), S / 5);
        let first = motions.said(&said("nod", "over"), 2 * S);
        assert_eq!(first[0].0, "c_1");
        assert_eq!(first[0].1["re"], 1);
        motions.said(&said("nod", "began"), 2 * S);
        let second = motions.said(&said("nod", "over"), 4 * S);
        assert_eq!(
            (second[0].0.as_str(), &second[0].1["re"]),
            ("c_2", &json!(9))
        );
    }

    #[test]
    fn a_gone_computer_is_told_nothing_and_a_full_list_tells_its_oldest() {
        let mut motions = Motions::default();
        motions.sent("c_1", None, 1, "nod", 0);
        motions.gone("c_1");
        assert!(motions.is_empty());
        for re in 0..MOST_PENDING as u64 {
            assert!(motions.sent("c_3", None, re, "nod", 0).is_empty());
        }
        let told = motions.sent("c_3", None, 99, "nod", 0);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].1["re"], 0);
    }
}
