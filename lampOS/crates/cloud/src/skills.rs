//! The app's skills page (#1722, the first builder's 17:21 on mobile's
//! design): `skills.list`, every skill folder on the lamp as the running
//! `lamp-skills` loads it, each with its group, whether it can be removed or
//! turned off, and what it may use in plain words; and `skills.remove`, an
//! installed or made-here skill taken off on the person's tap, through
//! `lamp-skills`' own remove ([`remove`]), never a core one; `skills.off`
//! and `skills.on`, a skill turned off or on as the person's own choice
//! ([`turn`], #2815); and, with
//! `LAMP_SKILLS_STORE=on` too, `skills.install`, a package from the Skills
//! Store at a URL, which root's manage helper fetches, checks against the
//! Store's key and installs ([`install`]). Nothing here writes the
//! skills folder. Off unless `LAMP_SKILLS_PAGE=on`, with
//! `LAMP_CLOUD=on`; without it each kind is answered as any this lamp
//! lacks, `not on this lamp: skills.list` (`docs/cloud.md`, "The skills
//! page").
//!
//! The skills are read where `lamp-skills` reads them, its folder
//! (`/var/lib/lampOS/skills`, the product unit's `--dir`), with its own
//! loader ([`lamp_skills::load_each`]), so the page says what `lamp-skills
//! list` says: no new socket, topic or copy of the schema.
use lamp_skills::{Permissions, SkillKind};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// `on` answers `skills.list`, `skills.remove`, `skills.off` and `skills.on`, with `LAMP_CLOUD=on`. Anything else: the
/// kind is one this lamp lacks.
pub const ENVIRONMENT: &str = "LAMP_SKILLS_PAGE";

/// The reply's own version. Adding a field keeps 1; removing, renaming or
/// retyping one is 2.
pub const VERSION: u64 = 1;

/// The most skills one reply lists; the rest are counted in `left_out`, so
/// a reply stays one small MQTT message.
pub const MOST_SKILLS: usize = 64;
/// The most bytes of a title, a description and a reason a skill does not
/// load, each cut at a character's edge.
pub const TITLE_MOST: usize = 80;
pub const DESCRIPTION_MOST: usize = 1_024;
pub const WHY_MOST: usize = 300;
/// The most bytes read of a `SKILL.md` or a `skill.toml`, and of the off file.
const FILE_MOST: u64 = 64 * 1_024;

/// What a person makes on this lamp by talking to it says so in its
/// `SKILL.md` front matter, `made: here`: an owner's skill, its own group
/// ("Made on this lamp", the first builder's 17:21). Only an installable
/// skill can be one; a core skill that says it is still core.
pub const MADE_HERE: &str = "here";

/// `SKILL.md` front matter `added: file` beside `made: here`: a skill added
/// from a file in the app (`crate::upload`), listed `"uploaded": true`.
pub const ADDED_FILE: &str = "file";

/// What a skill written in the app in its person's own words says beside
/// `made: here` (`lamp_voice::made_skill::WRITTEN_MARK`, `written: app`):
/// shown as written there, never as one from the Store.
pub const WRITTEN_IN: &str = "app";

/// The privacy switch's line, beside what a camera or microphone skill may
/// use (the first builder's 17:21: "since that's what a person will ask").
pub const PRIVACY: &str = "the privacy switch stops it";

/// `on` answers `skills.install` too, with the page's two switches: a
/// package from the Skills Store put on the lamp from a URL (#1722). A
/// switch of its own, apart from the page's: listing and removing change
/// nothing that was not already on the lamp, and an install puts new code
/// there, so the page can be on while the Store, its server and its key
/// are not.
/// The manage helper checks the same switch in its own environment
/// (`lamp-skills-manage@.service`), so this is not the only gate.
pub const STORE_ENVIRONMENT: &str = lamp_skills::package::STORE_SWITCH;

/// Whether the Store's switch is on, with the page's ([`gates`]).
pub fn store_gates(cloud: Option<&str>, page: Option<&str>, store: Option<&str>) -> bool {
    gates(cloud, page) && lamp_skills::package::store_switched_on(store)
}

/// [`store_gates`] as the environment says, and the Store's own public key,
/// the build's in `folder` or else the factory's, as the manage helper
/// reads it (`lamp_skills::package::store_keys`), must be present and valid
/// before the app is offered installs. Read once, at the start: the helper
/// reads the keys again for every install, so this is only whether the app
/// is offered them.
pub fn store_on_from_environment(folder: &Path) -> bool {
    store_gates(
        std::env::var("LAMP_CLOUD").ok().as_deref(),
        std::env::var(ENVIRONMENT).ok().as_deref(),
        std::env::var(STORE_ENVIRONMENT).ok().as_deref(),
    ) && lamp_skills::package::store_keys(folder, Path::new(lamp_skills::package::STORE_KEY))
        .is_ok()
}

/// Whether the switch is on: both `LAMP_CLOUD` and `LAMP_SKILLS_PAGE` are `on`.
pub fn gates(cloud: Option<&str>, page: Option<&str>) -> bool {
    cloud == Some("on") && page == Some("on")
}

/// [`gates`] as the environment says.
pub fn on_from_environment() -> bool {
    gates(
        std::env::var("LAMP_CLOUD").ok().as_deref(),
        std::env::var(ENVIRONMENT).ok().as_deref(),
    )
}

/// Where the skills are read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    /// `lamp-skills`' folder, core and installable skills side by side.
    pub folder: PathBuf,
    /// The skills a person turned off by voice or in the app, a name a
    /// line, kept by `lamp-skills --state-dir` (#1886, #2815); a snooze is
    /// kept only in its memory, so it is never known here.
    pub off: PathBuf,
    /// The manage helper's socket, root's, which removes a skill for the
    /// page ([`lamp_skills::package::MANAGE_SOCKET`]): `lamp-cloud` never
    /// writes the folder itself.
    pub manage: PathBuf,
    /// Whether `skills.install` is answered ([`STORE_ENVIRONMENT`]).
    pub store: bool,
    /// Whether add-ons run on this lamp: lamp-skills loads a `kind =
    /// "addon"` folder only with `LAMP_ADDONS=on` in its own unit, so the
    /// page reads the same switch from its own (`docs/addons.md`), and says
    /// an add-on is off rather than show it working.
    pub addons: bool,
    /// Whether the lamp says `humans/doing_more` (tiredness, desk work and
    /// celebrating, #6543): `lamp-seen` says it only with
    /// [`SEEN_MORE_ENVIRONMENT`]`=on` in its own unit, so the page reads
    /// the same switch from its own, as [`Places::addons`] is read. On,
    /// `can` names `skills.seen_more` and a row that names the topic
    /// carries `seen_more_allowed`; off, the page is as before.
    pub seen_more: bool,
    /// The owner's desk-noticing yes's file
    /// ([`lamp_skills::DESK_NOTICING_YES`]): while it stands, the four seen
    /// reactions ([`lamp_skills::SEEN_PRODUCT`], core) carry
    /// `seen_more_allowed` true, as `lamp-skills` gives them the topic
    /// (the owner's call, 23 Nov on #7668). Read only with
    /// [`Places::seen_more`] on.
    pub desk_noticing: PathBuf,
    /// `lamp-services`' admin socket, asked once a list which services are
    /// linked, for each row's `needs_link` and the [`NEEDS_LINK_KIND`]
    /// event, with [`LINK_ENVIRONMENT`] on; none without it.
    pub link: Option<PathBuf>,
}

impl Places {
    /// The product's: the unit's `--dir`, and its `--state-dir`'s off file
    /// (`deploy/product/lamp-skills.service`, the folder #1732 shares).
    pub fn product() -> Self {
        let folder = PathBuf::from("/var/lib/lampOS/skills");
        Self {
            store: store_on_from_environment(&folder),
            folder,
            off: "/var/lib/lampos-skills-state/off".into(),
            manage: lamp_skills::package::MANAGE_SOCKET.into(),
            addons: std::env::var(lamp_skills::ADDONS_ENVIRONMENT).is_ok_and(|value| value == "on"),
            seen_more: std::env::var(SEEN_MORE_ENVIRONMENT).is_ok_and(|value| value == "on"),
            desk_noticing: lamp_skills::DESK_NOTICING_YES.into(),
            link: link_on_from(std::env::var(LINK_ENVIRONMENT).ok().as_deref())
                .then(|| crate::services::ADMIN_SOCKET.into()),
        }
    }
}

/// `lamp-seen`'s switch for tiredness, desk work and celebrating
/// (`lamp_seen::sitting::ENVIRONMENT`, #6543), read by `lamp-cloud` from
/// its own unit for [`Places::seen_more`]: `on` only.
pub const SEEN_MORE_ENVIRONMENT: &str = "LAMP_SEEN_MORE_DOINGS";

/// `on` tells the app a skill that needs a connector not linked (App
/// Only's proposal on #6059): `skills.list` rows carry `needs_link`, and an
/// install or an app make that lands one sends [`NEEDS_LINK_KIND`]. Off
/// unless set.
pub const LINK_ENVIRONMENT: &str = "LAMP_SKILL_LINK_APP";

/// Whether `value`, [`LINK_ENVIRONMENT`] as set or not, is on: `on` only.
pub fn link_on_from(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The unasked event on the lamp's account channel: `{"skill", "title",
/// "needs": [{"code", "name"}], "why": "installed" | "made"}`, codes and
/// names only.
pub const NEEDS_LINK_KIND: &str = "skills.needs_link";

/// How long a list waits for `lamp-services` to say what is linked: it
/// answers from memory, and the broker's loop waits on it.
pub const LINK_WAIT: std::time::Duration = std::time::Duration::from_secs(1);

/// The most events kept waiting for the broker; the oldest go first.
const TOLD_MOST: usize = 8;
/// The most app makes remembered as told, so a polled `skills.made` is
/// told once.
const MADE_TOLD_MOST: usize = 32;

/// Events waiting for the broker's loop ([`take_told`]).
static TOLD: Mutex<VecDeque<Value>> = Mutex::new(VecDeque::new());
/// The app makes already told, by request id.
static MADE_TOLD: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

/// The codes linked now, from `lamp-services`' admin `list` at `socket`;
/// none when it can't be told (not running, no answer in [`LINK_WAIT`]).
/// An expired link is still linked: a read renews it.
pub fn linked_codes(socket: &Path) -> Option<Vec<String>> {
    let reply = crate::services::ask(socket, &json!({"op": "list"}), LINK_WAIT).ok()?;
    Some(
        reply
            .get("connected")?
            .as_array()?
            .iter()
            .filter_map(|entry| entry.get("code")?.as_str().map(str::to_owned))
            .collect(),
    )
}

/// The services of `services` not in `linked`, `[{"code", "name"}]`, as
/// `lamp_voice::made_skill::needs_link` tells them: either Gmail code is
/// linked by the other, as `lamp-services` reads it.
pub fn needs_of(services: &[String], linked: &[String]) -> Vec<Value> {
    services
        .iter()
        .filter(|code| {
            !linked.iter().any(|linked| {
                linked == *code
                    || matches!(
                        (code.as_str(), linked.as_str()),
                        ("gmail", "gmail-app") | ("gmail-app", "gmail")
                    )
            })
        })
        .map(|code| json!({"code": code, "name": lamp_services::spoken::name(code)}))
        .collect()
}

/// [`NEEDS_LINK_KIND`]'s data, kept for the broker's loop.
fn tell(skill: &str, title: &str, needs: &Value, why: &str) {
    if let Ok(mut told) = TOLD.lock() {
        if told.len() >= TOLD_MOST {
            told.pop_front();
        }
        told.push_back(json!({"skill": skill, "title": title, "needs": needs, "why": why}));
    }
}

/// The events waiting, oldest first, for the broker's loop to send.
pub fn take_told() -> Vec<Value> {
    TOLD.lock()
        .map(|mut told| told.drain(..).collect())
        .unwrap_or_default()
}

/// An installed skill's row in `page` (an install's answer): told once,
/// `why: "installed"`, when it carries `needs_link`.
fn note_installed(page: &Value, name: &str) {
    let row = page["skills"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|row| row["name"] == name);
    if let Some(row) = row
        && row["needs_link"]
            .as_array()
            .is_some_and(|needs| !needs.is_empty())
    {
        let title = row["title"].as_str().unwrap_or(name);
        tell(name, title, &row["needs_link"], "installed");
    }
}

/// `skills.made`'s answer, `told`: a made skill that needs a service not
/// linked is told once a make, `why: "made"`, however often the app asks.
pub fn note_made(told: &Value) {
    let (Some(name), Some(id)) = (told["name"].as_str(), told["request_id"].as_str()) else {
        return;
    };
    if told["state"] == "not_kept" || told["needs_link"].as_array().is_none_or(Vec::is_empty) {
        return;
    }
    let Ok(mut made) = MADE_TOLD.lock() else {
        return;
    };
    if made.iter().any(|told| told == id) {
        return;
    }
    if made.len() >= MADE_TOLD_MOST {
        made.pop_front();
    }
    made.push_back(id.to_owned());
    drop(made);
    tell(name, name, &told["needs_link"], "made");
}

/// What the page says of an add-on while add-ons are off on this lamp.
pub const ADDONS_OFF: &str = "add-ons are off on this lamp";

/// A skill's group on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    /// Comes with the lamp, always installed, never removed.
    Core,
    /// Put on by its owner, from a folder or a package.
    Installed,
    /// Made on this lamp by its person ([`MADE_HERE`]).
    MadeHere,
    /// Pushed from a paired computer (`lamp skill push`), in the pushed
    /// folder beside the lamp's own: its `.pushed.json` says so. Not
    /// removed or turned off from the page; `camera_allowed` is the owner's
    /// yes to its seeing the picture.
    Pushed,
}

