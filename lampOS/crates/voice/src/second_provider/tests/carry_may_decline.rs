//! `LAMP_GOING_ON_MAY_DECLINE` and #1712's carry (#9697 goal 2): on
//! lamp-dbda on 9 Dec (p2, the desk call), a line let out only as begun
//! within 20 s of the lamp's words was cut short by the next line, which the
//! one rule held, and its words were answered in that held line's place.
//! The held line was never told it might be talk, so the model could not
//! decline it, and the cut line's verdict was `Answered`: two of the arm's
//! four false wakes (fw_score on p2: 4, 4.1/h, #9697 c7564666257). With [`Engine::carrying_declines`], the held line may
//! be declined as the cut line could be, and the cut line's one verdict
//! waits on that answer.
use super::*;

/// The cut line: a going-on line, its first round still running when cut.
const CUT: &str = "Any";
/// The held line that cuts it short.
const HELD: &str = "Can you tell me what this is?";

/// Request 1 says [`CUT`], let out as the conversation going on and told
/// `worker::CONVERSATION_ALONE`; its first round waits 10 s. 2 s in, request
/// 2 says [`HELD`], held by the rule, and request 1's words, cut short, are
/// answered in its place by `rounds`. `switch`: the engine as
/// `LAMP_GOING_ON_MAY_DECLINE` sets it; `carries`: what the worker says of
/// the carry ([`Engine::carrying_declines`]). The verdicts told, the carries
/// asked about, the answer's words given the voice (never the
/// [`ANNOUNCEMENT`], which is readied ahead of every turn whether or not
/// anything is said), and how many rounds were asked.
async fn carried(
    switch: bool,
    carries: bool,
    rounds: Vec<Vec<net::Result<ChatEvent>>>,
) -> (
    Vec<(u64, lamp_msgs::TurnVerdict)>,
    Vec<(u64, u64)>,
    Vec<String>,
    usize,
) {
    let mut chats = vec![round_of("Well, it is a fine one.", false)];
    chats.extend(rounds);
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(CUT.to_owned()), Ok(HELD.to_owned())].into()),
        chats: Mutex::new(chats.into()),
        round_after: Mutex::new([Duration::from_secs(10)].into()),
        piece_gap: Some(Duration::from_millis(40)),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    // The worker's note: request 1's, and request 2's once it carries it.
    let declinable = move |request: u64| request == 1 || (carries && request == 2);
    let engine = engine
        .noting_the_conversation_alone(Arc::new(move |request| {
            declinable(request).then_some(worker::CONVERSATION_ALONE)
        }))
        .noting_whether_called(Arc::new(|_, _| Some(worker::CONVERSATION_ALONE)))
        .declining_silently(switch)
        .cutting_first_words(4)
        .heeding(Arc::new(|request, _, _, _, _| {
            (request == 2).then_some("held by the one rule")
        }));
    let asked: Arc<Mutex<Vec<(u64, u64)>>> = Arc::default();
    let engine = if switch {
        let seen = asked.clone();
        engine
            .never_declining(Arc::new(move |request| !declinable(request)))
            .holding_round_one_when(Arc::new(declinable))
            .carrying_declines(Arc::new(move |cut, request| {
                seen.lock().unwrap().push((cut, request));
                carries
            }))
    } else {
        engine
    };
    let (mut engine, told) = telling(engine);
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(end(1));
    tokio::time::sleep(Duration::from_secs(2)).await;
    engine.submit(start(2));
    engine.retire_through(1);
    engine.submit(audio(2, 1));
    engine.submit(end(2));
    loop {
        let event = tokio::time::timeout(Duration::from_secs(30), engine.next())
            .await
            .expect("request 2's turn ends");
        if matches!(event, ProviderOutput::TurnComplete { request: 2, .. }) {
            break;
        }
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    let told = told.lock().unwrap().clone();
    let asked = asked.lock().unwrap().clone();
    let spoken = script
        .spoken
        .lock()
        .unwrap()
        .iter()
        .filter(|text| *text != ANNOUNCEMENT)
        .cloned()
        .collect();
    let rounds = script.asked.lock().unwrap().len();
    (told, asked, spoken, rounds)
}

