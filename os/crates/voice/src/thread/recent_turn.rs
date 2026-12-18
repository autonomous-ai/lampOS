//! The newest admitted spoken turn, only for the next chat history.
//! Persisted threads, memory journals and running summaries keep their own bounds
//! (the journal's is the memory's: 600 bytes heard, 800 said).
use std::time::Instant;

const BYTES: usize = 4096;
const OMITTED: &str = " [remaining words omitted]";

pub(super) struct RecentTurn {
    pub request: u64,
    pub at: Instant,
    pub whose: Option<String>,
    pub words: String,
}

impl RecentTurn {
    pub fn new(request: u64, scrubbed: &str, at: Instant) -> Self {
        let mut words = String::with_capacity(scrubbed.len().min(BYTES));
        let mut omitted = false;
        for c in scrubbed.chars() {
            let c = if c.is_control() || c.is_whitespace() {
                ' '
            } else {
                c
            };
            if c == ' ' && words.ends_with(' ') {
                continue;
            }
            if words.len() + c.len_utf8() > BYTES {
                omitted = true;
                break;
            }
            words.push(c);
        }
        if omitted {
            let mut end = BYTES - OMITTED.len();
            while !words.is_char_boundary(end) {
                end -= 1;
            }
            words.truncate(end);
            words.push_str(OMITTED);
        }
        Self {
            request,
            at,
            whose: None,
            words,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thread::{REMEMBERED_FOR, Thread};
    use std::time::{Duration, SystemTime};

    fn answered(thread: &mut Thread, request: u64, text: &str, now: Instant, scope: Option<&str>) {
        thread.person(text, true, now);
        thread.line_of(request, text);
        thread.lamp_for(request, "I have the passage.", now, scope);
    }
    fn chat(thread: &Thread, scope: Option<&str>, now: Instant) -> Vec<crate::thread::Recent> {
        thread.recent_for_chat(scope, now, REMEMBERED_FOR, 12, false)
    }
    fn passage() -> String {
        format!(
            "{}The answer at the end is violet.",
            "A synthetic context sentence. ".repeat(15)
        )
    }

    #[test]
    fn the_next_chat_gets_the_tail_but_file_journal_and_old_history_do_not() {
        let _one = crate::provider_worker::tests::one_thread();
        let now = Instant::now();
        let mut thread = Thread::new();
        let text = passage();
        answered(&mut thread, 1, &text, now, Some("person-a"));
        assert_eq!(chat(&thread, Some("person-a"), now)[0].person, text);
        assert!(
            thread.recent_for(Some("person-a"), now, REMEMBERED_FOR, 12)[0]
                .person
                .len()
                <= 300
        );
        let saved = thread.save(now, SystemTime::now()).unwrap();
        assert!(!saved.contains("violet"));
        assert!(
            !thread
                .recall_for(Some("person-a"), now, usize::MAX)
                .unwrap()
                .contains("violet")
        );
        // A reload has only the unchanged persisted excerpt; no long text schema.
        let loaded = Thread::load(&saved, now, SystemTime::now());
        assert!(
            !chat(&loaded, Some("person-a"), now)[0]
                .person
                .contains("violet")
        );
        // Taking a later admitted line does not discard the previous answer
        // before that later turn's model request is assembled.
        thread.line_of(2, "What was the answer?");
        assert_eq!(chat(&thread, Some("person-a"), now)[0].person, text);
        thread.person("What was the answer?", true, now);
        thread.lamp_for(2, "Violet.", now, Some("person-a"));
        assert!(
            !chat(&thread, Some("person-a"), now)[0]
                .person
                .contains("violet")
        );
    }

    #[test]
    fn one_scope_never_gets_anothers_tail_and_it_expires() {
        let _one = crate::provider_worker::tests::one_thread();
        let now = Instant::now();
        let mut thread = Thread::new();
        answered(&mut thread, 1, &passage(), now, Some("person-a"));
        assert!(chat(&thread, Some("person-b"), now).is_empty());
        assert!(chat(&thread, None, now).is_empty());
        assert!(
            chat(
                &thread,
                Some("person-a"),
                now + REMEMBERED_FOR + Duration::from_nanos(1)
            )
            .is_empty()
        );
        answered(
            &mut thread,
            2,
            "Someone else's question.",
            now,
            Some("person-b"),
        );
        assert!(
            !chat(&thread, Some("person-a"), now)[0]
                .person
                .contains("violet")
        );
    }

    #[test]
    fn stops_forgets_cuts_and_withdrawn_requests_drop_the_extension() {
        let _one = crate::provider_worker::tests::one_thread();
        for action in 0..5 {
            let now = Instant::now();
            let mut thread = Thread::new();
            answered(&mut thread, 1, &passage(), now, None);
            match action {
                0 => thread.close_conversation(now),
                1 => thread.forget(),
                2 => thread.unsay(1),
                3 => thread.heard_only(1, "I have"),
                _ => thread.private_for(1),
            }
            assert!(
                chat(&thread, None, now)
                    .iter()
                    .all(|r| !r.person.contains("violet"))
            );
            assert!(thread.answered_recent.is_none());
        }
    }

    #[test]
    fn pending_lines_cannot_attach_to_a_different_request_or_survive_forget() {
        let _one = crate::provider_worker::tests::one_thread();
        let now = Instant::now();
        let mut thread = Thread::new();
        thread.person(&passage(), true, now);
        thread.line_of(1, &passage());
        thread.line_of(2, "Different admitted line.");
        thread.lamp_for(1, "Late answer.", now, None);
        assert!(!chat(&thread, None, now)[0].person.contains("violet"));
        thread.line_of(3, &passage());
        thread.forget();
        thread.lamp_for(3, "Late after forget.", now, None);
        assert!(thread.answered_recent.is_none());
    }

    /// The journal takes the person's line up to the memory's 600 bytes,
    /// never the chat's 4,096: a tail past 600 reaches the next chat only.
    #[test]
    fn long_chat_words_never_expand_finished_journal_entries() {
        let _one = crate::provider_worker::tests::one_thread();
        let now = Instant::now();
        let mut thread = Thread::new();
        let long = format!(
            "{}{}",
            "A synthetic context sentence. ".repeat(10),
            passage()
        );
        assert!(long.len() > 600 && long.len() < BYTES);
        answered(&mut thread, 1, &long, now, None);
        let finished = thread.finished(1, now);
        assert_eq!(finished.len(), 1);
        assert!(finished[0].heard.len() <= 600);
        assert!(!finished[0].heard.contains("violet"));
        assert!(chat(&thread, None, now)[0].person.contains("violet"));
    }

    #[test]
    fn room_selection_follows_the_conversation_and_never_runs_backwards() {
        let _one = crate::provider_worker::tests::one_thread();
        let now = Instant::now();
        let mut thread = Thread::new();
        answered(
            &mut thread,
            1,
            "A person's own question.",
            now,
            Some("person-a"),
        );
        answered(&mut thread, 2, &passage(), now, None);
        let shared = thread.recent_for_chat(Some("person-a"), now, REMEMBERED_FOR, 12, true);
        assert_eq!(shared.len(), 2);
        assert!(shared[1].room && shared[1].person.contains("violet"));
        // B's face placed now: the room's line of the talk going on is
        // told (#11506), A's own line never.
        let isolated = thread.recent_for_chat(Some("person-b"), now, REMEMBERED_FOR, 12, true);
        assert_eq!(isolated.len(), 1);
        assert!(isolated[0].room && isolated[0].person.contains("violet"));
        answered(&mut thread, 3, &passage(), now, Some("person-a"));
        assert!(
            chat(&thread, None, now)
                .iter()
                .all(|row| !row.person.contains("violet"))
        );
    }

    #[test]
    fn a_fold_keeps_the_turn_in_the_chat_and_the_long_turn_out_of_the_summary() {
        let _one = crate::provider_worker::tests::one_thread();
        let now = Instant::now();
        let mut thread = Thread::new();
        answered(&mut thread, 1, &passage(), now, Some("person-a"));
        let given = thread.summary_rest(Some("person-a"), now);
        assert_eq!(given.len(), 1);
        assert!(given[0].1.len() <= 300 && !given[0].1.contains("violet"));
        thread.folded(Some("person-a"), &given, (77, 1));
        // #11506: a fold never takes a turn out of the chat's window.
        assert_eq!(chat(&thread, Some("person-a"), now).len(), 1);
    }

    #[test]
    fn four_kib_is_an_exact_utf8_prefix_with_an_explicit_omission() {
        let now = Instant::now();
        for text in [
            "a".repeat(BYTES + 1),
            "界".repeat(BYTES),
            "🙂".repeat(BYTES),
        ] {
            let line = RecentTurn::new(1, &text, now);
            assert!(line.words.len() <= BYTES);
            assert!(line.words.ends_with(OMITTED));
            assert!(text.starts_with(line.words.strip_suffix(OMITTED).unwrap()));
        }
        let exact = "a".repeat(BYTES);
        assert_eq!(RecentTurn::new(1, &exact, now).words, exact);
        assert_eq!(RecentTurn::new(1, "a\n\t b", now).words, "a b");
    }
}
