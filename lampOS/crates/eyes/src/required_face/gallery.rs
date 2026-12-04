//! Bounded required-face gallery sidecar and its single blocking CAS writer.
//!
//! No runtime, thread, switch, entropy source or legacy writer is installed.
//! The caller must fence legacy mutations while this sidecar is in use and put
//! every Store operation on one off-thread executor. Pre/post legacy hashes
//! detect drift; they cannot lock an unrelated writer that ignores our lock.
//! Normal writes leave canonical v1 untouched. Forget is a journaled exception:
//! it erases canonical and set-aside copies before acknowledging completion.
//! Reads and post-rename uncertainty do not authorize a verified reply: recovery
//! rewrites validated state through file-sync/rename/directory-sync first.
use super::{Camera, Staged, UnitPrint, anchor_digest, verification_bank_digest};
use lamp_ipc::private_store::{self, Expected, Fault, WriteOutcome};
use lamp_msgs::required_face::{
    self as wire, Authority, Binding, Name, PersonId, Receipt, Request, Target,
};
use lamp_turn_owner::BootId;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest as _, Sha256};
use std::{
    fmt,
    path::{Path, PathBuf},
};

pub const MAX_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_LEGACY_BYTES: usize = 256 * 1024;
pub const MAX_PEOPLE: usize = 20;
pub const MAX_ANCHORS: usize = 10;
pub const MAX_SPARES: usize = 10;
pub const MAX_RECEIPTS: usize = 128;
const VERSION: u32 = 2;
type Digest = [u8; 32];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LegacySource {
    Missing,
    Sha256 { digest: Digest },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Size,
    Encoding,
    Version,
    Invalid,
    InvalidPrint,
    InvalidProof,
    Identity,
    Conflict,
    Busy,
    Full,
    Cancelled,
    Authority,
    Owner,
    Exhausted,
    LegacyChanged,
    Uncertain,
    Storage(Fault),
    Read,
}

/// Explicit sidecar-owned generations, not an assertion of hardware privacy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthorityCause {
    Restart,
    Privacy,
    Reset,
    Forget,
}
impl AuthorityCause {
    fn advance(self, mut authority: Authority) -> Result<Authority, Error> {
        let value = match self {
            Self::Restart | Self::Privacy => &mut authority.privacy_epoch,
            Self::Reset | Self::Forget => &mut authority.reset_generation,
        };
        *value = value.checked_add(1).ok_or(Error::Exhausted)?;
        Ok(authority)
    }
}

