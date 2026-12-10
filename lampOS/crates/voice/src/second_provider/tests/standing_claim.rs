//! A promise to act each time the person says a phrase, with no
//! `make_skill` in its turn (#10046, `LAMP_MAKE_STANDING_TOLD` with
//! `LAMP_ACTION_CLAIM_CHECKED`): on lamp-9adf (10 Dec, build 19145) "When I
//! say top song, name Billboard's top hit." got no call and "Got it — when
//! you say "top song," I'll name Billboard's top hit.", and nothing was
//! made. From the person's real line: not said, the round asked again with
//! [`STANDING_NOTE`], and a second such reply is the not-done line. A reply
//! telling what a skill the person made on that phrase does is said.
use super::*;
use crate::action_claim::{MadeSkill, NOT_DONE_LINE, STANDING_NOTE};

/// What a turn said, as `said:` labels, and the notes its rounds were
/// asked with, each once.
#[derive(Debug, Default)]
struct Went {
    said: Vec<String>,
    notes: Vec<String>,
}

/// `heard` asked in request 1 with the model's `rounds`, the claim check
/// and the standing switch on, and `made` the skills the person made.
fn went(heard: &str, made: &[&str], rounds: Vec<Vec<net::Result<ChatEvent>>>) -> Went {
    crate::skill_recurring::set_standing_here(Some(true));
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(heard.to_owned())].into()),
        chats: Mutex::new(rounds.into()),
        ..Script::default()
    });
    let tools: ToolRunner = Arc::new(|_, _, _, _| Box::pin(async { json!({"ok": true}) }));
    let made: Vec<MadeSkill> = made
        .iter()
        .map(|name| MadeSkill {
            name: (*name).to_owned(),
            on: true,
        })
        .collect();
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(|| Told {
            text: "SYSTEM".into(),
            after: None,
            history: Vec::new(),
        }),
        tools,
        Arc::new(Instant::now),
    )
    .announcing(false)
    .checking_action_claims(true)
    .reading_made_names(Some(Arc::new(move || made.clone())));
    let labels = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            engine.submit(start(1));
            engine.submit(audio(1, 1));
            engine.submit(end(1));
            turn(&mut engine).await
        });
    crate::skill_recurring::set_standing_here(None);
    let notes = script
        .asked
        .lock()
        .unwrap()
        .iter()
        .flatten()
        .filter_map(|message| message.content.as_ref().and_then(Value::as_str))
        .filter(|content| content.starts_with("(For you to know"))
        .map(str::to_owned)
        .fold(Vec::new(), |mut notes: Vec<String>, note| {
            if !notes.contains(&note) {
                notes.push(note);
            }
            notes
        });
    Went {
        said: labels
            .into_iter()
            .filter(|label| label.starts_with("said:"))
            .collect(),
        notes,
    }
}

fn saying(words: &str) -> Vec<net::Result<ChatEvent>> {
    vec![text(words), Ok(ChatEvent::Done)]
}

/// The live o06 line and its promise.
const ASK: &str = "When I say top song, name Billboard's top hit.";
const PROMISE: &str = "Got it \u{2014} when you say \"top song,\" I'll name Billboard's top hit.";

/// Asked again with the note, the model makes the skill: the promise is
/// never said, the make's round is.
#[test]
fn a_promise_on_a_phrase_with_no_make_is_asked_again_and_never_said() {
    let went = went(
        ASK,
        &[],
        vec![
            saying(PROMISE),
            vec![
                Ok(ChatEvent::ToolCalls(vec![call(
                    "c1",
                    crate::made_skill::MAKE,
                    json!({"request": ASK}),
                )])),
                Ok(ChatEvent::Done),
            ],
            saying("Made top song."),
        ],
    );
    assert_eq!(went.notes, [STANDING_NOTE], "{went:?}");
    assert!(
        !went.said.iter().any(|said| said.contains("I'll name")),
        "{went:?}"
    );
    assert!(
        went.said.iter().any(|said| said.contains("Made top song.")),
        "{went:?}"
    );
}

/// Promised again after the note: the plain not-done line, never the
/// promise.
#[test]
fn a_second_promise_with_no_make_is_said_not_done() {
    let went = went(ASK, &[], vec![saying(PROMISE), saying(PROMISE)]);
    assert_eq!(went.notes, [STANDING_NOTE], "{went:?}");
    assert_eq!(went.said, [format!("said:{NOT_DONE_LINE}")], "{went:?}");
}

/// A skill the person made on that phrase: telling what it does is true,
/// said with no call and no note.
#[test]
fn what_a_made_skill_on_the_phrase_does_is_said() {
    let reply = "When you say space news, I'll tell you the latest launch.";
    let went = went(
        "Tell me what space news does.",
        &["space-news"],
        vec![saying(reply)],
    );
    assert!(went.notes.is_empty(), "{went:?}");
    let said: String = went
        .said
        .iter()
        .map(|said| said.trim_start_matches("said:"))
        .collect();
    assert_eq!(said, reply, "{went:?}");
}
