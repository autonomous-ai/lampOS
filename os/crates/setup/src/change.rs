//! A name or the time zone changed after setup, without a reset (#1959,
//! `docs/setup.md`, "Changed after setup").
//!
//! `pai-cloud` runs as `lampos` with no write access, so it asks root's
//! helper, `pai-setup change`, one line each way on a socket systemd holds
//! (`pai-setup-change.socket`). The helper checks every request itself,
//! whoever connects, and writes with setup's own writers ([`crate::serve::Files`]),
//! so a change leaves the files as a setup with the new value would.
//!
//! What reads each value, and how it follows:
//! - the person's name (`/etc/pai/person/name`): the voice reads it again
//!   at each hello and each new session, so nothing restarts;
//! - the lamp's name in the app (`/etc/pai/setup/display-name`):
//!   `pai-cloud` reads it at each answer. It never changes what the lamp
//!   answers to: the wake word stays "Lamp";
//! - the zone (`/etc/localtime`, `/etc/timezone`, `/etc/pai/zone.env`):
//!   the voice, memory, Expression and skills follow `/etc/localtime` at each
//!   reading. `pai-schedule` takes `PAI_ZONE` from `zone.env` at start, so
//!   it is restarted, once the lamp is quiet ([`wait_for_quiet`]). Reminders
//!   already set keep the zone they were set in;
//! - the owner's approximate place (`/etc/pai/person/place`, beside the
//!   name, #4333, `docs/owner-place.md`): rounded here again to about a
//!   kilometre ([`pai_msgs::owner_place::fit`]) and kept root's, 0600; the
//!   voice reads it again for each question that needs a place, so nothing
//!   restarts and a clear holds from the next question. `pai-cloud` sends
//!   it only with `PAI_OWNER_PLACE=on`;
//! - the owner's language (`/etc/pai/setup/language`, #4473): one code,
//!   root's, 0644, as setup writes it. The voice reads it at start, so once
//!   it changed the voice is restarted when it rests between turns (5 s, at
//!   most [`REST_MOST`]), as the app's restart waits ([`when_rested`]);
//! - the owner's developer setting (`control.set`, `docs/control.md`):
//!   with the kit installed, apply its shared switch and reader restarts
//!   under the updater lock before replying. Older installations keep their
//!   existing Control-only path. Control is restarted so
//!   its local product sockets remain available with the network door shut;
//! - the owner's dev monitor (`monitor.set`, #5883, `docs/peek.md`):
//!   pai-peek's drop-in ([`MONITOR_DROPIN`], `PAI_PEEK=monitor`), as
//!   developer access: on is written, answered, then [`PEEK_UNIT`] is
//!   restarted once no update is at work ([`restart_peek_when_unlocked`]);
//!   off stops it before the answer ([`close_before_answer`]), so no page is
//!   left open once the app says off. `pai-cloud` sends it only with
//!   the monitor's ask;
//! - the owner's chosen voice and character words (`voice` and `character`
//!   beside the language, #5394, `docs/chosen-voice.md`): one line each,
//!   root's, 0644, checked by [`pai_msgs::chosen_voice`]'s rules; an empty
//!   one removes the file. The voice reads them at start, so it restarts as
//!   for a new language. The reset's plan wipes both. `pai-cloud` sends
//!   them only with `PAI_CHOSEN_VOICE=on`;
//! - the owner's two yeses from the app (`consent`, #5500,
//!   `docs/onboarding.md`): face expressions for pai-eyes and room sounds
//!   for pai-ears, each a file in [`Config::consent`] as the voice's
//!   onboarding keeps it, with `"by":"app"` ([`pai_msgs::consent`]),
//!   `root:lampos` 0640 (the folder's group; 0600 with none). Off removes
//!   it, or keeps a no where a missing file is on (#7767, slice 6:
//!   `PAI_NOTICING_BY_DEFAULT=on`, or the old nos kept, [`apply_or`]).
//!   pai-eyes reads its yes every 2 s, so nothing restarts; pai-ears
//!   reads room sounds' only at start, so a new yes there restarts it once
//!   no update is at work ([`restart_ears_when_unlocked`]); an off is
//!   followed within 2 s as it is. `pai-cloud` sends them only with
//!   the app's `consent.set`, room sounds only on a lamp with no slide. Each
//!   is a compare-and-set: it names the key's revision the app last saw
//!   (`if`, [`pai_msgs::consent::rev`]), and applies only while that is
//!   still the key's revision, holding the folder
//!   ([`pai_msgs::consent::hold`]); each change, here, at the voice or by
//!   the reset, writes a fresh revision into the state
//!   ([`pai_msgs::consent::STATE_FILE`]) before the yes or the no, so a
//!   retry of an old tap, or one made before a later "no" at the lamp,
//!   changes nothing and answers what the lamp keeps now (`stale`). The
//!   reset's plan, a forget of everything and a redo of setup remove both
//!   yeses, whoever gave them, each through a fresh revision;
//! - the owner's desk noticing switch from the app (`desk_noticing`, #6543,
//!   `docs/cloud.md`, "Desk noticing from the app"): seen activity's yes as
//!   `consent`'s, with the app's `request_id` (its send time in Unix ms).
//!   A yes is kept only with an id above the mark beside it
//!   ([`pai_msgs::consent::SEEN_ACTIVITY_MARK`]), so a resent or late yes
//!   never lands after a later "no"; each request taken raises the mark to
//!   its id, and the voice's stop and any forget raise it to the lamp's now.
//!   An off is never refused. The check and the write are made under the
//!   mark's lock ([`pai_msgs::consent::lock_mark`]), as the voice's stop
//!   raises and removes under it, so no yes checked before a stop lands
//!   after it. A `request_id` more than a day past the lamp's now
//!   ([`pai_msgs::consent::REQUEST_AHEAD_MOST_MS`]) is no send time: a yes
//!   is refused, an off raises the mark only to the lamp's now. `pai-cloud`
//!   sends it. With
//!   `PAI_NOTICING_BY_DEFAULT=on` (#7767, `pai_msgs::consent`), where a
//!   missing file is on, an off keeps a no (`"by":"app"`) in place of the
//!   removal, under the same lock and mark ([`apply_or`]). Each write
//!   holds the consent folder too, after the mark's lock, with a fresh
//!   revision first, as `consent`'s;
//! - the privacy light's look (`privacy_light`, #8696,
//!   `docs/ring-choreography.md`, "The person's look"): red, dim or off, kept
//!   whole in [`Config::privacy_light`] (`pai_msgs::privacy_light::PATH`),
//!   root's, 0600, in the light folder that stays 0700; and read back with
//!   `{"privacy_light_get": true}`, since `pai-cloud` cannot read that
//!   folder. The voice's privacy ring worker looks at the file every 100 ms,
//!   so nothing restarts. Both lines are taken only from pai-cloud's own
//!   process, by its peer credentials ([`privacy_light_refused`]). The
//!   reset's plan wipes the folder, so a reset gives red. `pai-cloud` sends
//!   them only with `PAI_PRIVACY_LIGHT=on` on a lamp with a slide;
//! - the owner's Loudness boost (`speaker_boost`,
//!   `docs/setup.md`): [`pai_msgs::speaker_boost::DROPIN`] on the image's
//!   speaker unit, root's, 0644, exactly its text, written or removed as
//!   pai-peek's drop-in is; once answered, lamp-update's lock, then
//!   `daemon-reload` and a `start` of the unit, so the card takes its level
//!   at once ([`follow_speaker_boost_when_unlocked`]). The pins run at each
//!   boot and each return of the card. The reset's plan removes it.
use crate::serve::{Config, Files, Save, write_private};
use pai_update::quiet::{Heard, QUIET, Quiet};
use serde_json::{Value, json};
use std::{fs, io, path::Path, time::Duration};

/// The switch on `pai-cloud`: `on` takes the kinds below from the app.
/// Anything else, and they are refused as kinds this lamp lacks.
pub const ENVIRONMENT: &str = "PAI_SETTINGS_CHANGE";

/// The longest name kept, in characters: setup's and the voice's own bound.
pub const NAME_MOST: usize = 64;
/// The longest request line read, in bytes.
pub const LINE_MOST: usize = 4_096;
/// How long a zone change waits for the lamp to be quiet before it leaves
/// `pai-schedule` on the old zone until its next start.
pub const QUIET_MOST: Duration = Duration::from_secs(30 * 60);
/// How long the voice rests, nobody heard and nothing said, before it is
/// restarted to take a person's key saved or removed (`keys.set`,
/// `keys.remove`): 1 s, not an update's [`QUIET`] (the lead's call on
/// #8710, 26 Nov). A person who saves a key speaks next and expects the new
/// route to answer; 45 s of quiet left that turn on the old one. A turn in
/// flight is still waited out, so none is cut.
pub const KEY_CHANGE_QUIET: Duration = Duration::from_secs(1);
/// The unit restarted after a zone change.
pub const SCHEDULE_UNIT: &str = "pai-schedule.service";
/// The unit restarted after a new room sounds yes from the app.
pub const EARS_UNIT: &str = "pai-ears.service";
/// The unit restarted after the owner's developer setting changed.
pub const CONTROL_UNIT: &str = "pai-control.service";
/// Optional On or Off override for the product's default-on listeners.
pub const CONTROL_DROPIN: &str = "/etc/systemd/system/pai-control.service.d/developer.conf";
/// One authoritative setting for Connect SDK and the kit.
pub const CONTROL_DROPIN_TEXT: &str = pai_msgs::kit::ON;
/// The unit started and stopped with the owner's dev monitor (#5883).
pub const PEEK_UNIT: &str = "pai-peek.service";
/// pai-peek's drop-in while the dev monitor is on.
pub const MONITOR_DROPIN: &str = "/etc/systemd/system/pai-peek.service.d/monitor.conf";
/// What it holds, exactly.
pub const MONITOR_DROPIN_TEXT: &str = "[Service]\nEnvironment=PAI_PEEK=monitor\n";
/// pai-peek's kept turns, with the words heard and said, kept only in
/// monitor mode (#9211, docs/peek.md): removed at the owner's Off, once
/// pai-peek has stopped, with the `.new` a rewrite may leave beside it.
pub const MONITOR_KEPT: &str = "/var/lib/pai-peek/turns.jsonl";
/// Said when pai-peek stopped but its kept turns could not be removed:
/// pai-peek removes them at its next start without the drop-in.
pub const MONITOR_KEPT_STAYS: &str =
    "the dev monitor is off, but its kept turns stay until pai-peek next starts";