/// Values are private face descriptors. Debug never prints them.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spare {
    pub print: Vec<f32>,
    pub added_unix_s: u64,
}
impl fmt::Debug for Spare {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Spare(<private>)")
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonV2 {
    pub id: PersonId,
    pub imported_from_v1: bool,
    pub display_name: Option<Name>,
    pub identity_revision: u64,
    /// The imported v1 or first v2 setup bank is immutable; setup verifies it.
    pub anchors: Vec<Vec<f32>>,
    pub spares: Vec<Spare>,
    pub added_unix_s: u64,
    pub familiar: Option<f32>,
    pub tell_visits: Option<bool>,
    pub aliases: Vec<String>,
    /// Additive v1 fields are retained, never interpreted as permissions.
    pub legacy_extra: Map<String, Value>,
}
impl fmt::Debug for PersonV2 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersonV2")
            .field("identity_revision", &self.identity_revision)
            .field("anchors", &self.anchors.len())
            .field("spares", &self.spares.len())
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ReservationState {
    Reserved,
    Cancelled,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reservation {
    request_digest: Digest,
    binding: Binding,
    person: PersonId,
    display_name: Option<Name>,
    new_person: bool,
    added_unix_s: u64,
    state: ReservationState,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RetainedReceipt {
    person: PersonId,
    request_digest: Digest,
    receipt: Receipt,
    /// Fresh coverage coefficients for this attempt, distinct from the
    /// immutable recognition bank on verification-only redo.
    coverage: Vec<Vec<f32>>,
    /// Set only after the caller's durable walk completion/fencing. A new
    /// enrolment cannot evict a still-active identity receipt.
    released: bool,
}

/// A bounded, temporary privacy obligation, never a completed-person tombstone.
/// Only surviving canonical data and hashes needed to finish erasure are kept.
/// Its presence fences all recognition and normal writes, including on reopen.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Erasure {
    target: Digest,
    names: Vec<Digest>,
    /// A target alias may also be another live person's name. A name-only
    /// historical row with that ambiguity cannot be erased or called searched.
    protected_names: Vec<Digest>,
    canonical: Option<String>,
}
fn name_digest(name: &str) -> Digest {
    sha(name.trim().to_lowercase().as_bytes())
}
fn person_names(person: &PersonV2) -> impl Iterator<Item = Digest> + '_ {
    person
        .display_name
        .iter()
        .map(|n| name_digest(n.as_str()))
        .chain(person.aliases.iter().map(|n| name_digest(n)))
}
impl Erasure {
    fn new(
        target: Digest,
        imported: &GalleryV2,
        live: &GalleryV2,
        bytes: Option<Vec<u8>>,
    ) -> Result<Self, Error> {
        let mut names: Vec<_> = imported
            .people
            .iter()
            .chain(&live.people)
            .filter(|p| target_of(&p.id) == target)
            .flat_map(person_names)
            .collect();
        names.sort_unstable();
        names.dedup();
        let protected_names = Self::protected(target, &names, imported, live);
        let mut erasure = Self {
            target,
            names,
            protected_names,
            canonical: None,
        };
        erasure.canonical = erasure.canonical_after(imported, bytes)?;
        Ok(erasure)
    }
    fn protected(
        target: Digest,
        names: &[Digest],
        imported: &GalleryV2,
        live: &GalleryV2,
    ) -> Vec<Digest> {
        let mut protected: Vec<_> = imported
            .people
            .iter()
            .chain(&live.people)
            .filter(|p| target_of(&p.id) != target)
            .filter_map(|p| p.display_name.as_ref())
            .map(|n| name_digest(n.as_str()))
            .filter(|n| names.contains(n))
            .collect();
        protected.sort_unstable();
        protected.dedup();
        protected
    }
    fn canonical_after(
        &self,
        imported: &GalleryV2,
        bytes: Option<Vec<u8>>,
    ) -> Result<Option<String>, Error> {
        bytes
            .map(|bytes| {
                let mut root: Value =
                    serde_json::from_slice(&bytes).map_err(|_| Error::Encoding)?;
                let list = root["people"].as_array_mut().ok_or(Error::Invalid)?;
                let mut survivors = Vec::new();
                let mut changed = false;
                for (mut row, known) in std::mem::take(list).into_iter().zip(&imported.people) {
                    if target_of(&known.id) == self.target {
                        changed = true;
                        continue;
                    }
                    if let Some(aliases) = row.get_mut("aliases").and_then(Value::as_array_mut) {
                        let before = aliases.len();
                        aliases.retain(|alias| {
                            !alias.as_str().is_some_and(|name| self.erasable_name(name))
                        });
                        changed |= aliases.len() != before;
                    }
                    // Pin allocated IDs before removing a row that could have
                    // occupied a deterministic name/suffix collision.
                    row["id"] = Value::String(known.id.as_str().to_owned());
                    survivors.push(row);
                }
                if !changed {
                    return String::from_utf8(bytes).map_err(|_| Error::Encoding);
                }
                *list = survivors;
                serde_json::to_string(&root).map_err(|_| Error::Encoding)
            })
            .transpose()
    }
    fn validate_original(
        &self,
        imported: &GalleryV2,
        live: &GalleryV2,
        bytes: Option<Vec<u8>>,
    ) -> Result<(), Error> {
        if imported
            .people
            .iter()
            .filter(|p| target_of(&p.id) == self.target)
            .flat_map(person_names)
            .any(|name| !self.names.contains(&name))
            || self.protected_names != Self::protected(self.target, &self.names, imported, live)
            || self.canonical != self.canonical_after(imported, bytes)?
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
    fn source(&self) -> LegacySource {
        self.canonical
            .as_ref()
            .map_or(LegacySource::Missing, |bytes| LegacySource::Sha256 {
                digest: sha(bytes.as_bytes()),
            })
    }
    fn matches_name(&self, name: &str) -> bool {
        self.names.contains(&name_digest(name))
    }
    fn erasable_name(&self, name: &str) -> bool {
        self.matches_name(name) && !self.protected_names.contains(&name_digest(name))
    }
    fn strip_aliases(&self, aliases: &mut Vec<String>) {
        aliases.retain(|alias| !self.erasable_name(alias));
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GalleryV2 {
    version: u32,
    source_v1: LegacySource,
    revision: u64,
    authority: Authority,
    owner: BootId,
    attempt_owner: Option<BootId>,
    last_attempt: u64,
    scored_at_unix_s: Option<u64>,
    legacy_extra: Map<String, Value>,
    people: Vec<PersonV2>,
    /// Aggregate only: missing imported rows are intentional erasures, never
    /// restored from the pinned source. No forgotten identity is retained.
    #[serde(default, skip_serializing_if = "is_zero")]
    forgotten_import_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    erasure: Option<Erasure>,
    pending: Option<Reservation>,
    receipts: Vec<RetainedReceipt>,
}
impl fmt::Debug for GalleryV2 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GalleryV2")
            .field("revision", &self.revision)
            .field("people", &self.people.len())
            .field("pending", &self.pending.is_some())
            .field("receipts", &self.receipts.len())
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Query {
    Reserved(Binding),
    Verified(Box<Receipt>),
    Absent,
    Cancelled,
}

/// Pure candidate: no filesystem or durable acknowledgement. Private fields
/// prevent callers from swapping the base or installing an unchecked gallery.
pub struct Prepared {
    base: Digest,
    next: GalleryV2,
}

pub fn target_of(person: &PersonId) -> Digest {
    person.target_digest()
}

fn bank_of(person: &PersonV2) -> Result<Digest, Error> {
    let valid = if person.imported_from_v1 {
        person.identity_revision == 0
            && (1..=crate::who::MOST_PRINTS).contains(&person.anchors.len())
    } else {
        person.identity_revision != 0
            && (wire::MIN_ANCHORS..=MAX_ANCHORS).contains(&person.anchors.len())
    };
    if !valid {
        return Err(Error::InvalidProof);
    }
    let prints = person
        .anchors
        .iter()
        .map(|p| UnitPrint::from_slice(p))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| Error::InvalidPrint)?;
    Ok(verification_bank_digest(
        target_of(&person.id),
        person.identity_revision,
        &prints,
    ))
}
fn sha(bytes: &[u8]) -> Digest {
    Sha256::digest(bytes).into()
}
fn is_zero(count: &usize) -> bool {
    *count == 0
}
fn request_digest(request: &Request) -> Result<Digest, Error> {
    wire::encode_request(request)
        .map(|bytes| sha(&bytes))
        .map_err(|_| Error::Invalid)
}
fn valid_name(name: &str) -> bool {
    crate::who::plain_name(name).as_deref() == Some(name)
}
fn valid_print(print: &[f32]) -> bool {
    UnitPrint::from_slice(print).is_ok()
}

impl GalleryV2 {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn authority(&self) -> Authority {
        self.authority
    }
    pub fn owner(&self) -> BootId {
        self.owner
    }
    pub fn people(&self) -> &[PersonV2] {
        &self.people
    }
    pub fn source_v1(&self) -> LegacySource {
        self.source_v1
    }

    /// All-or-nothing import. No salvage, renormalization, name change, alias
    /// removal or duplicate-ID repair. Explicit IDs are kept first; missing IDs
    /// use the same legacy deterministic name/lowest-free-suffix mapping.
    pub fn import(
        bytes: Option<&[u8]>,
        authority: Authority,
        owner: BootId,
    ) -> Result<Self, Error> {
        let mut gallery = Self {
            version: VERSION,
            source_v1: LegacySource::Missing,
            revision: 0,
            authority,
            owner,
            attempt_owner: None,
            last_attempt: 0,
            scored_at_unix_s: None,
            legacy_extra: Map::new(),
            people: Vec::new(),
            forgotten_import_count: 0,
            erasure: None,
            pending: None,
            receipts: Vec::new(),
        };
        let Some(bytes) = bytes else {
            return Ok(gallery);
        };
        if bytes.is_empty() || bytes.len() > MAX_LEGACY_BYTES {
            return Err(Error::Size);
        }
        let mut value: Value = serde_json::from_slice(bytes).map_err(|_| Error::Encoding)?;
        if value["version"] != 1 {
            return Err(Error::Version);
        }
        let list = value["people"].as_array().ok_or(Error::Invalid)?;
        if list.len() > MAX_PEOPLE {
            return Err(Error::Full);
        }
        let mut legacy = Vec::with_capacity(list.len());
        let mut taken = Vec::<String>::new();
        for entry in list {
            let person: crate::who::Person =
                serde_json::from_value(entry.clone()).map_err(|_| Error::Invalid)?;
            if !valid_name(&person.name)
                || !(1..=crate::who::MOST_PRINTS).contains(&person.prints.len())
                || person.prints.iter().any(|print| !valid_print(print))
                || person.familiar.is_some_and(|v| !v.is_finite() || v < 0.0)
                || person.aliases.iter().any(|name| !valid_name(name))
                || legacy
                    .iter()
                    .any(|(old, _): &(crate::who::Person, Map<String, Value>)| {
                        crate::who::is_same_name(&old.name, &person.name)
                    })
            {
                return Err(Error::Invalid);
            }
            if let Some(id) = &person.id {
                PersonId::new(id).map_err(|_| Error::Identity)?;
                if taken.contains(id) {
                    return Err(Error::Identity);
                }
                taken.push(id.clone());
            }
            let mut extra = entry.as_object().ok_or(Error::Invalid)?.clone();
            for key in [
                "name",
                "prints",
                "added_unix_s",
                "familiar",
                "tell_visits",
                "id",
                "aliases",
            ] {
                extra.remove(key);
            }
            legacy.push((person, extra));
        }
        for (person, extra) in legacy {
            let id = match person.id {
                Some(id) => id,
                None => {
                    let refs: Vec<&str> = taken.iter().map(String::as_str).collect();
                    let id = lamp_msgs::known::unique_id(
                        &lamp_msgs::known::person_id(&person.name),
                        &refs,
                    );
                    if taken.contains(&id) {
                        return Err(Error::Identity);
                    }
                    taken.push(id.clone());
                    id
                }
            };
            gallery.people.push(PersonV2 {
                id: PersonId::new(&id).map_err(|_| Error::Identity)?,
                imported_from_v1: true,
                display_name: Some(Name::new(&person.name).map_err(|_| Error::Invalid)?),
                identity_revision: 0,
                anchors: person.prints,
                spares: Vec::new(),
                added_unix_s: person.added_unix_s,
                familiar: person.familiar,
                tell_visits: person.tell_visits,
                aliases: person.aliases,
                legacy_extra: extra,
            });
        }
        gallery.scored_at_unix_s = match value.get("scored_at_unix_s") {
            None | Some(Value::Null) => None,
            Some(value) => Some(value.as_u64().ok_or(Error::Invalid)?),
        };
        let root = value.as_object_mut().ok_or(Error::Invalid)?;
        for key in ["version", "people", "scored_at_unix_s"] {
            root.remove(key);
        }
        gallery.legacy_extra = root.clone();
        gallery.source_v1 = LegacySource::Sha256 { digest: sha(bytes) };
        gallery.validate()?;
        Ok(gallery)
    }

    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(|_| Error::Encoding)?;
        if bytes.len() > MAX_BYTES {
            return Err(Error::Size);
        }
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.is_empty() || bytes.len() > MAX_BYTES {
            return Err(Error::Size);
        }
        let gallery: Self = serde_json::from_slice(bytes).map_err(|_| Error::Encoding)?;
        gallery.validate()?;
        Ok(gallery)
    }
    fn validate(&self) -> Result<(), Error> {
        if self.version != VERSION {
            return Err(Error::Version);
        }
        if let Some(erasure) = &self.erasure {
            if erasure
                .canonical
                .as_ref()
                .is_some_and(|s| s.is_empty() || s.len() > MAX_LEGACY_BYTES)
                || self
                    .people
                    .iter()
                    .any(|p| target_of(&p.id) == erasure.target)
                || erasure.names.windows(2).any(|p| p[0] >= p[1])
                || erasure.protected_names.windows(2).any(|p| p[0] >= p[1])
                || erasure
                    .protected_names
                    .iter()
                    .any(|name| !erasure.names.contains(name))
            {
                return Err(Error::Invalid);
            }
            self.erased_gallery()?.validate()?;
        }
        if self.people.len() > MAX_PEOPLE
            || self.receipts.len() > MAX_RECEIPTS
            || self.forgotten_import_count > MAX_PEOPLE
        {
            return Err(Error::Full);
        }
        if self.attempt_owner.is_none() && self.last_attempt != 0 {
            return Err(Error::Invalid);
        }
        if self.source_v1 == LegacySource::Missing
            && (self.people.iter().any(|p| p.imported_from_v1) || self.forgotten_import_count != 0)
        {
            return Err(Error::Invalid);
        }
        for (i, person) in self.people.iter().enumerate() {
            if !(1..=MAX_ANCHORS).contains(&person.anchors.len())
                || person.spares.len() > MAX_SPARES
                || person.anchors.iter().any(|p| !valid_print(p))
                || person.spares.iter().any(|p| !valid_print(&p.print))
                || person.familiar.is_some_and(|v| !v.is_finite() || v < 0.0)
                || person
                    .display_name
                    .as_ref()
                    .is_some_and(|n| !valid_name(n.as_str()))
                || person.aliases.iter().any(|n| !valid_name(n))
                || self.people[..i].iter().any(|old| old.id == person.id)
            {
                return Err(Error::Invalid);
            }
            bank_of(person)?;
        }
        if let Some(pending) = &self.pending {
            pending.binding.validate().map_err(|_| Error::Invalid)?;
            if target_of(&pending.person) != pending.binding.target
                || pending.request_digest == [0; 32]
                || (pending.binding.authority == self.authority
                    && Some(pending.binding.attempt.boot) == self.attempt_owner
                    && pending.binding.attempt.number > self.last_attempt)
                || pending
                    .display_name
                    .as_ref()
                    .is_some_and(|n| !valid_name(n.as_str()))
            {
                return Err(Error::Invalid);
            }
            if pending.state == ReservationState::Reserved {
                if pending.binding.authority != self.authority
                    || Some(pending.binding.attempt.boot) != self.attempt_owner
                    || pending.binding.gallery_revision != self.revision
                {
                    return Err(Error::Invalid);
                }
                let existing = self.people.iter().find(|p| p.id == pending.person);
                if pending.new_person {
                    if existing.is_some()
                        || self.people.len() == MAX_PEOPLE
                        || pending.binding.identity_revision != 0
                        || pending.binding.verification_bank.is_some()
                    {
                        return Err(Error::Invalid);
                    }
                } else {
                    let person = existing.ok_or(Error::Identity)?;
                    if person.identity_revision != pending.binding.identity_revision
                        || pending.binding.verification_bank != Some(bank_of(person)?)
                    {
                        return Err(Error::Invalid);
                    }
                }
            }
        }
        for (i, kept) in self.receipts.iter().enumerate() {
            let person = self
                .people
                .iter()
                .find(|p| p.id == kept.person)
                .ok_or(Error::Identity)?;
            if self.receipts[..i].iter().any(|old| {
                old.receipt.binding.attempt == kept.receipt.binding.attempt
                    || old.receipt.committed_revision == kept.receipt.committed_revision
            }) || kept.request_digest == [0; 32]
                || target_of(&person.id) != kept.receipt.binding.target
                || kept.receipt.committed_identity_revision != person.identity_revision
                || kept.receipt.committed_revision > self.revision
                || wire::validate(&kept.receipt, &kept.receipt.binding).is_err()
            {
                return Err(Error::InvalidProof);
            }
            let prints: Result<Vec<_>, _> = kept
                .coverage
                .iter()
                .map(|p| UnitPrint::from_slice(p))
                .collect();
            let proof = &kept.receipt.proof;
            if kept.coverage.len() != proof.anchors.len() {
                return Err(Error::InvalidProof);
            }
            match proof.binding.verification_bank {
                Some(expected) => {
                    if bank_of(person)? != expected
                        || (!person.imported_from_v1
                            && !self.receipts.iter().any(|first| {
                                first.person == kept.person
                                    && first.receipt.binding.verification_bank.is_none()
                                    && first.receipt.committed_revision
                                        < kept.receipt.committed_revision
                            }))
                    {
                        return Err(Error::InvalidProof);
                    }
                }
                None => {
                    if person.imported_from_v1
                        || kept.coverage != person.anchors
                        || proof.binding.identity_revision != 0
                    {
                        return Err(Error::InvalidProof);
                    }
                }
            }
            if anchor_digest(
                proof.binding,
                Camera {
                    boot: proof.camera_boot,
                    epoch: proof.camera_epoch,
                },
                &proof.anchors,
                &prints.map_err(|_| Error::InvalidPrint)?,
            ) != proof.anchor_set
            {
                return Err(Error::InvalidProof);
            }
        }
        for person in &self.people {
            let first = self
                .receipts
                .iter()
                .filter(|kept| {
                    kept.person == person.id && kept.receipt.binding.verification_bank.is_none()
                })
                .count();
            if first != usize::from(!person.imported_from_v1) {
                return Err(Error::InvalidProof);
            }
        }
        Ok(())
    }
    /// Validate the surviving subset against the complete pinned source. All
    /// original IDs stay unavailable to new identities, including erased IDs;
    /// neither their identities nor their descriptors are copied into state.
    fn validate_imports(&self, imported: &Self) -> Result<(), Error> {
        if self.source_v1 != imported.source_v1 {
            return Err(Error::LegacyChanged);
        }
        if imported.legacy_extra != self.legacy_extra
            || imported.scored_at_unix_s != self.scored_at_unix_s
            || self
                .people
                .iter()
                .filter(|p| p.imported_from_v1)
                .count()
                .checked_add(self.forgotten_import_count)
                != Some(imported.people.len())
        {
            return Err(Error::Invalid);
        }
        for kept in &self.people {
            let original = imported.people.iter().find(|p| p.id == kept.id);
            if kept.imported_from_v1 {
                let original = original.ok_or(Error::Invalid)?;
                if kept.display_name != original.display_name
                    || kept.added_unix_s != original.added_unix_s
                    || kept.aliases != original.aliases
                    || kept.familiar != original.familiar
                    || kept.tell_visits != original.tell_visits
                    || kept.legacy_extra != original.legacy_extra
                    || kept.anchors != original.anchors
                {
                    return Err(Error::Invalid);
                }
            } else if original.is_some() {
                return Err(Error::Identity);
            }
        }
        if self.pending.as_ref().is_some_and(|p| {
            p.new_person
                && imported
                    .people
                    .iter()
                    .any(|original| original.id == p.person)
        }) {
            return Err(Error::Identity);
        }
        Ok(())
    }
    fn candidate(&self, next: Self) -> Result<Prepared, Error> {
        next.encode()?;
        Ok(Prepared {
            base: sha(&self.encode()?),
            next,
        })
    }
    fn check_authority(&self, current: Authority) -> Result<(), Error> {
        if self.authority == current {
            Ok(())
        } else {
            Err(Error::Authority)
        }
    }
    fn lookup(&self, binding: Binding) -> Result<Query, Error> {
        binding.validate().map_err(|_| Error::Invalid)?;
        if binding.authority != self.authority {
            return Err(Error::Authority);
        }
        if let Some(p) = &self.pending
            && p.binding.attempt == binding.attempt
        {
            if p.binding != binding {
                return Err(Error::Conflict);
            }
            return Ok(match p.state {
                ReservationState::Reserved => Query::Reserved(binding),
                ReservationState::Cancelled => Query::Cancelled,
            });
        }
        if let Some(r) = self
            .receipts
            .iter()
            .find(|r| r.receipt.binding.attempt == binding.attempt)
        {
            if r.receipt.binding != binding {
                return Err(Error::Conflict);
            }
            return Ok(Query::Verified(Box::new(r.receipt.clone())));
        }
        Ok(Query::Absent)
    }

    pub fn prepare_reserve(
        &self,
        request: &Request,
        entropy: BootId,
        added_unix_s: u64,
    ) -> Result<(Prepared, Binding), Error> {
        let digest = request_digest(request)?;
        let Request::Reserve {
            attempt,
            authority,
            recipe,
            target,
        } = request
        else {
            return Err(Error::Invalid);
        };
        self.check_authority(*authority)?;
        if let Some(r) = self
            .receipts
            .iter()
            .find(|r| r.receipt.binding.attempt == *attempt)
        {
            if r.request_digest != digest {
                return Err(Error::Conflict);
            }
            return Ok((self.candidate(self.clone())?, r.receipt.binding));
        }
        if let Some(p) = &self.pending
            && p.binding.attempt == *attempt
        {
            if p.request_digest != digest {
                return Err(Error::Conflict);
            }
            if p.state == ReservationState::Cancelled {
                return Err(Error::Cancelled);
            }
            return Ok((self.candidate(self.clone())?, p.binding));
        }
        if self.receipts.len() == MAX_RECEIPTS {
            return Err(Error::Full);
        }
        if self
            .attempt_owner
            .is_some_and(|owner| attempt.boot != owner)
        {
            return Err(Error::Owner);
        }
        if attempt.number <= self.last_attempt {
            return Err(Error::Conflict);
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|p| p.state == ReservationState::Reserved)
        {
            return Err(Error::Busy);
        }
        let (person, display_name, identity_revision, new_person, verification_bank) = match target
        {
            Target::Existing { person } => {
                let kept = self
                    .people
                    .iter()
                    .find(|p| &p.id == person)
                    .ok_or(Error::Identity)?;
                if self
                    .receipts
                    .iter()
                    .any(|r| r.person == *person && !r.released)
                {
                    return Err(Error::Busy);
                }
                (
                    person.clone(),
                    kept.display_name.clone(),
                    kept.identity_revision,
                    false,
                    Some(bank_of(kept)?),
                )
            }
            Target::New { display_name } => {
                if self.people.len() == MAX_PEOPLE {
                    return Err(Error::Full);
                }
                if display_name.as_ref().is_some_and(|n| {
                    !valid_name(n.as_str())
                        || self.people.iter().any(|p| {
                            p.display_name.as_ref().is_some_and(|old| {
                                crate::who::is_same_name(old.as_str(), n.as_str())
                            }) || p
                                .aliases
                                .iter()
                                .any(|old| crate::who::is_same_name(old, n.as_str()))
                        })
                }) {
                    return Err(Error::Identity);
                }
                let mut hash = Sha256::new();
                hash.update(b"lamp-required-face-new-person-v1\0");
                hash.update(entropy.bytes());
                // Forget advances this aggregate namespace. Fresh consent can
                // never reissue the erased ID just by repeating old entropy;
                // no per-person tombstone is needed after erasure completes.
                hash.update(self.authority.reset_generation.to_le_bytes());
                let hash = hash.finalize();
                let id = hash[..8].iter().fold(String::from("p-"), |mut out, b| {
                    use std::fmt::Write as _;
                    write!(out, "{b:02x}").expect("string write");
                    out
                });
                let person = PersonId::new(&id).map_err(|_| Error::Identity)?;
                if self.people.iter().any(|p| p.id == person) {
                    return Err(Error::Identity);
                }
                (person, display_name.clone(), 0, true, None)
            }
        };
        let binding = Binding {
            attempt: *attempt,
            authority: *authority,
            target: target_of(&person),
            gallery_revision: self.revision,
            identity_revision,
            recipe: *recipe,
            verification_bank,
        };
        binding.validate().map_err(|_| Error::Exhausted)?;
        let mut next = self.clone();
        next.attempt_owner = Some(attempt.boot);
        next.last_attempt = attempt.number;
        next.pending = Some(Reservation {
            request_digest: digest,
            binding,
            person,
            display_name,
            new_person,
            added_unix_s,
            state: ReservationState::Reserved,
        });
        Ok((self.candidate(next)?, binding))
    }

    pub fn prepare_commit(&self, staged: &Staged, receipt_id: BootId) -> Result<Prepared, Error> {
        let proof = staged.proof();
        wire::validate_proof(proof, &proof.binding).map_err(|_| Error::InvalidProof)?;
        if staged.anchors().len() != proof.anchors.len()
            || anchor_digest(
                proof.binding,
                Camera {
                    boot: proof.camera_boot,
                    epoch: proof.camera_epoch,
                },
                &proof.anchors,
                staged.anchors(),
            ) != proof.anchor_set
        {
            return Err(Error::InvalidProof);
        }
        self.check_authority(proof.binding.authority)?;
        if let Some(old) = self
            .receipts
            .iter()
            .find(|r| r.receipt.binding.attempt == proof.binding.attempt)
        {
            if old.receipt.binding != proof.binding || old.receipt.proof != *proof {
                return Err(Error::Conflict);
            }
            return self.candidate(self.clone());
        }
        if self.receipts.len() == MAX_RECEIPTS {
            return Err(Error::Full);
        }
        let pending = self
            .pending
            .as_ref()
            .filter(|p| p.binding == proof.binding)
            .ok_or(Error::Conflict)?;
        if pending.state != ReservationState::Reserved {
            return Err(Error::Cancelled);
        }
        if self.revision != proof.binding.gallery_revision {
            return Err(Error::Conflict);
        }
        let revision = self.revision.checked_add(1).ok_or(Error::Exhausted)?;
        let identity_revision = proof
            .binding
            .committed_identity_revision()
            .map_err(|_| Error::InvalidProof)?;
        let receipt = Receipt {
            binding: proof.binding,
            receipt_id,
            committed_revision: revision,
            committed_identity_revision: identity_revision,
            durably_committed: true,
            proof: proof.clone(),
        };
        wire::validate(&receipt, &proof.binding).map_err(|_| Error::InvalidProof)?;
        let anchors: Vec<Vec<f32>> = staged
            .anchors()
            .iter()
            .map(|p| p.values().to_vec())
            .collect();
        let coverage = anchors.clone();
        let mut next = self.clone();
        if pending.new_person {
            next.people.push(PersonV2 {
                id: pending.person.clone(),
                imported_from_v1: false,
                display_name: pending.display_name.clone(),
                identity_revision,
                anchors,
                spares: Vec::new(),
                added_unix_s: pending.added_unix_s,
                familiar: None,
                tell_visits: None,
                aliases: Vec::new(),
                legacy_extra: Map::new(),
            });
        } else {
            let person = next
                .people
                .iter_mut()
                .find(|p| p.id == pending.person)
                .ok_or(Error::Identity)?;
            if person.identity_revision != proof.binding.identity_revision {
                return Err(Error::Conflict);
            }
            match proof.binding.verification_bank {
                Some(expected) if bank_of(person)? == expected => {
                    // Existing identities, including first setup of an import,
                    // keep their recognition bank and revision unchanged.
                }
                Some(_) => return Err(Error::Conflict),
                None => return Err(Error::Conflict),
            }
        }
        next.receipts.push(RetainedReceipt {
            person: pending.person.clone(),
            request_digest: pending.request_digest,
            receipt,
            coverage,
            released: false,
        });
        next.revision = revision;
        next.pending = None;
        self.candidate(next)
    }

    pub fn prepare_cancel(&self, binding: Binding) -> Result<Prepared, Error> {
        self.check_authority(binding.authority)?;
        let mut next = self.clone();
        match self.lookup(binding)? {
            Query::Reserved(_) => {
                next.pending.as_mut().expect("reserved").state = ReservationState::Cancelled
            }
            Query::Verified(_) | Query::Cancelled => {}
            Query::Absent => return Err(Error::Conflict),
        }
        self.candidate(next)
    }
    pub fn prepare_release(&self, binding: Binding) -> Result<Prepared, Error> {
        self.check_authority(binding.authority)?;
        let mut next = self.clone();
        let r = next
            .receipts
            .iter_mut()
            .find(|r| r.receipt.binding == binding)
            .ok_or(Error::Conflict)?;
        r.released = true;
        self.candidate(next)
    }

    pub fn prepare_release_exact(
        &self,
        binding: Binding,
        receipt: BootId,
    ) -> Result<Prepared, Error> {
        self.check_authority(binding.authority)?;
        if !self
            .receipts
            .iter()
            .any(|kept| kept.receipt.binding == binding && kept.receipt.receipt_id == receipt)
        {
            return Err(Error::Conflict);
        }
        self.prepare_release(binding)
    }
    /// Authority changes fence every old pending write/receipt. A plain owner
    /// boot change waits for explicit completion release and no active reserve.
    pub fn prepare_session(&self, owner: BootId, current: Authority) -> Result<Prepared, Error> {
        if current.privacy_epoch < self.authority.privacy_epoch
            || current.reset_generation < self.authority.reset_generation
        {
            return Err(Error::Authority);
        }
        let changed = current != self.authority;
        if !changed
            && owner != self.owner
            && (self
                .pending
                .as_ref()
                .is_some_and(|p| p.state == ReservationState::Reserved)
                || self.receipts.iter().any(|r| !r.released))
        {
            return Err(Error::Busy);
        }
        let mut next = self.clone();
        if changed {
            if let Some(p) = &mut next.pending {
                p.state = ReservationState::Cancelled;
            }
            for r in &mut next.receipts {
                r.released = true;
            }
            next.authority = current;
            next.attempt_owner = None;
            next.last_attempt = 0;
        }
        if next.owner != owner {
            next.owner = owner;
        }
        self.candidate(next)
    }
    pub fn prepare_advance(&self, owner: BootId, cause: AuthorityCause) -> Result<Prepared, Error> {
        self.prepare_session(owner, cause.advance(self.authority)?)
    }

    /// Remove this sidecar's anchors, spares, receipts and reservation with a
    /// generation/revision advance. Imported erasure increments only an
    /// aggregate count, checked against the pinned source's surviving subset.
    /// This pure candidate alone is not an erasure receipt. Store journals and
    /// finishes canonical/set-aside erasure and cleans scoped crash copies.
    pub fn prepare_forget_v2(&self, person: &PersonId) -> Result<Prepared, Error> {
        let mut next = self
            .prepare_advance(self.owner, AuthorityCause::Forget)?
            .next;
        if next
            .people
            .iter()
            .any(|p| &p.id == person && p.imported_from_v1)
        {
            next.forgotten_import_count = next
                .forgotten_import_count
                .checked_add(1)
                .ok_or(Error::Exhausted)?;
        }
        next.people.retain(|p| &p.id != person);
        next.receipts.retain(|r| &r.person != person);
        if next.pending.as_ref().is_some_and(|p| &p.person == person) {
            next.pending = None;
        }
        next.revision = next.revision.checked_add(1).ok_or(Error::Exhausted)?;
        self.candidate(next)
    }

    fn erased_gallery(&self) -> Result<Self, Error> {
        let erasure = self.erasure.as_ref().ok_or(Error::Invalid)?;
        let imported = Self::import(
            erasure.canonical.as_deref().map(str::as_bytes),
            self.authority,
            self.owner,
        )?;
        if imported
            .people
            .iter()
            .any(|p| target_of(&p.id) == erasure.target)
        {
            return Err(Error::Invalid);
        }
        let mut next = self.clone();
        next.erasure = None;
        next.source_v1 = imported.source_v1;
        if erasure.protected_names
            != Erasure::protected(erasure.target, &erasure.names, &imported, &next)
        {
            return Err(Error::Invalid);
        }
        for person in &mut next.people {
            erasure.strip_aliases(&mut person.aliases);
        }
        next.forgotten_import_count = imported
            .people
            .len()
            .checked_sub(next.people.iter().filter(|p| p.imported_from_v1).count())
            .ok_or(Error::Invalid)?;
        next.validate_imports(&imported)?;
        Ok(next)
    }
}

/// Derivation makes it impossible for Store to select the canonical v1 leaf as
/// its output, including on a case-insensitive filesystem.
pub fn sidecar_of(legacy: &Path) -> PathBuf {
    let mut path = legacy.as_os_str().to_owned();
    path.push(".required-face-v2");
    PathBuf::from(path)
}
fn legacy_snapshot(path: &Path) -> Result<(LegacySource, Option<Vec<u8>>), Error> {
    match private_store::load(path, MAX_LEGACY_BYTES).map_err(|_| Error::Read)? {
        None => Ok((LegacySource::Missing, None)),
        Some(s) => Ok((LegacySource::Sha256 { digest: s.digest }, Some(s.bytes))),
    }
}

fn expected_source(source: LegacySource) -> Expected {
    match source {
        LegacySource::Missing => Expected::Missing,
        LegacySource::Sha256 { digest } => Expected::Digest(digest),
    }
}

fn durable_replace<G>(
    path: &Path,
    expected: Expected,
    bytes: &[u8],
    limit: usize,
    fence: impl FnOnce() -> Option<G>,
) -> Result<(), Error> {
    match private_store::replace_fenced(path, expected, bytes, limit, fence) {
        WriteOutcome::Durable(digest) if digest == sha(bytes) => Ok(()),
        WriteOutcome::NotWritten(fault) => Err(Error::Storage(fault)),
        _ => Err(Error::Uncertain),
    }
}

fn discard_legacy_temps(path: &Path) -> Result<(), Error> {
    // These exact uncommitted siblings are discarded by v1 open/forget too.
    // Unlink never follows a symlink; directories and other failures stop us.
    for suffix in [".new", ".repair.new"] {
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(suffix);
        match std::fs::remove_file(PathBuf::from(temporary)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(Error::Storage(Fault::Cleanup)),
        }
    }
    std::fs::File::open(path.parent().ok_or(Error::Read)?)
        .and_then(|parent| parent.sync_all())
        .map_err(|_| Error::Storage(Fault::DirectorySync))
}

fn erase_set_aside<G>(
    legacy: &Path,
    erasure: &Erasure,
    fence: &mut impl FnMut() -> Option<G>,
) -> Result<(), Error> {
    let folder = legacy
        .parent()
        .ok_or(Error::Read)?
        .join(crate::who::SET_ASIDE);
    match std::fs::symlink_metadata(&folder) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(Error::Read),
        Ok(metadata) if !metadata.is_dir() => return Err(Error::Read),
        Ok(_) => {}
    }
    // Check owned/private parent and every no-follow ancestor with the same
    // storage boundary used for writes, even when the directory is empty.
    private_store::load(
        &folder.join("required-face-erasure-probe"),
        MAX_LEGACY_BYTES,
    )
    .map_err(|_| Error::Read)?;
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(&folder).map_err(|_| Error::Read)? {
        if paths.len() == 4096 {
            return Err(Error::Size);
        }
        paths.push(entry.map_err(|_| Error::Read)?.path());
    }
    // Clean each record's scoped crash copies before examining leftovers. An
    // orphan/unknown scoped temp is unresolved, never silently skipped.
    paths.sort_by_key(|p| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(".required-face-store."))
    });
    let mut unsearched = false;
    for path in paths {
        let name = path.file_name().ok_or(Error::Read)?.to_string_lossy();
        if name == ".required-face-store.lock" || name.starts_with(crate::who::PENDING_FORGETS) {
            continue;
        }
        if name.starts_with(".required-face-store.") {
            match std::fs::symlink_metadata(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                _ => return Err(Error::Storage(Fault::Cleanup)),
            }
        }
        private_store::cleanup_temps(&path).map_err(Error::Storage)?;
        let Some(snapshot) =
            private_store::load(&path, MAX_LEGACY_BYTES).map_err(|_| Error::Read)?
        else {
            continue;
        };
        let Ok(mut value) = serde_json::from_slice::<Value>(&snapshot.bytes) else {
            unsearched = true;
            continue;
        };
        let empty = match &value {
            Value::Null | Value::Bool(_) | Value::Number(_) => true,
            Value::Array(v) => v.is_empty(),
            Value::Object(v) => v.is_empty(),
            Value::String(_) => false,
        };
        if empty {
            continue;
        }
        let Some(rows) = value.get_mut("people").and_then(Value::as_array_mut) else {
            unsearched = true;
            continue;
        };
        rows.retain_mut(|row| {
            let id = row
                .get("id")
                .and_then(Value::as_str)
                .and_then(|id| PersonId::new(id).ok());
            let name = row.get("name").and_then(Value::as_str);
            if id
                .as_ref()
                .is_some_and(|id| target_of(id) == erasure.target)
            {
                return false;
            }
            if id.is_none() && name.is_some_and(|name| erasure.matches_name(name)) {
                if name.is_some_and(|name| erasure.erasable_name(name)) {
                    return false;
                }
                unsearched = true;
            }
            // V1 treats a non-string name as unsearchable even if additive
            // fields exist. Do not infer that an unknown record shape is safe.
            if name.is_none() {
                unsearched = true;
            }
            if let Some(aliases) = row.get_mut("aliases") {
                if let Some(aliases) = aliases.as_array_mut() {
                    aliases.retain(|alias| {
                        if let Some(alias) = alias.as_str() {
                            !erasure.erasable_name(alias)
                        } else {
                            unsearched = true;
                            true
                        }
                    });
                } else {
                    unsearched = true;
                }
            }
            true
        });
        let bytes = serde_json::to_vec(&value).map_err(|_| Error::Encoding)?;
        // Retain unrelated fields and people, including unsupported versions.
        // An empty list is safe to keep; no destructive whole-file fallback.
        durable_replace(
            &path,
            Expected::Digest(snapshot.digest),
            &bytes,
            MAX_LEGACY_BYTES,
            &mut *fence,
        )?;
        private_store::cleanup_temps(&path).map_err(Error::Storage)?;
    }
    if unsearched {
        Err(Error::Uncertain)
    } else {
        Ok(())
    }
}