/// One thing a skill may use: a name the app keys on, and its line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Use {
    pub name: &'static str,
    pub says: &'static str,
    /// [`PRIVACY`] for what the camera or a microphone gives, else null.
    pub privacy: Option<&'static str>,
}

/// What a skill may use, by machine name, in the order the page shows it.
pub const USES: [Use; 23] = [
    use_of("speak", "speaks, or plays a short sound", false),
    use_of("light", "changes the light", false),
    use_of("body", "moves the lamp", false),
    use_of(
        "output_limits",
        "caps the light and the volume at set hours",
        false,
    ),
    use_of("messages", "sends a short message to your phone", false),
    // An add-on's only output, `propose` (lampOS/docs/addons.md): each act
    // it may propose, which the lamp's judge may drop.
    use_of(
        "propose_say",
        "suggests its own words for the lamp to say, quoted; the lamp may say no",
        false,
    ),
    use_of(
        "propose_light",
        "suggests a change of light; the lamp may say no",
        false,
    ),
    use_of(
        "propose_move",
        "suggests a small move; the lamp may say no",
        false,
    ),
    use_of(
        "propose_mood",
        "suggests a change of mood; the lamp may say no",
        false,
    ),
    use_of("camera", "uses the camera when it runs", true),
    use_of(
        "faces",
        "notices faces in front of it, with the camera",
        true,
    ),
    use_of(
        "known_faces",
        "knows whether a face is one it has met, never whose",
        true,
    ),
    use_of(
        "presence",
        "notices whether someone is at the desk, with the camera",
        true,
    ),
    // What the person at the desk was seen doing and how they sat, from
    // pictures sent to be labelled (#6543): the camera's, so private.
    use_of(
        "seen",
        "knows when you were last seen drinking, eating or stretching, and how you sat, from pictures sent to be labelled",
        true,
    ),
    // Tiredness, desk work and celebrating (#6543, `humans/doing_more`): a
    // use of its own, so a skill given `seen` never has these, and the
    // owner agrees to them only when a skill names the topic. Desk work
    // says most about a person (the first builder on #6543).
    use_of(
        "seen_more",
        "knows when you last looked tired, worked at the desk and at what, or celebrated, from pictures sent to be labelled",
        true,
    ),
    use_of("hearing", "hears what is said to it", true),
    use_of("room_sound", "hears how loud the room is", true),
    use_of("touch", "feels a touch on the lamp", false),
    use_of("air", "reads the air sensor", false),
    use_of("reminders", "knows when a reminder is due", false),
    use_of(
        "tasks",
        "knows how the work you handed over is going",
        false,
    ),
    use_of("memory", "reads what you asked it to remember", false),
    use_of("lamp_state", "knows what the lamp itself is doing", false),
];

/// The lamp's own functions by name: `[permissions] actions`, which no
/// skill names yet.
pub const ACTIONS: Use = use_of("actions", "uses the lamp's own controls", false);

const fn use_of(name: &'static str, says: &'static str, private: bool) -> Use {
    Use {
        name,
        says,
        privacy: if private { Some(PRIVACY) } else { None },
    }
}

/// The use a topic a skill reads gives, by name: the camera's, the
/// microphones', the sensors' and the parts', and `lamp_state` for any other.
fn topic_use(topic: &str) -> &'static str {
    match topic {
        "humans/faces/tracked" => "faces",
        "room/presence" | "room/activity" => "presence",
        "humans/doing" | "humans/doing_seen" | "humans/posture" => "seen",
        "humans/doing_more" => "seen_more",
        "voice/heard" | "name/heard" => "hearing",
        "ears/level" | "ears/sudden" => "room_sound",
        // A pet on the head (#3997) is a touch, as the head's others are.
        "controls/touch" | "controls/gesture" | "controls/pet" => "touch",
        "air/state" => "air",
        "schedule/due" => "reminders",
        "tasks/status" => "tasks",
        "memory/rules" => "memory",
        _ => "lamp_state",
    }
}

/// What `permissions` give, each once, in [`USES`]' order, then
/// [`ACTIONS`].
pub fn may_use(permissions: &Permissions) -> Vec<Use> {
    let mut named = BTreeSet::new();
    for (name, given) in [
        ("speak", permissions.speak),
        ("light", permissions.light),
        ("body", permissions.body),
        ("output_limits", permissions.output_limits),
        ("messages", permissions.messages),
        // `camera`, or format 1's `look`, which still gives the picture.
        ("camera", permissions.sees_picture()),
        // Format 2's `look` gives the presence topics without naming them.
        ("presence", permissions.look && permissions.format_2),
        ("known_faces", permissions.known_faces),
    ] {
        if given {
            named.insert(name);
        }
    }
    for act in &permissions.propose {
        named.insert(match act.as_str() {
            "say" => "propose_say",
            "light" => "propose_light",
            "move" => "propose_move",
            "mood" => "propose_mood",
            _ => continue,
        });
    }
    // The say grant goes only with `propose` naming `say`; either names the
    // same row, so the person reads that its words may reach the voice.
    if permissions.say.as_deref() == Some("quoted") {
        named.insert("propose_say");
    }
    // Format 2's `look` reads the presence topics without naming them: the
    // page says what they are, as for any topic.
    let presence: &[&str] = if permissions.look && permissions.format_2 {
        &lamp_skills::PRESENCE_TOPICS
    } else {
        &[]
    };
    for topic in permissions
        .topics
        .iter()
        .map(String::as_str)
        .chain(presence.iter().copied())
    {
        named.insert(topic_use(topic));
    }
    let mut uses: Vec<Use> = USES
        .iter()
        .copied()
        .filter(|known| named.contains(known.name))
        .collect();
    if !permissions.actions.is_empty() {
        uses.push(ACTIONS);
    }
    uses
}

/// One row of the page.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Listed {
    /// The folder's name, which is the skill's.
    pub name: String,
    /// `SKILL.md`'s heading, else the name.
    pub title: String,
    /// `SKILL.md`'s description; empty when it has none.
    pub description: String,
    pub group: Group,
    /// Its `skill.toml`'s version, if it says one.
    pub version: Option<String>,
    /// The SHA-256 of the package it was put on from, as the Store's
    /// catalogue names it ([`lamp_skills::package::installed_from`]); null
    /// for a core skill, one put on from a folder, or one whose folder no
    /// longer says that package's version.
    pub sha256: Option<String>,
    /// False for a core skill: it comes with the lamp.
    pub can_remove: bool,
    /// It loads and is not part of the lamp itself
    /// ([`lamp_skills::package::cannot_turn_off`]): the app may turn it
    /// off and on (`skills.off`, `skills.on`, #2815).
    pub can_turn_off: bool,
    /// When it can be turned off: true when it is off (in the off file, or
    /// shipped off and not turned on), false when it is not (it may be
    /// snoozed until the morning, which is not kept where this reads);
    /// null otherwise, or when the off file can't be read.
    pub off: Option<bool>,
    /// When it asks the camera's picture: true when it may see it (a core
    /// skill, or one the owner said yes to, `skills.camera`, kept in
    /// `lamp-skills`' `camera` beside the off file), false when not, or
    /// when that file can't be read (#3504's piece C); null when it
    /// doesn't ask the picture.
    pub camera_allowed: Option<bool>,
    /// With [`Places::seen_more`] on, when it names `humans/doing_more`
    /// (its `may_use` has `seen_more`): true when the owner said yes to it
    /// hearing that, `skills.seen_more`, kept in `lamp-skills`'
    /// `seen_more` beside the off file, false when not or when that file
    /// can't be read (#6543). A core skill too needs the yes, but the four
    /// seen reactions ([`lamp_skills::SEEN_PRODUCT`], core), which the
    /// owner's desk-noticing yes covers while it stands
    /// ([`Places::desk_noticing`]). Left out otherwise, so the page is as
    /// before with the switch off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seen_more_allowed: Option<bool>,
    /// Whether the running `lamp-skills` loads it.
    pub loads: bool,
    /// Why not, in the lamp's words, when it does not; else null.
    pub why: Option<String>,
    pub may_use: Vec<Use>,
    /// True for a skill added from a file in the app (`SKILL.md` front
    /// matter `added: file` beside `made: here`, `crate::upload`): the app
    /// labels it "Added from a file, not from the Store". Left out
    /// otherwise; such a skill is made here, never the Store's.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub uploaded: bool,
    /// Written in the app in its person's own words ([`WRITTEN_IN`]), in
    /// the "Made on this lamp" group; left out otherwise.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub written: bool,
    /// The linked services its `[permissions] services` names, by code;
    /// not said itself.
    #[serde(skip)]
    pub services: Vec<String>,
    /// Those not linked now, `[{"code", "name"}]`, with
    /// [`LINK_ENVIRONMENT`] on: the app opens that connector's Connect.
    /// Left out when all are linked, or when `lamp-services` can't say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_link: Option<Vec<Value>>,
    /// For a pushed skill only: the paired computer that pushed it, as its
    /// `.pushed.json` says (`computer` is the name the owner saw at pairing,
    /// `client` its id in `control.clients`), so the app can say where it came
    /// from and list it under that computer. Left out for every other skill.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pushed_by: Option<PushedBy>,
}

/// The computer that pushed a skill ([`Listed::pushed_by`]), or an app
/// (`crate::apps`, the row's `pushed_by`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PushedBy {
    /// Its name at pairing, at most 64 bytes.
    pub computer: String,
    /// Its id, `c_` and hex, as the door lists it.
    pub client: String,
}

/// `skills.list`'s reply: `{"version", "skills", "left_out"}`, the skills
/// by group (core, installed, made here) and by name in each.
pub fn list(places: &Places) -> Result<Value, String> {
    fs::read_dir(&places.folder).map_err(|_| "the lamp's skills can't be read now".to_owned())?;
    let off = read_off(&places.off);
    let camera = read_off(&places.off.with_file_name(lamp_skills::CAMERA_FILE));
    let mut rows: Vec<Listed> = lamp_skills::load_each(&places.folder)
        .into_iter()
        .map(|(folder, loaded)| {
            let mut listed = row(&folder, loaded, off.as_ref(), places.addons);
            listed.camera_allowed = listed
                .may_use
                .iter()
                .any(|used| used.name == "camera")
                .then(|| {
                    listed.group == Group::Core
                        || camera
                            .as_ref()
                            .is_some_and(|yes| yes.contains(&listed.name))
                });
            listed
        })
        .collect();
    // The skills a computer pushed, in their own group (never a name the
    // lamp's own folder already has: a push never takes its place).
    for listed in pushed_rows(places, off.as_ref()) {
        if !rows.iter().any(|other| other.name == listed.name) {
            rows.push(listed);
        }
    }
    // The owner's seen_more yes, only with the switch on (#6543), and the
    // desk-noticing yes's cover of the four seen reactions, as lamp-skills
    // reads both (the owner's call, 23 Nov on #7668).
    if places.seen_more {
        let yes = read_off(&places.off.with_file_name(lamp_skills::SEEN_MORE_FILE));
        let desk = lamp_skills::desk_noticing_yes(&places.desk_noticing);
        for listed in &mut rows {
            let covered = desk
                && listed.group == Group::Core
                && lamp_skills::SEEN_PRODUCT.contains(&listed.name.as_str());
            listed.seen_more_allowed = listed
                .may_use
                .iter()
                .any(|used| used.name == "seen_more")
                .then(|| covered || yes.as_ref().is_some_and(|yes| yes.contains(&listed.name)));
        }
    }
    rows.sort_by(|a, b| (a.group, &a.name).cmp(&(b.group, &b.name)));
    let left_out = rows.len().saturating_sub(MOST_SKILLS);
    rows.truncate(MOST_SKILLS);
    // What is linked, asked once a list and only when a row names a
    // service; `lamp-services` not telling leaves every `needs_link` out.
    if let Some(socket) = &places.link
        && rows.iter().any(|row| !row.services.is_empty())
        && let Some(linked) = linked_codes(socket)
    {
        for row in &mut rows {
            let needs = needs_of(&row.services, &linked);
            row.needs_link = (!needs.is_empty()).then_some(needs);
        }
    }
    Ok(json!({"version": VERSION, "skills": rows, "left_out": left_out}))
}