/// pai-control's second drop-in, while the owner's local agent switch is on:
/// the one user the lamp's coding agents run as, and the group and folder its
/// socket needs. Its text is [`pai_msgs::local_agent::DROPIN_TEXT`], fixed:
/// no request names a user.
pub const AGENT_DROPIN: &str = "/etc/systemd/system/pai-control.service.d/agent.conf";

/// One change, checked.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// The person's name; `None` removes it.
    PersonName(Option<String>),
    /// The lamp's name in the app.
    DisplayName(String),
    /// An IANA zone the lamp's zone data and the parts' both have.
    Zone(String),
    /// The owner's place, rounded; `None` clears it.
    OwnerPlace(Option<pai_msgs::owner_place::Place>),
    /// The owner's language: one of [`crate::serve::LANGUAGES`].
    Language(&'static str),
    /// The owner's developer setting: pai-control on or off.
    Control(bool),
    /// The owner's switch for the local agent (`docs/control.md`, "The local
    /// agent"): pai-control's socket for the one fixed user, on or off.
    LocalAgent(bool),
    /// The owner's dev monitor: pai-peek in monitor mode or off (#5883).
    Monitor(bool),
    /// The owner's Auto update (#8769): on removes the off mark, off writes
    /// it. Nothing restarts: lamp-update reads it at its next round.
    AutoUpdate(bool),
    /// The owner's Loudness boost: the speaker unit's drop-in written or
    /// removed, then the unit run again so the card takes its level now.
    SpeakerBoost(bool),
    /// The owner's quiet hours from the app: a window kept, or `None` for
    /// off, the file removed. Nothing restarts: every part reads it at
    /// each check (`pai_local_time::quiet_window`).
    QuietHours(Option<pai_local_time::QuietWindow>),
    /// The owner's chosen voice's name; `None` goes back to the default.
    Voice(Option<String>),
    /// The owner's words for the character; `None` clears them, and the
    /// energy with them. With them, the energy the owner chose, if any
    /// (#6893): otherwise worked out from the words when kept.
    Character(Option<String>, Option<u8>),
    /// The owner's movement level alone (#7566, `{"character": {"energy":
    /// N}}` with no `text`): kept as chosen, the kept words left as they
    /// are, so the app's picker sets a level in one tap, with or without
    /// words.
    Energy(u8),
    /// One of the owner's yeses from the app (a key of
    /// [`pai_msgs::consent::FILES`]): kept, or removed, only while the
    /// key's revision is the one the app saw (`if`,
    /// [`pai_msgs::consent::fit_rev`]).
    Consent(&'static str, bool, String),
    /// The owner's desk noticing switch from the app (#6543): seen
    /// activity's yes kept or removed, with the app's `request_id`, checked
    /// against the mark when a yes.
    DeskNoticing(bool, u64),
    /// The privacy light's look from the app (#8696): kept.
    PrivacyLight(pai_msgs::privacy_light::Look),
    /// The privacy light's look, read back for the app (#8696).
    PrivacyLightGet,
}

/// The user pai-cloud runs as (`User=pai` in its unit): its uid is half
/// of [`privacy_light_asker_may`]'s check.
pub const PRIVACY_LIGHT_ASKER_USER: &str = "pai";

/// Whether `line` asks for the privacy light: a JSON object with a key
/// that begins `privacy_light`, whatever its value or other keys, so a line
/// the helper would refuse anyway is still held to its asker.
pub fn is_privacy_light(line: &str) -> bool {
    serde_json::from_str::<Value>(line.trim()).is_ok_and(|value| {
        value
            .as_object()
            .is_some_and(|object| object.keys().any(|key| key.starts_with("privacy_light")))
    })
}

/// Whether `peer` is pai-cloud's own process (the first builder's rule on
/// #8696): the kernel's uid is `lampos_uid` and its cgroup is pai-cloud's
/// unit where the system's manager puts it ([`crate::keys::from_asker`]),
/// both. No peer, or no uid known for `lampos`, is never it.
pub fn privacy_light_asker_may(peer: Option<&crate::keys::Peer>, lampos_uid: Option<u32>) -> bool {
    peer.is_some_and(|peer| {
        lampos_uid.is_some_and(|uid| peer.uid == uid) && crate::keys::from_asker(&peer.cgroup)
    })
}

/// Whether the helper refuses `line` before answering it: a privacy light
/// line on a socket from any peer but pai-cloud's own process
/// ([`privacy_light_asker_may`]). Root running the helper by hand
/// (`socket` false) may, as for every change: it can write the file anyway.
pub fn privacy_light_refused(
    line: &str,
    socket: bool,
    peer: Option<&crate::keys::Peer>,
    lampos_uid: Option<u32>,
) -> bool {
    socket && is_privacy_light(line) && !privacy_light_asker_may(peer, lampos_uid)
}

/// The privacy light's refusal for a look it does not know.
pub const PRIVACY_LIGHT_REFUSED: &str = "look must be red, dim or off";

/// The quiet hours' refusal for anything but a window or `off`.
pub const QUIET_HOURS_REFUSED: &str =
    "quiet_hours must be HH:MM-HH:MM with two different times, such as 22:00-07:00, or off";

/// The owner's quiet hours as the app reads them, `{"on", "from", "to"}`:
/// off says the window the app offers (22:00 to 07:00), so a switch turned
/// on starts there.
pub fn quiet_hours_data(window: Option<pai_local_time::QuietWindow>) -> Value {
    let shown = window.unwrap_or(pai_local_time::QuietWindow::DEFAULT);
    json!({"on": window.is_some(), "from": shown.from_hhmm(), "to": shown.to_hhmm()})
}

/// A desk noticing yes whose `request_id` is not above the mark: sent
/// before the lamp's last change, or resent.
pub const DESK_OLDER: &str = "this request was sent before the lamp's last change: send a new one";
/// The mark is there but cannot be read: no yes until an off rewrites it.
pub const DESK_MARK_UNREAD: &str =
    "the lamp's last change could not be read: turn desk noticing off, then on";
/// A desk noticing yes whose `request_id` is more than
/// [`pai_msgs::consent::REQUEST_AHEAD_MOST_MS`] past the lamp's now.
pub const DESK_AHEAD: &str = "request_id is more than a day ahead of the lamp's clock: send the app's time in Unix milliseconds";

/// A change refused under its lock, after `parse` let it through: said back
/// as `{"refused": why}`, as `parse`'s refusals are.
#[derive(Debug)]
struct Refused(&'static str);

impl std::fmt::Display for Refused {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for Refused {}

/// Why a desk noticing yes with `id` is refused against `mark` (as
/// [`pai_msgs::consent::read_mark`] read it), or none.
fn desk_refused(id: u64, mark: Option<u64>) -> Option<&'static str> {
    if pai_msgs::consent::too_far_ahead(id) {
        return Some(DESK_AHEAD);
    }
    match mark {
        None => Some(DESK_MARK_UNREAD),
        Some(mark) if id <= mark => Some(DESK_OLDER),
        Some(_) => None,
    }
}

/// Where the chosen voice and the character words are kept: beside the
/// language, in the folder updates keep and the reset's plan names.
pub fn beside_language(config: &Config, name: &str) -> std::path::PathBuf {
    config.language.with_file_name(name)
}

/// A control character, a line or paragraph separator, or a mark that turns
/// the text's direction: none belongs in a name (the voice's own rule,
/// `crates/voice/src/person.rs`).
fn breaks_or_turns(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{2028}' | '\u{2029}' | '\u{200e}' | '\u{200f}')
        || ('\u{202a}'..='\u{202e}').contains(&c)
        || ('\u{2066}'..='\u{2069}').contains(&c)
}

/// A name trimmed, or why it can't be kept. Never echoes it.
pub fn fit_name(name: &str) -> Result<String, &'static str> {
    let name = name.trim();
    if name.chars().count() > NAME_MOST || name.chars().any(breaks_or_turns) {
        return Err("name must be at most 64 characters on one line");
    }
    Ok(name.to_owned())
}

/// The one line `pai-cloud` sends, checked against `config`: exactly
/// `{"person_name": s}`, `{"display_name": s}`, `{"timezone": s}`,
/// `{"language": s}`, `{"voice": s}`, `{"character": s}` (`""` clears
/// either; or `{"character": {"text": s, "energy"?: 1..5}}`, #6893, or
/// `{"character": {"energy": 1..5}}` alone, the words kept, #7566), or `{"owner_place": {"name", "lat", "lon", "set_at"}}`
/// (`null` clears it), or `{"control": bool}`, `{"local_agent": bool}`, `{"monitor": bool}`,
/// `{"auto_update": bool}` (#8769), `{"speaker_boost": bool}`, or `{"consent": {KEY: bool}, "if": REV}`
/// with exactly one key of [`pai_msgs::consent::FILES`] and the revision
/// the app saw (`if` goes with `consent` alone), or
/// `{"desk_noticing": {"allow": bool, "request_id": N}}` (N a positive
/// integer, the app's send time in Unix ms).
pub fn parse(line: &str, config: &Config) -> Result<Change, String> {
    if line.len() > LINE_MOST {
        return Err("the request is too long".into());
    }
    let value: Value = serde_json::from_str(line).map_err(|_| "the request is not JSON")?;
    let object = value.as_object().ok_or("the request is not an object")?;
    let rev = object.get("if");
    if object.len() != 1 + usize::from(rev.is_some()) {
        return Err("the request holds one change".into());
    }
    let (key, given) = object
        .iter()
        .find(|(key, _)| *key != "if")
        .ok_or("the request holds one change")?;
    if rev.is_some() && key != "consent" {
        return Err("the request holds one change".into());
    }
    let text = given.as_str();
    match key.as_str() {
        "person_name" => {
            let name = fit_name(text.ok_or("name must be text")?)?;
            Ok(Change::PersonName((!name.is_empty()).then_some(name)))
        }
        "display_name" => {
            let name = fit_name(text.ok_or("name must be text")?)?;
            if name.is_empty() {
                return Err("name must be 1 to 64 characters".into());
            }
            Ok(Change::DisplayName(name))
        }
        "timezone" => {
            let zone = text.ok_or("timezone must be text")?.trim();
            if !crate::serve::zone_known(zone, &config.zoneinfo)
                || pai_local_time::LocalTime::zone(zone).is_err()
            {
                return Err(
                    "timezone must be a zone the lamp knows, such as Asia/Ho_Chi_Minh".into(),
                );
            }
            Ok(Change::Zone(zone.to_owned()))
        }
        "language" => crate::serve::language(text.ok_or(crate::serve::LANGUAGE_REFUSED)?)
            .map(Change::Language)
            .ok_or_else(|| crate::serve::LANGUAGE_REFUSED.into()),
        // Checked again here, whatever pai-cloud sent (#5394).
        "voice" => pai_msgs::chosen_voice::fit_voice(text.ok_or("voice must be text")?)
            .map(Change::Voice)
            .map_err(Into::into),
        // `{"text", "energy"?}` (#6893), or the words alone as an older
        // pai-cloud sends them.
        "character" => {
            // The level alone, no `text` (#7566): the words are kept.
            if let Some(asked) = given.as_object()
                && matches!(asked.get("text"), None | Some(Value::Null))
                && let Some(energy) = pai_msgs::chosen_voice::energy_in(given)?
            {
                return Ok(Change::Energy(energy));
            }
            let (words, energy) = match given.as_object() {
                Some(asked) => (
                    asked.get("text").and_then(Value::as_str),
                    pai_msgs::chosen_voice::energy_in(given)?,
                ),
                None => (text, None),
            };
            let words =
                pai_msgs::chosen_voice::fit_character(words.ok_or("character must be text")?)?;
            Ok(Change::Character(words, energy))
        }
        // Rounded again here, whatever pai-cloud sent: root's copy of the
        // rule is the one that writes.
        "owner_place" if given.is_null() => Ok(Change::OwnerPlace(None)),
        "owner_place" => Ok(Change::OwnerPlace(Some(pai_msgs::owner_place::fit(given)?))),
        "control" => Ok(Change::Control(
            given.as_bool().ok_or("control must be true or false")?,
        )),
        // The agent's socket is pai-control's, which runs only while
        // developer access is on: turning the agent on with it off is
        // refused in words, and nothing is written.
        "local_agent" => {
            let on = given.as_bool().ok_or("local_agent must be true or false")?;
            if on && !developer_enabled(config) {
                return Err("turn developer access on first: the local agent's socket is the developer door's".into());
            }
            if on && !agent_ready(config) {
                return Err(AGENT_NOT_READY.into());
            }
            Ok(Change::LocalAgent(on))
        }
        "monitor" => Ok(Change::Monitor(
            given.as_bool().ok_or("monitor must be true or false")?,
        )),
        "auto_update" => Ok(Change::AutoUpdate(
            given.as_bool().ok_or("auto_update must be true or false")?,
        )),
        "speaker_boost" => Ok(Change::SpeakerBoost(
            given
                .as_bool()
                .ok_or("speaker_boost must be true or false")?,
        )),
        // Checked again here, whatever pai-cloud sent.
        "quiet_hours" => pai_local_time::QuietWindow::parse(text.ok_or(QUIET_HOURS_REFUSED)?)
            .map(Change::QuietHours)
            .map_err(|_| QUIET_HOURS_REFUSED.into()),
        // Checked again here, whatever pai-cloud sent (#5500).
        "consent" => {
            let why = "consent holds one of face_expressions, room_sounds or seen_activity, true or false";
            let asked = given
                .as_object()
                .filter(|asked| asked.len() == 1)
                .ok_or(why)?;
            let (key, yes) = asked.iter().next().ok_or(why)?;
            let key = pai_msgs::consent::FILES
                .iter()
                .map(|(known, _)| *known)
                .find(|known| known == key)
                .ok_or(why)?;
            let yes = yes.as_bool().ok_or(why)?;
            let rev = pai_msgs::consent::fit_rev(rev)?;
            Ok(Change::Consent(key, yes, rev.to_owned()))
        }
        // Checked again here, whatever pai-cloud sent (#6543): a yes only
        // with an id above the mark and within a day of the lamp's now; an
        // off whatever its id. `apply` checks a yes again under the lock.
        "desk_noticing" => {
            let why =
                "desk_noticing holds allow, true or false, and request_id, a positive integer";
            let asked = given
                .as_object()
                .filter(|asked| asked.len() == 2)
                .ok_or(why)?;
            let allow = asked.get("allow").and_then(Value::as_bool).ok_or(why)?;
            let id = asked
                .get("request_id")
                .and_then(Value::as_u64)
                .filter(|id| *id > 0)
                .ok_or(why)?;
            if allow {
                let mark =
                    pai_msgs::consent::read_mark(&pai_msgs::consent::mark_in(&config.consent));
                if let Some(why) = desk_refused(id, mark) {
                    return Err(why.into());
                }
            }
            Ok(Change::DeskNoticing(allow, id))
        }
        // Checked again here, whatever pai-cloud sent (#8696).
        "privacy_light" => text
            .and_then(pai_msgs::privacy_light::Look::named)
            .map(Change::PrivacyLight)
            .ok_or_else(|| PRIVACY_LIGHT_REFUSED.into()),
        "privacy_light_get" if given == &Value::Bool(true) => Ok(Change::PrivacyLightGet),
        "privacy_light_get" => Err("privacy_light_get must be true".into()),
        _ => Err("the request names no change this lamp makes".into()),
    }
}

/// What a change wrote, for the reply and for what follows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    /// The reply's `data`.
    pub data: Value,
    /// `pai-schedule` must take the new zone: `zone.env` changed.
    pub restart_schedule: bool,
    /// The voice must take the new language: the language file changed.
    pub restart_voice: bool,
    /// pai-control must follow its drop-in: it was written or removed.
    pub restart_control: bool,
    /// pai-ears must take a new room sounds yes, read only at its start.
    pub restart_ears: bool,
    /// pai-peek must follow its drop-in: the dev monitor was turned on.
    pub restart_peek: bool,
    /// The speaker's pin must be run again: the Loudness boost's drop-in
    /// was written or removed.
    pub restart_speaker: bool,
    /// The journal's line: what changed, never a name.
    pub said: String,
}