pub struct Store {
    legacy: PathBuf,
    sidecar: PathBuf,
    gallery: GalleryV2,
    expected: Expected,
    ready: bool,
    /// Only these two possible contents may be reconciled after our write.
    uncertain: Option<(Expected, Digest)>,
}
impl Store {
    /// The owner argument initializes only a missing sidecar. Existing ownership
    /// is retained for restart reconciliation, then changed explicitly.
    pub fn open(legacy: PathBuf, authority: Authority, owner: BootId) -> Result<Self, Error> {
        let (source, bytes) = legacy_snapshot(&legacy)?;
        let sidecar = sidecar_of(&legacy);
        let (gallery, expected) =
            match private_store::load(&sidecar, MAX_BYTES).map_err(|_| Error::Read)? {
                Some(snapshot) => (
                    GalleryV2::decode(&snapshot.bytes)?,
                    Expected::Digest(snapshot.digest),
                ),
                None => (
                    GalleryV2::import(bytes.as_deref(), authority, owner)?,
                    Expected::Missing,
                ),
            };
        if gallery.source_v1 != source
            && !gallery
                .erasure
                .as_ref()
                .is_some_and(|e| e.source() == source)
        {
            return Err(Error::LegacyChanged);
        }
        Ok(Self {
            legacy,
            sidecar,
            gallery,
            expected,
            ready: false,
            uncertain: None,
        })
    }
    pub fn gallery(&self) -> &GalleryV2 {
        &self.gallery
    }
    pub fn is_ready(&self) -> bool {
        self.ready
    }
    fn legacy_current(&self) -> Result<GalleryV2, Error> {
        let (source, bytes) = legacy_snapshot(&self.legacy)?;
        if source != self.gallery.source_v1 {
            return Err(Error::LegacyChanged);
        }
        let imported =
            GalleryV2::import(bytes.as_deref(), self.gallery.authority, self.gallery.owner)?;
        self.gallery.validate_imports(&imported)?;
        Ok(imported)
    }
    fn current_sidecar(&self) -> Result<(), Error> {
        let actual = private_store::load(&self.sidecar, MAX_BYTES).map_err(|_| Error::Read)?;
        let expected = actual.map_or(Expected::Missing, |s| Expected::Digest(s.digest));
        if expected != self.expected {
            return Err(Error::Conflict);
        }
        Ok(())
    }
    fn require_ready(&self, current: Authority) -> Result<(), Error> {
        if !self.ready || self.uncertain.is_some() || self.gallery.erasure.is_some() {
            return Err(Error::Uncertain);
        }
        self.gallery.check_authority(current)?;
        self.legacy_current()?;
        self.current_sidecar()
    }
    /// Only call on the exclusive owner. A matching read still needs a fresh
    /// file/directory sync before any authoritative State or Verified reply.
    pub fn reconcile(&mut self, current: Authority) -> Result<(), Error> {
        self.reconcile_with_fence(current, || Some(()))
    }
    pub fn reconcile_with_fence<G>(
        &mut self,
        current: Authority,
        mut fence: impl FnMut() -> Option<G>,
    ) -> Result<(), Error> {
        self.ready = false;
        if self.gallery.erasure.is_none() {
            self.legacy_current()?;
        }
        let actual = private_store::load(&self.sidecar, MAX_BYTES).map_err(|_| Error::Read)?;
        let expected = actual
            .as_ref()
            .map_or(Expected::Missing, |s| Expected::Digest(s.digest));
        let allowed = self
            .uncertain
            .map_or(expected == self.expected, |(before, attempted)| {
                expected == before || expected == Expected::Digest(attempted)
            });
        if !allowed {
            return Err(Error::Conflict);
        }
        let gallery = match actual {
            Some(s) => GalleryV2::decode(&s.bytes)?,
            None => self.gallery.clone(),
        };
        if gallery.source_v1 != self.gallery.source_v1
            && !(self.gallery.erasure.is_some() && gallery == self.gallery.erased_gallery()?)
        {
            return Err(Error::LegacyChanged);
        }
        gallery.check_authority(current)?;
        self.gallery = gallery;
        self.expected = expected;
        self.uncertain = None;
        if self.gallery.erasure.is_some() {
            return self.finish_erasure(&mut fence);
        }
        self.write_with_fence(
            self.gallery.candidate(self.gallery.clone())?,
            current,
            fence,
        )
    }
    /// Compatibility API for an already exclusively fenced caller. Runtime
    /// paths with asynchronous revocation must use `write_with_fence` instead.
    pub fn write(&mut self, prepared: Prepared, current: Authority) -> Result<(), Error> {
        self.write_with_fence(prepared, current, || Some(()))
    }
    pub fn write_with_fence<G>(
        &mut self,
        prepared: Prepared,
        current: Authority,
        fence: impl FnOnce() -> Option<G>,
    ) -> Result<(), Error> {
        self.write_using(prepared, current, |path, expected, bytes| {
            private_store::replace_fenced(path, expected, bytes, MAX_BYTES, fence)
        })
    }
    fn write_using(
        &mut self,
        prepared: Prepared,
        current: Authority,
        replace: impl FnOnce(&Path, Expected, &[u8]) -> WriteOutcome,
    ) -> Result<(), Error> {
        if self.uncertain.is_some() {
            return Err(Error::Uncertain);
        }
        if self.gallery.erasure.is_some() {
            return Err(Error::Uncertain);
        }
        if sha(&self.gallery.encode()?) != prepared.base {
            return Err(Error::Conflict);
        }
        prepared.next.check_authority(current)?;
        let imported = self.legacy_current()?;
        prepared.next.validate_imports(&imported)?;
        let bytes = prepared.next.encode()?;
        let digest = sha(&bytes);
        let before = self.expected;
        match replace(&self.sidecar, self.expected, &bytes) {
            WriteOutcome::Durable(actual) if actual == digest => {
                self.gallery = prepared.next;
                self.expected = Expected::Digest(digest);
                self.uncertain = None;
                self.ready = false;
                self.legacy_current()?;
                // Includes crash copies from earlier attempts. Cleanup failure
                // withholds all success until explicit recovery succeeds.
                private_store::cleanup_temps(&self.sidecar).map_err(Error::Storage)?;
                self.ready = self.gallery.erasure.is_none();
                Ok(())
            }
            WriteOutcome::NotWritten(fault) => {
                if matches!(fault, Fault::Stale | Fault::Read | Fault::Revoked) {
                    self.ready = false;
                }
                Err(Error::Storage(fault))
            }
            WriteOutcome::Durable(_) | WriteOutcome::Indeterminate(_) => {
                self.ready = false;
                self.uncertain = Some((before, digest));
                Err(Error::Uncertain)
            }
        }
    }
    pub fn reserve(
        &mut self,
        request: &Request,
        entropy: BootId,
        added_unix_s: u64,
        current: Authority,
    ) -> Result<Binding, Error> {
        self.reserve_with_fence(request, entropy, added_unix_s, current, || Some(()))
    }
    pub fn reserve_with_fence<G>(
        &mut self,
        request: &Request,
        entropy: BootId,
        added_unix_s: u64,
        current: Authority,
        fence: impl FnOnce() -> Option<G>,
    ) -> Result<Binding, Error> {
        self.require_ready(current)?;
        let (prepared, binding) = self
            .gallery
            .prepare_reserve(request, entropy, added_unix_s)?;
        self.write_with_fence(prepared, current, fence)?;
        Ok(binding)
    }
    pub fn query(&self, binding: Binding, current: Authority) -> Result<Query, Error> {
        self.require_ready(current)?;
        self.gallery.lookup(binding)
    }
    /// Complete writer-owned inventory, independent of camera permission and
    /// reservation lifetime. An erased reservation is not an erased identity.
    pub fn inspect_target(&self, target: Digest, current: Authority) -> Result<(u64, bool), Error> {
        if target == [0; 32] {
            return Err(Error::Invalid);
        }
        self.require_ready(current)?;
        let present = self
            .gallery
            .people
            .iter()
            .any(|p| target_of(&p.id) == target)
            || self
                .gallery
                .pending
                .as_ref()
                .is_some_and(|p| p.binding.target == target || target_of(&p.person) == target)
            || self
                .gallery
                .receipts
                .iter()
                .any(|r| r.receipt.binding.target == target || target_of(&r.person) == target);
        Ok((self.gallery.revision(), present))
    }
    pub fn cancel(&mut self, binding: Binding, current: Authority) -> Result<Query, Error> {
        self.cancel_with_fence(binding, current, || Some(()))
    }
    pub fn cancel_with_fence<G>(
        &mut self,
        binding: Binding,
        current: Authority,
        fence: impl FnOnce() -> Option<G>,
    ) -> Result<Query, Error> {
        self.require_ready(current)?;
        let prepared = self.gallery.prepare_cancel(binding)?;
        self.write_with_fence(prepared, current, fence)?;
        self.query(binding, current)
    }
    pub fn commit(
        &mut self,
        staged: &Staged,
        receipt_id: BootId,
        current: Authority,
    ) -> Result<Receipt, Error> {
        self.commit_with_fence(staged, receipt_id, current, || Some(()))
    }
    pub fn commit_with_fence<G>(
        &mut self,
        staged: &Staged,
        receipt_id: BootId,
        current: Authority,
        fence: impl FnOnce() -> Option<G>,
    ) -> Result<Receipt, Error> {
        self.require_ready(current)?;
        let prepared = self.gallery.prepare_commit(staged, receipt_id)?;
        self.write_with_fence(prepared, current, fence)?;
        match self.query(staged.proof().binding, current)? {
            Query::Verified(r) => Ok(*r),
            _ => Err(Error::Conflict),
        }
    }
    pub fn release(&mut self, binding: Binding, current: Authority) -> Result<(), Error> {
        self.release_with_fence(binding, current, || Some(()))
    }
    pub fn release_with_fence<G>(
        &mut self,
        binding: Binding,
        current: Authority,
        fence: impl FnOnce() -> Option<G>,
    ) -> Result<(), Error> {
        self.require_ready(current)?;
        let prepared = self.gallery.prepare_release(binding)?;
        self.write_with_fence(prepared, current, fence)
    }

