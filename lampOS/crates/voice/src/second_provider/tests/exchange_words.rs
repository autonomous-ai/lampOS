//! A turn's exchange (`voice/exchange`, #9211), as its rounds tally it:
//! every call's name in the order called; the line sent, each call's
//! arguments and the results the next round gives back only with its words
//! kept (lamp-peek's monitor flag there as the turn began).
use super::*;

/// Two rounds: a call in round 1, its result given back in round 2.
fn rounds(tools: &mut TurnTools) {
    let mut messages = vec![
        Message::system("You are a lamp."),
        Message::user("What is the weather in Hanoi?"),
    ];
    let first = [call("c1", "weather", serde_json::json!({"city": "Hanoi"}))];
    tools.round(None, &messages, &[], &first, false);
    messages.push(Message::assistant_calls(None, &first));
    messages.push(Message::tool("c1", "Clear and warm"));
    tools.round(None, &messages, &[], &[], false);
}

#[test]
fn an_exchange_has_words_only_when_they_were_kept() {
    let mut kept = TurnTools {
        words: true,
        ..TurnTools::default()
    };
    rounds(&mut kept);
    let exchange = kept.exchange(
        9,
        Some("Clear and warm in Hanoi."),
        (Some(300), None, Some(900), Some(1_400)),
    );
    exchange.check().unwrap();
    assert_eq!(
        exchange.sent.as_ref().map(|sent| sent.text.as_str()),
        Some("What is the weather in Hanoi?")
    );
    assert_eq!(
        exchange.reply.as_ref().map(|reply| reply.text.as_str()),
        Some("Clear and warm in Hanoi.")
    );
    assert_eq!(exchange.calls.len(), 1);
    assert_eq!(exchange.calls[0].name, "weather");
    assert_eq!(
        exchange.calls[0]
            .args
            .as_ref()
            .map(|args| args.text.as_str()),
        Some("{\"city\":\"Hanoi\"}")
    );
    assert_eq!(
        exchange.calls[0]
            .result
            .as_ref()
            .map(|result| result.text.as_str()),
        Some("Clear and warm")
    );
    assert_eq!(
        (
            exchange.words_ms,
            exchange.chat_first_ms,
            exchange.first_answer_audio_ms
        ),
        (Some(300), Some(900), Some(1_400))
    );

    // Not kept: the same turn gives names and times only.
    let mut bare = TurnTools::default();
    rounds(&mut bare);
    let exchange = bare.exchange(
        9,
        Some("Clear and warm in Hanoi."),
        (Some(300), None, None, None),
    );
    let text = serde_json::to_string(&exchange).unwrap();
    assert_eq!(
        text,
        "{\"request\":9,\"calls\":[{\"name\":\"weather\"}],\"words_ms\":300}"
    );
}

/// At most [`lamp_msgs::EXCHANGE_MOST_CALLS`] calls, each cut at 2 KB of
/// arguments on a whole character, saying so.
#[test]
fn an_exchanges_calls_and_words_are_bounded() {
    let mut tools = TurnTools {
        words: true,
        ..TurnTools::default()
    };
    let calls: Vec<ToolCall> = (0..20)
        .map(|n| {
            call(
                &format!("c{n}"),
                "look",
                serde_json::json!({"note": "\u{e9}".repeat(1_200)}),
            )
        })
        .collect();
    tools.round(None, &[Message::user("Look.")], &[], &calls, false);
    let exchange = tools.exchange(2, None, Default::default());
    assert_eq!(exchange.calls.len(), lamp_msgs::EXCHANGE_MOST_CALLS);
    let args = exchange.calls[0].args.as_ref().unwrap();
    assert!(args.cut && args.text.len() <= lamp_msgs::EXCHANGE_MOST_BYTES);
    assert!(exchange.reply.is_none());
    exchange.check().unwrap();
}