/// Remove `path`, durably; one that is not there is removed already.
fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    }
    if let Some(parent) = path.parent() {
        fs::File::open(parent)?.sync_all()?;
    }
    Ok(())
}

/// Make `change` with setup's writers on the files `config` names.
pub fn apply(change: &Change, config: &Config) -> io::Result<Done> {
    apply_or(change, config, pai_msgs::consent::noticing_by_default())
}

/// [`apply`] with `PAI_NOTICING_BY_DEFAULT` given (#7767): `by_default`
/// changes only the app's yeses (`consent` and desk noticing), whose off
/// then keeps a no (`"by":"app"`), as it does with the switch off once the
/// old nos are kept ([`pai_msgs::consent::OLD_NOS_DONE`], slice 6), and
/// whose yes with no file, on by default already, writes nothing.
pub fn apply_or(change: &Change, config: &Config, by_default: bool) -> io::Result<Done> {
    let mut files = Files(config);
    match change {
        Change::PersonName(Some(name)) => {
            files.name(name)?;
            Ok(Done {
                data: json!({"name": name}),
                restart_schedule: false,
                restart_voice: false,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said: format!(
                    "the person's name was changed ({} characters)",
                    name.chars().count()
                ),
            })
        }
        Change::PersonName(None) => {
            remove(&config.name)?;
            Ok(Done {
                data: json!({"name": ""}),
                restart_schedule: false,
                restart_voice: false,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said: "the person's name was removed".into(),
            })
        }
        Change::DisplayName(name) => {
            files.display_name(name)?;
            Ok(Done {
                data: json!({"name": name}),
                restart_schedule: false,
                restart_voice: false,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said: format!(
                    "the lamp's name in the app was changed ({} characters)",
                    name.chars().count()
                ),
            })
        }
        Change::Zone(zone) => {
            let before = fs::read(&config.zone_env).ok();
            files.timezone(zone)?;
            let after = fs::read(&config.zone_env).ok();
            Ok(Done {
                data: json!({"timezone": zone}),
                restart_schedule: before != after,
                restart_voice: false,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                // A zone is no one's name: said, as setup's own line says it.
                said: format!("the time zone is now {zone}"),
            })
        }
        // The journal says only that it changed: never the name or where.
        Change::OwnerPlace(Some(place)) => {
            write_private(
                &pai_msgs::owner_place::beside_name(&config.name),
                pai_msgs::owner_place::text(place).as_bytes(),
            )?;
            Ok(Done {
                data: json!(place),
                restart_schedule: false,
                restart_voice: false,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said: "the owner's place was set".into(),
            })
        }
        Change::Language(code) => {
            let before = fs::read(&config.language).ok();
            files.language(code)?;
            let after = fs::read(&config.language).ok();
            Ok(Done {
                data: json!({"language": code}),
                restart_schedule: false,
                restart_voice: before != after,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said: format!("the language is now {code}"),
            })
        }
        // Written only when it is not there as it should be, so a repeat
        // restarts nothing.
        Change::Control(on) => {
            let changed =
                follow_dropin(&config.control_dropin, *on, CONTROL_DROPIN_TEXT, |text| {
                    files.control_dropin(text)
                })?;
            Ok(Done {
                data: json!({"on": on}),
                restart_schedule: false,
                restart_voice: false,
                restart_control: changed,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said: format!(
                    "developer access is {}{}",
                    if *on { "on" } else { "off" },
                    if changed { "" } else { " already" }
                ),
            })
        }
        // Written only when it is not there as it should be, so a repeat
        // restarts nothing.
        Change::LocalAgent(on) => {
            let path = &config.agent_dropin;
            let text = pai_msgs::local_agent::DROPIN_TEXT.as_bytes();
            let changed = if *on {
                let there = fs::read(path).ok();
                if there.as_deref() != Some(text) {
                    files.agent_dropin(text)?;
                    true
                } else {
                    false
                }
            } else if fs::symlink_metadata(path).is_ok() {
                remove(path)?;
                true
            } else {
                false
            };
            Ok(Done {
                data: json!({"on": on}),
                restart_schedule: false,
                restart_voice: false,
                restart_control: changed,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said: format!(
                    "the local agent is {}{}",
                    if *on { "on" } else { "off" },
                    if changed { "" } else { " already" }
                ),
            })
        }
        // Off reaches here only with no drop-in there (or the helper off):
        // [`close_before_answer`] takes an off that has one to remove.
        Change::Monitor(on) => {
            let changed =
                follow_dropin(&config.monitor_dropin, *on, MONITOR_DROPIN_TEXT, |text| {
                    files.monitor_dropin(text)
                })?;
            Ok(Done {
                data: json!({"on": on}),
                restart_schedule: false,
                restart_voice: false,
                restart_control: false,
                restart_ears: false,
                restart_peek: *on && changed,
                restart_speaker: false,
                said: format!(
                    "the dev monitor is {}{}",
                    if *on { "on" } else { "off" },
                    if changed { "" } else { " already" }
                ),
            })
        }
        Change::AutoUpdate(on) => {
            let changed = keep_line(&config.auto_update_off, (!*on).then_some("off"))?;
            Ok(Done {
                data: json!({"on": on}),
                restart_schedule: false,
                restart_voice: false,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said: format!(
                    "Auto update is {}{}",
                    if *on { "on" } else { "off" },
                    if changed { "" } else { " already" }
                ),
            })
        }
        // Written only when it is not there as it should be, so a repeat
        // runs nothing.
        Change::SpeakerBoost(on) => {
            let changed = follow_dropin(
                &config.speaker_boost_dropin,
                *on,
                pai_msgs::speaker_boost::DROPIN_TEXT,
                |text| files.speaker_boost_dropin(text),
            )?;
            Ok(Done {
                data: json!({"on": on}),
                restart_schedule: false,
                restart_voice: false,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: changed,
                said: format!(
                    "Loudness boost is {}{}",
                    if *on { "on" } else { "off" },
                    if changed { "" } else { " already" }
                ),
            })
        }
        Change::QuietHours(window) => {
            let setting = window.map(|window| window.setting());
            let changed = keep_line(&config.quiet_hours, setting.as_deref())?;
            Ok(Done {
                data: quiet_hours_data(*window),
                restart_schedule: false,
                restart_voice: false,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said: format!(
                    "quiet hours are {}{}",
                    window.map_or_else(|| "off".to_owned(), |window| format!("{window} local")),
                    if changed { "" } else { " already" }
                ),
            })
        }
        Change::Voice(voice) => {
            let path = beside_language(config, "voice");
            let changed = keep_line(&path, voice.as_deref())?;
            Ok(Done {
                data: json!({"provider": "elevenlabs", "voice": voice.as_deref().unwrap_or(""), "speed": 1.0}),
                restart_schedule: false,
                restart_voice: changed,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                // A voice's name is no one's: said, as the language is.
                said: format!(
                    "the chosen voice is now {}",
                    voice.as_deref().unwrap_or("the default")
                ),
            })
        }
        // The journal says only how long the words are, never them.
        // The energy is worked out once, here, and kept: it never restarts
        // the voice, which the words alone shape (#6893). A derived level is
        // the keyword table's. For movement pai-cloud publishes
        // the model's in its place (#7314).
        // A level the owner chose stays through a save of words alone; only
        // a derived one is derived again (the first builder's 18:36 on
        // #7566), and empty words still clear both.
        Change::Character(text, chosen) => {
            let path = beside_language(config, "character");
            let kept = pai_msgs::chosen_voice::energy_kept(&beside_language(config, "energy"));
            let level = text.as_deref().map(|words| match chosen {
                Some(level) => (*level, true),
                None if kept.chosen => (kept.level, true),
                None => (pai_msgs::chosen_voice::energy_of(words), false),
            });
            // Publish the privacy decision before replacing the words. A failed
            // choice must never expose new words under the previous derived level.
            // Clear in reverse order so old chosen words stay protected.
            let energy = beside_language(config, "energy");
            let changed = if let Some((level, chosen)) = level {
                keep_line(
                    &energy,
                    Some(&pai_msgs::chosen_voice::energy_line(level, chosen)),
                )?;
                keep_line(&path, text.as_deref())?
            } else {
                let changed = keep_line(&path, None)?;
                keep_line(&energy, None)?;
                changed
            };
            Ok(Done {
                data: json!({
                    "text": text.as_deref().unwrap_or(""),
                    "energy": level.map_or(1, |(level, _)| level),
                }),
                restart_schedule: false,
                restart_voice: changed,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said: match text {
                    Some(text) => format!(
                        "the character's words were set ({} characters)",
                        text.chars().count()
                    ),
                    None => "the character's words were cleared".into(),
                },
            })
        }
        // The level alone (#7566): kept as the owner's choice beside the
        // words, which stay as they are; like any energy, it never restarts
        // the voice.
        Change::Energy(level) => {
            let words = fs::read_to_string(beside_language(config, "character"))
                .ok()
                .map(|words| words.trim().to_owned())
                .filter(|words| !words.is_empty());
            keep_line(
                &beside_language(config, "energy"),
                Some(pai_msgs::chosen_voice::energy_line(*level, true).as_str()),
            )?;
            Ok(Done {
                data: json!({
                    "text": words.as_deref().unwrap_or(""),
                    "energy": level,
                }),
                restart_schedule: false,
                restart_voice: false,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said: format!("the character's movement level was set to {level}"),
            })
        }
        Change::Consent(key, yes, seen) => {
            use pai_msgs::consent;
            let path = consent::file_in(&config.consent, key)
                .ok_or_else(|| io::Error::other("no such yes"))?;
            let words = match *key {
                consent::ROOM_SOUNDS => "room sounds",
                consent::SEEN_ACTIVITY => "seen activity",
                _ => "face expressions",
            };
            // One change at a time, the helper's (the socket starts one per
            // connection), the voice's and the reset's alike. A state that
            // can't be read is put back as a fresh boundary first, so no
            // revision from before it matches.
            let held = consent::hold(&config.consent)?;
            let now = held.rev(key)?;
            // The readers' one rule (#7767): with the default on, no file
            // is a yes already, and a kept no is no.
            let before = consent::read_or(&path, key, by_default).yes;
            let unchanged = |data: Value, said: String| Done {
                data,
                restart_schedule: false,
                restart_voice: false,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said,
            };
            // A tap made against another revision (a retry of one already
            // applied, or one made before a later change at the lamp):
            // nothing changes, and the reply is what the lamp keeps now.
            if *seen != now {
                return Ok(unchanged(
                    json!({"stale": { key.to_string(): before }, "rev": { key.to_string(): now }}),
                    format!(
                        "the {words} yes was asked from an older view in the app: left as it is"
                    ),
                ));
            }
            // A yes that stands already is left as it is (the voice's
            // stays the voice's; a default's writes nothing and restarts
            // nothing, #7767). An off is an explicit "no": it always renews
            // the revision, even with no yes there, so no set made against
            // the one before it applies after.
            if *yes && before {
                return Ok(unchanged(
                    json!({"done": { key.to_string(): true }, "rev": { key.to_string(): now }}),
                    format!("the {words} yes is on from the app already"),
                ));
            }
            // The state's fresh revision first, then the yes: a yes that
            // fails after it leaves the key `gone-REV`, every revision
            // from before stale.
            // Where a missing file is on (#7767, [`keeps_no`]), the off
            // keeps a no in place of the removal, its fresh revision first
            // all the same.
            let at = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            let rev = if *yes {
                held.keep_yes(key, at, consent::BY_APP)?
            } else if keeps_no(config, by_default) {
                held.keep_no(key, at, consent::BY_APP)?
            } else {
                held.take_back(key)?
            };
            Ok(Done {
                data: json!({"done": { key.to_string(): *yes }, "rev": { key.to_string(): rev }}),
                restart_schedule: false,
                restart_voice: false,
                restart_control: false,
                restart_ears: *yes && *key == consent::ROOM_SOUNDS,
                restart_peek: false,
                restart_speaker: false,
                said: format!(
                    "the {words} yes is {} from the app{}",
                    if *yes { "on" } else { "off" },
                    if !*yes && !before { " already" } else { "" }
                ),
            })
        }
        // All under the mark's lock (Twelve's P2 on #7551): a yes checked
        // again against the mark there, so a stop by voice between `parse`
        // and here refuses it. The mark raised before a yes is kept, and
        // after an off is made, so a failed write never leaves a yes without
        // its mark; an off's id past a day ahead raises it only to now.
        Change::DeskNoticing(yes, id) => {
            let key = pai_msgs::consent::SEEN_ACTIVITY;
            let path = pai_msgs::consent::file_in(&config.consent, key)
                .ok_or_else(|| io::Error::other("no such yes"))?;
            let lock = pai_msgs::consent::lock_mark(&config.consent)?;
            // The folder held after the mark's lock, never before (#5500):
            // each write keeps a fresh revision first, so a `consent.set`
            // of seen activity made before it is stale after.
            let held = pai_msgs::consent::hold(&config.consent)?;
            let before = pai_msgs::consent::read_or(&path, key, by_default).yes;
            let at = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            if *yes {
                if let Some(why) = desk_refused(*id, lock.read()) {
                    return Err(io::Error::other(Refused(why)));
                }
                lock.raise(*id)?;
                if !before {
                    held.keep_yes(key, at, pai_msgs::consent::BY_APP)?;
                }
            } else {
                if keeps_no(config, by_default) {
                    held.keep_no(key, at, pai_msgs::consent::BY_APP)?;
                } else {
                    held.take_back(key)?;
                }
                let id = if pai_msgs::consent::too_far_ahead(*id) {
                    pai_msgs::consent::now_unix_ms()
                } else {
                    *id
                };
                lock.raise(id)?;
            }
            drop(held);
            drop(lock);
            Ok(Done {
                data: json!({ key: *yes }),
                restart_schedule: false,
                restart_voice: false,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said: format!(
                    "the seen activity yes is {} from the app's desk noticing{}",
                    if *yes { "on" } else { "off" },
                    if *yes == before { " already" } else { "" }
                ),
            })
        }
        // Kept whole (beside, then renamed), root's, 0600: only the voice's
        // ring worker (root) reads it, and pai-cloud asks here for it.
        Change::PrivacyLight(look) => {
            let path = &config.privacy_light;
            if let Some(folder) = path.parent()
                && !folder.exists()
            {
                use std::os::unix::fs::DirBuilderExt;
                fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(folder)?;
            }
            let temporary =
                crate::serve::stage(path, &pai_msgs::privacy_light::bytes(*look), 0o600)?;
            crate::serve::put_in_place(&temporary, path)?;
            let kept = pai_msgs::privacy_light::read(path);
            Ok(Done {
                data: json!({"look": kept.name()}),
                restart_schedule: false,
                restart_voice: false,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said: format!("the privacy light is now {}", kept.name()),
            })
        }
        Change::PrivacyLightGet => Ok(Done {
            data: json!({"look": pai_msgs::privacy_light::read(&config.privacy_light).name()}),
            restart_schedule: false,
            restart_voice: false,
            restart_control: false,
            restart_ears: false,
            restart_peek: false,
            restart_speaker: false,
            said: "the privacy light was read".into(),
        }),
        Change::OwnerPlace(None) => {
            remove(&pai_msgs::owner_place::beside_name(&config.name))?;
            Ok(Done {
                data: json!({"cleared": true}),
                restart_schedule: false,
                restart_voice: false,
                restart_control: false,
                restart_ears: false,
                restart_peek: false,
                restart_speaker: false,
                said: "the owner's place was cleared".into(),
            })
        }
    }
}