    pub fn release_exact_with_fence<G>(
        &mut self,
        binding: Binding,
        receipt: BootId,
        current: Authority,
        fence: impl FnOnce() -> Option<G>,
    ) -> Result<(), Error> {
        self.require_ready(current)?;
        let prepared = self.gallery.prepare_release_exact(binding, receipt)?;
        self.write_with_fence(prepared, current, fence)
    }
    pub fn enter_session(&mut self, owner: BootId, current: Authority) -> Result<(), Error> {
        let prepared = self.gallery.prepare_session(owner, current)?;
        self.write(prepared, current)
    }
    /// Run at startup before reporting State, or after immediate in-memory
    /// revocation. The old authority must never be republished while pending.
    /// After an indeterminate transition first reload/reconcile the actual
    /// bounded sidecar; this method never guesses whether a generation advanced.
    pub fn advance_authority_with_fence<G>(
        &mut self,
        owner: BootId,
        cause: AuthorityCause,
        mut fence: impl FnMut() -> Option<G>,
    ) -> Result<Authority, Error> {
        if self.gallery.erasure.is_some() {
            self.reconcile_with_fence(self.gallery.authority, &mut fence)?;
        }
        let prepared = self.gallery.prepare_advance(owner, cause)?;
        let next = prepared.next.authority;
        self.write_with_fence(prepared, next, fence)?;
        Ok(next)
    }
    /// Durably erase canonical v1, v2 and searchable set-aside copies.
    /// The owner must clear its staged/cache/collector copies
    /// before this call and keep them fenced until the returned authority is
    /// durable. An interrupted or unsearchable erasure stays journaled and
    /// unavailable until reconcile/restart finishes it. External backups are
    /// outside this store's ownership. Each rename reacquires the final permit.
    pub fn forget_v2_with_fence<G>(
        &mut self,
        person: &PersonId,
        current: Authority,
        mut fence: impl FnMut() -> Option<G>,
    ) -> Result<Authority, Error> {
        if let Err(error) = self.require_ready(current) {
            self.ready = false;
            return Err(error);
        }
        self.ready = false;
        let mut prepared = self.gallery.prepare_forget_v2(person)?;
        let (_, bytes) = legacy_snapshot(&self.legacy)?;
        let imported = GalleryV2::import(bytes.as_deref(), current, self.gallery.owner)?;
        let erasure = Erasure::new(target_of(person), &imported, &self.gallery, bytes)?;
        prepared.next.erasure = Some(erasure);
        prepared.next.validate()?;
        let next = prepared.next.authority;
        // From this point even a pre-rename failure cannot leave a ready old
        // snapshot for the caller to republish after revoking the person.
        self.ready = false;
        self.write_with_fence(prepared, next, &mut fence)?;
        self.finish_erasure(&mut fence)?;
        Ok(next)
    }

