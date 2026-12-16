//! Native core reflex. Voice snapshots the shipped bindings before processing
//! input. No file access, model turn or second bus trip on a hold.
use pai_msgs::ControlSource;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Policy {
    Cue,
    ConversationCue,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    head: Policy,
    button: Policy,
    base: Policy,
}

#[derive(Deserialize)]
struct Skill {
    hold_to_sleep: Definition,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Action {
    Sleep,
    CueThenSleep,
}

impl Definition {
    pub fn shipped() -> Self {
        toml::from_str::<Skill>(include_str!("../../../../skills/hold-to-sleep/skill.toml"))
            .expect("checked core hold-to-sleep skill")
            .hold_to_sleep
    }

    pub(crate) fn on_hold(
        &self,
        source: ControlSource,
        onboarding: bool,
        line: bool,
        conversation: bool,
    ) -> Option<Action> {
        if onboarding {
            return None;
        }
        let cue = match source {
            ControlSource::Headpad => self.head,
            ControlSource::Button => self.button,
            ControlSource::Base => self.base,
        };
        Some(if line && (cue == Policy::Cue || conversation) {
            Action::CueThenSleep
        } else {
            Action::Sleep
        })
    }
}

#[test]
fn holds_use_the_shipped_bindings() {
    use ControlSource::*;
    let skill = Definition::shipped();
    for source in [Headpad, Button, Base] {
        assert_eq!(skill.on_hold(source, true, true, true), None);
        assert_eq!(
            skill.on_hold(source, false, false, true),
            Some(Action::Sleep)
        );
        assert_eq!(
            skill.on_hold(source, false, true, true),
            Some(Action::CueThenSleep)
        );
        assert_eq!(
            skill.on_hold(source, false, true, false),
            Some(if source == Headpad {
                Action::CueThenSleep
            } else {
                Action::Sleep
            })
        );
    }
}