/// Whether an app's off keeps a no in place of the removal (#7767): with
/// the switch on, and once the old nos are kept with it off too, so on, off,
/// on still reads it as no, as the voice's stop.
fn keeps_no(config: &Config, by_default: bool) -> bool {
    by_default || pai_msgs::consent::old_nos_done(&config.consent)
}

/// A drop-in at `path` made to follow `on`: written with `write` when it
/// does not hold `text` exactly, removed when off. Whether it changed, so a
/// repeat restarts nothing.
fn follow_dropin(
    path: &Path,
    on: bool,
    text: &str,
    write: impl FnOnce(&[u8]) -> io::Result<()>,
) -> io::Result<bool> {
    if on {
        if fs::read(path).ok().as_deref() == Some(text.as_bytes()) {
            return Ok(false);
        }
        write(text.as_bytes())?;
        return Ok(true);
    }
    if fs::symlink_metadata(path).is_err() {
        return Ok(false);
    }
    remove(path)?;
    Ok(true)
}

/// `line` kept at `path` as one line, root's, 0644 (the voice reads it as
/// `lampos`), or the file removed for `None`; whether its bytes changed.
fn keep_line(path: &Path, line: Option<&str>) -> io::Result<bool> {
    let before = fs::read(path).ok();
    match line {
        Some(line) => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            let temporary = crate::serve::stage(path, format!("{line}\n").as_bytes(), 0o644)?;
            crate::serve::put_in_place(&temporary, path)?;
        }
        None => remove(path)?,
    }
    Ok(before != fs::read(path).ok())
}