    fn finish_erasure<G>(&mut self, fence: &mut impl FnMut() -> Option<G>) -> Result<(), Error> {
        self.ready = false;
        self.current_sidecar()?;
        let erasure = self.gallery.erasure.clone().ok_or(Error::Invalid)?;
        let next = self.gallery.erased_gallery()?;
        let (source, original_bytes) = legacy_snapshot(&self.legacy)?;
        if source != self.gallery.source_v1 && source != erasure.source() {
            return Err(Error::LegacyChanged);
        }
        if source == self.gallery.source_v1 {
            let imported = self.legacy_current()?;
            erasure.validate_original(&imported, &self.gallery, original_bytes)?;
        }
        if let Some(bytes) = &erasure.canonical {
            // Rewrite even the already-renamed copy: a crash or failed
            // directory sync must not be promoted to durability by a read.
            durable_replace(
                &self.legacy,
                expected_source(source),
                bytes.as_bytes(),
                MAX_LEGACY_BYTES,
                &mut *fence,
            )?;
        }
        private_store::cleanup_temps(&self.legacy).map_err(Error::Storage)?;
        discard_legacy_temps(&self.legacy)?;
        erase_set_aside(&self.legacy, &erasure, fence)?;
        private_store::cleanup_temps(&self.sidecar).map_err(Error::Storage)?;
        if legacy_snapshot(&self.legacy)?.0 != erasure.source() {
            return Err(Error::LegacyChanged);
        }
        let bytes = next.encode()?;
        let before = self.expected;
        match private_store::replace_fenced(&self.sidecar, before, &bytes, MAX_BYTES, fence) {
            WriteOutcome::Durable(digest) if digest == sha(&bytes) => {
                self.gallery = next;
                self.expected = Expected::Digest(digest);
                self.uncertain = None;
                self.legacy_current()?;
                private_store::cleanup_temps(&self.sidecar).map_err(Error::Storage)?;
                self.ready = true;
                Ok(())
            }
            WriteOutcome::NotWritten(fault) => Err(Error::Storage(fault)),
            _ => {
                self.uncertain = Some((before, sha(&bytes)));
                Err(Error::Uncertain)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_msgs::required_face::{
        Anchor, Attempt, Capture, Competitor, Distance, Gate, PRINT_INTERVAL_US, Proof,
        Verification, Yaw,
    };
    use std::{
        fs::{self, DirBuilder, OpenOptions},
        io::Write,
        os::unix::fs::{DirBuilderExt, OpenOptionsExt},
        sync::atomic::{AtomicU64, Ordering},
    };

    fn boot(n: u8) -> BootId {
        BootId::new([n; 16]).unwrap()
    }
    fn authority() -> Authority {
        Authority {
            privacy_epoch: 1,
            reset_generation: 2,
        }
    }
    fn empty() -> GalleryV2 {
        GalleryV2::import(None, authority(), boot(10)).unwrap()
    }
    fn unit(n: usize) -> Vec<f32> {
        let mut p = vec![0.; 128];
        p[n] = 1.;
        p
    }
    fn request(g: &GalleryV2, number: u64, target: Target) -> Request {
        Request::Reserve {
            attempt: Attempt {
                boot: boot(11),
                number,
            },
            authority: g.authority(),
            recipe: 1,
            target,
        }
    }
    fn reserve(g: &mut GalleryV2, number: u64, entropy: u8, target: Target) -> Binding {
        let (p, b) = g
            .prepare_reserve(&request(g, number, target), boot(entropy), 123)
            .unwrap();
        *g = p.next;
        b
    }
    fn staged(binding: Binding, count: usize) -> Staged {
        let anchors: Vec<_> = (0..count)
            .map(|i| Anchor {
                capture: Capture {
                    sequence: i as u64 + 1,
                    at_us: i as u64 * PRINT_INTERVAL_US,
                },
                yaw: [Yaw::Front, Yaw::Left, Yaw::Right][i % 3],
                distance: if i + 1 == count {
                    Distance::Closer
                } else {
                    Distance::Seat
                },
                gate: Gate::TrialCueFitAlone,
            })
            .collect();
        let prints: Vec<_> = (0..count)
            .map(|i| UnitPrint::from_slice(&unit(i)).unwrap())
            .collect();
        let camera = Camera {
            boot: boot(12),
            epoch: 3,
        };
        let last = anchors.last().unwrap().capture;
        let proof = Proof {
            binding,
            camera_boot: camera.boot,
            camera_epoch: camera.epoch,
            anchor_set: anchor_digest(binding, camera, &anchors, &prints),
            anchors,
            look_away: Capture {
                sequence: last.sequence + 1,
                at_us: last.at_us + 1,
            },
            look_back: Capture {
                sequence: last.sequence + 2,
                at_us: last.at_us + 2,
            },
            verification: std::array::from_fn(|i| Verification {
                capture: Capture {
                    sequence: last.sequence + 3 + i as u64,
                    at_us: last.at_us + (i as u64 + 1) * PRINT_INTERVAL_US,
                },
                score: 0.75,
                competitor: Competitor::Best(0.5),
                gate: Gate::TrialCueFitAlone,
            }),
        };
        assert_eq!(wire::validate_proof(&proof, &binding), Ok(()));
        Staged {
            proof,
            anchors: prints,
        }
    }
    fn enroll(g: &mut GalleryV2, number: u64, entropy: u8) -> (Binding, PersonId) {
        let b = reserve(g, number, entropy, Target::New { display_name: None });
        let id = g.pending.as_ref().unwrap().person.clone();
        *g = g.prepare_commit(&staged(b, 8), boot(13)).unwrap().next;
        (b, id)
    }
    fn legacy() -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({"version":1,"scored_at_unix_s":10,"future_root":{"a":true},"people":[
            {"id":"p-0000000000000001-2","name":"Keeper","prints":[unit(1)],"added_unix_s":9,"familiar":0.5,"tell_visits":false,"aliases":["Steward"],"future_person":"retained"},
            {"name":"Visitor","prints":[unit(2)],"added_unix_s":11}
        ]})).unwrap()
    }

    #[test]
    fn legacy_import_preserves_ids_metadata_and_additive_fields() {
        let bytes = legacy();
        let g = GalleryV2::import(Some(&bytes), authority(), boot(10)).unwrap();
        let p = &g.people()[0];
        assert_eq!(p.id.as_str(), "p-0000000000000001-2");
        assert!(p.imported_from_v1);
        assert_eq!(p.added_unix_s, 9);
        assert_eq!(p.familiar, Some(0.5));
        assert_eq!(p.tell_visits, Some(false));
        assert_eq!(p.aliases, ["Steward"]);
        assert_eq!(p.legacy_extra["future_person"], "retained");
        assert_eq!(g.legacy_extra["future_root"]["a"], true);
        assert_eq!(
            g.people[1].id.as_str(),
            lamp_msgs::known::person_id("Visitor")
        );
        assert_eq!(GalleryV2::decode(&g.encode().unwrap()).unwrap(), g);
        assert_eq!(
            g.source_v1(),
            LegacySource::Sha256 {
                digest: sha(&bytes)
            }
        );
    }
    #[test]
    fn invalid_legacy_is_not_salvaged_or_renormalized() {
        for change in 0..4 {
            let mut value: Value = serde_json::from_slice(&legacy()).unwrap();
            match change {
                0 => value["people"][1]["id"] = value["people"][0]["id"].clone(),
                1 => value["people"][0]["prints"][0][1] = 2.0.into(),
                2 => value["version"] = 2.into(),
                _ => value["people"][0]["name"] = "  Keeper".into(),
            }
            assert!(
                GalleryV2::import(
                    Some(&serde_json::to_vec(&value).unwrap()),
                    authority(),
                    boot(10)
                )
                .is_err()
            );
        }
        assert!(matches!(
            GalleryV2::import(
                Some(&vec![b' '; MAX_LEGACY_BYTES + 1]),
                authority(),
                boot(10)
            ),
            Err(Error::Size)
        ));
    }
    #[test]
    fn anonymous_reserve_commit_is_idempotent_and_keeps_exact_trial_proof() {
        for count in 8..=10 {
            let mut g = empty();
            let r = request(&g, 1, Target::New { display_name: None });
            let (p, b) = g.prepare_reserve(&r, boot(21), 123).unwrap();
            g = p.next;
            let id = g.pending.as_ref().unwrap().person.clone();
            assert_eq!(g.prepare_reserve(&r, boot(22), 999).unwrap().1, b);
            let stage = staged(b, count);
            g = g.prepare_commit(&stage, boot(13)).unwrap().next;
            let saved = g.lookup(b).unwrap();
            g = g.prepare_commit(&stage, boot(14)).unwrap().next;
            assert_eq!(g.lookup(b).unwrap(), saved);
            assert_eq!(g.people.len(), 1);
            assert_eq!(g.people[0].id, id);
            assert_eq!(g.people[0].display_name, None);
            assert_eq!(g.people[0].anchors.len(), count);
            let Query::Verified(receipt) = saved else {
                panic!("missing receipt")
            };
            assert_eq!(receipt.proof, stage.proof);
            assert_eq!(receipt.receipt_id, boot(13));
            assert_eq!(
                g.prepare_cancel(b).unwrap().next.lookup(b).unwrap(),
                Query::Verified(receipt)
            );
            let mut bad = staged(b, count);
            bad.proof.verification[1].score = 0.4;
            assert!(matches!(
                g.prepare_commit(&bad, boot(13)),
                Err(Error::InvalidProof)
            ));
        }
    }
    #[test]
    fn same_attempt_changed_request_or_print_is_conflict() {
        let mut g = empty();
        let b = reserve(&mut g, 1, 21, Target::New { display_name: None });
        let changed = request(
            &g,
            1,
            Target::New {
                display_name: Some(Name::new("Keeper").unwrap()),
            },
        );
        assert!(matches!(
            g.prepare_reserve(&changed, boot(22), 123),
            Err(Error::Conflict)
        ));
        let mut bad = staged(b, 8);
        bad.anchors[0] = UnitPrint::from_slice(&unit(99)).unwrap();
        assert!(matches!(
            g.prepare_commit(&bad, boot(13)),
            Err(Error::InvalidProof)
        ));
        g = g.prepare_cancel(b).unwrap().next;
        assert_eq!(g.lookup(b).unwrap(), Query::Cancelled);
        assert!(matches!(
            g.prepare_commit(&staged(b, 8), boot(13)),
            Err(Error::Cancelled)
        ));
        assert!(matches!(
            g.prepare_reserve(
                &request(&g, 1, Target::New { display_name: None }),
                boot(21),
                123
            ),
            Err(Error::Cancelled)
        ));
    }
    #[test]
    fn imported_first_setup_and_redo_verify_original_bank_without_replacement() {
        let mut g = GalleryV2::import(Some(&legacy()), authority(), boot(10)).unwrap();
        let other = g.people[1].clone();
        let before = g.people[0].clone();
        let b = reserve(
            &mut g,
            1,
            21,
            Target::Existing {
                person: before.id.clone(),
            },
        );
        assert_eq!(b.identity_revision, 0);
        assert_eq!(b.verification_bank, Some(bank_of(&before).unwrap()));
        g = g.prepare_commit(&staged(b, 8), boot(13)).unwrap().next;
        assert_eq!(g.people[1], other);
        assert_eq!(g.people[0], before);
        assert_ne!(g.receipts[0].coverage, before.anchors);
        assert_eq!(g.receipts[0].receipt.committed_identity_revision, 0);
        assert_eq!(GalleryV2::decode(&g.encode().unwrap()).unwrap(), g);
        let r = request(
            &g,
            2,
            Target::Existing {
                person: before.id.clone(),
            },
        );
        assert!(matches!(
            g.prepare_reserve(&r, boot(22), 123),
            Err(Error::Busy)
        ));
        g = g.prepare_release(b).unwrap().next;
        let (prepared, redo) = g.prepare_reserve(&r, boot(22), 123).unwrap();
        g = prepared.next;
        assert_eq!(redo.verification_bank, b.verification_bank);
        g = g.prepare_commit(&staged(redo, 8), boot(14)).unwrap().next;
        assert_eq!(g.people[0], before);
        assert_eq!(g.receipts.len(), 2);
        assert!(
            g.receipts
                .iter()
                .all(|r| r.receipt.committed_identity_revision == 0)
        );
        assert_eq!(GalleryV2::decode(&g.encode().unwrap()).unwrap(), g);
    }

    #[test]
    fn imported_receipts_and_reservations_require_the_pinned_original_bank() {
        let mut g = GalleryV2::import(Some(&legacy()), authority(), boot(10)).unwrap();
        let id = g.people[0].id.clone();
        let b = reserve(&mut g, 1, 21, Target::Existing { person: id });
        for bank in [None, Some([44; 32])] {
            let mut corrupted = g.clone();
            corrupted
                .pending
                .as_mut()
                .unwrap()
                .binding
                .verification_bank = bank;
            assert!(GalleryV2::decode(&serde_json::to_vec(&corrupted).unwrap()).is_err());
            let mut altered = b;
            altered.verification_bank = bank;
            assert!(g.prepare_commit(&staged(altered, 8), boot(13)).is_err());
        }
        g = g.prepare_commit(&staged(b, 8), boot(13)).unwrap().next;
        for bank in [None, Some([44; 32])] {
            let mut corrupted = g.clone();
            let receipt = &mut corrupted.receipts[0].receipt;
            receipt.binding.verification_bank = bank;
            receipt.proof.binding = receipt.binding;
            assert!(GalleryV2::decode(&serde_json::to_vec(&corrupted).unwrap()).is_err());
        }
    }

    #[test]
    fn previously_overwritten_imported_sidecar_is_refused_without_migration() {
        let mut g = GalleryV2::import(Some(&legacy()), authority(), boot(10)).unwrap();
        let id = g.people[0].id.clone();
        let b = reserve(&mut g, 1, 21, Target::Existing { person: id });
        // Exact old semantics: no original bank, fresh coverage replaces the
        // imported identity and the first receipt advances it from 0 to 1.
        let mut old_binding = b;
        old_binding.verification_bank = None;
        let old = staged(old_binding, 8);
        let pending = g.pending.take().unwrap();
        g.people[0].anchors = old.anchors().iter().map(|p| p.values().to_vec()).collect();
        g.people[0].identity_revision = 1;
        g.revision = 1;
        g.receipts.push(RetainedReceipt {
            person: pending.person,
            request_digest: pending.request_digest,
            coverage: g.people[0].anchors.clone(),
            released: false,
            receipt: Receipt {
                binding: old_binding,
                receipt_id: boot(13),
                committed_revision: 1,
                committed_identity_revision: 1,
                durably_committed: true,
                proof: old.proof().clone(),
            },
        });
        assert!(wire::validate(&g.receipts[0].receipt, &old_binding).is_ok());
        let bytes = serde_json::to_vec(&g).unwrap();
        assert!(GalleryV2::decode(&bytes).is_err());
        let f = Fixture::new();
        f.put_legacy(&legacy());
        let sidecar = sidecar_of(&f.legacy_path());
        assert!(matches!(
            private_store::replace(&sidecar, Expected::Missing, &bytes, MAX_BYTES),
            WriteOutcome::Durable(_)
        ));
        assert!(matches!(
            Store::open(f.legacy_path(), authority(), boot(10)),
            Err(Error::InvalidProof)
        ));
        assert_eq!(fs::read(sidecar).unwrap(), bytes);
        assert_eq!(fs::read(f.legacy_path()).unwrap(), legacy());
    }

    #[test]
    fn imported_anchor_drift_cannot_pass_pinned_v1_provenance_or_rewrite_the_sidecar() {
        let f = Fixture::new();
        let bytes = legacy();
        f.put_legacy(&bytes);
        let s = f.ready();
        let mut altered = s.gallery.clone();
        altered.people[0].anchors = vec![unit(40)];
        let changed = altered.encode().unwrap();
        let sidecar = sidecar_of(&f.legacy_path());
        assert!(matches!(
            private_store::replace(&sidecar, s.expected, &changed, MAX_BYTES),
            WriteOutcome::Durable(_)
        ));
        let mut reopened = f.store();
        assert_eq!(reopened.reconcile(authority()), Err(Error::Invalid));
        assert!(!reopened.is_ready());
        assert_eq!(fs::read(sidecar).unwrap(), changed);
        assert_eq!(fs::read(f.legacy_path()).unwrap(), bytes);
    }

    #[test]
    fn exact_release_and_redo_keep_bank_spares_and_prior_evidence() {
        let mut g = empty();
        let (first, id) = enroll(&mut g, 1, 21);
        g.people[0].spares.push(Spare {
            print: unit(30),
            added_unix_s: 55,
        });
        let person = g.people[0].clone();
        let before = g.encode().unwrap();
        assert!(matches!(
            g.prepare_release_exact(first, boot(99)),
            Err(Error::Conflict)
        ));
        let mut stale = first;
        stale.authority.privacy_epoch += 1;
        assert!(matches!(
            g.prepare_release_exact(stale, boot(13)),
            Err(Error::Authority)
        ));
        stale = first;
        stale.target[0] ^= 1;
        assert!(matches!(
            g.prepare_release_exact(stale, boot(13)),
            Err(Error::Conflict)
        ));
        assert_eq!(g.encode().unwrap(), before);
        g = g.prepare_release_exact(first, boot(13)).unwrap().next;
        let released = g.encode().unwrap();
        assert_eq!(
            g.prepare_release_exact(first, boot(13))
                .unwrap()
                .next
                .encode()
                .unwrap(),
            released
        );
        let prior = g.receipts[0].clone();
        let next = reserve(&mut g, 2, 22, Target::Existing { person: id.clone() });
        assert_eq!(next.verification_bank, Some(bank_of(&person).unwrap()));
        let mut coverage = staged(next, 8);
        coverage.anchors = vec![UnitPrint::from_slice(&unit(40)).unwrap(); 8];
        coverage.proof.anchor_set = anchor_digest(
            next,
            Camera {
                boot: coverage.proof.camera_boot,
                epoch: coverage.proof.camera_epoch,
            },
            &coverage.proof.anchors,
            &coverage.anchors,
        );
        g = g.prepare_commit(&coverage, boot(14)).unwrap().next;
        assert_eq!(g.people[0], person);
        assert_eq!(g.receipts.len(), 2);
        assert!(g.receipts[0] == prior);
        assert_ne!(g.receipts[1].coverage, person.anchors);
        assert_eq!(
            g.receipts[1].receipt.committed_identity_revision,
            person.identity_revision
        );
        assert_eq!(
            g.receipts[1].receipt.committed_revision,
            first.gallery_revision + 2
        );
        assert_eq!(
            GalleryV2::decode(&g.encode().unwrap())
                .unwrap()
                .encode()
                .unwrap(),
            g.encode().unwrap()
        );
        // A late exact release retry cannot release the newer attempt.
        g = g.prepare_release_exact(first, boot(13)).unwrap().next;
        assert!(!g.receipts[1].released);
        assert!(matches!(g.lookup(first).unwrap(), Query::Verified(_)));
        let next_request = request(&g, 3, Target::Existing { person: id });
        assert!(matches!(
            g.prepare_reserve(&next_request, boot(23), 123),
            Err(Error::Busy)
        ));
    }

    #[test]
    fn receipt_capacity_and_byte_bound_fail_without_evicting_evidence() {
        let mut g = empty();
        let (first, id) = enroll(&mut g, 1, 21);
        let bank = g.people[0].clone();
        let proof = g.receipts[0].receipt.clone();
        let mut last = first;
        for number in 2..=MAX_RECEIPTS as u64 {
            g = g.prepare_release_exact(last, boot(13)).unwrap().next;
            last = reserve(&mut g, number, 21, Target::Existing { person: id.clone() });
            g = g.prepare_commit(&staged(last, 8), boot(13)).unwrap().next;
        }
        assert_eq!(g.receipts.len(), MAX_RECEIPTS);
        assert_eq!(g.people[0], bank);
        assert_eq!(g.receipts[0].receipt, proof);
        g = g.prepare_release_exact(last, boot(13)).unwrap().next;
        let before = g.encode().unwrap();
        assert!(matches!(
            g.prepare_reserve(
                &request(&g, 129, Target::Existing { person: id }),
                boot(22),
                123
            ),
            Err(Error::Full)
        ));
        assert_eq!(g.encode().unwrap(), before);
        let mut oversized = g.clone();
        oversized.legacy_extra.insert(
            "generated_bound".into(),
            Value::String("x".repeat(MAX_BYTES)),
        );
        assert!(matches!(oversized.encode(), Err(Error::Size)));
        assert_eq!(g.encode().unwrap(), before);
    }
    #[test]
    fn entropy_collision_and_foreign_issuer_fail_closed() {
        let mut g = empty();
        enroll(&mut g, 1, 21);
        assert!(matches!(
            g.prepare_reserve(
                &request(&g, 2, Target::New { display_name: None }),
                boot(21),
                123
            ),
            Err(Error::Identity)
        ));
        let mut r = request(&g, 2, Target::New { display_name: None });
        if let Request::Reserve { attempt, .. } = &mut r {
            attempt.boot = boot(77);
        }
        assert!(matches!(
            g.prepare_reserve(&r, boot(22), 123),
            Err(Error::Owner)
        ));
    }
    #[test]
    fn bounded_population_and_anchor_spare_format() {
        let mut g = empty();
        for i in 1..=20 {
            enroll(&mut g, i, 20 + i as u8);
        }
        assert!(matches!(
            g.prepare_reserve(
                &request(&g, 21, Target::New { display_name: None }),
                boot(99),
                123
            ),
            Err(Error::Full)
        ));
        assert!(g.encode().unwrap().len() < MAX_BYTES);
        let mut bad = g.clone();
        bad.people[0].spares = (0..11)
            .map(|_| Spare {
                print: unit(1),
                added_unix_s: 1,
            })
            .collect();
        assert!(bad.encode().is_err());
        let mut bad = g.clone();
        bad.people[0].anchors.push(unit(100));
        assert!(bad.encode().is_err()); // receipt digest changes even below cap
        let mut value: Value = serde_json::from_slice(&g.encode().unwrap()).unwrap();
        value["unsupported"] = true.into();
        assert!(GalleryV2::decode(&serde_json::to_vec(&value).unwrap()).is_err());
        assert!(matches!(
            GalleryV2::decode(&vec![0; MAX_BYTES + 1]),
            Err(Error::Size)
        ));
    }
    #[test]
    fn authority_advances_fence_pending_and_old_receipts_and_overflow() {
        let mut g = empty();
        let (b, _) = enroll(&mut g, 1, 21);
        let next = g
            .prepare_advance(boot(99), AuthorityCause::Restart)
            .unwrap()
            .next;
        assert_eq!(next.authority.privacy_epoch, g.authority.privacy_epoch + 1);
        assert_eq!(next.lookup(b), Err(Error::Authority));
        assert_eq!(next.attempt_owner, None);
        let changed = request(&next, 1, Target::New { display_name: None });
        // Authority advance retains receipt evidence. Reusing the same Voice
        // boot/attempt number with a different authority is not a fresh attempt.
        assert!(matches!(
            next.prepare_reserve(&changed, boot(22), 123),
            Err(Error::Conflict)
        ));
        assert_eq!(next.receipts.len(), 1);
        assert_eq!(next.receipts[0].receipt, g.receipts[0].receipt);
        assert!(next.receipts[0].released);
        assert!(
            next.prepare_reserve(
                &request(&next, 2, Target::New { display_name: None }),
                boot(22),
                123
            )
            .is_ok()
        );
        let mut restarted = request(&next, 1, Target::New { display_name: None });
        if let Request::Reserve { attempt, .. } = &mut restarted {
            attempt.boot = boot(77);
        }
        assert!(next.prepare_reserve(&restarted, boot(22), 123).is_ok());
        let mut full = empty();
        full.authority.privacy_epoch = u64::MAX;
        assert!(matches!(
            full.prepare_advance(boot(1), AuthorityCause::Privacy),
            Err(Error::Exhausted)
        ));
        full.authority.reset_generation = u64::MAX;
        assert!(matches!(
            full.prepare_advance(boot(1), AuthorityCause::Reset),
            Err(Error::Exhausted)
        ));
        let mut pending = empty();
        let b = reserve(&mut pending, 1, 21, Target::New { display_name: None });
        let revoked = pending
            .prepare_advance(boot(10), AuthorityCause::Privacy)
            .unwrap()
            .next;
        assert!(matches!(
            revoked.prepare_commit(&staged(b, 8), boot(13)),
            Err(Error::Authority)
        ));
    }
    #[test]
    fn forget_new_identity_erases_owned_state_and_preserves_others() {
        let mut g = empty();
        let (_, id) = enroll(&mut g, 1, 21);
        let (_, other_id) = enroll(&mut g, 2, 22);
        let before = g.people[1].clone();
        let old_authority = g.authority;
        g = g.prepare_forget_v2(&id).unwrap().next;
        assert_eq!(g.people.len(), 1);
        assert_eq!(g.people[0], before);
        assert_eq!(g.people[0].id, other_id);
        assert!(g.receipts.iter().all(|r| r.person != id));
        assert_eq!(
            g.authority.reset_generation,
            old_authority.reset_generation + 1
        );
        assert!(g.prepare_forget_v2(&id).is_ok());
    }

    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let base = fs::canonicalize(std::env::temp_dir()).unwrap();
            for _ in 0..32 {
                let path = base.join(format!(
                    "required-gallery-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match DirBuilder::new().mode(0o700).create(&path) {
                    Ok(()) => return Self(path),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(e) => panic!("create fixture: {e}"),
                }
            }
            panic!("fixture collision budget")
        }
        fn legacy_path(&self) -> PathBuf {
            self.0.join("faces.json")
        }
        fn put_legacy(&self, bytes: &[u8]) {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(self.legacy_path())
                .unwrap()
                .write_all(bytes)
                .unwrap();
        }
        fn store(&self) -> Store {
            Store::open(self.legacy_path(), authority(), boot(10)).unwrap()
        }
        fn ready(&self) -> Store {
            let mut s = self.store();
            s.reconcile(authority()).unwrap();
            s
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            if !std::thread::panicking() {
                fs::remove_dir_all(&self.0).unwrap();
            }
        }
    }

