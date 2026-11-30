//! The person's goals, kept by the policy (the core loop, #9152,
//! `docs/core-loop.md`): read from a file in its private folder at the
//! start, changed by a [`GoalSet`] on `goals/set`, written back whole before
//! anything is told, and published on `goals/state` for every part to read.
//! With `--gate` only: the moment question obeys them.
use lamp_bus::{Bus, Publisher};
use lamp_msgs::{GoalSet, Goals};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// The file's name in the policy's log folder (made 0700 at the start).
pub const FILE: &str = "goals.json";

/// The goals and where they are kept.
pub struct Keeper {
    path: PathBuf,
    goals: Goals,
    out: Option<Publisher>,
    /// Whether the newest goals are on the bus.
    told: bool,
}

/// What became of a [`GoalSet`].
#[derive(Debug, PartialEq, Eq)]
pub enum Applied {
    Changed,
    Same,
    /// Refused, with why; the goals stay as they were.
    Refused(String),
}

impl Keeper {
    /// The goals in `folder`'s [`FILE`], or the defaults when there is none.
    /// A file that cannot be read or is wrong gives the defaults too, and
    /// why, for the journal; it is left as it is until a change replaces it.
    pub fn open(folder: &Path) -> (Self, Option<String>) {
        let path = folder.join(FILE);
        let (goals, why) = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<Goals>(&bytes) {
                Ok(goals) if goals.check().is_ok() => (goals, None),
                Ok(_) => (
                    Goals::default(),
                    Some("goals file fails its check".to_owned()),
                ),
                Err(error) => (
                    Goals::default(),
                    Some(format!("goals file unreadable: {error}")),
                ),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => (Goals::default(), None),
            Err(error) => (
                Goals::default(),
                Some(format!("goals file unreadable: {}", error.kind())),
            ),
        };
        (
            Self {
                path,
                goals,
                out: None,
                told: false,
            },
            why,
        )
    }

    pub fn goals(&self) -> &Goals {
        &self.goals
    }

    /// Apply `set` at `unix_ms`: a change is written to the file (a new file
    /// renamed over the old, so it is there whole or not at all) before it
    /// is kept, and a write that fails refuses it.
    pub fn apply(&mut self, set: &GoalSet, unix_ms: u64) -> Applied {
        let next = match self.goals.applied(set, unix_ms) {
            Ok(next) => next,
            Err(why) => return Applied::Refused(why.0),
        };
        let same = Goals {
            set_by: self.goals.set_by.clone(),
            set_at_unix_ms: self.goals.set_at_unix_ms,
            ..next.clone()
        } == self.goals;
        if same {
            return Applied::Same;
        }
        if let Err(error) = write_whole(&self.path, &next) {
            return Applied::Refused(format!("goals file not written: {}", error.kind()));
        }
        self.goals = next;
        self.told = false;
        Applied::Changed
    }

    /// Put the newest goals on `goals/state` if they are not there yet.
    /// A bus that cannot be published to is tried again at the next call.
    pub fn tell(&mut self, bus: &Bus, source: &str, at_us: u64) -> io::Result<()> {
        if self.told {
            return Ok(());
        }
        if self.out.is_none() {
            self.out = Some(bus.publisher_declared(Goals::TOPIC, &Goals::declaration(), source)?);
        }
        let out = self.out.as_mut().expect("made above");
        out.publish_json(at_us, &self.goals)?;
        self.told = true;
        Ok(())
    }
}

fn write_whole(path: &Path, goals: &Goals) -> io::Result<()> {
    let fresh = path.with_extension("json.new");
    let bytes = serde_json::to_vec(goals).map_err(io::Error::from)?;
    fs::write(&fresh, bytes)?;
    fs::rename(&fresh, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_msgs::GoalWindow;

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("lamp-policy-goals-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn focus() -> GoalSet {
        GoalSet {
            op: "set".into(),
            kind: "focus".into(),
            window: Some(GoalWindow {
                from_min: 540,
                to_min: 720,
            }),
            per_hour: None,
            per_day: None,
            by: "person".into(),
        }
    }

    #[test]
    fn a_change_is_written_whole_and_read_back_at_the_next_start() {
        let folder = folder("kept");
        let (mut keeper, why) = Keeper::open(&folder);
        assert_eq!(why, None);
        assert_eq!(keeper.goals(), &Goals::default());
        assert_eq!(keeper.apply(&focus(), 5), Applied::Changed);
        assert_eq!(keeper.apply(&focus(), 6), Applied::Same);
        let (again, why) = Keeper::open(&folder);
        assert_eq!(why, None);
        assert_eq!(again.goals(), keeper.goals());
        assert!(again.goals().quiet_at(600));
        assert!(!folder.join("goals.json.new").exists());
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_wrong_set_or_a_bad_file_leaves_the_defaults_and_says_why() {
        let folder = folder("wrong");
        let (mut keeper, _) = Keeper::open(&folder);
        let wrong = GoalSet {
            by: "stranger".into(),
            ..focus()
        };
        assert!(matches!(keeper.apply(&wrong, 1), Applied::Refused(_)));
        assert_eq!(keeper.goals(), &Goals::default());
        fs::write(folder.join(FILE), b"{not json").unwrap();
        let (bad, why) = Keeper::open(&folder);
        assert_eq!(bad.goals(), &Goals::default());
        assert!(why.unwrap().starts_with("goals file unreadable"));
        let _ = fs::remove_dir_all(&folder);
    }
}
