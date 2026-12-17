//! The pair is immutable. Save the verified bytes before any product work so
//! an interrupted legacy journal can be unwound even with the network down.
use super::{PIN, SIZE, SOURCE, verify};
use crate::{
    fetch::Channel,
    manifest, own,
    records::{self, Lock},
    regular_file,
    round::Config,
};

const ENVELOPE: &str = "legacy-21233-envelope.json";
const INSTALLER: &str = "legacy-21233-installer";

pub struct Inputs {
    envelope: Vec<u8>,
    installer: Vec<u8>,
}

impl Inputs {
    pub fn fetch(key: &[u8; 32], channel: &mut dyn Channel) -> Result<Self, String> {
        let mut envelope = vec![];
        channel
            .fetch(
                &format!("{SOURCE}{}", manifest::ENVELOPE),
                manifest::MOST_ENVELOPE_BYTES,
                &mut envelope,
            )
            .map_err(|why| format!("cannot fetch 21233 envelope: {why}"))?;
        if manifest::sha256_hex(&envelope) != PIN || manifest::open(&envelope, key).is_err() {
            return Err("invalid pinned 21233 envelope".into());
        }
        let mut installer = vec![];
        channel
            .fetch(&format!("{SOURCE}{}", own::BINARY), SIZE, &mut installer)
            .map_err(|why| format!("cannot fetch 21233 installer: {why}"))?;
        verify(key, &envelope, &installer)?;
        Ok(Self {
            envelope,
            installer,
        })
    }

    pub fn save(&self, lock: &Lock) -> Result<(), String> {
        for (name, bytes) in [(INSTALLER, &self.installer), (ENVELOPE, &self.envelope)] {
            records::write_whole(&lock.folder().join(name), bytes, 0o600)
                .map_err(|why| format!("cannot persist {name}: {why}"))?;
        }
        Ok(())
    }

    pub fn load(key: &[u8; 32], lock: &Lock) -> Result<Self, String> {
        let read = |name: &str, limit| {
            regular_file::read(&lock.folder().join(name), limit)
                .map_err(|why| format!("cannot read {name}: {why}"))
        };
        let envelope = read(ENVELOPE, manifest::MOST_ENVELOPE_BYTES)?;
        let installer = read(INSTALLER, SIZE)?;
        verify(key, &envelope, &installer)?;
        Ok(Self {
            envelope,
            installer,
        })
    }

    pub fn apply(self, config: &Config) -> Result<(), String> {
        super::apply(config, &self.envelope, &self.installer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fetch::Fetch, records::Records};
    use std::{io::Write, os::unix::fs::symlink};
    struct Wrong;
    impl Channel for Wrong {
        fn fetch(&mut self, url: &str, limit: u64, out: &mut dyn Write) -> Result<u64, Fetch> {
            assert_eq!(url, format!("{SOURCE}lampos-manifest.json"));
            assert_eq!(limit, manifest::MOST_ENVELOPE_BYTES);
            out.write_all(b"wrong").unwrap();
            Ok(5)
        }
    }

    #[test]
    fn reject_wrong_envelope_before_fetching_installer() {
        assert!(Inputs::fetch(&[0; 32], &mut Wrong).is_err());
    }

    #[test]
    fn missing_changed_or_linked_inputs_fail_offline() {
        let tmp = tempfile::tempdir().unwrap();
        let lock = Records::new(tmp.path().into()).lock().unwrap();
        let load = || Inputs::load(&[0; 32], &lock);
        assert!(load().is_err());
        let pair = Inputs {
            envelope: b"wrong".to_vec(),
            installer: vec![1],
        };
        pair.save(&lock).unwrap();
        assert!(matches!(load(), Err(e) if e.contains("wrong 21233 envelope")));
        let file = tmp.path().join(INSTALLER);
        std::fs::remove_file(&file).unwrap();
        symlink(tmp.path().join(ENVELOPE), file).unwrap();
        assert!(matches!(load(), Err(e) if e.contains("cannot read")));
    }
}