    #[test]
    fn target_inspection_covers_pending_cancelled_released_and_erased_identity() {
        let f = Fixture::new();
        let mut s = f.ready();
        let b = s
            .reserve(
                &request(s.gallery(), 1, Target::New { display_name: None }),
                boot(21),
                123,
                authority(),
            )
            .unwrap();
        assert!(s.inspect_target(b.target, authority()).unwrap().1);
        assert!(!s.inspect_target([45; 32], authority()).unwrap().1);
        s.commit(&staged(b, 8), boot(13), authority()).unwrap();
        s.release_exact_with_fence(b, boot(13), authority(), || Some(()))
            .unwrap();
        assert!(s.inspect_target(b.target, authority()).unwrap().1);
        let id = s.gallery.people[0].id.clone();
        let next = s
            .forget_v2_with_fence(&id, authority(), || Some(()))
            .unwrap();
        assert_eq!(
            s.inspect_target(b.target, next).unwrap(),
            (s.gallery.revision(), false)
        );
        assert_eq!(
            s.inspect_target(b.target, authority()),
            Err(Error::Authority)
        );
        let f = Fixture::new();
        let mut s = f.ready();
        let b = s
            .reserve(
                &request(s.gallery(), 1, Target::New { display_name: None }),
                boot(21),
                123,
                authority(),
            )
            .unwrap();
        s.cancel(b, authority()).unwrap();
        // A retained cancellation still contains identity-bearing target data.
        assert!(s.inspect_target(b.target, authority()).unwrap().1);
    }

    #[test]
    fn target_inspection_requires_complete_current_durable_inventory() {
        let f = Fixture::new();
        f.put_legacy(&legacy());
        let mut s = f.store();
        let target = target_of(&s.gallery.people[0].id);
        assert_eq!(s.inspect_target(target, authority()), Err(Error::Uncertain));
        s.reconcile(authority()).unwrap();
        assert!(s.inspect_target(target, authority()).unwrap().1);
        assert_eq!(s.inspect_target([0; 32], authority()), Err(Error::Invalid));
        s.uncertain = Some((s.expected, [1; 32]));
        assert_eq!(s.inspect_target(target, authority()), Err(Error::Uncertain));
        s.uncertain = None;
        fs::write(f.legacy_path(), b"{}").unwrap();
        assert_eq!(
            s.inspect_target(target, authority()),
            Err(Error::LegacyChanged)
        );

        let f = Fixture::new();
        let s = f.ready();
        assert!(matches!(
            private_store::replace(&s.sidecar, s.expected, b"{}", MAX_BYTES),
            WriteOutcome::Durable(_)
        ));
        assert_eq!(s.inspect_target(target, authority()), Err(Error::Conflict));
    }

    #[test]
    fn sidecar_writes_leave_legacy_bytes_unchanged_and_reopen_needs_durable_sync() {
        let f = Fixture::new();
        let bytes = legacy();
        f.put_legacy(&bytes);
        let mut s = f.ready();
        let req = request(s.gallery(), 1, Target::New { display_name: None });
        let b = s.reserve(&req, boot(21), 123, authority()).unwrap();
        s.commit(&staged(b, 8), boot(13), authority()).unwrap();
        assert_eq!(fs::read(f.legacy_path()).unwrap(), bytes);
        let mut reopened = f.store();
        assert!(!reopened.is_ready());
        assert!(matches!(
            reopened.query(b, authority()),
            Err(Error::Uncertain)
        ));
        reopened.reconcile(authority()).unwrap();
        assert!(matches!(
            reopened.query(b, authority()),
            Ok(Query::Verified(_))
        ));
        assert_eq!(fs::read(f.legacy_path()).unwrap(), bytes);
    }
    #[test]
    fn stale_cas_and_legacy_drift_withhold_authoritative_state() {
        let f = Fixture::new();
        let mut one = f.ready();
        let mut two = f.store();
        two.reconcile(authority()).unwrap();
        one.reserve(
            &request(one.gallery(), 1, Target::New { display_name: None }),
            boot(21),
            123,
            authority(),
        )
        .unwrap();
        assert!(matches!(
            two.reserve(
                &request(two.gallery(), 2, Target::New { display_name: None }),
                boot(22),
                123,
                authority()
            ),
            Err(Error::Conflict)
        ));
        f.put_legacy(&legacy());
        assert!(matches!(
            one.query(one.gallery.pending.as_ref().unwrap().binding, authority()),
            Err(Error::LegacyChanged)
        ));
    }
    #[test]
    fn final_fence_denies_rename_and_generation_revokes_afterward() {
        let f = Fixture::new();
        let mut s = f.ready();
        let before = fs::read(sidecar_of(&f.legacy_path())).unwrap();
        let req = request(s.gallery(), 1, Target::New { display_name: None });
        assert!(matches!(
            s.reserve_with_fence(&req, boot(21), 123, authority(), || None::<()>),
            Err(Error::Storage(Fault::Revoked))
        ));
        assert_eq!(fs::read(sidecar_of(&f.legacy_path())).unwrap(), before);
        assert!(!s.is_ready());
        let next = s
            .advance_authority_with_fence(boot(10), AuthorityCause::Privacy, || Some(()))
            .unwrap();
        assert_eq!(next.privacy_epoch, authority().privacy_epoch + 1);
        assert!(s.is_ready());
        assert!(matches!(
            s.reserve(&req, boot(21), 123, authority()),
            Err(Error::Authority)
        ));
    }
    #[test]
    fn post_rename_uncertainty_never_publishes_verified_before_reconciliation() {
        let f = Fixture::new();
        let mut s = f.ready();
        let b = s
            .reserve(
                &request(s.gallery(), 1, Target::New { display_name: None }),
                boot(21),
                123,
                authority(),
            )
            .unwrap();
        let stage = staged(b, 8);
        let p = s.gallery.prepare_commit(&stage, boot(13)).unwrap();
        let outcome = s.write_using(p, authority(), |path, expected, bytes| {
            assert!(matches!(
                private_store::replace_fenced(path, expected, bytes, MAX_BYTES, || Some(())),
                WriteOutcome::Durable(_)
            ));
            WriteOutcome::Indeterminate(Fault::DirectorySync)
        });
        assert_eq!(outcome, Err(Error::Uncertain));
        assert!(matches!(s.query(b, authority()), Err(Error::Uncertain)));
        assert!(matches!(
            s.commit(&stage, boot(13), authority()),
            Err(Error::Uncertain)
        ));
        s.reconcile(authority()).unwrap();
        let Query::Verified(r) = s.query(b, authority()).unwrap() else {
            panic!("not reconciled")
        };
        assert_eq!(r.receipt_id, boot(13));
        assert_eq!(s.gallery.people.len(), 1);
    }
    #[test]
    fn recovery_never_overwrites_unknown_sidecar_content() {
        let f = Fixture::new();
        let mut s = f.ready();
        let path = sidecar_of(&f.legacy_path());
        assert!(matches!(
            private_store::replace(&path, s.expected, b"{}", MAX_BYTES),
            WriteOutcome::Durable(_)
        ));
        assert_eq!(s.reconcile(authority()), Err(Error::Conflict));
        assert_eq!(fs::read(path).unwrap(), b"{}");
    }
    #[test]
    fn imported_forget_erases_both_stores_and_restart_keeps_no_tombstone() {
        for phase in 0..4 {
            let f = Fixture::new();
            let bytes = legacy();
            f.put_legacy(&bytes);
            let mut s = f.ready();
            let id = s.gallery.people[0].id.clone();
            let other = s.gallery.people[1].clone();
            let mut with_spare = s.gallery.clone();
            with_spare.people[0].spares.push(Spare {
                print: unit(40),
                added_unix_s: 55,
            });
            s.write(s.gallery.candidate(with_spare).unwrap(), authority())
                .unwrap();
            let mut previous = None;
            if phase > 0 {
                let b = s
                    .reserve(
                        &request(s.gallery(), 1, Target::Existing { person: id.clone() }),
                        boot(21),
                        123,
                        authority(),
                    )
                    .unwrap();
                previous = Some(b);
                if phase > 1 {
                    s.commit(&staged(b, 8), boot(13), authority()).unwrap();
                }
                if phase > 2 {
                    s.release(b, authority()).unwrap();
                    s.reserve(
                        &request(s.gallery(), 2, Target::Existing { person: id.clone() }),
                        boot(22),
                        124,
                        authority(),
                    )
                    .unwrap();
                }
            }
            let next = s
                .forget_v2_with_fence(&id, authority(), || Some(()))
                .unwrap();
            assert_eq!(s.gallery.people, vec![other.clone()]);
            assert!(s.gallery.receipts.is_empty());
            assert!(s.gallery.pending.is_none());
            assert_eq!(s.gallery.forgotten_import_count, 0);
            assert!(
                !String::from_utf8(fs::read(f.legacy_path()).unwrap())
                    .unwrap()
                    .contains("Keeper")
            );
            let sidecar_bytes = fs::read(sidecar_of(&f.legacy_path())).unwrap();
            let sidecar_text = std::str::from_utf8(&sidecar_bytes).unwrap();
            assert!(!sidecar_text.contains("Keeper"));
            assert!(!sidecar_text.contains("Steward"));
            assert!(!sidecar_text.contains(id.as_str()));
            assert!(!sidecar_text.contains("future_person"));
            assert!(!sidecar_text.contains("forgotten_imports"));
            for index in [0, 1, 3, 4, 5, 6, 7, 40] {
                assert!(!sidecar_text.contains(&serde_json::to_string(&unit(index)).unwrap()));
            }
            let mut reopened = f.store();
            reopened.reconcile(next).unwrap();
            assert_eq!(reopened.gallery.people, vec![other]);
            assert_eq!(reopened.gallery.forgotten_import_count, 0);
            assert!(matches!(
                reopened.reserve(
                    &request(
                        reopened.gallery(),
                        1,
                        Target::Existing { person: id.clone() }
                    ),
                    boot(23),
                    125,
                    next,
                ),
                Err(Error::Identity)
            ));
            if let Some(old) = previous {
                assert!(matches!(
                    reopened.commit(&staged(old, 8), boot(13), next),
                    Err(Error::Authority)
                ));
            }
            reopened
                .forget_v2_with_fence(&id, next, || Some(()))
                .unwrap();
            assert_eq!(reopened.gallery.forgotten_import_count, 0);
            assert!(
                !String::from_utf8(fs::read(f.legacy_path()).unwrap())
                    .unwrap()
                    .contains("Keeper")
            );
        }
    }