/// The folder pushed skills are kept in: beside the lamp's own, as the
/// product has them (`/var/lib/lampOS/skills-dev`, [`lamp_skills::PUSHED_DIR`]).
pub(crate) fn pushed_dir(places: &Places) -> PathBuf {
    places.folder.with_file_name("skills-dev")
}

/// The folder of the skill `name` and its group, as the page lists it
/// ([`list`]'s rows: the lamp's own folder first, then the pushed folder,
/// never a name the lamp's own folder already has); none when no skill has
/// the name. The one place a name becomes a folder for the reads that take
/// one (`skills.files`, `crate::skill_files`), so they and the page cannot
/// disagree.
pub(crate) fn located(places: &Places, name: &str) -> Option<(PathBuf, Group)> {
    if let Some((folder, loaded)) = lamp_skills::load_each(&places.folder)
        .into_iter()
        .find(|(folder, _)| folder.file_name().is_some_and(|file| file == name))
    {
        // A real folder only, as a pushed row is: a link in the lamp's
        // folder is no skill here, and is never read through (#8629).
        if !fs::symlink_metadata(&folder).is_ok_and(|meta| meta.is_dir()) {
            return None;
        }
        let group = row(&folder, loaded, None, places.addons).group;
        return Some((folder, group));
    }
    pushed_rows(places, None)
        .into_iter()
        .find(|row| row.name == name)
        .map(|row| (pushed_dir(places).join(name), row.group))
}

/// The rows of the skills a computer pushed, as the page lists them and as
/// `skills.share` judges them (one test for both, so the row and Share
/// cannot disagree): each a real folder holding `.pushed.json`, never a
/// link; `camera_allowed` is the owner's yes when it asks the picture.
pub(crate) fn pushed_rows(places: &Places, off: Option<&BTreeSet<String>>) -> Vec<Listed> {
    let dev = pushed_dir(places);
    if !fs::symlink_metadata(&dev).is_ok_and(|dev| dev.is_dir()) {
        return Vec::new();
    }
    let yes = lamp_skills::package::picture_yes(&dev);
    lamp_skills::load_each(&dev)
        .into_iter()
        .filter_map(|(folder, loaded)| {
            // The folder first: a link is no pushed skill, and its
            // `.pushed.json` is never read through it.
            if !fs::symlink_metadata(&folder).is_ok_and(|meta| meta.is_dir()) {
                return None;
            }
            let from = lamp_skills::package::pushed_from(&folder)?;
            Some((folder, loaded, from))
        })
        .map(|(folder, loaded, from)| {
            let mut listed = row(&folder, loaded, off, places.addons);
            listed.pushed_by = Some(PushedBy {
                computer: cut(&from.computer, 64),
                client: cut(&from.client, 64),
            });
            listed.group = Group::Pushed;
            listed.can_remove = false;
            listed.can_turn_off = false;
            listed.sha256 = None;
            listed.camera_allowed = listed
                .may_use
                .iter()
                .any(|used| used.name == "camera")
                .then(|| yes.contains(&listed.name));
            listed
        })
        .collect()
}

/// What `skills.remove` says of a `name` that is not a skill's: the name
/// is not said back, so nothing the app sent is echoed.
pub const NOT_A_NAME: &str =
    "name must be a skill's name: 1 to 64 lowercase letters, digits and hyphens";

/// `skills.remove {"name"}` (#1722): an installed or made-here skill taken
/// off the lamp, on the person's tap in the app. `lamp-cloud` talks to the
/// network, so it never writes the skills folder (the first builder's 18:33):
/// it asks the manage helper over its local socket ([`ask_helper`]), root's
/// `lamp-skills asked`, which checks the request again itself and runs
/// `lamp-skills`' own remove ([`lamp_skills::package::remove`]): renamed
/// aside under the folder's lock, gone at once for the running program, then
/// deleted. The reply is the page as it now is, [`list`]'s, read after the
/// remove. A core skill is refused, and so is a name that is not a skill's
/// (no `/`, `..`, NUL or more than 64 bytes get past
/// [`lamp_skills::package::skill_name_ok`]) or one not on the lamp, here
/// before the helper is asked and by the helper again.
pub fn remove(places: &Places, data: &Value) -> Result<Value, String> {
    let name = data
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| lamp_skills::package::skill_name_ok(name))
        .ok_or(NOT_A_NAME)?;
    fs::read_dir(&places.folder).map_err(|_| "the lamp's skills can't be read now".to_owned())?;
    let (folder, loaded) = lamp_skills::load_each(&places.folder)
        .into_iter()
        .find(|(folder, _)| folder.file_name() == Some(std::ffi::OsStr::new(name)))
        .ok_or_else(|| format!("no skill {name} on this lamp"))?;
    if row(&folder, loaded, None, places.addons).group == Group::Core {
        return Err(format!(
            "{name} is a core skill: it comes with the lamp, so it can't be removed"
        ));
    }
    let page = changed(
        places,
        "skills.remove",
        &json!({ "remove": name }),
        ASK_TIMEOUT,
    )?;
    // Told to the voice: a first-run line still waiting for it is never
    // said (`store/removed`, #9027).
    if let Some(event) =
        crate::installed::of_removed(lamp_msgs::installed::SKILL, name, lamp_ipc::monotonic_us())
    {
        crate::installed::tell_removed(&event);
    }
    Ok(page)
}

/// `skills.off {"name"}` and `skills.on {"name"}` (#2815): a skill turned
/// off or on on the person's tap in the app, kept as their own choice
/// where a `[stop]`'s off is (`--state-dir`'s `off`), so a round and a
/// restart keep it. As a remove, asked of the manage helper, which turns
/// it ([`lamp_skills::package::turn`]) and refuses one that is part of
/// the lamp itself with why ([`lamp_skills::package::cannot_turn_off`]),
/// or a core skill shipped off turned on in its file and kept in `on`
/// (#2585). The reply is the page as it now is, [`list`]'s.
pub fn turn(places: &Places, data: &Value, off: bool) -> Result<Value, String> {
    let name = data
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| lamp_skills::package::skill_name_ok(name))
        .ok_or(NOT_A_NAME)?;
    let (kind, way) = if off {
        ("skills.off", "off")
    } else {
        ("skills.on", "on")
    };
    changed(places, kind, &json!({ way: name }), ASK_TIMEOUT)
}

/// `skills.camera {"name", "allow"}` (#3504's piece C): the owner's yes to
/// the skill seeing the camera's picture, given (`allow` true) or taken
/// back, on their tap past the app's warning. As off and on, asked of the
/// manage helper, which keeps it in `lamp-skills`' `camera`
/// ([`lamp_skills::package::camera`]); the name need not be on the lamp
/// yet, as a Store package that asks the camera installs only once it is
/// given. The reply is the page as it now is, [`list`]'s, with
/// `"camera": {"name", "allowed"}`: what the helper kept for that name,
/// on the lamp or not (#4099).
pub fn camera(places: &Places, data: &Value) -> Result<Value, String> {
    let name = data
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| lamp_skills::package::skill_name_ok(name))
        .ok_or(NOT_A_NAME)?;
    let allow = data
        .get("allow")
        .and_then(Value::as_bool)
        .ok_or("allow must be true or false")?;
    let way = if allow { "camera" } else { "camera_off" };
    let mut page = changed(places, "skills.camera", &json!({ way: name }), ASK_TIMEOUT)?;
    // What the helper kept, read back from its one file, so a yes given
    // before the install reads back with no row for it (#4099); null only
    // when the file can't be read now.
    let kept = lamp_skills::read_names(&places.off.with_file_name(lamp_skills::CAMERA_FILE))
        .ok()
        .map(|yes| yes.contains(name));
    page["camera"] = json!({"name": name, "allowed": kept});
    Ok(page)
}

/// `skills.seen_more {"name", "allow"}` (#6543): the owner's yes to the
/// skill hearing `humans/doing_more` (when they last looked tired, worked
/// at the desk and at what, or celebrated), given (`allow` true) or taken
/// back, as [`camera`] gives the camera's: asked of the manage helper,
/// which keeps it in `lamp-skills`' `seen_more`
/// ([`lamp_skills::package::seen_more`]); the name need not be on the
/// lamp yet. Answered only with [`Places::seen_more`] on. The reply is the
/// page as it now is, [`list`]'s, with `"seen_more": {"name", "allowed"}`:
/// what the helper kept for that name.
pub fn seen_more(places: &Places, data: &Value) -> Result<Value, String> {
    let name = data
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| lamp_skills::package::skill_name_ok(name))
        .ok_or(NOT_A_NAME)?;
    let allow = data
        .get("allow")
        .and_then(Value::as_bool)
        .ok_or("allow must be true or false")?;
    let way = if allow { "seen_more" } else { "seen_more_off" };
    let mut page = changed(
        places,
        "skills.seen_more",
        &json!({ way: name }),
        ASK_TIMEOUT,
    )?;
    let kept = lamp_skills::read_names(&places.off.with_file_name(lamp_skills::SEEN_MORE_FILE))
        .ok()
        .map(|yes| yes.contains(name));
    page["seen_more"] = json!({"name": name, "allowed": kept});
    Ok(page)
}

/// `request` asked of the manage helper for the app's `kind`, waiting at
/// most `within`: the page as it now is, or why not in one line.
fn changed(
    places: &Places,
    kind: &str,
    request: &Value,
    within: std::time::Duration,
) -> Result<Value, String> {
    changed_said(places, kind, request, within).map(|(_, page)| page)
}

/// [`changed`], with what the helper said it did.
fn changed_said(
    places: &Places,
    kind: &str,
    request: &Value,
    within: std::time::Duration,
) -> Result<(String, Value), String> {
    let said = match ask_helper(&places.manage, request, within) {
        Ok(said) => {
            eprintln!("lamp-cloud: {kind} from the app: {said}");
            said
        }
        Err(Asked::Refused(why)) => {
            eprintln!("lamp-cloud: {kind} from the app refused: {why}");
            return Err(cut(&one_line(&why), WHY_MOST));
        }
        Err(Asked::Unanswered(error)) => {
            eprintln!("lamp-cloud: {kind}: the manage helper did not answer: {error}");
            return Err(NOT_CHANGED.to_owned());
        }
    };
    list(places).map(|page| (said, page))
}

/// What the app is told when the manage helper can't be reached or does
/// not answer: the helper's own words when another run holds the folder.
pub const NOT_CHANGED: &str = lamp_skills::package::BUSY;

/// The longest `skills.remove` waits for the manage helper's answer: a
/// remove takes milliseconds, but it waits for the folder's lock while an
/// install by hand runs. The helper waits for that lock at most
/// [`lamp_skills::package::ASKED_LOCK_WAIT`], under this, then refuses with
/// nothing done, so no remove is finished after `lamp-cloud` gave up.
pub const ASK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
const _: () = assert!(lamp_skills::package::ASKED_LOCK_WAIT.as_millis() < ASK_TIMEOUT.as_millis());

/// The longest `skills.install` waits for the manage helper's answer: its
/// fetch's own bound ([`lamp_skills::package::FETCH_WITHIN`], 25 s), and
/// time for the checks, the folder's lock (waited for at most
/// [`lamp_skills::package::ASKED_LOCK_WAIT`], 4 s, then refused busy) and
/// the install. `lamp-cloud`
/// answers one command at a time, so its other commands wait as long; the
/// broker's keepalive (60 s, a link lost at about 90 s) outlasts it.
pub const INSTALL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(40);
const _: () = assert!(
    lamp_skills::package::FETCH_WITHIN.as_millis()
        + lamp_skills::package::ASKED_LOCK_WAIT.as_millis()
        < INSTALL_TIMEOUT.as_millis()
);

/// What `skills.install` says when the Store's switch is off and the
/// page's is on: the kind is one this lamp lacks.
pub fn store_off() -> String {
    lamp_skills::package::STORE_OFF.to_owned()
}

/// `skills.install {"url", "sha256", "name", "version"}` (#1722), all but
/// `url` optional: the Skills Store catalogue's entry for a package (the
/// first builder's 22:23), put on the lamp on the person's tap in the app.
/// `lamp-cloud` checks the request's shape (an https URL, a SHA-256 as 64
/// lowercase hex, a skill's name, `MAJOR.MINOR.PATCH`) so the app is told
/// plainly, and passes it on: root's
/// manage helper fetches the package itself, checks it again and installs
/// it only when it is signed with the Store's key, never a core
/// skill or one with a core skill's name
/// ([`lamp_skills::package::install_from_url`]). `lamp-cloud` writes nothing
/// and fetches nothing. The reply is the page as it now is, [`list`]'s.
pub fn install(places: &Places, data: &Value) -> Result<Value, String> {
    if !places.store {
        return Err(store_off());
    }
    let text = |key: &str| match data.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.as_str())),
        Some(_) => Err(format!("{key} must be a string")),
    };
    let asked = lamp_skills::package::Asked {
        url: data
            .get("url")
            .and_then(Value::as_str)
            .ok_or(lamp_skills::package::NOT_A_STORE_URL)?,
        sha256: text("sha256")?,
        name: text("name")?,
        version: text("version")?,
    };
    if let Some(why) = asked.refused() {
        return Err(why.to_owned());
    }
    let (said, page) = changed_said(places, "skills.install", &asked.request(), INSTALL_TIMEOUT)?;
    // A new skill, not one replaced (an update), is told to the voice
    // (`store/installed`, #7814): it may have a first-run line to say.
    if let Some(event) = installed_event(&said, &page, &places.folder, lamp_ipc::monotonic_us()) {
        crate::installed::tell(&event);
    }
    // The skill put on, by the entry's name or the helper's "installed
    // NAME" / "replaced NAME": told to the app when it needs a connector.
    if places.link.is_some()
        && let Some(name) = asked.name.map(str::to_owned).or_else(|| {
            let mut words = said.split_whitespace();
            matches!(words.next(), Some("installed" | "replaced"))
                .then(|| words.next().map(str::to_owned))
                .flatten()
        })
    {
        note_installed(&page, &name);
    }
    Ok(page)
}