/// The consent folder's revisions put in place if missing or unreadable
/// ([`pai_msgs::consent::Held::revs`], #5500), on each connection before
/// its request is read, so a `consent.get` after any change helper start
/// gives a real revision; a folder that is not there is left so. Why it
/// failed, for the journal.
pub fn consent_boundary(config: &Config) -> Result<(), String> {
    match pai_msgs::consent::hold(&config.consent).and_then(|held| held.revs()) {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "the consent revisions could not be kept: {}",
            error.kind()
        )),
    }
}

/// The refusal of every request without `--enable`.
pub const OFF: &str = "changes after setup are off";

/// The helper's reply line to one request: `{"done": data}` or
/// `{"refused": why}`; a yes from the app's, `{"done": {KEY: bool}, "rev":
/// {KEY: REV}}` or `{"stale": {KEY: bool}, "rev": {KEY: REV}}`, as it is.
/// A refusal never holds what was asked.
pub fn answer(line: &str, config: &Config, enabled: bool) -> (Value, Option<Done>) {
    if !enabled {
        return (json!({ "refused": OFF }), None);
    }
    let change = match parse(line.trim_end_matches(['\n', '\r']), config) {
        Ok(change) => change,
        Err(why) => return (json!({"refused": why}), None),
    };
    match apply(&change, config) {
        Ok(done) if matches!(change, Change::Consent(..)) => (done.data.clone(), Some(done)),
        Ok(done) => (json!({"done": done.data}), Some(done)),
        Err(error) => match error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<Refused>())
        {
            Some(Refused(why)) => (json!({ "refused": why }), None),
            None => (
                json!({"refused": format!("the change could not be saved: {}", error.kind())}),
                None,
            ),
        },
    }
}

/// [`answer`], with lamp-update's lock in `records` for a new language
/// (#4473, Fourth's P2 on #4485): the voice restarts after it, and a round
/// puts its build back when a unit it watches restarts within its watch.
/// So the lock is taken before anything is written, waited for as turning
/// developer access off waits for it ([`CLOSE_LOCK_MOST`], under
/// pai-cloud's wait for the reply): the change before it holds it until
/// the voice has restarted (#5394), so one made meanwhile waits and then
/// applies. Still held then, the change is refused with [`STILL_APPLYING`]
/// and nothing is written. Otherwise the lock is given back with the
/// reply, to hold through the voice's restart, or let go at once when
/// there is none (the same language).
pub fn answer_holding(
    line: &str,
    config: &Config,
    enabled: bool,
    records: &pai_update::records::Records,
    ears: &mut impl Ears,
) -> (Value, Option<Done>, Option<pai_update::records::Lock>) {
    // This branch releases the lock before the separately scheduled
    // Control restart. Account creation and publication share one wait.
    if let Some((reply, done)) = answer_agent_on(line, config, enabled, records, ears, &mut System)
    {
        return (reply, done, None);
    }
    // The chosen voice and character restart the voice too (#5394).
    let language = enabled
        && matches!(
            parse(line.trim_end_matches(['\n', '\r']), config),
            Ok(Change::Language(_) | Change::Voice(_) | Change::Character(..))
        );
    if !language {
        let (reply, done) = answer(line, config, enabled);
        return (reply, done, None);
    }
    let lock = match unlocked(ears, records, CLOSE_LOCK_EVERY, CLOSE_LOCK_MOST) {
        Ok(lock) => lock,
        Err(why) if why == STILL_HELD => {
            return (json!({ "refused": STILL_APPLYING }), None, None);
        }
        Err(why) => return (json!({ "refused": why }), None, None),
    };
    let (reply, done) = answer(line, config, enabled);
    let held = done
        .as_ref()
        .filter(|done| done.restart_voice)
        .map(|_| lock);
    (reply, done, held)
}

/// The app's restart and shutdown (`system.reboot`, `system.shutdown`;
/// #2193, #3697): `pai_keeper::restart`'s requests, answers and update
/// lock, the keeper's own.
pub use pai_keeper::restart::Power;

/// How long a restart from the app waits for the voice to rest between
/// turns before it restarts all the same: the keeper's own bound.
pub const REST_MOST: Duration = QUIET;

/// What `pai-skills` (`keys::TURN_OFF_UNIT`) may ask the helper: the
/// turn-off its unplug sends after a confirmed fold and a spoken yes
/// (#5747), exactly the app's shutdown request, and nothing else.
pub fn turn_off_asker_may(line: &str) -> bool {
    Power::of(line) == Some(Power::Shutdown)
}

/// Write `reply` as one line to the caller: whether it was taken. A failed
/// write or flush (the caller gone) is never an error: what the change
/// wrote still gets its restart (Reviewer 3's P2 on #10737).
pub fn reply_sent(out: &mut impl io::Write, reply: &Value) -> bool {
    writeln!(out, "{reply}").is_ok() && out.flush().is_ok()
}

/// What the voice (`keys::VOICE_UNIT`) may ask the helper: the language or
/// the voice, one of them, `{"language": string}` or `{"voice": string}`,
/// as the app's `language.set` and `voice.set` send them, and nothing else.
/// The value is checked again as any change is.
pub fn voice_asker_may(line: &str) -> bool {
    serde_json::from_str::<Value>(line.trim_end_matches(['\n', '\r']))
        .ok()
        .and_then(|value| value.as_object().cloned())
        .is_some_and(|object| {
            object.len() == 1
                && object.iter().all(|(key, value)| {
                    matches!(key.as_str(), "language" | "voice") && value.is_string()
                })
        })
}

/// The reply to a restart or shutdown that `line` asks, read against
/// lamp-update's lock in `records`, and the lock to hold while acting when
/// it is to act; `None` when `line` asks neither. Off (no `--enable`),
/// refused as every change is.
pub fn power(
    line: &str,
    enabled: bool,
    records: &pai_update::records::Records,
) -> Option<(Power, Value, Option<pai_update::records::Lock>)> {
    let power = Power::of(line)?;
    if !enabled {
        return Some((power, json!({ "refused": OFF }), None));
    }
    let lock = pai_keeper::restart::update_lock(records);
    let (reply, go) = power.reply(lock.as_ref().map(|_| ()).map_err(Clone::clone));
    Some((power, reply, lock.ok().filter(|_| go)))
}

/// A restart from the app, once answered: wait for the voice to rest
/// between turns (5 s resting, nobody heard, nothing said), at most
/// [`REST_MOST`], then `restart`, all the same if it never rested, as the
/// keeper's restart does. What happened, for the journal.
pub fn restart_when_rested(
    ears: &mut impl Ears,
    restart: impl FnOnce() -> Result<(), String>,
) -> String {
    when_rested(ears, "pai.target", restart)
}