    #[test]
    fn imported_forget_count_and_surviving_rows_must_match_the_pinned_source() {
        for count in [1, 2] {
            let f = Fixture::new();
            f.put_legacy(&legacy());
            let mut s = f.ready();
            let id = s.gallery.people[0].id.clone();
            let next = s
                .forget_v2_with_fence(&id, authority(), || Some(()))
                .unwrap();
            let mut forged = s.gallery.clone();
            forged.forgotten_import_count = count;
            let sidecar = sidecar_of(&f.legacy_path());
            let bad = forged.encode().unwrap();
            assert!(matches!(
                private_store::replace(&sidecar, s.expected, &bad, MAX_BYTES),
                WriteOutcome::Durable(_)
            ));
            let mut reopened = f.store();
            assert_eq!(reopened.reconcile(next), Err(Error::Invalid));
            assert!(!reopened.is_ready());
            assert_eq!(fs::read(sidecar).unwrap(), bad, "no automatic repair");
        }
        let original = GalleryV2::import(Some(&legacy()), authority(), boot(10)).unwrap();
        let id = original.people[0].id.clone();
        let erased = original.prepare_forget_v2(&id).unwrap().next;
        let mut restored = erased.clone();
        restored.people.push(original.people[0].clone());
        assert_eq!(restored.validate_imports(&original), Err(Error::Invalid));
        let mut excess = erased.clone();
        excess.forgotten_import_count = MAX_PEOPLE + 1;
        assert!(excess.encode().is_err());
        let mut missing = empty();
        missing.forgotten_import_count = 1;
        assert_eq!(missing.encode(), Err(Error::Invalid));
        let mut source = erased;
        source.source_v1 = LegacySource::Sha256 { digest: [99; 32] };
        assert_eq!(
            source.validate_imports(&original),
            Err(Error::LegacyChanged)
        );
    }

    #[test]
    fn forgotten_source_ids_cannot_be_reused_by_new_pending_or_committed_people() {
        let mut generated = empty();
        let (_, id) = enroll(&mut generated, 1, 21);
        let mut value: Value = serde_json::from_slice(&legacy()).unwrap();
        value["people"][0]["id"] = id.as_str().into();
        let bytes = serde_json::to_vec(&value).unwrap();
        let f = Fixture::new();
        f.put_legacy(&bytes);
        let mut s = f.ready();
        let ask = request(s.gallery(), 1, Target::New { display_name: None });
        assert!(matches!(
            s.reserve(&ask, boot(21), 123, authority()),
            Err(Error::Identity)
        ));
        let next = s
            .forget_v2_with_fence(&id, authority(), || Some(()))
            .unwrap();
        let mut reopened = f.store();
        reopened.reconcile(next).unwrap();
        assert_eq!(reopened.gallery.forgotten_import_count, 0);
        assert!(reopened.gallery.erasure.is_none());
        let ask = request(reopened.gallery(), 1, Target::New { display_name: None });
        let binding = reopened.reserve(&ask, boot(21), 123, next).unwrap();
        let new_id = reopened.gallery.pending.as_ref().unwrap().person.clone();
        assert_ne!(
            new_id, id,
            "same entropy after forget belongs to a fresh namespace"
        );
        reopened
            .commit(&staged(binding, 8), boot(13), next)
            .unwrap();
        let mut again = f.store();
        again.reconcile(next).unwrap();
        assert!(again.gallery.people.iter().all(|p| p.id != id));
        assert!(again.gallery.people.iter().any(|p| p.id == new_id));
        assert!(
            !String::from_utf8(fs::read(f.legacy_path()).unwrap())
                .unwrap()
                .contains(id.as_str())
        );
    }

    #[test]
    fn imported_forget_formats_fail_closed_in_both_reader_directions() {
        // Historical f8ab2a610 sidecar shape: unknown fields were refused.
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct PreviousGallery {
            #[serde(rename = "version")]
            _version: Value,
            #[serde(rename = "source_v1")]
            _source_v1: Value,
            #[serde(rename = "revision")]
            _revision: Value,
            #[serde(rename = "authority")]
            _authority: Value,
            #[serde(rename = "owner")]
            _owner: Value,
            #[serde(rename = "attempt_owner")]
            _attempt_owner: Value,
            #[serde(rename = "last_attempt")]
            _last_attempt: Value,
            #[serde(rename = "scored_at_unix_s")]
            _scored_at_unix_s: Value,
            #[serde(rename = "legacy_extra")]
            _legacy_extra: Value,
            #[serde(rename = "people")]
            _people: Value,
            #[serde(rename = "forgotten_imports", default)]
            _forgotten_imports: Vec<PersonId>,
            #[serde(rename = "pending")]
            _pending: Value,
            #[serde(rename = "receipts")]
            _receipts: Value,
        }
        let original = GalleryV2::import(Some(&legacy()), authority(), boot(10)).unwrap();
        assert!(serde_json::from_slice::<PreviousGallery>(&original.encode().unwrap()).is_ok());
        let id = original.people[1].id.clone();
        assert_eq!(id.as_str(), lamp_msgs::known::person_id("Visitor"));
        let erased = original.prepare_forget_v2(&id).unwrap().next;
        let bytes = erased.encode().unwrap();
        assert!(serde_json::from_slice::<PreviousGallery>(&bytes).is_err());
        assert!(!std::str::from_utf8(&bytes).unwrap().contains(id.as_str()));
        let mut old: Value = serde_json::from_slice(&bytes).unwrap();
        old.as_object_mut()
            .unwrap()
            .remove("forgotten_import_count");
        old["forgotten_imports"] = serde_json::json!([id]);
        let old = serde_json::to_vec(&old).unwrap();
        assert!(serde_json::from_slice::<PreviousGallery>(&old).is_ok());
        assert_eq!(GalleryV2::decode(&old).unwrap_err(), Error::Encoding);
        let f = Fixture::new();
        f.put_legacy(&legacy());
        let path = sidecar_of(&f.legacy_path());
        assert!(matches!(
            private_store::replace(&path, Expected::Missing, &old, MAX_BYTES),
            WriteOutcome::Durable(_)
        ));
        assert!(matches!(
            Store::open(f.legacy_path(), authority(), boot(10)),
            Err(Error::Encoding)
        ));
        assert_eq!(fs::read(path).unwrap(), old, "no automatic migration");
    }

    #[test]
    fn privacy_forget_imported_erases_canonical_and_reopens_without_resurrection() {
        let f = Fixture::new();
        f.put_legacy(&legacy());
        let mut s = f.ready();
        let target = s.gallery.people[0].id.clone();
        let survivor = s.gallery.people[1].clone();
        let next = s
            .forget_v2_with_fence(&target, authority(), || Some(()))
            .unwrap();
        let canonical =
            GalleryV2::import(Some(&fs::read(f.legacy_path()).unwrap()), next, boot(10)).unwrap();
        assert_eq!(
            canonical.people.len(),
            1,
            "forget must erase canonical v1, not only its sidecar"
        );
        assert_eq!(canonical.people[0], survivor);
        let mut reopened = f.store();
        reopened.reconcile(next).unwrap();
        assert_eq!(reopened.gallery.people, vec![survivor]);
        assert!(
            !String::from_utf8(fs::read(f.legacy_path()).unwrap())
                .unwrap()
                .contains("Keeper")
        );
    }

    fn put_private(path: &Path, bytes: &[u8]) {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }

    #[test]
    fn privacy_v2_only_forget_preserves_imports_other_v2_and_canonical_bytes() {
        let f = Fixture::new();
        let bytes = legacy();
        f.put_legacy(&bytes);
        let mut s = f.ready();
        for (number, entropy) in [(1, 21), (2, 22)] {
            let b = s
                .reserve(
                    &request(s.gallery(), number, Target::New { display_name: None }),
                    boot(entropy),
                    123,
                    authority(),
                )
                .unwrap();
            s.commit(&staged(b, 8), boot(entropy + 10), authority())
                .unwrap();
        }
        let id = s.gallery.people[2].id.clone();
        let survivors: Vec<_> = s
            .gallery
            .people
            .iter()
            .filter(|p| p.id != id)
            .cloned()
            .collect();
        let next = s
            .forget_v2_with_fence(&id, authority(), || Some(()))
            .unwrap();
        assert_eq!(fs::read(f.legacy_path()).unwrap(), bytes);
        let mut reopened = f.store();
        reopened.reconcile(next).unwrap();
        assert_eq!(reopened.gallery.people, survivors);
        assert!(reopened.gallery.receipts.iter().all(|r| r.person != id));
        assert!(reopened.gallery.erasure.is_none());
        assert!(
            !String::from_utf8(reopened.gallery.encode().unwrap())
                .unwrap()
                .contains(id.as_str())
        );
    }

    #[test]
    fn privacy_v2_only_forget_reaches_historical_names_and_aliases() {
        let f = Fixture::new();
        f.put_legacy(&legacy());
        let mut s = f.ready();
        let binding = s
            .reserve(
                &request(
                    s.gallery(),
                    1,
                    Target::New {
                        display_name: Some(Name::new("Member").unwrap()),
                    },
                ),
                boot(21),
                123,
                authority(),
            )
            .unwrap();
        s.commit(&staged(binding, 8), boot(13), authority())
            .unwrap();
        let id = s.gallery.people[2].id.clone();
        let mut with_alias = s.gallery.clone();
        with_alias.people[2].aliases.push("OldMember".into());
        s.write(s.gallery.candidate(with_alias).unwrap(), authority())
            .unwrap();
        let aside = f.0.join(crate::who::SET_ASIDE);
        DirBuilder::new().mode(0o700).create(&aside).unwrap();
        let historical = aside.join("people-old.json");
        put_private(
            &historical,
            &serde_json::to_vec(&serde_json::json!({"people":[
                {"name":"Member","prints":[unit(30)]},
                {"name":"OldMember","prints":[unit(31)]},
                {"id":"p-0000000000000999","name":"Member","prints":[unit(32)]}
            ]}))
            .unwrap(),
        );
        let next = s
            .forget_v2_with_fence(&id, authority(), || Some(()))
            .unwrap();
        let kept: Value = serde_json::from_slice(&fs::read(historical).unwrap()).unwrap();
        assert_eq!(
            kept["people"],
            serde_json::json!([{"id":"p-0000000000000999","name":"Member","prints":[unit(32)]}])
        );
        assert_eq!(fs::read(f.legacy_path()).unwrap(), legacy());
        let mut reopened = f.store();
        reopened.reconcile(next).unwrap();
        assert_eq!(reopened.gallery.people.len(), 2);
        assert!(reopened.gallery.erasure.is_none());
    }

    #[test]
    fn privacy_ambiguous_historical_name_withholds_success_and_preserves_the_other_person() {
        let f = Fixture::new();
        f.put_legacy(&legacy());
        let mut s = f.ready();
        let binding = s
            .reserve(
                &request(
                    s.gallery(),
                    1,
                    Target::New {
                        display_name: Some(Name::new("Member").unwrap()),
                    },
                ),
                boot(21),
                123,
                authority(),
            )
            .unwrap();
        s.commit(&staged(binding, 8), boot(13), authority())
            .unwrap();
        let target = s.gallery.people[2].id.clone();
        let visitor = s.gallery.people[1].clone();
        let mut with_alias = s.gallery.clone();
        with_alias.people[2].aliases.push("Visitor".into());
        s.write(s.gallery.candidate(with_alias).unwrap(), authority())
            .unwrap();
        let aside = f.0.join(crate::who::SET_ASIDE);
        DirBuilder::new().mode(0o700).create(&aside).unwrap();
        let historical = aside.join("people-ambiguous.json");
        put_private(
            &historical,
            &serde_json::to_vec(
                &serde_json::json!({"people":[{"name":"Visitor","prints":[unit(31)]}]}),
            )
            .unwrap(),
        );
        assert_eq!(
            s.forget_v2_with_fence(&target, authority(), || Some(())),
            Err(Error::Uncertain)
        );
        assert!(!s.is_ready());
        assert!(s.gallery.erasure.is_some());
        assert_eq!(s.gallery.people[1], visitor);
        assert_eq!(
            s.inspect_target(target_of(&target), s.gallery.authority),
            Err(Error::Uncertain)
        );
        assert_eq!(fs::read(f.legacy_path()).unwrap(), legacy());
        let mut reopened = f.store();
        let next = reopened.gallery.authority;
        assert_eq!(reopened.reconcile(next), Err(Error::Uncertain));
        // Once the row is positively attributed to the surviving person it
        // can be preserved without calling an ambiguous erasure successful.
        fs::write(&historical, serde_json::to_vec(&serde_json::json!({"people":[{"id":visitor.id.as_str(),"name":"Visitor","prints":[unit(31)]}]})).unwrap()).unwrap();
        reopened.reconcile(next).unwrap();
        assert!(reopened.is_ready());
        assert_eq!(reopened.gallery.people[1], visitor);
        assert!(!fs::read(historical).unwrap().is_empty());
    }

    #[test]
    fn privacy_canonical_rewrite_pins_surviving_implicit_collision_ids() {
        let f = Fixture::new();
        let mut value: Value = serde_json::from_slice(&legacy()).unwrap();
        value["people"][0]["id"] = lamp_msgs::known::person_id("Visitor").into();
        f.put_legacy(&serde_json::to_vec(&value).unwrap());
        let mut s = f.ready();
        let id = s.gallery.people[0].id.clone();
        let other = s.gallery.people[1].clone();
        assert!(other.id.as_str().ends_with("-2"));
        let next = s
            .forget_v2_with_fence(&id, authority(), || Some(()))
            .unwrap();
        let mut reopened = f.store();
        reopened.reconcile(next).unwrap();
        assert_eq!(reopened.gallery.people, vec![other.clone()]);
        let canonical =
            GalleryV2::import(Some(&fs::read(f.legacy_path()).unwrap()), next, boot(10)).unwrap();
        assert_eq!(canonical.people, vec![other]);
        assert_eq!(canonical.legacy_extra, s.gallery.legacy_extra);
        assert_eq!(canonical.scored_at_unix_s, Some(10));
    }

