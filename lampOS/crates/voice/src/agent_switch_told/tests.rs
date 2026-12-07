use super::*;

/// A task the switch ended is told as the lamp's exact line in its
/// language, said as written, never a prompt for the chat model.
#[test]
fn a_task_the_switch_ended_is_told_the_lamps_exact_line_in_its_language() {
    let english = ended_note(None).unwrap();
    assert_eq!(
        crate::onboarding::own_words(&english),
        Some("That stopped because I switched to another agent. Please ask me again.")
    );
    assert_eq!(
        crate::onboarding::own_words(&ended_note(Some(Language::Vietnamese)).unwrap()),
        Some("Việc đó đã dừng vì mình chuyển sang agent khác. Bạn hỏi lại mình nhé.")
    );
    let mut seen = vec![english];
    for language in [
        Language::Vietnamese,
        Language::Japanese,
        Language::Chinese,
        Language::Korean,
        Language::French,
        Language::Danish,
    ] {
        let note = ended_note(Some(language))
            .unwrap_or_else(|| panic!("{language:?}: can't be said as written"));
        assert!(!seen.contains(&note), "{language:?}: {note}");
        seen.push(note);
    }
}

/// #9210: the lamp says no "Switching to X." or "X is ready." line (the
/// owner's call: an app switch is shown in the app only): the coordinator
/// reads no switch and writes no switch turn, no written basis or did is
/// left for one, and no source of the voice holds either line.
#[test]
fn the_lamp_says_no_switching_or_ready_line() {
    let coordinator = include_str!("../coordinator.rs");
    for gone in ["AgentSwitchTold", "\"agent_switch\"", "agent_switch_said"] {
        assert!(
            !coordinator.contains(gone),
            "the coordinator still has {gone}"
        );
    }
    assert!(
        !crate::turn_ledger::WRITTEN_ORIGINS
            .iter()
            .any(|(basis, _)| *basis == "agent_switch")
    );
    for source in [
        include_str!("../agent_switch_told.rs"),
        include_str!("../did_voice.rs"),
        include_str!("../skill_words.rs"),
    ] {
        for line in [
            "Switching to OpenClaw.",
            "Switching to Hermes.",
            "OpenClaw is ready.",
            "Hermes is ready.",
            "lamp-voice:agent-switch",
        ] {
            assert!(!source.contains(line), "{line}");
        }
    }
}