/// A round streaming `words`, a word a piece, then `not_for_me` if
/// `declined`.
fn round_of(words: &str, declined: bool) -> Vec<net::Result<ChatEvent>> {
    let mut events: Vec<_> = words.split_inclusive(' ').map(text).collect();
    if declined {
        events.push(Ok(ChatEvent::ToolCalls(vec![call(
            "c1",
            NOT_FOR_ME,
            json!({}),
        )])));
    }
    events.push(Ok(ChatEvent::Done));
    events
}

/// Request 1's verdicts alone.
fn of_the_cut(told: &[(u64, lamp_msgs::TurnVerdict)]) -> Vec<lamp_msgs::TurnVerdict> {
    told.iter()
        .filter(|(request, _)| *request == 1)
        .map(|(_, verdict)| *verdict)
        .collect()
}

const ANSWER: &str = "Hold it up close to my light and I'll tell you.";

/// Whether [`ANSWER`]'s words were given the voice.
fn said_the_answer(spoken: &[String]) -> bool {
    spoken.concat().contains("Hold it up close")
}

/// p2's 548 then 549, with the switch: the carried answer declined says
/// nothing, and the cut line's one verdict is `HeldBack`, so it is no false
/// wake; the held line's is `HeldBack` as before, told once, at its
/// admission (the Reviewer-lead's P2-1 on #10027).
#[tokio::test(start_paused = true)]
async fn a_carried_going_on_line_declined_says_nothing_and_is_held_back_once() {
    let (told, asked, spoken, _) = carried(true, true, vec![round_of(ANSWER, true)]).await;
    assert_eq!(asked, [(1, 2)], "{told:?}");
    assert!(spoken.is_empty(), "{spoken:?}");
    assert_eq!(
        of_the_cut(&told),
        [lamp_msgs::TurnVerdict::HeldBack],
        "{told:?}"
    );
    assert!(
        told.iter()
            .all(|told| *told != (2, lamp_msgs::TurnVerdict::Answered)),
        "{told:?}"
    );
    assert_eq!(
        told.iter()
            .filter(|told| **told == (2, lamp_msgs::TurnVerdict::HeldBack))
            .count(),
        1,
        "{told:?}"
    );
}

/// The carried answer not declined (a follow-up said to the lamp): said,
/// and the cut line's one verdict is `Answered`, told as its words go out.
#[tokio::test(start_paused = true)]
async fn a_carried_going_on_line_answered_is_said_and_answered_once() {
    let (told, asked, spoken, _) = carried(true, true, vec![round_of(ANSWER, false)]).await;
    assert_eq!(asked, [(1, 2)], "{told:?}");
    assert!(said_the_answer(&spoken), "{spoken:?}");
    assert_eq!(
        of_the_cut(&told),
        [lamp_msgs::TurnVerdict::Answered],
        "{told:?}"
    );
}

/// The worker says the carry may not be declined (the held line asks for
/// the lamp's own work, or was not held right after the declinable line):
/// the model's `not_for_me` is not taken, it is asked once more and
/// answers, and the cut line is `Answered` once, as without the carry.
#[tokio::test(start_paused = true)]
async fn a_carry_the_worker_refuses_is_said_to_the_lamp_and_answered_once() {
    let (told, asked, spoken, rounds) = carried(
        true,
        false,
        vec![round_of(ANSWER, true), round_of(ANSWER, false)],
    )
    .await;
    assert_eq!(asked, [(1, 2)], "{told:?}");
    assert_eq!(rounds, 3, "{told:?}");
    assert!(said_the_answer(&spoken), "{spoken:?}");
    assert_eq!(
        of_the_cut(&told),
        [lamp_msgs::TurnVerdict::Answered],
        "{told:?}"
    );
}

/// Without the switch, as today: the cut line is `Answered` at admission,
/// once, and the carried answer is said.
#[tokio::test(start_paused = true)]
async fn without_the_switch_a_carried_line_is_answered_as_today() {
    let (told, asked, spoken, _) = carried(false, false, vec![round_of(ANSWER, false)]).await;
    assert!(asked.is_empty(), "{asked:?}");
    assert!(said_the_answer(&spoken), "{spoken:?}");
    assert_eq!(
        of_the_cut(&told),
        [lamp_msgs::TurnVerdict::Answered],
        "{told:?}"
    );
}