/// The install the helper's `said` tells, as `store/installed` has it: only
/// "installed NAME", a skill new to the lamp; "replaced NAME" is an update,
/// and says nothing. Its title is the page's row's, its first-run line the
/// installed `skill.toml`'s ([`lamp_skills::first_run_of`]).
pub fn installed_event(
    said: &str,
    page: &Value,
    folder: &Path,
    finished_us: u64,
) -> Option<lamp_msgs::Installed> {
    let mut words = said.split_whitespace();
    if words.next() != Some("installed") {
        return None;
    }
    let name = words.next()?;
    let title = page["skills"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|row| row["name"] == name)
        .and_then(|row| row["title"].as_str())
        .unwrap_or(name);
    let dir = folder.join(name);
    let description = std::fs::read_to_string(dir.join("SKILL.md"))
        .ok()
        .and_then(|card| front_field(&card, "description"));
    crate::installed::of_skill(
        name,
        title,
        lamp_skills::first_run_of(&dir),
        description.as_deref(),
        lamp_skills::runs_on_its_own(&dir),
        finished_us,
    )
}

/// Why the manage helper did not remove or install a skill.
enum Asked {
    /// It answered no, and why.
    Refused(String),
    /// It could not be asked, or its answer did not come or was not one.
    Unanswered(String),
}

/// `request`, `{"remove": NAME}` or `{"install": {...}}`, asked of the
/// manage helper at `socket`, one line each way, waiting at most `within`
/// ([`lamp_skills::package::asked`]): what it did, or why not. The helper
/// is root's and owns the folder; `lamp-cloud` writes nothing there.
fn ask_helper(
    socket: &Path,
    request: &Value,
    within: std::time::Duration,
) -> Result<String, Asked> {
    use std::io::{BufRead, Write};
    let unanswered = |error: std::io::Error| Asked::Unanswered(error.to_string());
    let stream = std::os::unix::net::UnixStream::connect(socket).map_err(unanswered)?;
    stream.set_read_timeout(Some(within)).map_err(unanswered)?;
    stream
        .set_write_timeout(Some(ASK_TIMEOUT))
        .map_err(unanswered)?;
    writeln!(&stream, "{request}").map_err(unanswered)?;
    let mut line = String::new();
    std::io::BufReader::new((&stream).take(lamp_skills::package::ASKED_MOST))
        .read_line(&mut line)
        .map_err(unanswered)?;
    let answer: Value = serde_json::from_str(line.trim_end())
        .map_err(|_| Asked::Unanswered(format!("not an answer: {:?}", cut(&line, 200))))?;
    match (answer["done"].as_str(), answer["refused"].as_str()) {
        (Some(said), None) => Ok(said.to_owned()),
        (None, Some(why)) => Err(Asked::Refused(why.to_owned())),
        _ => Err(Asked::Unanswered(format!("not an answer: {answer}"))),
    }
}

/// The person's no to reports: the skills' run totals and the voice's
/// made-skill counts deleted by the manage helper, which owns both
/// (`{"forget_counts": {}}`, [`lamp_skills::package::asked`]). True once it
/// says done; why not goes to the journal, and it is asked again later.
pub fn forget_counts(socket: &Path) -> bool {
    match ask_helper(socket, &json!({"forget_counts": {}}), ASK_TIMEOUT) {
        Ok(_) => true,
        Err(Asked::Refused(why) | Asked::Unanswered(why)) => {
            eprintln!("lamp-cloud: the skills' counts not deleted yet: {why}");
            false
        }
    }
}

/// A folder as the page shows it, loaded or not.
fn row(
    folder: &Path,
    loaded: Result<lamp_skills::Skill, String>,
    off: Option<&BTreeSet<String>>,
    addons: bool,
) -> Listed {
    let name = folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let card = read_small(&folder.join("SKILL.md")).unwrap_or_default();
    let toml = read_small(&folder.join("skill.toml"))
        .and_then(|text| text.parse::<toml::Table>().ok())
        .unwrap_or_default();
    // Shipped off and not turned on: off as the page shows it.
    let mut disabled = false;
    let (kind, version, permissions, description, why) = match loaded {
        Ok(skill) => {
            disabled = !skill.enabled;
            (
                skill.kind,
                skill.version,
                skill.permissions,
                skill.description,
                None,
            )
        }
        // What a folder that does not load says of itself, read on its own,
        // as `lamp-skills list` does.
        Err(why) => (
            SkillKind::read(toml.get("kind").and_then(toml::Value::as_str)).unwrap_or_default(),
            toml.get("version")
                .and_then(toml::Value::as_str)
                .map(str::to_owned),
            toml.get("permissions")
                .cloned()
                .and_then(|table| table.try_into::<Permissions>().ok())
                // Its format is the file's, not the table's: a format 2
                // `look` is presence even when the skill doesn't load.
                .map(|mut permissions| {
                    permissions.format_2 =
                        toml.get("format").and_then(toml::Value::as_integer) == Some(2);
                    permissions
                })
                .unwrap_or_default(),
            front_field(&card, "description").unwrap_or_default(),
            Some(cut(&one_line(&why), WHY_MOST)),
        ),
    };
    // An add-on that loads is still not run without the switch: said so.
    let why = why.or_else(|| (kind == SkillKind::Addon && !addons).then(|| ADDONS_OFF.to_owned()));
    let loads = why.is_none();
    let group = match kind {
        SkillKind::Core => Group::Core,
        SkillKind::Installable if front_field(&card, "made").as_deref() == Some(MADE_HERE) => {
            Group::MadeHere
        }
        // A partner's add-on is put on and taken off as an installed skill is:
        // the app's groups stay as they are (docs/addons.md).
        SkillKind::Installable | SkillKind::Addon => Group::Installed,
    };
    let can_turn_off =
        loads && lamp_skills::package::cannot_turn_off(&name, &permissions).is_none();
    let uploaded =
        group == Group::MadeHere && front_field(&card, "added").as_deref() == Some(ADDED_FILE);
    let written =
        group == Group::MadeHere && front_field(&card, "written").as_deref() == Some(WRITTEN_IN);
    Listed {
        title: heading(&card).unwrap_or_else(|| name.clone()),
        description: cut(&description, DESCRIPTION_MOST),
        group,
        version: version.map(|version| cut(&version, 32)),
        sha256: lamp_skills::package::installed_from(folder).map(|installed| installed.sha256),
        can_remove: kind != SkillKind::Core,
        can_turn_off,
        off: can_turn_off
            .then(|| off.map(|off| disabled || off.contains(&name)))
            .flatten(),
        camera_allowed: None,
        seen_more_allowed: None,
        loads,
        why,
        may_use: may_use(&permissions),
        uploaded,
        written,
        services: permissions.services.keys().cloned().collect(),
        needs_link: None,
        pushed_by: None,
        name,
    }
}

/// A file of at most [`FILE_MOST`] bytes, or nothing.
fn read_small(path: &Path) -> Option<String> {
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(FILE_MOST)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

/// The off file's names; an empty set when there is none (nothing is off),
/// and nothing when it can't be read.
pub(crate) fn read_off(path: &Path) -> Option<BTreeSet<String>> {
    match fs::metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(BTreeSet::new()),
        Err(_) => None,
        Ok(_) => read_small(path).map(|text| {
            text.lines()
                .map(str::trim)
                .filter(|line| lamp_skills::package::skill_name_ok(line))
                .map(str::to_owned)
                .collect()
        }),
    }
}