/// [`restart_when_rested`] for any `unit`, named in what it says: the
/// voice after a new language too (#4473).
pub fn when_rested(
    ears: &mut impl Ears,
    unit: &str,
    restart: impl FnOnce() -> Result<(), String>,
) -> String {
    let waited = match wait_for_rest(ears, pai_update::quiet::BETWEEN_TURNS, REST_MOST) {
        Ok(()) => "the voice rested".to_owned(),
        Err(why) => format!(
            "the voice did not rest within {} s ({why})",
            REST_MOST.as_secs()
        ),
    };
    match restart() {
        Ok(()) => format!("{waited}; {unit} restarted"),
        Err(why) => format!("{waited}; {unit} could not be restarted: {why}"),
    }
}

/// What the voice says on the bus, for [`wait_for_quiet`]. Injected for tests.
pub trait Ears {
    /// What the voice said in the next `wait`, which this takes.
    fn listen(&mut self, wait: Duration) -> Vec<Heard>;
    /// Monotonic milliseconds.
    fn now_ms(&mut self) -> u64;
}

/// Wait until the lamp is quiet as an update judges it before it restarts
/// the voice (`pai_update::quiet`): the voice resting, nobody heard and
/// nothing said for 45 s. At most `most`; why not, when it never was.
pub fn wait_for_quiet(ears: &mut impl Ears, most: Duration) -> Result<(), String> {
    wait_for_rest(ears, QUIET, most)
}

/// How long [`quiet_and_unlocked`] waits before it looks for lamp-update's
/// lock again while an update holds it.
pub const UPDATE_LOOK_EVERY: Duration = Duration::from_secs(10);

/// The voice resting, nobody heard and nothing said, for `rest`
/// ([`QUIET`], as [`wait_for_quiet`], or [`KEY_CHANGE_QUIET`] for a key),
/// and then lamp-update's lock, for the caller to hold
/// through a restart of its own: a round restarts and watches the lamp's
/// units, and puts its build back when one it restarted changes process
/// within its watch (`updates.md` step 9, `MainPID`), so a zone's
/// `pai-schedule` restart or a voice restart for new keys must never fall
/// in it. While an update holds the lock, the quiet is waited for again
/// [`UPDATE_LOOK_EVERY`] later, or once `most` is spent if that comes
/// first. At most `most` in all; why not.
pub fn quiet_and_unlocked(
    ears: &mut impl Ears,
    records: &pai_update::records::Records,
    rest: Duration,
    most: Duration,
) -> Result<pai_update::records::Lock, String> {
    let started = ears.now_ms();
    let mut installing = false;
    loop {
        let spent = Duration::from_millis(ears.now_ms().saturating_sub(started));
        if let Err(why) = wait_for_rest(ears, rest, most.saturating_sub(spent)) {
            return Err(if installing {
                format!("an update was installing, and then {why}")
            } else {
                why
            });
        }
        match records.lock() {
            Ok(lock) => return Ok(lock),
            Err(why) if why.kind() == io::ErrorKind::WouldBlock => installing = true,
            Err(why) => return Err(format!("the update's state could not be checked: {why}")),
        }
        let spent = Duration::from_millis(ears.now_ms().saturating_sub(started));
        if spent >= most {
            return Err("an update was installing all along".into());
        }
        // Never past `most`: a one-pass caller's bound holds while an update
        // holds the lock too (Reviewer-lead's P2 on #10028).
        ears.listen(UPDATE_LOOK_EVERY.min(most.saturating_sub(spent)));
    }
}

/// lamp-update's lock alone, with no quiet: for pai-control, whose restart
/// makes no sound but must still never fall in a round's watch. Looked for
/// every `every`, at most `most`; why not.
pub fn unlocked(
    ears: &mut impl Ears,
    records: &pai_update::records::Records,
    every: Duration,
    most: Duration,
) -> Result<pai_update::records::Lock, String> {
    let started = ears.now_ms();
    loop {
        match records.lock() {
            Ok(lock) => return Ok(lock),
            Err(why) if why.kind() == io::ErrorKind::WouldBlock => {}
            Err(why) => return Err(format!("the update's state could not be checked: {why}")),
        }
        if ears.now_ms().saturating_sub(started) >= most.as_millis() as u64 {
            return Err(STILL_HELD.into());
        }
        ears.listen(every);
    }
}

/// Why [`unlocked`] gave up: the lock was held all along.
pub const STILL_HELD: &str = "an update was installing all along";

/// How long turning developer access off, and a change that restarts the
/// voice, wait for lamp-update's lock before they refuse: under
/// pai-cloud's 10 s wait for this helper (`pai_cloud::settings::WAIT`),
/// so the app hears the result, never a timeout.
pub const CLOSE_LOCK_MOST: Duration = Duration::from_secs(8);
/// How often it looks for the lock meanwhile.
pub const CLOSE_LOCK_EVERY: Duration = Duration::from_secs(1);
/// The refusal of a change that restarts the voice while the lock is held
/// past [`CLOSE_LOCK_MOST`]: by the change before it, still waiting for the
/// voice to rest (at most [`REST_MOST`]), or by an update; which one is not
/// told, so the words fit both.
pub const STILL_APPLYING: &str = "the lamp is still applying a change; try again in a moment";
/// The refusal while an update holds the lock past [`CLOSE_LOCK_MOST`].
pub const CLOSE_INSTALLING: &str = "an update is installing: try again in a few minutes";
/// Said when the drop-in is gone but pai-control did not stop (or, for the
/// local agent, did not restart).
pub const CLOSE_MAY_STAY_OPEN: &str = "the door may stay open until the lamp next restarts";

/// What the local agent's switch is refused with while the lamp lacks the
/// agent's group, user or socket folder and they were not made: a unit that
/// names the group or the folder does not start, and pai-control (the
/// developer door too) would be down. The owner's tap makes all three first
/// ([`answer_agent_on`]), so this is only said where that was not run.
pub const AGENT_NOT_READY: &str =
    "the local agent's user, group or socket folder is not on this lamp yet";

fn developer_enabled(config: &Config) -> bool {
    let paths = pai_update::developer::Paths::new(&config.control_dropin);
    if paths.installed() {
        paths.enabled().unwrap_or(false)
    } else {
        // Older installations have only the original Control opt-in.
        fs::symlink_metadata(&config.control_dropin).is_ok()
    }
}

/// Whether the agent's group is in the group file and its socket folder is
/// there.
fn agent_ready(config: &Config) -> bool {
    let group = pai_msgs::local_agent::GROUP;
    fs::read_to_string(&config.agent_group_file).is_ok_and(|text| {
        text.lines()
            .any(|line| line.split(':').next() == Some(group))
    }) && config.agent_folder.is_dir()
}

/// The lamp's accounts, as the change helper makes the local agent's: the
/// fixed group, the fixed user and the socket's folder, never anything a
/// request names. Injected for tests.
pub trait Accounts {
    fn has_group(&self, group: &str) -> bool;
    fn has_user(&self, user: &str) -> bool;
    /// A system group `group`; why not.
    fn make_group(&mut self, group: &str) -> Result<(), String>;
    /// The unprivileged user `user` with a home and a shell, in `group` and no
    /// other, no password, no sudo; why not.
    fn make_user(&mut self, user: &str, group: &str) -> Result<(), String>;
    /// The folder `path`, 0755 and `lampos`'s; why not.
    fn make_folder(&mut self, path: &std::path::Path) -> Result<(), String>;
}

/// The real accounts: `/etc/group` and `/etc/passwd` read here, and each step
/// run by systemd itself as a **transient unit** (`systemd-run --wait`), not by
/// this helper: the helper's own unit is sandboxed (`ProtectSystem=strict`,
/// `ProtectHome=yes`) and rightly so, and the steps need `/home` and `/run`,
/// which a wider unit would give the helper for every change. Each unit runs
/// one fixed program with the constants' arguments and nothing else, and ends.
pub struct System;

impl System {
    fn run(program: &str, args: &[&str]) -> Result<(), String> {
        match std::process::Command::new("/usr/bin/systemd-run")
            .args(["--wait", "--collect", "--quiet", "--"])
            .arg(program)
            .args(args)
            .status()
        {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(format!("{program}: {status}")),
            Err(error) => Err(format!("systemd-run: {error}")),
        }
    }
    fn listed(file: &str, name: &str) -> bool {
        fs::read_to_string(file).is_ok_and(|text| {
            text.lines()
                .any(|line| line.split(':').next() == Some(name))
        })
    }
}

impl Accounts for System {
    fn has_group(&self, group: &str) -> bool {
        Self::listed("/etc/group", group)
    }
    fn has_user(&self, user: &str) -> bool {
        Self::listed("/etc/passwd", user)
    }
    fn make_group(&mut self, group: &str) -> Result<(), String> {
        Self::run("/usr/sbin/groupadd", &["--system", group])
    }
    fn make_user(&mut self, user: &str, group: &str) -> Result<(), String> {
        // Its primary group is the agents' group, so no group of its own can
        // clash with one the lamp already has by the user's name.
        Self::run(
            "/usr/sbin/useradd",
            &[
                "--create-home",
                "--shell",
                "/bin/bash",
                "--no-user-group",
                "--gid",
                group,
                user,
            ],
        )
    }
    fn make_folder(&mut self, path: &std::path::Path) -> Result<(), String> {
        let path = path.to_string_lossy();
        Self::run(
            "/usr/bin/install",
            &["-d", "-m", "0755", "-o", "pai", "-g", "pai", &path],
        )
    }
}

