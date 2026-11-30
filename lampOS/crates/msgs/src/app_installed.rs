//! The apps installed on the lamp, started or not, for the voice
//! (`apps/installed`, the newest kept; the owner's ask of 30 Nov, after
//! lamp-9adf heard "let's do squats with Gym Coach" as "Let's do plus with
//! 10 codes."). lamp-control tells each installed app's manifest name, its
//! title, and a one-line summary of what it does, from its English `help`
//! ([`summary_of`]). The voice reads it only with `LAMP_APP_KNOWN=on`: the
//! titles join the terms its speech to text listens for, and a running
//! app's summary is told beside its title in the app tools' section, as a
//! quoted note that is data, never an instruction. A topic of its own, so
//! a build one apart on either side reads its own topics as before. Local
//! to the lamp; no audio.
use crate::Invalid;
use lamp_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// The most characters of a title (the manifest's own limit).
pub const TITLE_MOST: usize = 40;
/// The most characters of a summary.
pub const SUMMARY_MOST: usize = 120;

/// Every installed app, started or not, the newest kept (`apps/installed`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstalledApps {
    pub apps: Vec<InstalledApp>,
}

/// One installed app: its manifest name, its title as the manifest gives
/// it, tidied, and its summary ([`summary_of`]) when it has English help.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstalledApp {
    pub app: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

/// What an app does, in one line, from its help (`help.en`): tidied as
/// help is told (`app_help::tidy`: one line, no quotes, markup or links),
/// its first sentence, and at most [`SUMMARY_MOST`] characters, cut at a
/// word and ended with `…`. `None` when nothing is left. Told twice, it
/// gives the same line.
pub fn summary_of(help: &str) -> Option<String> {
    let tidy = crate::app_help::tidy(help)?;
    let chars: Vec<char> = tidy.chars().collect();
    // The first sentence: up to a `.`, `!` or `?` that a space follows.
    let end = (0..chars.len())
        .find(|&at| matches!(chars[at], '.' | '!' | '?') && chars.get(at + 1) == Some(&' '))
        .map_or(chars.len(), |at| at + 1);
    let sentence: String = chars[..end].iter().collect();
    if sentence.chars().count() <= SUMMARY_MOST {
        return Some(sentence);
    }
    let head: String = sentence.chars().take(SUMMARY_MOST - 1).collect();
    let cut = head.rfind(' ').map_or(head.as_str(), |at| &head[..at]);
    let cut = cut.trim_end_matches([',', ';', ':', ' ', '-']);
    (!cut.is_empty()).then(|| format!("{cut}…"))
}

/// A title as told: 1 to [`TITLE_MOST`] characters, tidied already.
fn title_ok(title: &str) -> bool {
    (1..=TITLE_MOST).contains(&title.chars().count())
        && crate::app_help::tidy(title).as_deref() == Some(title)
}

impl InstalledApps {
    pub const TYPE: &str = "lamp_msgs/InstalledApps";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "apps/installed";
    pub const MAX_APPS: usize = 32;

    /// Said by lamp-control every 5 s; older than 30 s is a dead
    /// publisher's, and the voice reads none.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Duration::from_secs(10))
            .lasting(Duration::from_secs(30))
    }

    pub fn check(&self) -> Result<(), Invalid> {
        if self.apps.len() > Self::MAX_APPS {
            return Err(Invalid("too many installed apps".into()));
        }
        for (index, app) in self.apps.iter().enumerate() {
            if !crate::app_triggers::name_ok(&app.app)
                || self.apps[..index].iter().any(|seen| seen.app == app.app)
            {
                return Err(Invalid(
                    "an app's name is not a manifest name, or repeats".into(),
                ));
            }
            if !title_ok(&app.title) {
                return Err(Invalid("an app's title is not a tidy title".into()));
            }
            if let Some(summary) = &app.summary
                && summary_of(summary).as_deref() != Some(summary.as_str())
            {
                return Err(Invalid("an app's summary is not one told line".into()));
            }
        }
        Ok(())
    }
}

pub fn app_installed_topics() -> Vec<(&'static str, Declaration)> {
    vec![(InstalledApps::TOPIC, InstalledApps::declaration())]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, title: &str, summary: Option<&str>) -> InstalledApp {
        InstalledApp {
            app: name.into(),
            title: title.into(),
            summary: summary.map(str::to_owned),
        }
    }

    #[test]
    fn a_summary_is_the_helps_first_sentence_tidied_and_capped() {
        assert_eq!(
            summary_of("Counts your squats and coaches your form.\nSay end workout to stop.")
                .as_deref(),
            Some("Counts your squats and coaches your form.")
        );
        // Markup, quotes and links go; the summary never holds them.
        let told = summary_of("Counts <b>squats</b> *now* [x] \"live\" www.x.io").unwrap();
        assert_eq!(told, "Counts bsquats/b now x live");
        let long = "word ".repeat(80);
        let told = summary_of(&long).unwrap();
        assert!(told.chars().count() <= SUMMARY_MOST, "{told}");
        assert!(told.ends_with('…'));
        for help in [
            "Counts your squats and coaches your form.",
            long.as_str(),
            "One. Two.",
        ] {
            let once = summary_of(help).unwrap();
            assert_eq!(summary_of(&once).as_deref(), Some(once.as_str()));
        }
        assert_eq!(summary_of("<>*"), None);
    }

    #[test]
    fn the_list_is_held_to_names_titles_and_told_summaries() {
        let good = InstalledApps {
            apps: vec![
                app("gym-coach", "Gym Coach (beta)", Some("Counts your squats.")),
                app("timer", "Focus Timer", None),
            ],
        };
        assert!(good.check().is_ok());
        for bad in [
            app("Gym", "Gym Coach", None),
            app("gym", "", None),
            app("gym", "Gym \"Coach\"", None),
            app("gym", &"A".repeat(TITLE_MOST + 1), None),
            app("gym", "Gym Coach", Some("Counts <b>squats</b>.")),
            app("gym", "Gym Coach", Some(&"word ".repeat(40))),
        ] {
            assert!(
                InstalledApps {
                    apps: vec![bad.clone()]
                }
                .check()
                .is_err(),
                "{bad:?}"
            );
        }
        let twice = InstalledApps {
            apps: vec![app("gym", "Gym", None), app("gym", "Gym", None)],
        };
        assert!(twice.check().is_err());
        // A summary is left out of the message when there is none.
        let json = serde_json::to_string(&good.apps[1]).unwrap();
        assert!(!json.contains("summary"), "{json}");
    }
}
