//! Opening words must reach the model unchanged.
use super::*;
#[tokio::test]
async fn a_similar_opening_is_never_replaced_with_the_lamps_name() {
    for heard in [
        "Life, what time is it?",
        "Hey Lynn, can we talk?",
        "Mom, can you help?",
    ] {
        let script = Arc::new(Script {
            heard: Mutex::new([Ok(heard.to_owned())].into()),
            chats: Mutex::new([vec![text("Sure."), Ok(ChatEvent::Done)]].into()),
            ..Script::default()
        });
        let (engine, _, _) = scripted(script.clone());
        let mut engine = engine;
        engine.submit(start(1));
        engine.submit(ProviderInput::Audio {
            request: 1,
            privacy_generation: 1,
            sequence: 1,
            read_completed_at_us: 5_000_000,
            samples: vec![0; lamp_audio::CAPTURE_SAMPLES],
        });
        engine.submit(end(1));
        assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
        let asked = script
            .asked
            .lock()
            .unwrap()
            .first()
            .and_then(|messages| messages.last().cloned())
            .and_then(|message| message.content)
            .and_then(|content| content.as_str().map(str::to_owned));
        assert_eq!(asked.as_deref(), Some(heard));
    }
}
#[test]
fn a_word_sounds_like_the_name_by_its_shape_or_as_heard_for_it() {
    use super::super::sounds_like_the_name;
    for like in [
        "Louvre", "Month", "Life", "Light", "Length", "LUMP", "loom", "Lean", "Learn", "lawn",
        "lip",
    ] {
        assert!(sounds_like_the_name(like), "{like}");
    }
    for not in [
        "Thanks", "Right", "Like", "Look", "Land", "Listen", "Lemon", "Lamps", "Lane's", "Mike",
        "Lynn", "Lane", "Lan", "Lin", "Liam", "Lam", "Loan", "Leanne", "Lorne",
        // Compared after its silent "e", "line" is "Lin", a name; "Lamb",
        // its "-mb" an M, is "Lam" (the rule reads "Lamb" as the lamp's
        // name already).
        "line", "Lamb", "What", "No", "", "1",
    ] {
        assert!(!sounds_like_the_name(not), "{not}");
    }
}

/// Set off as a name is: first, past a greeting at most, then a comma or
/// a stop, or the whole line.
#[test]
fn a_first_word_is_set_off_by_a_comma_a_stop_or_the_lines_end() {
    use super::super::first_word_set_off;
    fn word(text: &str) -> Option<&str> {
        first_word_set_off(text).map(|(from, to)| &text[from..to])
    }
    assert_eq!(word("Louvre, I want"), Some("Louvre"));
    assert_eq!(word("  Life. I need a gift"), Some("Life"));
    assert_eq!(word("Hey Month, what"), Some("Month"));
    assert_eq!(word("Hey, Life."), Some("Life"));
    assert_eq!(word("Lynn"), Some("Lynn"));
    assert_eq!(word("Louvre is a museum"), None);
    assert_eq!(word("Hey"), None);
    assert_eq!(word(""), None);
}
#[test]
fn no_word_heard_for_the_name_is_said_to_a_person() {
    use super::super::{HEARD_FOR_THE_NAME, NAMES_OF_ITS_SHAPE};
    use crate::attention::said_to_a_person;
    for word in HEARD_FOR_THE_NAME
        .iter()
        .chain(NAMES_OF_ITS_SHAPE.iter())
        .chain(["1", "2nd", "ma'am1", "--"].iter())
    {
        let line = format!("{word}, what time is it in London?");
        assert_eq!(said_to_a_person(&line), None, "{line}");
    }
    assert_eq!(said_to_a_person("Ma'am, the salt?"), Some("ma'am"));
}
