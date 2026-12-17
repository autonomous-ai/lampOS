//! The owner's opt-in to seen activity as `pai-seen` holds it
//! (`seen/opt_in`, #6543, `docs/seen.md`, "The opt-in on the bus"): whether
//! it stands now. The yes itself stays where it is kept
//! (`seen-activity.json` in [`crate::consent::FOLDER`], the voice's and root's
//! helper's own store), and `pai-seen` takes it on `consent/state`
//! ([`crate::ConsentState`]); this topic says only whether `pai-seen` takes
//! it, with no name, time or word.
//!
//! The eyes count visits (`humans/familiar`, #1670, `docs/eyes.md`) only
//! while it says yes. Until it moved onto the bus (#10152, "everything over
//! topics") the eyes learned it from a file `pai-seen` kept for their unit
//! at start (`eyes-visits.env`), read once, so a change waited for their
//! next start.
use crate::Invalid;
use pai_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Whether the owner's opt-in to seen activity stands, as `pai-seen` holds
/// it: the kept yes (or, with `PAI_NOTICING_BY_DEFAULT`, no answer yet),
/// not taken back, and not undone by a forget since. A reader takes no fresh
/// value as no.
///
/// It is a gate, so its writer is checked: the eyes take it only from
/// [`SeenOptIn::WRITERS`], as the kernel names each message's sender
/// (`pai_bus::Bus::subscribe_from`), and never from the kept file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeenOptIn {
    /// Yes, the opt-in stands now; no, it doesn't.
    pub on: bool,
}

impl SeenOptIn {
    pub const TYPE: &str = "pai_msgs/SeenOptIn";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "seen/opt_in";
    /// Said this often, and at once when it changes.
    pub const EVERY: Duration = Duration::from_secs(1);
    /// A value older than this means nothing: a yes has run out, as when
    /// `pai-seen` has stopped.
    pub const LASTS: Duration = Duration::from_secs(3);
    /// The one unit it is taken from: `pai-seen.service`, run as `pai`
    /// (`deploy/product/pai-seen.service`). Any other part run as `pai`,
    /// root in another unit and a login shell are refused.
    pub const WRITERS: &'static [pai_bus::Writer] =
        &[pai_bus::Writer::new("pai-seen.service", "pai")];

    /// Kept, said once a second and on each change, and good for 3 s.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Self::EVERY)
            .lasting(Self::LASTS)
    }

    /// Nothing to check: yes or no.
    pub fn check(&self) -> Result<(), Invalid> {
        Ok(())
    }
}

/// The seen opt-in's topic, apart from the first topics.
pub fn seen_opt_in_topics() -> Vec<(&'static str, Declaration)> {
    vec![(SeenOptIn::TOPIC, SeenOptIn::declaration())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_opt_in_reads_and_is_declared_and_found() {
        assert_eq!(
            serde_json::from_str::<SeenOptIn>(r#"{"on":true}"#).unwrap(),
            SeenOptIn { on: true }
        );
        // A field a newer pai-seen adds is ignored; a missing `on` is not
        // a value.
        assert_eq!(
            serde_json::from_str::<SeenOptIn>(r#"{"on":false,"why":"forgot"}"#).unwrap(),
            SeenOptIn { on: false }
        );
        assert!(serde_json::from_str::<SeenOptIn>("{}").is_err());
        let declared = crate::declaration_of(SeenOptIn::TOPIC).unwrap();
        assert_eq!(declared, SeenOptIn::declaration());
        assert_eq!(SeenOptIn::WRITERS[0].unit, "pai-seen.service");
        assert_eq!(SeenOptIn::WRITERS[0].user, "pai");
    }
}
