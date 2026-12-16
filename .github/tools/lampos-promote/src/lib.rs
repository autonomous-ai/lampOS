//! Byte-preserving promotion of an already signed and published build.
use pai_update::manifest::{self, Manifest};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

pub mod github;
pub mod notes;
pub const REPO: &str = "autonomous-ai/lampOS";
const REPOSITORIES: [&str; 2] = [REPO, "autonomous-ai/physical-ai"];

// Only the current workflow name is a write destination. Signed URLs can
// refer to either era, including the previous stable when promoting.
pub fn active_repo() -> &'static str {
    let name = std::env::var("GITHUB_REPOSITORY").unwrap_or_default();
    REPOSITORIES
        .into_iter()
        .find(|&repo| repo == name)
        .unwrap_or(REPO)
}

pub const STABLE: &str = "lampos-stable";
pub const CHANNEL: &str = "lamp-voice";
pub const WORKFLOW: &str = ".github/workflows/lampos-arm64.yml";
pub type Result<T> = std::result::Result<T, String>;
const MAX_ASSETS: usize = 1024;
const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;

pub fn require(ok: bool, why: &str) -> Result<()> {
    if ok { Ok(()) } else { Err(why.to_owned()) }
}
pub fn positive(text: &str) -> Result<u64> {
    require(
        !text.is_empty() && !text.starts_with('0') && text.bytes().all(|c| c.is_ascii_digit()),
        "expected a positive decimal integer",
    )?;
    let value = text
        .parse::<u64>()
        .map_err(|_| "integer exceeds u64".to_owned())?;
    require(value > 0, "integer is zero")?;
    Ok(value)
}
fn plain(name: &str) -> bool {
    name.len() <= 255
        && name
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
}
fn commit(sha: &str) -> bool {
    sha.len() == 40 && manifest::is_lower_hex(sha)
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Release {
    pub id: u64,
    pub tag_name: String,
    pub target_commitish: String,
    pub draft: bool,
    pub prerelease: bool,
    // GitHub permits null notes on unrelated releases. Selected source notes
    // still have to match the publisher's exact provenance in `notes`.
    #[serde(default, deserialize_with = "nullable_notes")]
    pub body: String,
}
fn nullable_notes<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    Option::<String>::deserialize(deserializer).map(Option::unwrap_or_default)
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Asset {
    pub id: u64,
    pub name: String,
    pub size: u64,
    pub state: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HashSize {
    pub size: u64,
    pub sha256: String,
}
#[derive(Clone, Debug, Deserialize)]
pub struct WorkflowRun {
    pub id: u64,
    pub run_attempt: u64,
    pub run_number: u64,
    pub head_sha: String,
    pub head_branch: String,
    pub path: String,
    pub event: String,
    pub status: String,
    pub conclusion: Option<String>,
    pub repository: Repository,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Repository {
    pub full_name: String,
    pub private: bool,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Job {
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
    pub run_id: u64,
    pub head_sha: String,
}
/// Operations are injected so every remote mutation and uncertain response can be tested.
pub trait Remote {
    fn repository(&mut self) -> Result<Repository>;
    /// The release named by `tag`; None when GitHub has none (404).
    fn release(&mut self, tag: &str) -> Result<Option<Release>>;
    fn tag(&mut self, name: &str) -> Result<Option<String>>;
    fn assets(&mut self, release: u64) -> Result<Vec<Asset>>;
    fn read(&mut self, asset: &Asset, most: u64) -> Result<Vec<u8>>;
    fn hash(&mut self, asset: &Asset, most: u64) -> Result<HashSize>;
    fn run(&mut self, run: u64, attempt: u64) -> Result<WorkflowRun>;
    fn jobs(&mut self, run: u64, attempt: u64) -> Result<Vec<Job>>;
    fn create(&mut self, tag: &str, sha: &str, notes: &str, name: &str, bytes: &[u8])
    -> Result<()>;
    fn upload(&mut self, tag: &str, name: &str, bytes: &[u8]) -> Result<()>;
    fn rename(&mut self, id: u64, name: &str) -> Result<Asset>;
    /// Deletes one release asset by its id; never asked again.
    fn delete(&mut self, id: u64) -> Result<()>;
}
#[derive(Clone)]
pub struct Context {
    pub sequence: u64,
    pub run: u64,
    pub attempt: u64,
    pub key: [u8; 32],
    pub rename_gate_pass: String,
    pub approved_pass: String,
}
impl Context {
    pub fn environment(sequence: &str, env: &BTreeMap<String, String>) -> Result<Self> {
        require(
            env.get("GITHUB_REPOSITORY")
                .is_some_and(|v| REPOSITORIES.contains(&v.as_str())),
            "invalid GITHUB_REPOSITORY",
        )?;
        require(
            matches!(
                env.get("GITHUB_REF").map(String::as_str),
                Some("refs/heads/lamp-voice" | "refs/heads/main")
            ),
            "invalid GITHUB_REF",
        )?;
        for (name, expected) in [
            ("GITHUB_ACTIONS", "true"),
            ("GITHUB_EVENT_NAME", "workflow_dispatch"),
            ("LAMPOS_STABLE_PROMOTION", "on"),
        ] {
            require(
                env.get(name).is_some_and(|v| v == expected),
                &format!("invalid {name}"),
            )?;
        }
        require(
            env.get("PROMOTE_FULL")
                .is_none_or(|v| v == "false" || v.is_empty()),
            "promotion cannot also be a full build",
        )?;
        let value = |name| {
            env.get(name)
                .map(String::as_str)
                .ok_or_else(|| format!("missing {name}"))
        };
        Ok(Self {
            sequence: positive(sequence)?,
            rename_gate_pass: env.get("RENAME_GATE_PASS").cloned().unwrap_or_default(),
            approved_pass: env
                .get("LAMPOS_RENAME_GATE_PASS")
                .cloned()
                .unwrap_or_default(),
            run: positive(value("GITHUB_RUN_ID")?)?,
            attempt: positive(value("GITHUB_RUN_ATTEMPT")?)?,
            key: manifest::read_public_key(value("LAMPOS_UPDATE_PUBLIC_KEY")?).map_err(|e| e.0)?,
        })
    }
}
#[derive(Debug, Serialize)]
pub struct Receipt {
    pub outcome: &'static str,
    pub sequence: u64,
    pub commit: String,
    pub source_run: u64,
    pub source_attempt: u64,
    pub promotion_run: u64,
    pub promotion_attempt: u64,
    pub previous_asset: Option<u64>,
    pub stable_asset: u64,
    pub envelope_sha256: String,
}
struct Candidate {
    release: Release,
    bytes: Vec<u8>,
    manifest: Manifest,
    run: u64,
    attempt: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Head {
    release: Release,
    asset: Asset,
    sha256: String,
    sequence: u64,
}

/// One release looked up by its tag, never the whole list: that grew past
/// 64 MiB on 5 Nov and stopped the promote.
fn lookup(remote: &mut impl Remote, tag: &str) -> Result<Option<Release>> {
    let Some(release) = remote.release(tag)? else {
        return Ok(None);
    };
    require(release.id > 0, "invalid release ID")?;
    require(release.tag_name == tag, "release answered for another tag")?;
    Ok(Some(release))
}
fn assets(remote: &mut impl Remote, release: u64) -> Result<BTreeMap<String, Asset>> {
    let entries = remote.assets(release)?;
    require(entries.len() <= MAX_ASSETS, "too many release assets")?;
    let mut names = BTreeMap::new();
    let mut ids = BTreeSet::new();
    for asset in entries {
        require(
            asset.id > 0 && ids.insert(asset.id) && plain(&asset.name) && asset.state == "uploaded",
            "invalid release asset inventory",
        )?;
        require(
            names.insert(asset.name.clone(), asset).is_none(),
            "duplicate release asset name",
        )?;
    }
    Ok(names)
}
fn read(remote: &mut impl Remote, asset: &Asset, most: u64) -> Result<Vec<u8>> {
    require(asset.size <= most, "asset exceeds its size bound")?;
    let bytes = remote.read(asset, most)?;
    require(
        bytes.len() as u64 == asset.size,
        "downloaded asset size differs",
    )?;
    Ok(bytes)
}
fn opened(bytes: &[u8], key: &[u8; 32]) -> Result<(Manifest, Vec<u8>)> {
    let (value, payload) = manifest::open(bytes, key).map_err(|e| e.0)?;
    require(value.channel == CHANNEL, "wrong signed channel")?;
    require(
        REPOSITORIES.iter().any(|repo| {
            value.files_url
                == format!(
                    "https://github.com/{repo}/releases/download/lampos-lamp-voice-{}/",
                    value.sequence
                )
        }),
        "signed payload URL is not its immutable build",
    )?;
    Ok((value, payload))
}
fn notes(release: &Release, sequence: u64) -> Result<(u64, u64)> {
    let prefix = format!(
        "Built and tested from {}; ARM64 workflow run ",
        release.target_commitish
    );
    let body = release.body.strip_suffix('\n').unwrap_or(&release.body);
    let remaining = body
        .strip_prefix(&prefix)
        .ok_or("source release lacks canonical provenance")?;
    let (run, remaining) = remaining
        .split_once(", attempt ")
        .ok_or("source run is absent")?;
    let (attempt, suffix) = remaining
        .split_once(", sequence ")
        .ok_or("source attempt is absent")?;
    require(
        suffix == format!("{sequence}."),
        "source note sequence differs",
    )?;
    Ok((positive(run)?, positive(attempt)?))
}
fn candidate(remote: &mut impl Remote, context: &Context) -> Result<Candidate> {
    let tag = format!("lampos-lamp-voice-{}", context.sequence);
    let release = lookup(remote, &tag)?.ok_or("selected published build is absent")?;
    require(
        !release.draft && release.prerelease && commit(&release.target_commitish),
        "source is not a published immutable build",
    )?;
    require(
        remote.tag(&tag)?.as_deref() == Some(&release.target_commitish),
        "source tag differs from its release commit",
    )?;
    let (run_id, attempt) = notes(&release, context.sequence)?;
    let run = remote.run(run_id, attempt)?;
    require(
        run.id == run_id
            && run.run_attempt == attempt
            && run.run_number == context.sequence
            && run.head_sha == release.target_commitish
            && matches!(run.head_branch.as_str(), "lamp-voice" | "main")
            && run.path == WORKFLOW
            && run.event == "push"
            && run.status == "completed"
            && run.conclusion.as_deref() == Some("success")
            && run.repository.full_name == active_repo()
            && !run.repository.private,
        "source workflow attempt is not a successful lamp-voice push",
    )?;
    let jobs = remote.jobs(run_id, attempt)?;
    let good = |job: &&Job| {
        job.run_id == run_id
            && job.head_sha == release.target_commitish
            && job.status == "completed"
            && job.conclusion.as_deref() == Some("success")
    };
    // A push that published the train pull request's tested build of the same
    // tree (#6556) skipped its own ARM64 jobs; its reuse job stands for them.
    // The reuse job is green on a refusal too: publish's own condition (both
    // ARM64 jobs green, or a reuse that named a run) guards what was signed.
    let reused = jobs
        .iter()
        .any(|j| j.name == "lampOS — reuse the train's tested ARM64 build" && good(&j));
    let arm: Vec<_> = jobs
        .iter()
        .filter(|j| {
            j.name
                .starts_with("lampOS — build and test on Linux ARM64 (")
                && !(reused && j.conclusion.as_deref() == Some("skipped"))
        })
        .collect();
    let publish: Vec<_> = jobs
        .iter()
        .filter(|j| j.name == "lampOS — sign and publish the tested lamp-voice artifact")
        .collect();
    require(
        // One ARM64 job per test runner: one before #6320, three on lamp-voice's push since.
        (!arm.is_empty() || reused)
            && arm.iter().all(good)
            && publish.len() == 1
            && publish.iter().all(good),
        "successful source build and publication jobs are absent",
    )?;
    let inventory = assets(remote, release.id)?;
    let envelope = inventory
        .get(manifest::ENVELOPE)
        .ok_or("source envelope is absent")?;
    let bytes = read(remote, envelope, manifest::MOST_ENVELOPE_BYTES)?;
    let (value, payload) = opened(&bytes, &context.key)?;
    require(
        value.sequence == context.sequence && value.commit == release.target_commitish,
        "source signed identity differs",
    )?;
    // Level 16 can replace its own updater before the product switch refuses.
    // Bind the protected approval to the verified payload before any stable write.
    if value.min_updater.unwrap_or_default() >= 17 {
        let pass = &context.rename_gate_pass;
        let comment = pass.strip_prefix(
            "https://github.com/autonomous-ai/physical-ai/issues/10966#issuecomment-",
        );
        require(
            comment.is_some_and(|id| positive(id).is_ok()),
            "level 17+ requires rename_gate_pass naming the PASS comment on #10966",
        )?;
        let expected = format!(
            "PASS {pass} {} {} {}",
            value.sequence,
            value.commit,
            manifest::sha256_hex(&payload)
        );
        require(
            context.approved_pass == expected,
            "rename PASS does not match the approved signed manifest",
        )?;
    }
    let raw = inventory
        .get("manifest.json")
        .ok_or("source plain manifest is absent")?;
    require(
        read(remote, raw, manifest::MOST_MANIFEST_BYTES as u64)? == payload,
        "plain manifest differs from signed bytes",
    )?;
    let mut names = BTreeSet::new();
    let mut total = 0u64;
    let declared = value
        .files
        .iter()
        .map(|f| {
            (
                f.name.clone(),
                f.size,
                f.sha256.as_str(),
                manifest::MOST_FILE_BYTES,
            )
        })
        .chain(value.units.iter().map(|u| {
            (
                u.file_name(),
                u.size,
                u.sha256.as_str(),
                manifest::MOST_UNIT_BYTES,
            )
        }));
    for (name, size, sha256, bound) in declared {
        require(
            plain(&name) && names.insert(name.clone()),
            "duplicate or unsafe declared asset",
        )?;
        total = total.checked_add(size).ok_or("payload size overflow")?;
        require(
            total <= MAX_TOTAL_BYTES,
            "declared release payload exceeds 2 GiB",
        )?;
        let asset = inventory
            .get(&name)
            .ok_or("declared payload asset is absent")?;
        require(
            asset.size == size && size <= bound,
            "declared asset size differs",
        )?;
        let actual = remote.hash(asset, bound)?;
        require(
            actual.size == size && actual.sha256 == sha256,
            "declared asset bytes differ",
        )?;
    }
    models(remote, &value, &release)?;
    Ok(Candidate {
        release,
        bytes,
        manifest: value,
        run: run_id,
        attempt,
    })
}
/// A model's URL as a release asset of this repository: its tag and name.
/// Any other place (another host or repository, a `file:///` URL, a query)
/// is not one the promotion can check, so it is none.
fn model_asset(url: &str) -> Option<(&str, &str)> {
    let rest = REPOSITORIES.iter().find_map(|repo| {
        url.strip_prefix(&format!("https://github.com/{repo}/releases/download/"))
    })?;
    let (tag, name) = rest.split_once('/')?;
    (plain(tag) && plain(name)).then_some((tag, name))
}
/// Every model the signed build lists (#5221) is an asset of a published
/// release of this repository, the source build's or another's, with the
/// size and SHA-256 the envelope signs for what its URL fetches: the
/// model's own, or its archive's when the model is a member of one (the
/// member itself is checked by the lamp once taken out). Each release is
/// looked up by its tag and each asset hashed once, the assets hashed 2 GiB
/// at most.
fn models(remote: &mut impl Remote, value: &Manifest, source: &Release) -> Result<()> {
    let mut published = BTreeMap::from([(source.tag_name.clone(), Some(source.clone()))]);
    let mut inventories: BTreeMap<u64, BTreeMap<String, Asset>> = BTreeMap::new();
    let mut hashed: BTreeMap<u64, HashSize> = BTreeMap::new();
    let mut total = 0u64;
    for model in &value.models {
        let refused = |why: &str| format!("model {}: {why}", model.path);
        let (tag, name) = model_asset(&model.url)
            .ok_or_else(|| refused("its URL is not a release asset of this repository"))?;
        let (size, sha256) = model
            .archive
            .as_ref()
            .map_or((model.bytes, &model.sha256), |a| (a.bytes, &a.sha256));
        let release = match published.entry(tag.to_owned()) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => new.insert(lookup(remote, tag)?),
        }
        .as_ref()
        .ok_or_else(|| refused("its release is absent"))?;
        require(!release.draft, &refused("its release is not published"))?;
        let inventory = match inventories.entry(release.id) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => new.insert(assets(remote, release.id)?),
        };
        let asset = inventory
            .get(name)
            .ok_or_else(|| refused("its asset is absent"))?
            .clone();
        require(
            asset.size == size && size <= manifest::MOST_FILE_BYTES,
            &refused("its asset's size differs"),
        )?;
        let actual = match hashed.entry(asset.id) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => {
                total = total.checked_add(size).ok_or("model size overflow")?;
                require(total <= MAX_TOTAL_BYTES, "declared models exceed 2 GiB")?;
                new.insert(remote.hash(&asset, manifest::MOST_FILE_BYTES)?)
            }
        };
        require(
            actual.size == size && actual.sha256 == *sha256,
            &refused("its asset's bytes differ"),
        )?;
    }
    Ok(())
}
fn head(remote: &mut impl Remote, key: &[u8; 32]) -> Result<Option<Head>> {
    let Some(release) = lookup(remote, STABLE)? else {
        require(
            remote.tag(STABLE)?.is_none(),
            "stable tag exists without a release; repair required",
        )?;
        return Ok(None);
    };
    require(
        !release.draft && release.prerelease,
        "stable is not a published prerelease",
    )?;
    let asset = assets(remote, release.id)?
        .remove(manifest::ENVELOPE)
        .ok_or("stable has no canonical envelope; repair required")?;
    let bytes = read(remote, &asset, manifest::MOST_ENVELOPE_BYTES)?;
    let (value, _) = opened(&bytes, key)?;
    Ok(Some(Head {
        release,
        asset,
        sha256: manifest::sha256_hex(&bytes),
        sequence: value.sequence,
    }))
}
fn rename(remote: &mut impl Remote, asset: &Asset, name: &str) -> Result<()> {
    let result = remote.rename(asset.id, name)?;
    require(
        result.id == asset.id
            && result.name == name
            && result.size == asset.size
            && result.state == "uploaded",
        "asset rename was not confirmed",
    )
}
fn restore(
    remote: &mut impl Remote,
    release: &Release,
    previous: Option<&Head>,
    staged: &Asset,
    staged_name: &str,
) -> Result<()> {
    let inventory = assets(remote, release.id)?;
    let canonical = inventory.get(manifest::ENVELOPE);
    if canonical.map(|a| a.id) != previous.map(|h| h.asset.id) {
        if let Some(canonical) = canonical {
            require(
                canonical.id == staged.id,
                "canonical changed outside this promotion",
            )?;
            rename(remote, staged, staged_name)?;
        }
        if let Some(previous) = previous {
            rename(remote, &previous.asset, manifest::ENVELOPE)?;
        }
    }
    let inventory = assets(remote, release.id)?;
    if let Some(previous) = previous {
        let restored = inventory
            .get(manifest::ENVELOPE)
            .ok_or("previous envelope was not restored")?;
        require(
            restored.id == previous.asset.id,
            "restored asset identity differs",
        )?;
        let bytes = read(remote, restored, manifest::MOST_ENVELOPE_BYTES)?;
        require(
            manifest::sha256_hex(&bytes) == previous.sha256,
            "restored envelope bytes differ",
        )?;
    } else {
        require(
            !inventory.contains_key(manifest::ENVELOPE),
            "initial canonical still exists",
        )?;
    }
    Ok(())
}
/// How many backups the stable release keeps, as the channel's publisher
/// does (#4161): GitHub allows at most 1000 assets on one release.
pub const KEEP_BACKUPS: usize = 20;
/// The most backups and stages one promotion deletes, oldest first.
pub const MOST_PRUNED: usize = 250;
/// The sequence in a backup's name, `lampos-manifest-previous-<seq>-<id>.json`,
/// or a stage's, `lampos-manifest-staged-<seq>-<run>-<attempt>.json`.
fn named_sequence(name: &str, prefix: &str, parts: usize) -> Option<u64> {
    let numbers: Vec<&str> = name
        .strip_prefix(prefix)?
        .strip_suffix(".json")?
        .split('-')
        .collect();
    (numbers.len() == parts
        && numbers
            .iter()
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && !n.starts_with('0')))
    .then(|| numbers[0].parse().ok())
    .flatten()
}
/// After a verified promotion to `sequence`: the backups beyond the newest
/// [`KEEP_BACKUPS`] (this promotion's own, and any of a later sequence,
/// always kept) and the stages of older sequences are deleted, oldest first
/// and [`MOST_PRUNED`] at most. The head is never among them. How many went.
fn prune(remote: &mut impl Remote, release: u64, sequence: u64) -> Result<usize> {
    let inventory = assets(remote, release)?;
    let mut older: Vec<(u64, u64)> = inventory
        .values()
        .filter_map(|a| {
            named_sequence(&a.name, "lampos-manifest-previous-", 2)
                .filter(|seq| *seq < sequence)
                .map(|seq| (seq, a.id))
        })
        .collect();
    older.sort_unstable();
    older.truncate(older.len().saturating_sub(KEEP_BACKUPS - 1));
    let mut doomed: Vec<(u64, u64)> = inventory
        .values()
        .filter_map(|a| {
            named_sequence(&a.name, "lampos-manifest-staged-", 3)
                .filter(|seq| *seq < sequence)
                .map(|seq| (seq, a.id))
        })
        .chain(older)
        .collect();
    doomed.sort_unstable();
    doomed.truncate(MOST_PRUNED);
    for (_, id) in &doomed {
        require(
            inventory.get(manifest::ENVELOPE).map(|a| a.id) != Some(*id),
            "the head is never pruned",
        )?;
        remote.delete(*id)?;
    }
    Ok(doomed.len())
}
/// No mutation occurs until the source, all payload bytes and existing head are verified.
pub fn promote(remote: &mut impl Remote, context: &Context) -> Result<Receipt> {
    let repo = remote.repository()?;
    require(
        repo.full_name == active_repo() && !repo.private,
        "wrong or inaccessible public repository",
    )?;
    let candidate = candidate(remote, context)?;
    let previous = head(remote, &context.key)?;
    let hash = manifest::sha256_hex(&candidate.bytes);
    let receipt = |outcome, stable_asset| Receipt {
        outcome,
        sequence: context.sequence,
        commit: candidate.manifest.commit.clone(),
        source_run: candidate.run,
        source_attempt: candidate.attempt,
        promotion_run: context.run,
        promotion_attempt: context.attempt,
        previous_asset: previous.as_ref().map(|h| h.asset.id),
        stable_asset,
        envelope_sha256: hash.clone(),
    };
    if let Some(old) = &previous {
        require(
            context.sequence >= old.sequence,
            "selected build is older than stable",
        )?;
        if context.sequence == old.sequence {
            require(
                hash == old.sha256,
                "same sequence has different envelope bytes",
            )?;
            return Ok(receipt("unchanged", old.asset.id));
        }
    }
    let staged_name = format!(
        "lampos-manifest-staged-{}-{}-{}.json",
        context.sequence, context.run, context.attempt
    );
    let release = if let Some(old) = &previous {
        require(
            !assets(remote, old.release.id)?.contains_key(&staged_name),
            "staged asset already exists; retry with a new attempt",
        )?;
        remote.upload(STABLE, &staged_name, &candidate.bytes)?;
        old.release.clone()
    } else {
        require(
            head(remote, &context.key)?.is_none(),
            "stable appeared before bootstrap",
        )?;
        let notes = format!(
            "Promoted unchanged from {}; source ARM64 run {}, attempt {}; promotion run {}, attempt {}.\n",
            candidate.release.tag_name,
            candidate.run,
            candidate.attempt,
            context.run,
            context.attempt
        );
        remote.create(
            STABLE,
            &candidate.manifest.commit,
            &notes,
            &staged_name,
            &candidate.bytes,
        )?;
        let made = lookup(remote, STABLE)?.ok_or("stable bootstrap was not confirmed")?;
        require(
            !made.draft && made.prerelease && made.target_commitish == candidate.manifest.commit,
            "stable bootstrap identity differs",
        )?;
        require(
            remote.tag(STABLE)?.as_deref() == Some(&candidate.manifest.commit),
            "stable bootstrap tag differs",
        )?;
        made
    };
    let inventory = assets(remote, release.id)?;
    let staged = inventory
        .get(&staged_name)
        .ok_or("staged envelope is absent")?
        .clone();
    require(
        read(remote, &staged, manifest::MOST_ENVELOPE_BYTES)? == candidate.bytes,
        "staged envelope bytes differ",
    )?;
    if previous.is_some() {
        require(
            head(remote, &context.key)? == previous,
            "stable changed before promotion",
        )?;
    } else {
        require(
            !inventory.contains_key(manifest::ENVELOPE),
            "initial stable unexpectedly has a head",
        )?;
    }
    let swap: Result<()> = (|| {
        if let Some(old) = &previous {
            let backup = format!(
                "lampos-manifest-previous-{}-{}.json",
                context.sequence, old.asset.id
            );
            require(!inventory.contains_key(&backup), "backup already exists")?;
            rename(remote, &old.asset, &backup)?;
        }
        rename(remote, &staged, manifest::ENVELOPE)?;
        let current = head(remote, &context.key)?.ok_or("promoted head is absent")?;
        require(
            current.release.id == release.id
                && current.asset.id == staged.id
                && current.sha256 == hash
                && current.sequence == context.sequence,
            "promoted head was not verified",
        )?;
        Ok(())
    })();
    if let Err(error) = swap {
        if let Err(recovery) = restore(remote, &release, previous.as_ref(), &staged, &staged_name) {
            return Err(format!(
                "promotion failed ({error}); restoration failed ({recovery}); inspect release {} and retained assets {}/{}",
                release.id,
                previous.as_ref().map_or(0, |h| h.asset.id),
                staged.id
            ));
        }
        return Err(format!(
            "promotion failed ({error}); previous canonical restored, or initial head left absent"
        ));
    }
    // The promotion stands whatever the cleanup does (#4161).
    match prune(remote, release.id, context.sequence) {
        Ok(0) => {}
        Ok(pruned) => eprintln!("lampos-promote: {pruned} old backups and stages deleted"),
        Err(why) => {
            eprintln!("lampos-promote: stable cleanup stopped, the promotion stands: {why}")
        }
    }
    Ok(receipt("promoted", staged.id))
}