/// Handle only a request to enable Local Agent. Take the updater lock
/// even for an installed account. A migration may be between its final
/// control check and the stop of this helper. Recheck the developer
/// setting and the account under that lock and publish before releasing.
pub fn answer_agent_on(
    line: &str,
    config: &Config,
    enabled: bool,
    records: &pai_update::records::Records,
    ears: &mut impl Ears,
    accounts: &mut impl Accounts,
) -> Option<(Value, Option<Done>)> {
    let line = line.trim_end_matches(['\n', '\r']);
    if !enabled || line.len() > LINE_MOST {
        return None;
    }
    let asked: Value = serde_json::from_str(line).ok()?;
    let object = asked.as_object()?;
    if object.len() != 1 || object.get("local_agent") != Some(&Value::Bool(true)) {
        return None;
    }
    let _held = match unlocked(ears, records, CLOSE_LOCK_EVERY, CLOSE_LOCK_MOST) {
        Ok(lock) => lock,
        Err(_) => return Some((json!({ "refused": CLOSE_INSTALLING }), None)),
    };
    if !developer_enabled(config) {
        return Some(answer(line, config, enabled));
    }
    let (group, user) = (pai_msgs::local_agent::GROUP, pai_msgs::local_agent::USER);
    let made = (|| {
        if !accounts.has_group(group) {
            accounts.make_group(group)?;
        }
        if !accounts.has_user(user) {
            accounts.make_user(user, group)?;
        }
        if !config.agent_folder.is_dir() {
            accounts.make_folder(&config.agent_folder)?;
        }
        Ok::<(), String>(())
    })();
    Some(match made {
        Ok(()) => answer(line, config, enabled),
        Err(why) => (
            json!({
                "refused": format!("the agent's user could not be set up: {why}")
            }),
            None,
        ),
    })
}

/// Said when pai-peek's drop-in is gone but it did not stop (#5883).
pub const MONITOR_MAY_STAY_OPEN: &str =
    "the dev monitor is off, but its page may stay open until the lamp next restarts";

/// systemd, as the change helper drives it for pai-control. Injected for tests.
pub trait Systemd {
    /// `systemctl` with `args`; why not, when it failed.
    fn systemctl(&mut self, args: &[&str]) -> Result<(), String>;
    /// Whether a reader needs restoration if this transition stops it.
    fn active(&mut self, _unit: &str) -> Result<bool, String> {
        Err("service state query is unavailable".into())
    }
    /// Whether `unit` is on this lamp at all, asked after its restart
    /// failed: false only when systemd has no such unit or it is masked, so
    /// there is nothing to restart. One that does not say is taken as there,
    /// so a failed restart stays a failure.
    fn here(&mut self, _unit: &str) -> Result<bool, String> {
        Ok(true)
    }
}

/// Whether a unit is on this lamp, from systemd's `LoadState`: `loaded`
/// is; `not-found` and `masked` are not, nothing to restart; any other
/// state (`error`, `bad-setting`) is a fault, not an absence.
pub fn here_by_load_state(state: &str) -> Result<bool, String> {
    match state {
        "loaded" => Ok(true),
        "not-found" | "masked" => Ok(false),
        other => Err(format!("its load state is {other:?}")),
    }
}

/// The real one: `/usr/bin/systemctl`.
pub struct Systemctl;

impl Systemd for Systemctl {
    fn active(&mut self, unit: &str) -> Result<bool, String> {
        let output = std::process::Command::new("/usr/bin/systemctl")
            .args(["show", "--property=ActiveState", "--value", unit])
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(format!("cannot read {unit} state: {}", output.status));
        }
        match String::from_utf8_lossy(&output.stdout).trim() {
            "active" | "reloading" | "activating" => Ok(true),
            "inactive" | "failed" | "deactivating" => Ok(false),
            _ => Err(format!("unknown active state for {unit}")),
        }
    }
    fn here(&mut self, unit: &str) -> Result<bool, String> {
        let output = std::process::Command::new("/usr/bin/systemctl")
            .args(["show", "--property=LoadState", "--value", unit])
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(format!("cannot read {unit} load state: {}", output.status));
        }
        here_by_load_state(String::from_utf8_lossy(&output.stdout).trim())
    }
    fn systemctl(&mut self, args: &[&str]) -> Result<(), String> {
        match std::process::Command::new("/usr/bin/systemctl")
            .args(args)
            .status()
        {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(status.to_string()),
            Err(error) => Err(error.to_string()),
        }
    }
}

/// A clock that only waits, for [`unlocked`] where no voice is listened to.
pub struct Clock(std::time::Instant);

impl Default for Clock {
    fn default() -> Self {
        Self(std::time::Instant::now())
    }
}

impl Ears for Clock {
    fn listen(&mut self, wait: Duration) -> Vec<Heard> {
        std::thread::sleep(wait);
        Vec::new()
    }
    fn now_ms(&mut self) -> u64 {
        self.0.elapsed().as_millis() as u64
    }
}

/// Developer access changed (installed-versus-legacy chosen under the updater
/// lock), or developer access turned off while pai-control's drop-in is there, the
/// local agent turned off while its drop-in is there, or the dev monitor
/// (#5883) turned off while pai-peek's drop-in is there: the door is closed
/// before the app is told. lamp-update's lock first, at most
/// [`CLOSE_LOCK_MOST`], else refused with nothing changed; then, holding it,
/// the drop-in removed (developer off also the agent's), `daemon-reload` and
/// `restart` of its unit (pai-control: with the drop-in gone it starts with
/// the door shut and serves only the owner's side, so no computer can reach
/// the lamp and the voice's yes records, skill runs and apps keep working;
/// pai-peek, for the dev monitor, is stopped, and only once it stopped its
/// kept turns removed, [`MONITOR_KEPT`], #9211: never before, since its stop
/// writes the turns over since its last look), and only then the reply,
/// which this returns for the caller to write. A restart or stop that failed
/// is said, never claimed closed; kept turns that could not be removed are
/// said too ([`MONITOR_KEPT_STAYS`]). `None` when `line` is not such
/// a request: it is answered by [`answer`] as any other.
pub fn close_before_answer(
    line: &str,
    config: &Config,
    enabled: bool,
    records: &pai_update::records::Records,
    ears: &mut impl Ears,
    systemd: &mut impl Systemd,
) -> Option<(Value, Option<Done>)> {
    if !enabled {
        return None;
    }
    let parsed = parse(line.trim_end_matches(['\n', '\r']), config);
    // Installation can add the Bridge unit while this request waits. Choose
    // the implementation only under the updater lock, and retain that lock
    // through legacy writes/restarts as well as the kit transition.
    let control_lock = if matches!(parsed, Ok(Change::Control(_) | Change::LocalAgent(false))) {
        match unlocked(ears, records, CLOSE_LOCK_EVERY, CLOSE_LOCK_MOST) {
            Ok(lock) => Some(lock),
            Err(_) => return Some((json!({"refused": CLOSE_INSTALLING}), None)),
        }
    } else {
        None
    };
    if let Ok(Change::Control(on)) = &parsed {
        let developer = pai_update::developer::Paths::new(&config.control_dropin);
        if developer.installed() {
            return Some(
                match developer.change(*on, &mut |args| match args {
                    ["active", unit] => systemd.active(unit),
                    _ => systemd.systemctl(args).map(|()| true),
                }) {
                    Ok(()) => (json!({"done": {"on": on, "closed": !on}}), None),
                    Err(why) => (json!({"refused": why}), None),
                },
            );
        }
        if *on
            || (fs::symlink_metadata(&config.control_dropin).is_err()
                && fs::symlink_metadata(&config.agent_dropin).is_err())
        {
            let (reply, mut done) = answer(line, config, enabled);
            if let Some(done) = &mut done
                && done.restart_control
            {
                if let Err(why) = systemd
                    .systemctl(&["daemon-reload"])
                    .and_then(|()| systemd.systemctl(&["restart", CONTROL_UNIT]))
                {
                    return Some((json!({"refused": why}), None));
                }
                done.restart_control = false;
            }
            return Some((reply, done));
        }
    }
    let there = |path: &Path| fs::symlink_metadata(path).is_ok();
    // Developer access off removes the agent's drop-in too: its socket is
    // the developer door's, and a later developer yes must not reopen the
    // agent without the owner's own yes. The agent off alone removes only its
    // drop-in and keeps the developer door, so the unit is restarted then
    // (a stop only when developer access is off as well).
    let (files, what, unit, part, note, restart): (Vec<&Path>, &str, &str, &str, &str, bool) =
        match parsed {
            // The agent's drop-in first, the developer's last: a removal that
            // fails then leaves the retry on this path. An agent drop-in left
            // with no developer one beside it is cleared too.
            Ok(Change::Control(false))
                if there(&config.control_dropin) || there(&config.agent_dropin) =>
            {
                (
                    vec![
                        config.agent_dropin.as_path(),
                        config.control_dropin.as_path(),
                    ],
                    "developer access",
                    CONTROL_UNIT,
                    "pai-control",
                    CLOSE_MAY_STAY_OPEN,
                    // A restart, never a stop: with the drop-in gone the unit
                    // starts again with the door shut (no `PAI_CONTROL=on`:
                    // nothing listens on the network), and goes on serving
                    // what the product needs of it (the voice's yes records,
                    // pai-tasks' mints, the run socket, the apps' socket).
                    true,
                )
            }
            // Finish an absent Off under the lock too. Falling through
            // would allow another helper to enable between check and reply.
            Ok(Change::LocalAgent(false)) if !there(&config.agent_dropin) => {
                return Some(answer(line, config, enabled));
            }
            Ok(Change::LocalAgent(false)) => (
                vec![config.agent_dropin.as_path()],
                "the local agent",
                CONTROL_UNIT,
                "pai-control",
                CLOSE_MAY_STAY_OPEN,
                // Always restarted, as developer access off is: what the
                // product needs of pai-control goes on without the door.
                true,
            ),
            Ok(Change::Monitor(false)) if there(&config.monitor_dropin) => (
                vec![config.monitor_dropin.as_path()],
                "the dev monitor",
                PEEK_UNIT,
                "pai-peek",
                MONITOR_MAY_STAY_OPEN,
                false,
            ),
            _ => return None,
        };
    // The dev monitor's kept turns (#9211): removed only once pai-peek
    // stopped.
    let kept_new = config.monitor_kept.with_extension("jsonl.new");
    let after: Vec<&Path> = if unit == PEEK_UNIT {
        vec![config.monitor_kept.as_path(), kept_new.as_path()]
    } else {
        Vec::new()
    };
    let _held = match control_lock {
        Some(lock) => lock,
        None => match unlocked(ears, records, CLOSE_LOCK_EVERY, CLOSE_LOCK_MOST) {
            Ok(lock) => lock,
            Err(_) => return Some((json!({ "refused": CLOSE_INSTALLING }), None)),
        },
    };
    // A removal that fails does not stop the rest: the unit is still reloaded
    // and stopped (or restarted), so the door is not left open with its drop-in
    // half gone, and the failure is then answered in words.
    let mut failed = None;
    for file in files {
        if there(file)
            && let Err(error) = remove(file)
        {
            failed.get_or_insert(error.kind());
        }
    }
    // A restart only when every removal worked: a drop-in left in place
    // would start pai-control with the door open again at once (Heron on
    // #7998), so then it is stopped, as before, and stays down until its
    // next start.
    let (verb, did) = if restart && failed.is_none() {
        ("restart", "restarted")
    } else {
        ("stop", "stopped")
    };
    let stopped = systemd
        .systemctl(&["daemon-reload"])
        .and_then(|()| systemd.systemctl(&[verb, unit]));
    // Refused, and said in full: what could not be removed, and whether
    // the unit was nevertheless stopped (it comes back at its next start
    // while a drop-in is still there) or the stop failed too.
    if let Some(kind) = failed {
        let then = match &stopped {
            Ok(()) => format!(
                "; {part} was {did} for now, and comes back at its next start while the drop-in is there"
            ),
            Err(why) => format!("; {part} did not {verb} either ({why})"),
        };
        return Some((
            json!({"refused": format!("the change could not be saved: {kind}{then}")}),
            None,
        ));
    }
    // Never before the stop: pai-peek writes the turns over since its last
    // look as it stops. A stop that failed leaves them to its next start.
    let mut kept_failed = None;
    if stopped.is_ok() {
        for file in after {
            if there(file)
                && let Err(error) = remove(file)
            {
                kept_failed.get_or_insert(error.kind());
            }
        }
    }
    let (data, said) = match (stopped, kept_failed) {
        (Ok(()), Some(kind)) => (
            json!({"on": false, "closed": true, "note": MONITOR_KEPT_STAYS}),
            format!("{what} is off; {part} {did}; its kept turns could not be removed: {kind}"),
        ),
        (Ok(()), None) => (
            json!({"on": false, "closed": true}),
            format!("{what} is off; {part} {did}"),
        ),
        (Err(why), _) => (
            json!({"on": false, "closed": false, "note": note}),
            format!("{what} is off; {part} did not {verb} ({why})"),
        ),
    };
    let done = Done {
        data: data.clone(),
        restart_schedule: false,
        restart_voice: false,
        restart_control: false,
        restart_ears: false,
        restart_peek: false,
        restart_speaker: false,
        said,
    };
    Some((json!({ "done": data }), Some(done)))
}