    #[test]
    fn privacy_every_rename_fence_withholds_success_and_reopens_consistently() {
        // Journal, canonical, then completion. The latter two leave a durable
        // obligation, on either side of the canonical atomic rename.
        for stop in 1..=3 {
            let f = Fixture::new();
            let old = legacy();
            f.put_legacy(&old);
            let mut s = f.ready();
            let id = s.gallery.people[0].id.clone();
            let mut calls = 0;
            assert_eq!(
                s.forget_v2_with_fence(&id, authority(), || {
                    calls += 1;
                    (calls != stop).then_some(())
                }),
                Err(Error::Storage(Fault::Revoked))
            );
            assert!(!s.is_ready());
            assert_eq!(calls, stop);
            assert_eq!(fs::read(f.legacy_path()).unwrap() == old, stop < 3);
            let mut reopened = f.store();
            assert!(!reopened.is_ready());
            if stop == 1 {
                // The request never reached its durable journal.
                assert!(reopened.gallery.erasure.is_none());
                assert_eq!(reopened.gallery.people.len(), 2);
                reopened
                    .forget_v2_with_fence(&id, authority(), || Some(()))
                    .unwrap_err();
                reopened.reconcile(authority()).unwrap();
                reopened
                    .forget_v2_with_fence(&id, authority(), || Some(()))
                    .unwrap();
            } else {
                assert!(reopened.gallery.erasure.is_some());
                let current = reopened.gallery.authority;
                reopened.reconcile(current).unwrap();
            }
            assert!(reopened.is_ready());
            assert_eq!(reopened.gallery.people.len(), 1);
            assert!(reopened.gallery.erasure.is_none());
            assert!(
                !String::from_utf8(fs::read(f.legacy_path()).unwrap())
                    .unwrap()
                    .contains("Keeper")
            );
        }
    }

    #[test]
    fn privacy_set_aside_unknown_records_keep_obligation_until_searchable() {
        let f = Fixture::new();
        f.put_legacy(&legacy());
        let aside = f.0.join(crate::who::SET_ASIDE);
        DirBuilder::new().mode(0o700).create(&aside).unwrap();
        let unknown = aside.join("people-future.json");
        put_private(&unknown, b"unreadable future records");
        let pending = aside.join(crate::who::PENDING_FORGETS);
        put_private(&pending, b"existing unrelated privacy obligations");
        let mut s = f.ready();
        let id = s.gallery.people[0].id.clone();
        assert_eq!(
            s.forget_v2_with_fence(&id, authority(), || Some(())),
            Err(Error::Uncertain)
        );
        assert!(!s.is_ready());
        assert!(s.gallery.erasure.is_some());
        assert_eq!(s.gallery.people.len(), 1);
        let mut reopened = f.store();
        let next = reopened.gallery.authority;
        assert_eq!(reopened.reconcile(next), Err(Error::Uncertain));
        assert!(!reopened.is_ready());
        // A future reader/operator makes the previously unsearchable record
        // searchable. Recovery must still erase the original target there.
        let value = serde_json::json!({"version":99,"future":"keep","people":[
            {"id":id.as_str(),"name":"FormerName","prints":[unit(30)]},
            {"name":"Keeper","prints":[unit(31)]},
            {"name":"Bystander","aliases":["Keeper","Safe"],"future_person":42}
        ]});
        fs::write(&unknown, serde_json::to_vec(&value).unwrap()).unwrap();
        // Legacy set-aside rewrite crash copies hold the same privacy data.
        put_private(
            &aside.join("people-future.json.new"),
            &serde_json::to_vec(&value).unwrap(),
        );
        reopened.reconcile(next).unwrap();
        for path in [unknown, aside.join("people-future.json.new")] {
            let kept: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            assert_eq!(
                kept["people"],
                serde_json::json!([{"name":"Bystander","aliases":["Safe"],"future_person":42}])
            );
            assert_eq!(kept["future"], "keep");
        }
        assert_eq!(
            fs::read(pending).unwrap(),
            b"existing unrelated privacy obligations"
        );
        assert!(reopened.gallery.erasure.is_none());
        let bytes = reopened.gallery.encode().unwrap();
        assert!(!String::from_utf8(bytes).unwrap().contains("erasure"));
    }

    #[test]
    fn privacy_storage_errors_remain_unavailable_and_recover_without_losing_others() {
        use std::os::unix::fs::PermissionsExt;
        let f = Fixture::new();
        let old = legacy();
        f.put_legacy(&old);
        let mut s = f.ready();
        let id = s.gallery.people[0].id.clone();
        fs::set_permissions(f.legacy_path(), fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            s.forget_v2_with_fence(&id, authority(), || Some(())),
            Err(Error::Read)
        );
        assert!(!s.is_ready());
        assert_eq!(fs::read(f.legacy_path()).unwrap(), old);
        fs::set_permissions(f.legacy_path(), fs::Permissions::from_mode(0o600)).unwrap();
        s.reconcile(authority()).unwrap();
        let blocker = f.0.join("faces.json.new");
        DirBuilder::new().mode(0o700).create(&blocker).unwrap();
        assert_eq!(
            s.forget_v2_with_fence(&id, authority(), || Some(())),
            Err(Error::Storage(Fault::Cleanup))
        );
        assert!(!s.is_ready());
        assert!(s.gallery.erasure.is_some());
        fs::rename(blocker, f.0.join("unrelated-blocker-kept")).unwrap();
        let mut reopened = f.store();
        let next = reopened.gallery.authority;
        reopened.reconcile(next).unwrap();
        assert_eq!(reopened.gallery.people.len(), 1);
        assert_eq!(
            reopened.gallery.people[0]
                .display_name
                .as_ref()
                .unwrap()
                .as_str(),
            "Visitor"
        );
    }

    #[test]
    fn privacy_recovery_refuses_unrelated_canonical_or_sidecar_drift() {
        for canonical in [false, true] {
            let f = Fixture::new();
            f.put_legacy(&legacy());
            let mut s = f.ready();
            let id = s.gallery.people[0].id.clone();
            let mut calls = 0;
            s.forget_v2_with_fence(&id, authority(), || {
                calls += 1;
                (calls < 2).then_some(())
            })
            .unwrap_err();
            let path = if canonical {
                f.legacy_path()
            } else {
                sidecar_of(&f.legacy_path())
            };
            fs::write(&path, b"unrelated changed bytes").unwrap();
            let current = s.gallery.authority;
            assert!(s.reconcile(current).is_err());
            assert!(!s.is_ready());
            assert!(Store::open(f.legacy_path(), authority(), boot(10)).is_err());
            assert_eq!(fs::read(path).unwrap(), b"unrelated changed bytes");
        }
    }

    #[test]
    fn privacy_uncertain_completion_accepts_only_exact_final_gallery() {
        let f = Fixture::new();
        f.put_legacy(&legacy());
        let mut s = f.ready();
        let id = s.gallery.people[0].id.clone();
        let mut calls = 0;
        s.forget_v2_with_fence(&id, authority(), || {
            calls += 1;
            (calls < 3).then_some(())
        })
        .unwrap_err();
        let next = s.gallery.erased_gallery().unwrap();
        let bytes = next.encode().unwrap();
        let before = s.expected;
        durable_replace(&s.sidecar, before, &bytes, MAX_BYTES, || Some(())).unwrap();
        // Model a rename that landed but whose directory-sync result was lost.
        s.uncertain = Some((before, sha(&bytes)));
        s.reconcile(next.authority).unwrap();
        assert!(s.is_ready());
        assert_eq!(s.gallery, next);
    }

    #[test]
    fn privacy_forget_removes_target_aliases_without_erasing_other_people() {
        let f = Fixture::new();
        let mut value: Value = serde_json::from_slice(&legacy()).unwrap();
        value["people"][1]["aliases"] = serde_json::json!(["KEEPER", "Guest"]);
        f.put_legacy(&serde_json::to_vec(&value).unwrap());
        let aside = f.0.join(crate::who::SET_ASIDE);
        DirBuilder::new().mode(0o700).create(&aside).unwrap();
        let old = aside.join("people-old.json");
        put_private(
            &old,
            &serde_json::to_vec(&serde_json::json!({"people":[
                {"name":"KEEPER","prints":[unit(31)]},
                {"name":"Other","aliases":["Keeper","Friend"],"other":true}
            ]}))
            .unwrap(),
        );
        let mut s = f.ready();
        let id = s.gallery.people[0].id.clone();
        let mut survivor = s.gallery.people[1].clone();
        survivor.aliases = vec!["Guest".into()];
        let next = s
            .forget_v2_with_fence(&id, authority(), || Some(()))
            .unwrap();
        let mut reopened = f.store();
        reopened.reconcile(next).unwrap();
        assert_eq!(reopened.gallery.people, vec![survivor]);
        let kept: Value = serde_json::from_slice(&fs::read(old).unwrap()).unwrap();
        assert_eq!(
            kept["people"],
            serde_json::json!([{"name":"Other","aliases":["Friend"],"other":true}])
        );
    }

    #[test]
    fn privacy_forget_erases_owned_crash_copies_and_leaves_unrelated_targets() {
        fn scoped(path: &Path) -> PathBuf {
            use std::os::unix::ffi::OsStrExt;
            let digest = sha(path.file_name().unwrap().as_bytes());
            let hex: String = digest.iter().map(|n| format!("{n:02x}")).collect();
            path.with_file_name(format!(".required-face-store.scoped-{hex}-123-456"))
        }
        let f = Fixture::new();
        f.put_legacy(&legacy());
        let mut s = f.ready();
        let id = s.gallery.people[0].id.clone();
        let copies = [
            f.0.join("faces.json.new"),
            f.0.join("faces.json.repair.new"),
            scoped(&f.legacy_path()),
            scoped(&s.sidecar),
        ];
        for path in &copies {
            put_private(path, &legacy());
        }
        let unrelated = scoped(&f.0.join("unrelated.json"));
        put_private(&unrelated, b"unrelated writer state");
        s.forget_v2_with_fence(&id, authority(), || Some(()))
            .unwrap();
        assert!(copies.iter().all(|path| !path.exists()));
        assert_eq!(fs::read(unrelated).unwrap(), b"unrelated writer state");
        assert_eq!(s.gallery.people.len(), 1);
    }

    #[test]
    fn privacy_set_aside_links_are_refused_without_touching_their_targets() {
        for folder_link in [false, true] {
            let f = Fixture::new();
            f.put_legacy(&legacy());
            let other = f.0.join("other-owned-folder");
            DirBuilder::new().mode(0o700).create(&other).unwrap();
            let keep = other.join("people-keep.json");
            put_private(&keep, &legacy());
            let aside = f.0.join(crate::who::SET_ASIDE);
            if folder_link {
                std::os::unix::fs::symlink(&other, &aside).unwrap();
            } else {
                DirBuilder::new().mode(0o700).create(&aside).unwrap();
                std::os::unix::fs::symlink(&keep, aside.join("people-link.json")).unwrap();
            }
            let mut s = f.ready();
            let id = s.gallery.people[0].id.clone();
            assert!(
                s.forget_v2_with_fence(&id, authority(), || Some(()))
                    .is_err()
            );
            assert!(!s.is_ready());
            assert!(s.gallery.erasure.is_some());
            assert_eq!(fs::read(keep).unwrap(), legacy());
            let mut reopened = f.store();
            assert!(reopened.reconcile(reopened.gallery.authority).is_err());
            assert!(!reopened.is_ready());
        }
    }

    #[test]
    fn privacy_startup_finishes_pending_erasure_before_advancing_authority() {
        let f = Fixture::new();
        f.put_legacy(&legacy());
        let mut s = f.ready();
        let id = s.gallery.people[0].id.clone();
        let mut calls = 0;
        s.forget_v2_with_fence(&id, authority(), || {
            calls += 1;
            (calls < 2).then_some(())
        })
        .unwrap_err();
        let mut reopened = f.store();
        let pending = reopened.gallery.authority;
        assert_eq!(
            reopened.advance_authority_with_fence(boot(20), AuthorityCause::Restart, || None::<()>),
            Err(Error::Storage(Fault::Revoked))
        );
        assert!(!reopened.is_ready());
        let next = reopened
            .advance_authority_with_fence(boot(20), AuthorityCause::Restart, || Some(()))
            .unwrap();
        assert_eq!(next.reset_generation, pending.reset_generation);
        assert_eq!(next.privacy_epoch, pending.privacy_epoch + 1);
        assert!(reopened.is_ready());
        assert!(reopened.gallery.erasure.is_none());
        assert_eq!(reopened.gallery.people.len(), 1);
        assert_eq!(reopened.gallery.owner, boot(20));
    }

    #[test]
    fn privacy_recovery_validates_erasure_against_the_exact_original_source() {
        let f = Fixture::new();
        f.put_legacy(&legacy());
        let mut s = f.ready();
        let id = s.gallery.people[0].id.clone();
        let mut calls = 0;
        s.forget_v2_with_fence(&id, authority(), || {
            calls += 1;
            (calls < 2).then_some(())
        })
        .unwrap_err();
        // A well-shaped but inconsistent obligation must not drop name-based
        // set-aside cleanup when the original canonical record still exists.
        let mut forged = s.gallery.clone();
        forged.erasure.as_mut().unwrap().names.clear();
        durable_replace(
            &s.sidecar,
            s.expected,
            &forged.encode().unwrap(),
            MAX_BYTES,
            || Some(()),
        )
        .unwrap();
        let mut reopened = f.store();
        assert_eq!(reopened.reconcile(forged.authority), Err(Error::Invalid));
        assert!(!reopened.is_ready());
        assert_eq!(fs::read(f.legacy_path()).unwrap(), legacy());
    }

    #[test]
    fn store_forget_returns_new_authority_and_erases_current_receipt() {
        let f = Fixture::new();
        let mut s = f.ready();
        let b = s
            .reserve(
                &request(s.gallery(), 1, Target::New { display_name: None }),
                boot(21),
                123,
                authority(),
            )
            .unwrap();
        s.commit(&staged(b, 8), boot(13), authority()).unwrap();
        let id = s.gallery.people[0].id.clone();
        let new = s
            .forget_v2_with_fence(&id, authority(), || Some(()))
            .unwrap();
        assert!(s.gallery.people.is_empty());
        assert!(s.gallery.receipts.is_empty());
        assert_eq!(new.reset_generation, authority().reset_generation + 1);
        let reopened = f.store();
        assert!(reopened.gallery.people.is_empty());
        assert!(reopened.gallery.receipts.is_empty());
    }
}