/// A field of `SKILL.md`'s front matter, as `lamp-skills` reads its name
/// and description.
fn front_field(card: &str, key: &str) -> Option<String> {
    let front = card.strip_prefix("---\n")?.split_once("\n---")?.0;
    front
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// `SKILL.md`'s first `# ` heading after its front matter.
fn heading(card: &str) -> Option<String> {
    let body = card
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---"))
        .map_or(card, |(_, body)| body);
    body.lines()
        .find_map(|line| line.strip_prefix("# "))
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(|title| cut(title, TITLE_MOST))
}

/// `text` on one line: each run of white space one space.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` cut to at most `most` bytes, at a character's edge.
pub(crate) fn cut(text: &str, most: usize) -> String {
    if text.len() <= most {
        return text.to_owned();
    }
    let mut end = most;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The off file as earlier builds of lamp-skills kept it (its
    /// `tests/fixtures/stores/`): lamp-cloud reads the same skills off.
    #[test]
    fn each_kept_off_file_reads_the_same_skills_off() {
        let kept: [(&str, &str); 1] = [(
            "2026-10-22",
            include_str!("../../skills/tests/fixtures/stores/off-2026-10-22"),
        )];
        for (day, text) in kept {
            let places = places(&format!("kept-off-{day}"));
            fs::write(&places.off, text).unwrap();
            assert_eq!(
                read_off(&places.off),
                Some(BTreeSet::from(["sip".to_owned()])),
                "{day}"
            );
        }
    }

    /// A skills folder of its own, and an off file beside it.
    pub fn places(name: &str) -> Places {
        let root = PathBuf::from(format!("/tmp/lcsk-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("skills")).unwrap();
        Places {
            folder: root.join("skills"),
            off: root.join("off"),
            manage: root.join("m.sock"),
            store: true,
            addons: false,
            seen_more: false,
            desk_noticing: root.join("seen-activity.json"),
            link: None,
        }
    }

    /// The manage helper on `places.manage`, a real Unix socket on a short
    /// `/tmp` path: each connection answered by `lamp_skills::package::asked`
    /// over the folder, as systemd's `Accept=yes` hands one to `lamp-skills
    /// asked`, with the lamp's wait for the folder. Only the process
    /// starting differs.
    pub fn helper(places: &Places) {
        helper_waiting(places, lamp_skills::package::ASKED_LOCK_WAIT);
    }

    /// [`helper`], waiting at most `lock_wait` for the folder, in place of
    /// any helper there before.
    pub fn helper_waiting(places: &Places, lock_wait: std::time::Duration) {
        let _ = fs::remove_file(&places.manage);
        let listener = std::os::unix::net::UnixListener::bind(&places.manage).unwrap();
        let folder = places.folder.clone();
        // Where the running program keeps `off`, the off file's folder.
        let state = places.off.parent().unwrap().to_path_buf();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = lamp_skills::package::asked(
                    &folder,
                    &folder.join("no-made"),
                    &state,
                    lock_wait,
                    None,
                    None,
                    &stream,
                    &stream,
                );
            }
        });
    }

    /// A skill that loads: a tool started only when asked, with `toml` for
    /// its kind, version, permissions and anything more, and `front` added
    /// to its front matter.
    pub fn skill(places: &Places, name: &str, title: &str, front: &str, toml: &str) {
        let dir = places.folder.join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!(
                "---\nname: {name}\ndescription: What {name} does.\n{front}---\n\n# {title}\n\nMore.\n"
            ),
        )
        .unwrap();
        fs::write(
            dir.join("skill.toml"),
            format!(
                "tool = \"{}\"\n{toml}\n\n[[do]]\nbody = {{ gesture = \"stretching\" }}\n",
                name.replace('-', "_")
            ),
        )
        .unwrap();
    }

    fn listed(places: &Places) -> Vec<Value> {
        list(places).unwrap()["skills"]
            .as_array()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn the_reply_lists_each_skill_with_its_group_and_what_it_may_use() {
        let places = places("shape");
        skill(
            &places,
            "stretch",
            "Stretch break",
            "",
            "kind = \"core\"\nversion = \"1.0.0\"\n[permissions]\nbody = true",
        );
        let reply = list(&places).unwrap();
        assert_eq!(reply["version"], 1);
        assert_eq!(reply["left_out"], 0);
        assert_eq!(
            reply["skills"],
            json!([{
                "name": "stretch",
                "title": "Stretch break",
                "description": "What stretch does.",
                "group": "core",
                "version": "1.0.0",
                "sha256": null,
                "can_remove": false,
                "can_turn_off": true,
                "off": false,
                "camera_allowed": null,
                "loads": true,
                "why": null,
                "may_use": [{"name": "body", "says": "moves the lamp", "privacy": null}],
            }])
        );
    }

    #[test]
    fn a_linked_folder_in_the_pushed_folder_is_not_listed_and_its_pushed_by_is_not_read() {
        let places = places("pushed-link");
        let dev = places.folder.with_file_name("skills-dev");
        let pushed_places = Places {
            folder: dev.clone(),
            ..places.clone()
        };
        // A real pushed skill, and a link beside it to a folder elsewhere that
        // holds a complete skill and a `.pushed.json` naming another computer.
        skill(
            &pushed_places,
            "wave",
            "wave",
            "",
            "kind = \"installable\"\nversion = \"0.1.0\"\n[permissions]\nbody = true",
        );
        fs::write(
            dev.join("wave").join(".pushed.json"),
            r#"{"computer":"laptop","client":"c_1","sha256":"ab","at_unix_ms":1}"#,
        )
        .unwrap();
        let outside = places.folder.with_file_name("outside-link");
        fs::create_dir_all(&outside).unwrap();
        fs::copy(dev.join("wave/SKILL.md"), outside.join("SKILL.md")).unwrap();
        fs::copy(dev.join("wave/skill.toml"), outside.join("skill.toml")).unwrap();
        fs::write(
            outside.join(".pushed.json"),
            r#"{"computer":"stranger","client":"c_link","sha256":"cd","at_unix_ms":2}"#,
        )
        .unwrap();
        std::os::unix::fs::symlink(&outside, dev.join("linked")).unwrap();
        let rows = listed(&places);
        assert!(rows.iter().all(|row| row["name"] != "linked"));
        assert!(
            rows.iter().all(|row| row["pushed_by"]["client"] != "c_link"
                && row["pushed_by"]["computer"] != "stranger"),
            "the link's .pushed.json must not be read: {rows:?}"
        );
        let wave = rows.iter().find(|row| row["name"] == "wave").unwrap();
        assert_eq!(
            wave["pushed_by"],
            json!({"computer": "laptop", "client": "c_1"})
        );
    }

    #[test]
    fn a_pushed_skill_is_listed_in_its_own_group_with_the_owners_yes_for_the_picture() {
        let places = places("pushed-list");
        skill(
            &places,
            "water",
            "Water",
            "made: here\n",
            "kind = \"installable\"\nversion = \"1.0.0\"\n[permissions]\nbody = true",
        );
        let dev = places.folder.with_file_name("skills-dev");
        let pushed_places = Places {
            folder: dev.clone(),
            ..places.clone()
        };
        for (name, toml) in [
            (
                "wave",
                "kind = \"installable\"\nversion = \"0.1.0\"\n[permissions]\nbody = true",
            ),
            (
                "watch",
                "format = 2\nkind = \"installable\"\nversion = \"0.1.0\"\n[permissions]\nbody = true\ncamera = true",
            ),
        ] {
            skill(&pushed_places, name, name, "", toml);
            fs::write(
                dev.join(name).join(".pushed.json"),
                r#"{"computer":"laptop","client":"c_1","sha256":"ab","at_unix_ms":1}"#,
            )
            .unwrap();
        }
        // A folder with no `.pushed.json` in the pushed folder is no pushed
        // skill, and a link to a folder elsewhere is not listed.
        skill(
            &pushed_places,
            "stray",
            "Stray",
            "",
            "kind = \"installable\"\n[permissions]\nbody = true",
        );
        let outside = places.folder.with_file_name("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::copy(dev.join("wave/SKILL.md"), outside.join("SKILL.md")).unwrap();
        fs::copy(dev.join("wave/skill.toml"), outside.join("skill.toml")).unwrap();
        fs::copy(dev.join("wave/.pushed.json"), outside.join(".pushed.json")).unwrap();
        std::os::unix::fs::symlink(&outside, dev.join("linked")).unwrap();
        let rows = listed(&places);
        let of = |name: &str| rows.iter().find(|row| row["name"] == name).cloned();
        assert_eq!(of("water").unwrap()["group"], "made_here");
        // Only a pushed row says which computer pushed it.
        assert!(of("water").unwrap().get("pushed_by").is_none());
        let wave = of("wave").unwrap();
        assert_eq!(wave["group"], "pushed");
        for name in ["wave", "watch"] {
            assert_eq!(
                of(name).unwrap()["pushed_by"],
                json!({"computer": "laptop", "client": "c_1"})
            );
        }
        // A computer's name is cut at 64 bytes, as the row's other free text is.
        fs::write(
            dev.join("wave").join(".pushed.json"),
            format!(
                r#"{{"computer":"{}","client":"c_2","sha256":"ab","at_unix_ms":1}}"#,
                "x".repeat(100)
            ),
        )
        .unwrap();
        let longer = listed(&places);
        let long = longer.iter().find(|row| row["name"] == "wave").unwrap();
        assert_eq!(long["pushed_by"]["computer"], "x".repeat(64));
        assert_eq!(long["pushed_by"]["client"], "c_2");
        fs::write(
            dev.join("wave").join(".pushed.json"),
            r#"{"computer":"laptop","client":"c_1","sha256":"ab","at_unix_ms":1}"#,
        )
        .unwrap();
        assert_eq!(
            (
                &wave["can_remove"],
                &wave["can_turn_off"],
                &wave["loads"],
                &wave["camera_allowed"]
            ),
            (&json!(false), &json!(false), &json!(true), &json!(null))
        );
        // It asks the picture and the owner has not said yes: false; with
        // their yes for these bytes: true.
        assert_eq!(of("watch").unwrap()["camera_allowed"], false);
        fs::write(
            dev.join(".yes.json"),
            r#"[{"name":"watch","client":"c_1","sha256":"ab"}]"#,
        )
        .unwrap();
        assert_eq!(
            listed(&places)
                .iter()
                .find(|row| row["name"] == "watch")
                .unwrap()["camera_allowed"],
            true
        );
        assert!(of("stray").is_none() && of("linked").is_none());
        // Pushed come after the made-here ones.
        let groups: Vec<_> = rows
            .iter()
            .map(|row| row["group"].as_str().unwrap())
            .collect();
        assert_eq!(groups, ["made_here", "pushed", "pushed"]);
    }

    #[test]
    fn a_new_skill_from_the_store_is_told_and_a_replaced_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("gym-tips");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("skill.toml"),
            "version = \"1.0.0\"\n[first_run]\nsay = \"Gym tips are ready. Want one now?\"\n",
        )
        .unwrap();
        let page = json!({"skills": [{"name": "gym-tips", "title": "Gym tips"}]});
        let event = installed_event("installed gym-tips", &page, dir.path(), 5).unwrap();
        assert_eq!(
            (event.item.as_str(), event.title.as_str(), event.by.as_str()),
            ("skill", "Gym tips", "owner")
        );
        assert_eq!(event.line(), "Gym tips are ready. Want one now?");
        assert!(installed_event("replaced gym-tips", &page, dir.path(), 5).is_none());
        let plain = installed_event("installed other", &json!({}), dir.path(), 5).unwrap();
        assert_eq!(plain.line(), "other is ready. Want to try it now?");
    }

    /// The owner on #9027: a skill's install carries the first sentence of
    /// its `SKILL.md` description as what it does; one with a trigger runs
    /// on its own, says it is on and asks nothing, unless `[first_run] ask`
    /// says otherwise.
    #[test]
    fn a_skills_install_says_what_it_does_and_whether_it_runs_on_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, toml: &str, description: &str| {
            let folder = dir.path().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("skill.toml"), toml).unwrap();
            std::fs::write(
                folder.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: {description}\n---\n# {name}\n"),
            )
            .unwrap();
        };
        let page = json!({"skills": [
            {"name": "posture-check", "title": "Posture Check"},
            {"name": "focus-tips", "title": "Focus tips"},
            {"name": "asked-posture", "title": "Posture Check"},
        ]});
        write(
            "posture-check",
            "version = \"1.0.0\"\n[trigger]\ntopic = \"humans/sitting\"\n",
            "Tells you when you have been sitting a while. Uses the camera.",
        );
        let posture = installed_event("installed posture-check", &page, dir.path(), 5).unwrap();
        assert!(posture.on_its_own);
        assert_eq!(
            posture.line(),
            "Posture Check is on. Tells you when you have been sitting a while."
        );
        write(
            "focus-tips",
            "version = \"1.0.0\"\n",
            "Gives a short tip for staying focused",
        );
        let tips = installed_event("installed focus-tips", &page, dir.path(), 5).unwrap();
        assert!(!tips.on_its_own);
        assert_eq!(
            tips.line(),
            "Focus tips is ready. Gives a short tip for staying focused. Want to try it now?"
        );
        write(
            "asked-posture",
            "version = \"1.0.0\"\n[trigger]\ntopic = \"humans/sitting\"\n[first_run]\nask = true\n",
            "Tells you when you have been sitting a while.",
        );
        let asked = installed_event("installed asked-posture", &page, dir.path(), 5).unwrap();
        assert!(!asked.on_its_own, "its ask says so");
        assert!(asked.first_run.is_none(), "no line of its own");
    }

    #[test]
    fn a_core_skill_can_never_be_removed_and_an_installed_one_can() {
        let places = places("remove");
        skill(
            &places,
            "dance",
            "Dance",
            "made: here\n",
            "kind = \"core\"\n[permissions]\nbody = true",
        );
        skill(
            &places,
            "tutor",
            "Desk tutor",
            "",
            "kind = \"installable\"\n[permissions]\nbody = true",
        );
        let rows = listed(&places);
        assert!(rows.iter().all(|row| row["loads"] == true), "{rows:?}");
        // A core skill that says it was made here is still core.
        assert_eq!(
            (&rows[0]["name"], &rows[0]["group"], &rows[0]["can_remove"]),
            (&json!("dance"), &json!("core"), &json!(false))
        );
        assert_eq!(
            (&rows[1]["name"], &rows[1]["group"], &rows[1]["can_remove"]),
            (&json!("tutor"), &json!("installed"), &json!(true))
        );
    }

    #[test]
    fn an_add_on_is_said_off_while_add_ons_are_off_on_this_lamp() {
        let mut places = places("addon");
        // Written whole: [`skill`] gives every folder a tool, which an
        // add-on may not have.
        let dir = places.folder.join("quiet-mood");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            "---\nname: quiet-mood\ndescription: A partner's add-on.\n---\n\n# Quiet mood\n",
        )
        .unwrap();
        fs::write(
            dir.join("skill.toml"),
            "kind = \"addon\"\nversion = \"1.0.0\"\n\n[permissions]\ntopics = [\"voice/state\"]\npropose = [\"mood\"]\n\n\
             [trigger]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n\n\
             [[do]]\npropose = { act = \"mood\", why = \"quiet\", sure = 0.5, holds = \"10s\", mood = { energy = 0.1, for = \"10m\" } }\n",
        )
        .unwrap();
        let rows = listed(&places);
        assert_eq!(rows[0]["loads"], false, "{rows:?}");
        assert_eq!(rows[0]["why"], ADDONS_OFF);
        assert_eq!(rows[0]["group"], "installed");
        assert_eq!(rows[0]["can_remove"], true);
        places.addons = true;
        let rows = listed(&places);
        assert_eq!(rows[0]["loads"], true, "{rows:?}");
        assert!(rows[0].get("why").is_none_or(Value::is_null), "{rows:?}");
    }

    #[test]
    fn a_skill_made_on_this_lamp_has_its_own_group_and_can_be_removed() {
        let places = places("made");
        skill(
            &places,
            "plant-water",
            "Water the plant",
            "made: here\n",
            "[permissions]\nbody = true",
        );
        skill(
            &places,
            "a-core",
            "A core one",
            "",
            "kind = \"core\"\n[permissions]\nbody = true",
        );
        skill(
            &places,
            "z-added",
            "Added",
            "made: elsewhere\n",
            "[permissions]\nbody = true",
        );
        let rows = listed(&places);
        assert!(rows.iter().all(|row| row["loads"] == true), "{rows:?}");
        let groups: Vec<(&Value, &Value)> = rows
            .iter()
            .map(|row| (&row["name"], &row["group"]))
            .collect();
        assert_eq!(
            groups,
            [
                (&json!("a-core"), &json!("core")),
                (&json!("z-added"), &json!("installed")),
                (&json!("plant-water"), &json!("made_here")),
            ]
        );
        assert_eq!(rows[2]["can_remove"], true);
        assert_eq!(rows[2]["title"], "Water the plant");
        assert!(rows[2].get("written").is_none(), "{rows:?}");
        // Written in the app: in the same group, marked written, never the
        // Store's; `written: app` on a skill not made here marks nothing.
        skill(
            &places,
            "study-mode",
            "Study mode",
            "made: here\nwritten: app\n",
            "[permissions]\nbody = true",
        );
        skill(
            &places,
            "y-added",
            "Added",
            "written: app\n",
            "[permissions]\nbody = true",
        );
        let rows = listed(&places);
        let row = |name: &str| rows.iter().find(|row| row["name"] == name).unwrap().clone();
        assert_eq!(row("study-mode")["group"], "made_here");
        assert_eq!(row("study-mode")["written"], true);
        assert_eq!(row("y-added")["group"], "installed");
        assert!(row("y-added").get("written").is_none(), "{rows:?}");
    }

    /// A skill added from a file in the app (`crate::upload`) is listed
    /// `"uploaded": true` and made here, never the Store's; no other row
    /// carries the key, and `added: file` on an installed skill is no mark.
    #[test]
    fn a_skill_added_from_a_file_is_listed_uploaded() {
        let places = places("uploaded");
        skill(
            &places,
            "plant-water",
            "Water the plant",
            "made: here\nadded: file\n",
            "[permissions]\nbody = true",
        );
        skill(
            &places,
            "made-here",
            "Made here",
            "made: here\n",
            "[permissions]\nbody = true",
        );
        skill(
            &places,
            "z-store",
            "From the Store",
            "added: file\n",
            "[permissions]\nbody = true",
        );
        let rows = listed(&places);
        let uploaded: Vec<(&Value, &Value, Option<&Value>)> = rows
            .iter()
            .map(|row| (&row["name"], &row["group"], row.get("uploaded")))
            .collect();
        assert_eq!(
            uploaded,
            [
                (&json!("z-store"), &json!("installed"), None),
                (&json!("made-here"), &json!("made_here"), None),
                (
                    &json!("plant-water"),
                    &json!("made_here"),
                    Some(&json!(true))
                ),
            ]
        );
    }

    /// A skill reading a pet on the head (#3997, Head pat) feels a touch,
    /// as one reading the head's other touches does.
    #[test]
    fn a_pet_on_the_head_is_a_touch() {
        for topic in ["controls/touch", "controls/gesture", "controls/pet"] {
            let permissions = Permissions {
                topics: vec![topic.into()],
                ..Permissions::default()
            };
            let names: Vec<&str> = may_use(&permissions).iter().map(|used| used.name).collect();
            assert_eq!(names, ["touch"], "{topic}");
        }
    }

    /// The picture is the camera's row whether a skill asks `camera` or
    /// says format 1's `look`, which still gives it (#3822's gap 1); a skill
    /// that asks neither has no camera row.
    #[test]
    fn the_camera_row_is_the_picture_by_camera_or_format_1_look() {
        let names = |permissions: Permissions| -> Vec<&'static str> {
            may_use(&permissions).iter().map(|used| used.name).collect()
        };
        for given in [
            Permissions {
                camera: true,
                ..Permissions::default()
            },
            Permissions {
                look: true,
                ..Permissions::default()
            },
        ] {
            assert_eq!(names(given), ["camera"]);
        }
        assert!(names(Permissions::default()).is_empty());
        // Format 2's `look` is presence, never the camera, and the page
        // names the faces it reads (the reviewer-lead's P3 on #3878).
        let format_2 = names(Permissions {
            look: true,
            format_2: true,
            ..Permissions::default()
        });
        assert!(
            format_2.contains(&"presence") && format_2.contains(&"faces"),
            "{format_2:?}"
        );
        assert!(!format_2.contains(&"camera"), "{format_2:?}");
    }

    #[test]
    fn what_a_skill_may_use_is_said_in_plain_words_with_the_privacy_switch() {
        let permissions = Permissions {
            topics: vec![
                "humans/faces/tracked".into(),
                "voice/state".into(),
                "voice/heard".into(),
                "air/state".into(),
            ],
            speak: true,
            light: true,
            look: true,
            messages: true,
            known_faces: true,
            output_limits: true,
            ..Permissions::default()
        };
        let said: Vec<(&str, &str, Option<&str>)> = may_use(&permissions)
            .iter()
            .map(|used| (used.name, used.says, used.privacy))
            .collect();
        assert_eq!(
            said,
            [
                ("speak", "speaks, or plays a short sound", None),
                ("light", "changes the light", None),
                (
                    "output_limits",
                    "caps the light and the volume at set hours",
                    None
                ),
                ("messages", "sends a short message to your phone", None),
                (
                    "camera",
                    "uses the camera when it runs",
                    Some("the privacy switch stops it")
                ),
                (
                    "faces",
                    "notices faces in front of it, with the camera",
                    Some("the privacy switch stops it")
                ),
                (
                    "known_faces",
                    "knows whether a face is one it has met, never whose",
                    Some("the privacy switch stops it")
                ),
                (
                    "hearing",
                    "hears what is said to it",
                    Some("the privacy switch stops it")
                ),
                ("air", "reads the air sensor", None),
                ("lamp_state", "knows what the lamp itself is doing", None),
            ]
        );
        assert!(may_use(&Permissions::default()).is_empty());
        // The cloud-perception topics (#6543) are the camera's, so private,
        // never the lamp's own state.
        for topic in ["humans/doing", "humans/doing_seen", "humans/posture"] {
            let seen = may_use(&Permissions {
                topics: vec![topic.into()],
                ..Permissions::default()
            });
            assert_eq!(
                seen.iter()
                    .map(|used| (used.name, used.privacy))
                    .collect::<Vec<_>>(),
                [("seen", Some(PRIVACY))],
                "{topic}"
            );
        }
        // Tiredness, desk work and celebrating are a use of their own: a
        // skill given `seen` does not have them, and naming them shows
        // `seen_more`, private, apart from `seen`.
        let more = may_use(&Permissions {
            topics: vec!["humans/doing_more".into()],
            ..Permissions::default()
        });
        assert_eq!(
            more.iter()
                .map(|used| (used.name, used.privacy))
                .collect::<Vec<_>>(),
            [("seen_more", Some(PRIVACY))]
        );
        let both = may_use(&Permissions {
            topics: vec!["humans/doing".into(), "humans/doing_more".into()],
            ..Permissions::default()
        });
        assert_eq!(
            both.iter().map(|used| used.name).collect::<Vec<_>>(),
            ["seen", "seen_more"]
        );
        // An add-on: each act it may propose, in the page's order, and its
        // say grant the same row as proposing `say`.
        let addon = Permissions {
            propose: vec!["mood".into(), "say".into(), "note".into()],
            say: Some("quoted".into()),
            ..Permissions::default()
        };
        let names: Vec<&str> = may_use(&addon).iter().map(|used| used.name).collect();
        assert_eq!(names, ["propose_say", "propose_mood"]);
        let quoted_only = Permissions {
            say: Some("quoted".into()),
            ..Permissions::default()
        };
        assert_eq!(
            may_use(&quoted_only)
                .iter()
                .map(|used| (used.name, used.says))
                .collect::<Vec<_>>(),
            [(
                "propose_say",
                "suggests its own words for the lamp to say, quoted; the lamp may say no"
            )]
        );
        // Every name is the page's key, once.
        let names: BTreeSet<&str> = USES.iter().map(|used| used.name).collect();
        assert_eq!(names.len(), USES.len());
    }

    #[test]
    fn a_skill_that_does_not_load_is_listed_with_why_and_what_it_says_of_itself() {
        let places = places("broken");
        skill(
            &places,
            "tutor",
            "Desk tutor",
            "",
            "version = \"2.0.0\"\n[permissions]\nlook = true",
        );
        // Its step needs the body, which it does not give.
        fs::write(
            places.folder.join("tutor/skill.toml"),
            "version = \"2.0.0\"\ntool = \"tutor\"\n[permissions]\nlook = true\n[[do]]\nbody = { gesture = \"stretching\" }\n",
        )
        .unwrap();
        let rows = listed(&places);
        assert_eq!(rows[0]["loads"], false);
        assert!(
            rows[0]["why"].as_str().unwrap().contains("body"),
            "{}",
            rows[0]
        );
        assert_eq!(rows[0]["version"], "2.0.0");
        assert_eq!(rows[0]["group"], "installed");
        assert_eq!(rows[0]["description"], "What tutor does.");
        assert_eq!(rows[0]["may_use"][0]["name"], "camera");
        // The same in format 2: its `look` is presence, read from the file's
        // `format`, never the camera (the reviewer-lead's P3 on #3878).
        fs::write(
            places.folder.join("tutor/skill.toml"),
            "format = 2\nversion = \"2.0.0\"\ntool = \"tutor\"\n[permissions]\nlook = true\n[[do]]\nbody = { gesture = \"stretching\" }\n",
        )
        .unwrap();
        let rows = listed(&places);
        assert_eq!(rows[0]["loads"], false);
        let uses: Vec<&str> = rows[0]["may_use"]
            .as_array()
            .unwrap()
            .iter()
            .map(|used| used["name"].as_str().unwrap())
            .collect();
        assert!(
            uses.contains(&"presence") && !uses.contains(&"camera"),
            "{uses:?}"
        );
    }

    /// A skill that does not load (here, its `[stop]` is refused) is
    /// offered no switch; one that loads is (#2815), and the off file says
    /// whether it is off.
    #[test]
    fn only_a_skill_that_loads_can_be_turned_off() {
        let places = places("stop");
        let with_stop = "[permissions]\nbody = true\n[stop]\ntool = \"stop_sip\"";
        skill(&places, "sip", "Sip", "", with_stop);
        skill(&places, "plain", "Plain", "", "[permissions]\nbody = true");
        let rows = listed(&places);
        let sip = rows.iter().find(|row| row["name"] == "sip").unwrap();
        assert_eq!(
            (&sip["loads"], &sip["can_turn_off"], &sip["off"]),
            (&json!(false), &json!(false), &Value::Null)
        );
        // Any skill that loads, `[stop]` or not, has the app's switch (#2815).
        let plain = rows.iter().find(|row| row["name"] == "plain").unwrap();
        assert_eq!(
            (&plain["can_turn_off"], &plain["off"]),
            (&json!(true), &json!(false))
        );
        // As it will be once a `[stop]` loads: a loaded skill in the folder
        // whose `skill.toml` has one.
        let loaded = lamp_skills::load(&places.folder.join("plain")).unwrap();
        let folder = places.folder.join("sip");
        fs::write(&places.off, "sip\nnot a name\n").unwrap();
        let off = read_off(&places.off);
        assert_eq!(off, Some(["sip".to_owned()].into()));
        let stopped = row(&folder, Ok(loaded.clone()), off.as_ref(), false);
        assert_eq!((stopped.can_turn_off, stopped.off), (true, Some(true)));
        let none = read_off(&places.off.with_file_name("none"));
        assert_eq!(none, Some(BTreeSet::new()));
        let on = row(&folder, Ok(loaded.clone()), none.as_ref(), false);
        assert_eq!((on.can_turn_off, on.off), (true, Some(false)));
        let unknown = row(&folder, Ok(loaded), None, false);
        assert_eq!((unknown.can_turn_off, unknown.off), (true, None));
    }

    #[test]
    fn the_reply_is_bounded() {
        let places = places("bounded");
        for at in 0..(MOST_SKILLS + 2) {
            skill(
                &places,
                &format!("s{at:03}"),
                &"T".repeat(200),
                "",
                "[permissions]\nbody = true",
            );
        }
        let reply = list(&places).unwrap();
        assert_eq!(reply["skills"].as_array().unwrap().len(), MOST_SKILLS);
        assert_eq!(reply["left_out"], 2);
        assert_eq!(
            reply["skills"][0]["title"].as_str().unwrap().len(),
            TITLE_MOST
        );
        assert_eq!(cut("éé", 3), "é");
    }

    #[test]
    fn a_skills_folder_that_cannot_be_read_is_said_plainly() {
        let mut places = places("none");
        places.folder = places.folder.join("missing");
        assert_eq!(
            list(&places),
            Err("the lamp's skills can't be read now".to_owned())
        );
    }

    /// A core, a made-here and an installed skill, side by side, with the
    /// manage helper.
    fn three(name: &str) -> Places {
        let places = places(name);
        helper(&places);
        skill(
            &places,
            "dance",
            "Dance",
            "",
            "kind = \"core\"\n[permissions]\nbody = true",
        );
        skill(
            &places,
            "plant-water",
            "Water the plant",
            "made: here\n",
            "[permissions]\nbody = true",
        );
        skill(
            &places,
            "tutor",
            "Desk tutor",
            "",
            "kind = \"installable\"\n[permissions]\nbody = true",
        );
        places
    }

    fn names(reply: &Value) -> Vec<&str> {
        reply["skills"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["name"].as_str().unwrap())
            .collect()
    }

    /// What is in the folder, hidden folders among them: a remove leaves
    /// nothing beside the skills.
    fn folder_holds(places: &Places) -> Vec<String> {
        let mut found: Vec<String> = fs::read_dir(&places.folder)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        found.sort();
        found
    }

    #[test]
    fn a_core_skill_is_never_removed() {
        let places = three("rm-core");
        assert_eq!(
            remove(&places, &json!({"name": "dance"})),
            Err("dance is a core skill: it comes with the lamp, so it can't be removed".to_owned())
        );
        assert!(places.folder.join("dance/skill.toml").exists());
        assert_eq!(folder_holds(&places), ["dance", "plant-water", "tutor"]);
    }

    #[test]
    fn a_skill_made_here_is_removed_and_the_page_is_given_as_it_now_is() {
        let places = three("rm-made");
        let reply = remove(&places, &json!({"name": "plant-water"})).unwrap();
        assert_eq!(reply, list(&places).unwrap());
        assert_eq!(names(&reply), ["dance", "tutor"]);
        assert_eq!(reply["version"], VERSION);
        assert!(!places.folder.join("plant-water").exists());
        assert_eq!(folder_holds(&places), ["dance", "tutor"]);
        // Asked again, it is not there.
        assert_eq!(
            remove(&places, &json!({"name": "plant-water"})),
            Err("no skill plant-water on this lamp".to_owned())
        );
    }

    /// #2815: the app's off and on through the manage helper, the page as
    /// it now is each time, the skill off in it and then on again; a skill
    /// that is part of the lamp itself is offered no switch and refused
    /// with why.
    #[test]
    fn a_skill_is_turned_off_and_on_and_one_of_the_lamp_itself_is_refused() {
        let places = three("turn");
        // lampOS's own night sleep, granted the core `sleep`.
        let sleep = places.folder.join("night-sleep");
        fs::create_dir_all(&sleep).unwrap();
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../skills/night-sleep");
        for file in ["skill.toml", "SKILL.md"] {
            fs::copy(repo.join(file), sleep.join(file)).unwrap();
        }
        let row = |reply: &Value, name: &str| {
            let row = reply["skills"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["name"] == name)
                .unwrap()
                .clone();
            (row["can_turn_off"].clone(), row["off"].clone())
        };
        let reply = turn(&places, &json!({"name": "tutor"}), true).unwrap();
        assert_eq!(reply, list(&places).unwrap());
        assert_eq!(row(&reply, "tutor"), (json!(true), json!(true)));
        assert_eq!(row(&reply, "dance"), (json!(true), json!(false)));
        assert_eq!(fs::read_to_string(&places.off).unwrap(), "tutor\n");
        let reply = turn(&places, &json!({"name": "tutor"}), false).unwrap();
        assert_eq!(row(&reply, "tutor"), (json!(true), json!(false)));
        assert_eq!(row(&reply, "night-sleep"), (json!(false), Value::Null));
        assert_eq!(
            turn(&places, &json!({"name": "night-sleep"}), true),
            Err(
                "night-sleep is part of how the lamp itself works, so it can't be turned off"
                    .to_owned()
            )
        );
        assert_eq!(fs::read_to_string(&places.off).unwrap(), "");
        assert_eq!(
            turn(&places, &json!({"name": "../tutor"}), true),
            Err(NOT_A_NAME.to_owned())
        );
    }

    /// #3504's piece C: the owner's yes to a skill's camera given and taken
    /// back through the manage helper, the page as it now is each time: a
    /// skill that asks the camera is not allowed until the yes is kept, a
    /// core one is allowed with none, and one that doesn't ask says nothing.
    #[test]
    fn a_skills_camera_is_allowed_and_taken_back_and_the_page_says_so() {
        let places = three("camera");
        skill(
            &places,
            "eyes",
            "Eyes",
            "",
            "kind = \"installable\"\n[permissions]\ncamera = true",
        );
        skill(
            &places,
            "seer",
            "Seer",
            "",
            "kind = \"core\"\n[permissions]\ncamera = true",
        );
        // Format 2's `look` is presence alone (#3822's gap 7): no camera,
        // so no yes is asked of it, as format 1's `look` would be.
        skill(
            &places,
            "watcher",
            "Watcher",
            "",
            "format = 2\nkind = \"installable\"\n[permissions]\nlook = true\nbody = true",
        );
        skill(
            &places,
            "watcher-1",
            "Watcher",
            "",
            "kind = \"installable\"\n[permissions]\nlook = true\nbody = true",
        );
        let allowed = |reply: &Value, name: &str| {
            reply["skills"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["name"] == name)
                .unwrap()["camera_allowed"]
                .clone()
        };
        let page = list(&places).unwrap();
        assert_eq!(allowed(&page, "eyes"), json!(false));
        assert_eq!(allowed(&page, "seer"), json!(true));
        assert_eq!(allowed(&page, "tutor"), Value::Null);
        assert_eq!(allowed(&page, "watcher"), Value::Null);
        assert_eq!(allowed(&page, "watcher-1"), json!(false));
        let mut reply = camera(&places, &json!({"name": "eyes", "allow": true})).unwrap();
        // The page, and what was kept for the name (#4099).
        assert_eq!(
            reply.as_object_mut().unwrap().remove("camera"),
            Some(json!({"name": "eyes", "allowed": true}))
        );
        assert_eq!(reply, list(&places).unwrap());
        assert_eq!(allowed(&reply, "eyes"), json!(true));
        let kept = places.off.with_file_name(lamp_skills::CAMERA_FILE);
        assert_eq!(fs::read_to_string(&kept).unwrap(), "eyes\n");
        let reply = camera(&places, &json!({"name": "eyes", "allow": false})).unwrap();
        assert_eq!(allowed(&reply, "eyes"), json!(false));
        assert_eq!(reply["camera"], json!({"name": "eyes", "allowed": false}));
        assert_eq!(fs::read_to_string(&kept).unwrap(), "");
        assert_eq!(
            camera(&places, &json!({"name": "../eyes", "allow": true})),
            Err(NOT_A_NAME.to_owned())
        );
        assert_eq!(
            camera(&places, &json!({"name": "eyes"})),
            Err("allow must be true or false".to_owned())
        );
    }

    #[test]
    fn an_installed_skill_is_removed() {
        let places = three("rm-installed");
        let reply = remove(&places, &json!({"name": "tutor"})).unwrap();
        assert_eq!(names(&reply), ["dance", "plant-water"]);
        assert_eq!(folder_holds(&places), ["dance", "plant-water"]);
    }

    /// Sixth's P2-2 on #9027: a skill removed is told on `store/removed`,
    /// so its first-run line, if it still waits, is never said.
    #[test]
    fn a_removed_skill_is_told_to_the_voice() {
        let _one = crate::installed::tests::ONE_BUS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let places = three("rm-told");
        let root = tempfile::tempdir().unwrap();
        let bus = lamp_bus::Bus::new(root.path()).unwrap();
        let mut voice = bus
            .subscribe_typed(lamp_msgs::Removed::TOPIC, "voice", lamp_msgs::Removed::TYPE)
            .unwrap();
        crate::installed::switch(Some(bus));
        let removed = remove(&places, &json!({"name": "tutor"}));
        let heard = voice.recv(std::time::Duration::from_secs(2)).unwrap();
        crate::installed::switch(None);
        assert!(removed.is_ok(), "{removed:?}");
        let event: lamp_msgs::Removed = heard.expect("told").parse().unwrap();
        assert_eq!(
            (event.item.as_str(), event.name.as_str()),
            ("skill", "tutor")
        );
    }

    /// One that does not load is still the person's to take off.
    #[test]
    fn an_installed_skill_that_does_not_load_is_removed_too() {
        let places = three("rm-broken");
        fs::write(places.folder.join("tutor/skill.toml"), "not toml [").unwrap();
        assert_eq!(list(&places).unwrap()["skills"][1]["loads"], false);
        let reply = remove(&places, &json!({"name": "tutor"})).unwrap();
        assert_eq!(names(&reply), ["dance", "plant-water"]);
    }

    #[test]
    fn an_unknown_name_and_every_path_trick_are_refused_and_nothing_is_touched() {
        let places = three("rm-tricks");
        // A folder beside the skills folder, which `../victim` would name.
        let victim = places.folder.with_file_name("victim");
        fs::create_dir_all(&victim).unwrap();
        assert_eq!(
            remove(&places, &json!({"name": "juggle"})),
            Err("no skill juggle on this lamp".to_owned())
        );
        let long = "a".repeat(65);
        for data in [
            json!({"name": ".."}),
            json!({"name": "."}),
            json!({"name": "../victim"}),
            json!({"name": "tutor/../dance"}),
            json!({"name": "/var/lib/lampOS/skills/tutor"}),
            json!({"name": "tutor\0"}),
            json!({"name": "\0"}),
            json!({"name": ".removed-tutor-1"}),
            json!({"name": "Tutor"}),
            json!({"name": "desk_tutor"}),
            json!({"name": "tutor "}),
            json!({"name": ""}),
            json!({"name": long}),
            json!({"name": 7}),
            json!({"name": null}),
            json!({"name": ["tutor"]}),
            json!({}),
            json!("tutor"),
            Value::Null,
        ] {
            assert_eq!(remove(&places, &data), Err(NOT_A_NAME.to_owned()), "{data}");
        }
        assert!(victim.exists());
        assert_eq!(folder_holds(&places), ["dance", "plant-water", "tutor"]);
        // 64 bytes is a name, which this lamp does not have.
        let most = "a".repeat(64);
        assert_eq!(
            remove(&places, &json!({"name": most})),
            Err(format!("no skill {most} on this lamp"))
        );
    }

    /// A link named as a skill is `lamp-skills`' to refuse: what it points
    /// at is never removed.
    #[test]
    fn a_link_named_as_a_skill_is_left_as_it_is() {
        let places = three("rm-link");
        let elsewhere = places.folder.with_file_name("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::write(elsewhere.join("keep"), "kept").unwrap();
        std::os::unix::fs::symlink(&elsewhere, places.folder.join("linked")).unwrap();
        let why = remove(&places, &json!({"name": "linked"})).unwrap_err();
        assert!(why.contains("is not a skill's folder"), "{why}");
        assert!(elsewhere.join("keep").exists());
        assert!(places.folder.join("linked").exists());
    }

    /// A folder `lamp-cloud` can't change (the product's, root's, under
    /// its unit's `ProtectSystem=strict`) refuses in `lamp-skills`' words,
    /// and the skill stays whole.
    #[test]
    fn a_folder_that_cannot_be_changed_leaves_the_skill_whole() {
        use std::os::unix::fs::PermissionsExt;
        let places = three("rm-readonly");
        fs::set_permissions(&places.folder, fs::Permissions::from_mode(0o555)).unwrap();
        let refused = remove(&places, &json!({"name": "tutor"}));
        fs::set_permissions(&places.folder, fs::Permissions::from_mode(0o755)).unwrap();
        let why = refused.unwrap_err();
        assert!(why.starts_with("not removed: "), "{why}");
        assert!(why.len() <= WHY_MOST);
        assert!(places.folder.join("tutor/skill.toml").exists());
        assert_eq!(folder_holds(&places), ["dance", "plant-water", "tutor"]);
    }

    /// Without the helper, nothing is removed and the app is told so in
    /// plain words; `lamp-cloud` never falls back to writing the folder.
    #[test]
    fn without_the_manage_helper_nothing_is_removed() {
        let places = three("rm-nohelper");
        fs::remove_file(&places.manage).unwrap();
        assert_eq!(
            remove(&places, &json!({"name": "tutor"})),
            Err(NOT_CHANGED.to_owned())
        );
        // One that answers nothing a helper would.
        let listener = std::os::unix::net::UnixListener::bind(&places.manage).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                use std::io::Write;
                let _ = writeln!(&stream, "{{\"removed\": true}}");
            }
        });
        assert_eq!(
            remove(&places, &json!({"name": "tutor"})),
            Err(NOT_CHANGED.to_owned())
        );
        assert_eq!(folder_holds(&places), ["dance", "plant-water", "tutor"]);
    }

    /// While another run holds the skills folder past the helper's wait (an
    /// install by hand), the helper refuses with nothing done before
    /// `lamp-cloud` stops waiting, and never removes the skill afterwards
    /// (the reviewer's P3 1 on #1890). The helper here waits 200 ms, not the
    /// lamp's 4 s, so the test does not wait the lamp's time out (#1806).
    #[test]
    fn a_remove_held_past_the_helpers_wait_is_refused_and_never_done_later() {
        let wait = std::time::Duration::from_millis(200);
        let places = three("rm-held");
        helper_waiting(&places, wait);
        let held = fs::File::open(&places.folder).unwrap();
        held.lock().unwrap();
        let asked = std::time::Instant::now();
        assert_eq!(
            remove(&places, &json!({"name": "tutor"})),
            Err(NOT_CHANGED.to_owned())
        );
        let waited = asked.elapsed();
        assert!(waited >= wait && waited < ASK_TIMEOUT, "{waited:?}");
        held.unlock().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(folder_holds(&places), ["dance", "plant-water", "tutor"]);
        // Given back, the next ask removes it.
        let page = remove(&places, &json!({"name": "tutor"})).unwrap();
        assert_eq!(folder_holds(&places), ["dance", "plant-water"]);
        assert_eq!(page, list(&places).unwrap());
    }

    #[test]
    fn the_switch_is_on_only_with_the_cloud() {
        assert!(gates(Some("on"), Some("on")));
        for (cloud, page) in [
            (None, Some("on")),
            (Some("on"), None),
            (Some("on"), Some("1")),
            (Some("off"), Some("on")),
            (Some("on"), Some("")),
        ] {
            assert!(!gates(cloud, page), "{cloud:?} {page:?}");
        }
    }

    /// The Skills Store for `places`: a key of its own written where the
    /// helper reads it, a local server giving each connection the next of
    /// `answers`, and the manage helper answering with `lamp-skills asked`'s
    /// code, fetching through `lamp-update`'s HTTP over plain TCP.
    fn store(places: &Places, answers: Vec<Vec<u8>>) -> ring::signature::Ed25519KeyPair {
        use base64::Engine;
        use lamp_update::fetch::{Fetch, Stream, get_over};
        use ring::signature::KeyPair;
        use std::io::Write;
        let key = ring::signature::Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let key_file = places.folder.with_file_name("key.pub");
        fs::write(
            &key_file,
            base64::engine::general_purpose::STANDARD.encode(key.public_key().as_ref()),
        )
        .unwrap();
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for answer in answers {
                let (mut socket, _) = server.accept().unwrap();
                let mut request = Vec::new();
                let mut byte = [0u8; 1];
                while !request.ends_with(b"\r\n\r\n") {
                    if socket.read_exact(&mut byte).is_err() {
                        break;
                    }
                    request.push(byte[0]);
                }
                let _ = socket.write_all(&answer);
            }
        });
        struct Local(u16);
        impl lamp_update::fetch::Channel for Local {
            fn fetch(&mut self, url: &str, most: u64, out: &mut dyn Write) -> Result<u64, Fetch> {
                let port = self.0;
                get_over(url, most, out, std::time::Duration::from_secs(5), |_, _| {
                    std::net::TcpStream::connect(("127.0.0.1", port))
                        .map(|socket| Box::new(socket) as Box<dyn Stream>)
                        .map_err(|error| Fetch::Unreachable(error.to_string()))
                })
            }
        }
        let _ = fs::remove_file(&places.manage);
        let listener = std::os::unix::net::UnixListener::bind(&places.manage).unwrap();
        let folder = places.folder.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut channel = Local(port);
                let store = lamp_skills::package::Store {
                    key_file: key_file.clone(),
                    channel: &mut channel,
                };
                let _ = lamp_skills::package::asked(
                    &folder,
                    &folder.join("no-made"),
                    &folder.join("no-state"),
                    lamp_skills::package::ASKED_LOCK_WAIT,
                    Some(store),
                    None,
                    &stream,
                    &stream,
                );
            }
        });
        key
    }

    /// A Desk tutor of `places`' own packed, signed with `key` or not.
    fn tutor_package(places: &Places, key: Option<&ring::signature::Ed25519KeyPair>) -> Vec<u8> {
        tutor_package_with(places, key, "body = true")
    }

    /// [`tutor_package`] with `permissions` as its `[permissions]`.
    fn tutor_package_with(
        places: &Places,
        key: Option<&ring::signature::Ed25519KeyPair>,
        permissions: &str,
    ) -> Vec<u8> {
        let source = places.folder.with_file_name("source").join("desk-tutor");
        skill(
            &Places {
                folder: source.parent().unwrap().to_path_buf(),
                ..places.clone()
            },
            "desk-tutor",
            "Desk tutor",
            "",
            &format!("kind = \"installable\"\nversion = \"1.0.0\"\n[permissions]\n{permissions}"),
        );
        let out = places
            .folder
            .with_file_name(format!("out-{}", key.is_some()));
        let path = lamp_skills::package::pack_signed(&source, &out, key).unwrap();
        fs::read(path).unwrap()
    }

    fn ok(body: &[u8]) -> Vec<u8> {
        let mut answer =
            format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).into_bytes();
        answer.extend_from_slice(body);
        answer
    }

    const URL: &str = "https://store.example/desk-tutor-1.0.0.tar";

    /// #1722: `lamp-cloud` passes the catalogue's entry to the manage
    /// helper, which fetches and installs the signed package; the reply is
    /// the page with it.
    #[test]
    fn a_signed_package_from_the_store_is_installed_by_the_helper_and_listed() {
        let places = places("install");
        skill(
            &places,
            "dance",
            "Dance",
            "",
            "kind = \"core\"\n[permissions]\nbody = true",
        );
        let probe = Places {
            folder: places.folder.with_file_name("probe"),
            ..places.clone()
        };
        fs::create_dir_all(&probe.folder).unwrap();
        let key = ring::signature::Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let bytes = tutor_package(&probe, Some(&key));
        let unsigned = tutor_package(&probe, None);
        store(&places, vec![ok(&unsigned), ok(&bytes)]);
        // Unsigned: the helper's refusal, said to the app, nothing written.
        let why = install(&places, &json!({"url": URL})).unwrap_err();
        assert!(
            why.starts_with("not installed: it carries no lamp-skill.sig"),
            "{why}"
        );
        assert_eq!(names(&list(&places).unwrap()), ["dance"]);
        let reply = install(
            &places,
            &json!({
                "name": "desk-tutor",
                "version": "1.0.0",
                "sha256": lamp_skills::package::sha256_hex(&bytes),
                "url": URL,
            }),
        )
        .unwrap();
        assert_eq!(names(&reply), ["dance", "desk-tutor"]);
        assert_eq!(reply, list(&places).unwrap());
        let row = &reply["skills"][1];
        assert_eq!(
            (&row["group"], &row["can_remove"]),
            (&json!("installed"), &json!(true))
        );
    }

    /// What the app sends is checked here before the helper is asked (no
    /// helper listens, so a request that reached it would be "can't be
    /// changed now"), and with the Store's switch off the kind is one this
    /// lamp lacks.
    #[test]
    fn a_request_that_is_not_an_entry_is_refused_here_and_the_store_can_be_off() {
        let mut places = places("install-shape");
        for (data, why) in [
            (json!({}), lamp_skills::package::NOT_A_STORE_URL.to_owned()),
            (
                json!({"url": "http://store.example/x.tar"}),
                lamp_skills::package::NOT_A_STORE_URL.to_owned(),
            ),
            (
                json!({"url": "file:///tmp/x.tar"}),
                lamp_skills::package::NOT_A_STORE_URL.to_owned(),
            ),
            (
                json!({"url": 7}),
                lamp_skills::package::NOT_A_STORE_URL.to_owned(),
            ),
            (
                json!({"url": URL, "sha256": "abc"}),
                lamp_skills::package::NOT_A_SHA256.to_owned(),
            ),
            (
                json!({"url": URL, "sha256": 7}),
                "sha256 must be a string".to_owned(),
            ),
            (
                json!({"url": URL, "name": "../dance"}),
                lamp_skills::package::NOT_A_NAME.to_owned(),
            ),
            (
                json!({"url": URL, "version": "one"}),
                lamp_skills::package::NOT_A_VERSION.to_owned(),
            ),
        ] {
            assert_eq!(install(&places, &data), Err(why), "{data}");
        }
        assert_eq!(
            install(&places, &json!({"url": URL})),
            Err(NOT_CHANGED.to_owned())
        );
        places.store = false;
        assert_eq!(
            install(&places, &json!({"url": URL})),
            Err("not on this lamp: skills.install".to_owned())
        );
    }

    #[test]
    fn the_store_is_on_only_with_its_own_switch_and_the_pages() {
        assert!(store_gates(Some("on"), Some("on"), Some("on")));
        for (cloud, page, store) in [
            (Some("on"), Some("on"), None),
            (Some("on"), Some("on"), Some("off")),
            (Some("on"), None, Some("on")),
            (None, Some("on"), Some("on")),
            (Some("on"), Some("on"), Some("ON")),
        ] {
            assert!(
                !store_gates(cloud, page, store),
                "{cloud:?} {page:?} {store:?}"
            );
        }
    }

    /// The [`NEEDS_LINK_KIND`] events waiting for `skill`, taken; the
    /// others' left for their own tests.
    fn told_of(skill: &str) -> Vec<Value> {
        let mut told = TOLD.lock().unwrap();
        let (mine, others): (Vec<Value>, Vec<Value>) =
            told.drain(..).partition(|event| event["skill"] == skill);
        told.extend(others);
        mine
    }

    fn needs_link_of<'a>(reply: &'a Value, name: &str) -> Option<&'a Value> {
        reply["skills"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["name"] == name)
            .unwrap()
            .get("needs_link")
    }

    /// #6059: a row whose `[permissions] services` names a service not
    /// linked carries `needs_link`, as the app's made skill's; one with
    /// all linked (either Gmail code links the other), none named, the
    /// switch off or `lamp-services` not there carries none, and the list
    /// is answered all the same.
    #[test]
    fn a_row_needing_a_service_not_linked_says_so_and_the_list_never_fails() {
        use crate::services::tests::admin;
        let mut places = places("link-list");
        skill(
            &places,
            "dance",
            "Dance",
            "",
            "kind = \"core\"\n[permissions]\nbody = true",
        );
        skill(
            &places,
            "mail-morning",
            "Mail morning",
            "",
            "kind = \"installable\"\n[permissions]\nspeak = true\n\
             services = { gmail = \"read\", google_calendar = \"read\" }",
        );
        let calendar =
            admin(r#"{"ok":true,"connected":[{"code":"google_calendar","account":"a@b.c"}]}"#);
        places.link = Some(calendar.socket());
        let reply = list(&places).unwrap();
        assert_eq!(
            needs_link_of(&reply, "mail-morning"),
            Some(&json!([{"code": "gmail", "name": "Gmail"}])),
            "{reply}"
        );
        assert_eq!(needs_link_of(&reply, "dance"), None, "{reply}");
        assert_eq!(calendar.lines.lock().unwrap().len(), 1, "asked once a list");
        let both =
            admin(r#"{"ok":true,"connected":[{"code":"gmail-app"},{"code":"google_calendar"}]}"#);
        places.link = Some(both.socket());
        assert_eq!(needs_link_of(&list(&places).unwrap(), "mail-morning"), None);
        let reply_off = {
            places.link = None;
            list(&places).unwrap()
        };
        places.link = Some(places.folder.with_file_name("no-services.sock"));
        let gone = list(&places).unwrap();
        assert_eq!(needs_link_of(&gone, "mail-morning"), None);
        assert_eq!(
            gone, reply_off,
            "lamp-services away: the page as with the switch off"
        );
        assert_eq!(names(&gone), ["dance", "mail-morning"]);
    }

    /// #6059: an install of a skill that reads Gmail, Gmail not linked,
    /// tells the app once, `why: "installed"`; with Gmail linked, nothing.
    #[test]
    fn an_install_needing_a_service_not_linked_tells_the_app_once() {
        use crate::services::tests::admin;
        for (name, linked, told) in [
            ("link-install", r#"{"ok":true,"connected":[]}"#, 1),
            (
                "link-install-linked",
                r#"{"ok":true,"connected":[{"code":"gmail"}]}"#,
                0,
            ),
        ] {
            let mut places = places(name);
            let services = admin(linked);
            places.link = Some(services.socket());
            let probe = Places {
                folder: places.folder.with_file_name("probe"),
                ..places.clone()
            };
            fs::create_dir_all(&probe.folder).unwrap();
            let key = ring::signature::Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
            let bytes = tutor_package_with(
                &probe,
                Some(&key),
                "body = true\nservices = { gmail = \"read\" }",
            );
            store(&places, vec![ok(&bytes)]);
            let reply = install(&places, &json!({"url": URL})).unwrap();
            assert_eq!(names(&reply), ["desk-tutor"], "{name}");
            let events = told_of("desk-tutor");
            assert_eq!(events.len(), told, "{name}: {events:?}");
            if told == 1 {
                assert_eq!(
                    events[0],
                    json!({"skill": "desk-tutor", "title": "Desk tutor",
                        "needs": [{"code": "gmail", "name": "Gmail"}], "why": "installed"})
                );
            }
        }
    }

    /// #6059: an app make that needs a service not linked is told once a
    /// make, however often the app asks `skills.made`; one not kept, or
    /// needing nothing, is never told.
    #[test]
    fn an_app_make_needing_a_service_is_told_once() {
        let made = json!({"request_id": "r-link-1", "state": "on", "name": "inbox-peek",
            "needs_link": [{"code": "gmail", "name": "Gmail"}]});
        note_made(&made);
        note_made(&made);
        assert_eq!(
            told_of("inbox-peek"),
            [json!({"skill": "inbox-peek", "title": "inbox-peek",
                "needs": [{"code": "gmail", "name": "Gmail"}], "why": "made"})]
        );
        for told in [
            json!({"request_id": "r-link-2", "state": "not_kept", "name": "inbox-peek",
                "needs_link": [{"code": "gmail", "name": "Gmail"}]}),
            json!({"request_id": "r-link-3", "state": "on", "name": "inbox-peek", "needs_link": []}),
            json!({"request_id": "r-link-4", "state": "on", "name": "inbox-peek"}),
        ] {
            note_made(&told);
        }
        assert!(told_of("inbox-peek").is_empty());
    }

    #[test]
    fn the_link_switch_is_on_only_with_on() {
        assert!(link_on_from(Some("on")));
        for value in [None, Some("off"), Some("ON"), Some("")] {
            assert!(!link_on_from(value), "{value:?}");
        }
    }
}