/// After developer access was turned on and answered: lamp-update's lock
/// alone ([`unlocked`], every [`UPDATE_LOOK_EVERY`], at most [`QUIET_MOST`]),
/// held through `daemon-reload` and a `restart` (never try-restart, so an
/// enabled unit that exited off starts). What happened, for the journal.
pub fn restart_control_when_unlocked(
    ears: &mut impl Ears,
    records: &pai_update::records::Records,
    systemd: &mut impl Systemd,
) -> String {
    let _held = match unlocked(ears, records, UPDATE_LOOK_EVERY, QUIET_MOST) {
        Ok(lock) => lock,
        Err(why) => {
            return format!(
                "no lock within {} min ({why}); pai-control follows the developer setting when it next starts",
                QUIET_MOST.as_secs() / 60
            );
        }
    };
    match systemd
        .systemctl(&["daemon-reload"])
        .and_then(|()| systemd.systemctl(&["restart", CONTROL_UNIT]))
    {
        Ok(()) => "pai-control restarted on the developer setting".into(),
        Err(why) => format!("pai-control's restart failed: {why}"),
    }
}

/// After the dev monitor was turned on and answered (#5883): as
/// [`restart_control_when_unlocked`], for [`PEEK_UNIT`]. What happened, for
/// the journal.
pub fn restart_peek_when_unlocked(
    ears: &mut impl Ears,
    records: &pai_update::records::Records,
    systemd: &mut impl Systemd,
) -> String {
    let _held = match unlocked(ears, records, UPDATE_LOOK_EVERY, QUIET_MOST) {
        Ok(lock) => lock,
        Err(why) => {
            return format!(
                "no lock within {} min ({why}); pai-peek follows the dev monitor when it next starts",
                QUIET_MOST.as_secs() / 60
            );
        }
    };
    match systemd
        .systemctl(&["daemon-reload"])
        .and_then(|()| systemd.systemctl(&["restart", PEEK_UNIT]))
    {
        Ok(()) => "pai-peek restarted on the dev monitor".into(),
        Err(why) => format!("pai-peek's restart failed: {why}"),
    }
}

/// After the Loudness boost was turned on or off and answered: as
/// [`restart_control_when_unlocked`], with `daemon-reload` and a `start` of
/// the speaker's unit (a oneshot that does not stay active, so `start` runs
/// its pins again: the image's or the factory's, then the boost's while its
/// drop-in is there). What happened, for the journal.
pub fn follow_speaker_boost_when_unlocked(
    ears: &mut impl Ears,
    records: &pai_update::records::Records,
    systemd: &mut impl Systemd,
) -> String {
    let _held = match unlocked(ears, records, UPDATE_LOOK_EVERY, QUIET_MOST) {
        Ok(lock) => lock,
        Err(why) => {
            return format!(
                "no lock within {} min ({why}); the speaker takes the Loudness boost at the next boot",
                QUIET_MOST.as_secs() / 60
            );
        }
    };
    let unit = pai_msgs::speaker_boost::UNIT;
    match systemd
        .systemctl(&["daemon-reload"])
        .and_then(|()| systemd.systemctl(&["start", unit]))
    {
        Ok(()) => "the speaker's level follows the Loudness boost".into(),
        Err(why) => format!("the speaker's pin failed: {why}"),
    }
}

/// After a new room sounds yes from the app was kept and answered: pai-ears
/// starts its classifier only at its start, so it is restarted, holding
/// lamp-update's lock alone ([`unlocked`], every [`UPDATE_LOOK_EVERY`], at
/// most [`QUIET_MOST`]), as pai-control is: its restart makes no sound, but
/// a round's watch must never see it. `try-restart`: an ears not running
/// reads the yes when it next starts. What happened, for the journal.
pub fn restart_ears_when_unlocked(
    ears: &mut impl Ears,
    records: &pai_update::records::Records,
    systemd: &mut impl Systemd,
) -> String {
    let _held = match unlocked(ears, records, UPDATE_LOOK_EVERY, QUIET_MOST) {
        Ok(lock) => lock,
        Err(why) => {
            return format!(
                "no lock within {} min ({why}); pai-ears takes the room sounds yes when it next starts",
                QUIET_MOST.as_secs() / 60
            );
        }
    };
    match systemd.systemctl(&["try-restart", EARS_UNIT]) {
        Ok(()) => "pai-ears restarted on the room sounds yes".into(),
        Err(why) => format!("pai-ears' restart failed: {why}"),
    }
}

/// Wait until the voice has rested, nobody heard and nothing said, for
/// `long`. At most `most`; why not, when it never did.
pub fn wait_for_rest(ears: &mut impl Ears, long: Duration, most: Duration) -> Result<(), String> {
    let started = ears.now_ms();
    let mut quiet = Quiet::new(started);
    loop {
        let now = ears.now_ms();
        if quiet.for_at_least(long, now).is_ok() {
            return Ok(());
        }
        if now.saturating_sub(started) >= most.as_millis() as u64 {
            return Err(quiet
                .for_at_least(long, now)
                .err()
                .unwrap_or_else(|| "never quiet".into()));
        }
        for heard in ears.listen(Duration::from_secs(1)) {
            let at = ears.now_ms();
            quiet.hear(heard, at);
        }
    }
}

/// The bus name the helper subscribes under. The bus refuses a `-`
/// (`[a-z][a-z0-9_]{0,31}`), and refused, quiet can never be judged.
pub const SUBSCRIBER: &str = "setup_change";

/// The real bus: `voice/state`, `voice/heard` and `voice/said`.
pub struct BusEars {
    state: Option<pai_bus::Subscriber>,
    speech: Vec<pai_bus::Subscriber>,
    started: std::time::Instant,
}

impl BusEars {
    /// Subscribes under [`SUBSCRIBER`]; a topic that can't be subscribed to
    /// is said and left out, and quiet then cannot be judged.
    pub fn new(bus: &pai_bus::Bus, say: &mut dyn FnMut(&str)) -> Self {
        use pai_msgs::{Speech, VoiceState};
        let mut subscribe = |topic: &str, type_name: &str| match bus
            .subscribe_typed(topic, SUBSCRIBER, type_name)
        {
            Ok(subscriber) => Some(subscriber),
            Err(error) => {
                say(&format!("{topic} cannot be subscribed to: {error}"));
                None
            }
        };
        let state = subscribe(VoiceState::TOPIC, VoiceState::TYPE);
        let speech = Speech::TOPICS
            .iter()
            .filter_map(|topic| subscribe(topic, Speech::TYPE))
            .collect();
        Self {
            state,
            speech,
            started: std::time::Instant::now(),
        }
    }
}

impl Ears for BusEars {
    fn listen(&mut self, wait: Duration) -> Vec<Heard> {
        let until = std::time::Instant::now() + wait;
        let mut heard = Vec::new();
        loop {
            let left = until.saturating_duration_since(std::time::Instant::now());
            match &mut self.state {
                Some(state) => {
                    if let Ok(Some(message)) = state.recv(left.min(Duration::from_millis(250))) {
                        let now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_or(0, |since| since.as_millis() as u64);
                        // The kept value of a voice that stopped says nothing of now.
                        if now.saturating_sub(message.header.at_unix_ms)
                            <= pai_update::quiet::STATE_LASTS.as_millis() as u64
                            && let Ok(said) = message.parse::<pai_msgs::VoiceState>()
                        {
                            heard.push(Heard::State(said.state));
                        }
                    }
                }
                None => std::thread::sleep(left.min(Duration::from_millis(250))),
            }
            for speech in &mut self.speech {
                while let Ok(Some(_)) = speech.recv(Duration::ZERO) {
                    heard.push(Heard::Speech);
                }
            }
            if std::time::Instant::now() >= until {
                return heard;
            }
        }
    }

    fn now_ms(&mut self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }
}
