//! The device API: the `data` kinds this lamp answers, each carried out by
//! the part of the lamp that already owns it (#1396). Everything else is
//! refused plainly, in V1's shape, so the app shows it.
use crate::light;
use crate::wire::not_here;
use lamp_msgs::{Light, MutedBy};
use serde::Serialize;
use serde_json::{Value, json};

/// The speaker's volume as V1's app shows it (`docs/mqtt.md`, `volume.*`):
/// `volume` is 0-100 of the allowed range, `raw` the mixer's percent and
/// `max_volume` the ceiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Volume {
    pub volume: u8,
    pub raw: u8,
    pub max_volume: u8,
}

/// The microphones as V1's app shows them (`mic.get`): `muted` is the
/// lamp's own mute, `hw_switch_muted` the privacy switch (`None` where
/// there is none), `available` whether the voice is running. `muted_by`
/// (#4332), only while muted, says who or what muted it, so a setup screen
/// can tell the restart guard's mute after a fault from one the person
/// chose; absent from a voice that does not say it. `hears_name`
/// (migrate-P2, `LAMP_SLEEP_HEARS_NAME`), only while true: asleep from a
/// hand's hold and still listening for its name alone, so the app can say
/// "asleep, wakes to its name", never "muted".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Mic {
    pub muted: bool,
    pub hw_switch_muted: Option<bool>,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub muted_by: Option<MutedBy>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hears_name: bool,
}

/// What the answers read from and ask of the lamp.
pub trait Lamp {
    /// Each part's installed version, by name.
    fn versions(&mut self) -> Value;
    /// The default route's interface: `private_ip`, `interface`, `mac`,
    /// `ssid`, `gateway`, as V1's `system.network`.
    fn network(&mut self) -> Value;
    /// `hostname`, `device_id`, `device_name`, `uptime_seconds`, `timezone`.
    fn host(&mut self) -> Value;
    fn volume(&mut self) -> Result<Volume, String>;
    /// Sets the volume to `volume` of 100 of the allowed range.
    fn set_volume(&mut self, volume: u8) -> Result<Volume, String>;
    fn mic(&mut self) -> Result<Mic, String>;
    /// Asks the voice to clear its software mute or sleep (#9036, `mic.set`
    /// with `muted: false`): never the privacy switch.
    fn clear_mute(&mut self) -> Result<(), String>;
    /// `lamp/health`'s level and message.
    fn health(&mut self) -> Result<Value, String>;
    /// The air sensor's newest reading in V1's environment snapshot shape
    /// (`environment.status`, #9608; [`crate::air::status`]).
    fn air(&mut self) -> Result<Value, String> {
        Err(not_here("environment.status"))
    }
    /// The person's own light as the ring shows it (`light/state`).
    fn light(&mut self) -> Result<Light, String>;
    /// Asks for the person's light (`light/command`), after giving back a
    /// preview still shown, and reads back what the ring shows.
    fn set_light(&mut self, light: &Light) -> Result<Light, String>;
    /// Shows `light` over the person's for [`PREVIEW_HOLDS`] unless asked
    /// again, without keeping it (`light/request`), until the person asks
    /// for a light at the lamp.
    fn preview_light(&mut self, light: &Light) -> Result<(), String>;
    /// `signed_out` while the lamp's login is no longer accepted
    /// (`LAMP_SIGNED_OUT`, "Signed out" in `docs/cloud.md`). None otherwise.
    fn account(&mut self) -> Option<&'static str> {
        None
    }
    /// Whether setup's hotspot opens by itself when the saved network is
    /// gone (#3020, `LAMP_WIFI_RECOVERY=on`), so the app may name it. False:
    /// no field, read as before.
    fn recovery(&self) -> bool {
        false
    }
    /// Whether the reset button's 5 s hold takes this lamp back into setup
    /// (#2937, for the app's Re-set up): `hold` when the controls' pins name
    /// a reset, `none` when they don't (a lamp moved from V1, which never
    /// has one). None, said by no field: not known, read as before.
    fn reset(&self) -> Option<&'static str> {
        None
    }
    /// Whether texts from the app are taken (`LAMP_MESSAGES=on`,
    /// `crate::chat`). Off unless a lamp says so.
    fn texting(&self) -> bool {
        false
    }
    /// Whether the skills' lines on `messages/out` go up (`crate::unasked`):
    /// with texts taken, or with `LAMP_SKILL_MESSAGES=on` alone (#1685),
    /// which takes no text and carries nothing else. Off unless a lamp says
    /// so.
    fn skill_lines(&self) -> bool {
        false
    }
    /// A new run's name, at `now_ms`.
    fn new_run(&mut self, now_ms: u64) -> String {
        format!("run-{now_ms}")
    }
    /// Puts `text` on the bus for the voice to answer (`chat/in`), and waits
    /// for its answer from `now_ms`.
    fn send_text(&mut self, _text: &lamp_msgs::ChatIn, _now_ms: u64) -> Result<(), String> {
        Err(not_here("chat.send"))
    }
    /// The `chat.event`s' `data` due at `now_ms`: pieces of answers from
    /// `chat/out`, and runs that waited too long.
    fn chat_events(&mut self, _now_ms: u64) -> Vec<Value> {
        Vec::new()
    }
    /// The skills' lines for the phone (`messages/out`, `crate::unasked`),
    /// while [`Lamp::skill_lines`]: those heard by `now_ms` are taken off the bus, and
    /// the pieces waiting are handed back to send when `give`, as the
    /// broker is there. With the journal's lines about those not sent.
    fn unasked(&mut self, _now_ms: u64, _give: bool) -> crate::unasked::Heard {
        crate::unasked::Heard::default()
    }
    /// Pieces not handed to the client, or lost before the broker's ack, to
    /// go again first.
    fn owe_unasked(&mut self, _pieces: Vec<crate::unasked::Piece>) {}
    /// A piece the broker acknowledged: how many have been since the start.
    fn unasked_sent(&mut self) -> u64 {
        0
    }
    /// Whether the desk and Hydrate bridge is on (`LAMP_DEVICES=on`, #7470,
    /// `crate::devices`): the session looks at it each tick only then.
    fn devices_on(&self) -> bool {
        false
    }
    /// The bridge's tick at `now_ms`: the voice's asks taken off the bus,
    /// what is due to go up, and the answers put back. Nothing when off.
    fn devices(&mut self, _now_ms: u64, _connected: bool) -> crate::devices::Polled {
        crate::devices::Polled::default()
    }
    /// A desk or Hydrate ask the client would not take (its queue was full):
    /// answered `busy` at once.
    fn devices_unsent(&mut self, _req_id: &str) {}
    /// One `devices.*` kind from the cloud: whether the bridge took it
    /// (always `false` when off, so the kind is refused as any unknown one).
    fn devices_down(&mut self, _kind: &str, _data: &Value, _now_ms: u64) -> bool {
        false
    }
    /// Health and crash reports (#1683, `crate::reports`): there only with
    /// `LAMP_CLOUD=on` and `LAMP_REPORTS=on`.
    fn reports(&self) -> Option<std::sync::Arc<crate::reports::Shared>> {
        None
    }
    /// Where the skills are read for the app's skills page (#1722,
    /// `crate::skills`): there only with `LAMP_CLOUD=on` and
    /// `LAMP_SKILLS_PAGE=on`.
    fn skills(&self) -> Option<crate::skills::Places> {
        None
    }
    /// Names and the time zone changed after setup (#1959,
    /// `crate::settings`): there only with `LAMP_CLOUD=on` and
    /// `LAMP_SETTINGS_CHANGE=on`.
    fn changes(&self) -> Option<std::sync::Arc<crate::settings::Changes>> {
        None
    }
    /// Whether the broker is left a will that says the lamp is offline
    /// (`LAMP_CLOUD_OFFLINE_WILL=on`, `crate::online::options_with_will`).
    /// Off unless a lamp says so.
    fn offline_will(&self) -> bool {
        false
    }
    /// Where a face from the app's photo goes, and the eyes to ask (#1968,
    /// `crate::photos`): there only with `LAMP_PHOTO_FACES=on`.
    fn photos(&self) -> Option<crate::photos::Place> {
        None
    }
    /// The eyes asked for the faces they know and to forget one (#2192,
    /// `crate::faces`): there only with `LAMP_FACES_PAGE=on`.
    fn faces(&self) -> Option<crate::faces::Eyes> {
        None
    }

    /// The face photos from four angles at setup, chosen in the app
    /// (`LAMP_FACE_ANGLES=on`, `crate::face_capture`): there only with the
    /// switch, the eyes' socket and a state folder.
    fn face_photos(&self) -> Option<std::sync::Arc<crate::face_capture::Photos>> {
        None
    }

    /// The voice's four-angle capture on its `onboarding/pending`
    /// heartbeat, if any.
    fn face_capture_now(&self) -> Option<lamp_msgs::face_angles::FaceCapture> {
        None
    }

    /// "Who you are"'s name offers on the voice's `onboarding/pending`
    /// heartbeat, with the walk's id: each offer's id and state, never the
    /// name.
    fn name_offers_now(&self) -> (Option<u64>, Vec<lamp_msgs::NameOffered>) {
        (None, Vec::new())
    }

    /// Hands what the app said of the face photos to the voice, on its own
    /// socket, which takes it from lamp-cloud's process alone
    /// (`face_capture::tell_voice`).
    fn face_app_said(&mut self, _said: &lamp_msgs::face_angles::FaceApp) -> Result<(), String> {
        Err(not_here("face.capture.choose"))
    }

    /// The walk led from the app (`LAMP_ONBOARDING_APP_LEADS=on` in
    /// lamp-cloud's unit): the app's walk kinds are answered.
    fn onboarding_app_leads(&self) -> bool {
        false
    }

    /// One of the app's walk asks handed to the voice (`{"start": ...}`,
    /// `{"go": ...}`, `{"finish": ...}`), its answer.
    fn onboarding_app_ask(&mut self, _walk: &Value) -> Result<Value, String> {
        Err(not_here(crate::onboarding_step::START_KIND))
    }

    /// The voice's walk led from the app, from its heartbeat.
    fn onboarding_app_walk(&self) -> Option<lamp_msgs::AppWalk> {
        None
    }

    /// lamp-skills' call socket, for guard mode from the owner's app
    /// (`LAMP_GUARD_FROM_APP=on`, #2562, `crate::guard`).
    fn guard(&self) -> Option<std::path::PathBuf> {
        None
    }

    /// lamp-tasks' app socket, for signing the lamp's Harness in from the
    /// owner's app (`LAMP_TASKS_SIGN_IN_APP=on`, #5198,
    /// `crate::harness_sign_in`).
    fn harness_sign_in(&self) -> Option<crate::harness_sign_in::Place> {
        None
    }

    /// When the setup walk handed out its done line, in Unix ms, from the
    /// voice's `onboarding/pending` heartbeat (#5812): none while unknown.
    fn onboarding(&self) -> Option<u64> {
        None
    }

    /// The file the app's `onboarding.done` acked is kept in
    /// (`crate::onboarding_done`): there only with
    /// `LAMP_APP_ONBOARDING_DONE=on` and a state folder.
    fn onboarding_done(&self) -> Option<std::path::PathBuf> {
        None
    }

    /// The setup walk's id and its steps ended, from the voice's
    /// `onboarding/pending` heartbeat (#5979): none without an id.
    fn onboarding_steps(&self) -> Option<(u64, Vec<lamp_msgs::OnboardingStepEnded>)> {
        None
    }

    /// The walk Lamp leads by voice (#8871): its steps after Wi-Fi, from the
    /// voice's heartbeat, while the voice's `LAMP_ONBOARDING_WALK_V2` is on;
    /// empty otherwise.
    fn onboarding_walk_steps(&self) -> Vec<String> {
        Vec::new()
    }

    /// The walk step Lamp asks now, from the voice's heartbeat: walk v2's
    /// (#8871), and walk v1's from a voice that says it (Mobile, 9 Dec).
    fn onboarding_asking(&self) -> Option<lamp_msgs::OnboardingStepAsked> {
        None
    }

    /// The app's open onboarding page (#6076, `crate::onboarding_page`).
    fn onboarding_page(&mut self, data: &Value) -> Result<Value, String> {
        crate::onboarding_page::PAGES
            .lock()
            .map_err(|_| "the page cannot be kept".to_owned())?
            .open(data, crate::onboarding_page::Seen::default(), |_| None)
    }

    /// The open page's line due now handed to the voice, and the reply's
    /// `data` when the page is done with it (#6076, #6353).
    fn onboarding_page_done(&mut self) -> Option<Value> {
        None
    }

    /// lamp-voice's app-make socket, for a skill typed in the owner's app
    /// (`LAMP_APP_MAKE_SKILL=on` with the skills page, #2813,
    /// `crate::make_skill`).
    fn make_skill(&self) -> Option<std::path::PathBuf> {
        None
    }

    /// lamp-voice's maker has a computer to hand the work to
    /// (`crate::make_skill::is_ready`, fourteen-P15): `can` names
    /// `skills.make` only then.
    fn make_skill_ready(&self) -> bool {
        false
    }

    /// lamp-voice's app-make socket, for a skill written in the owner's
    /// app in their own words (`LAMP_SKILL_WRITTEN=on` with the skills
    /// page, `crate::make_skill::write`).
    fn write_skill(&self) -> Option<std::path::PathBuf> {
        None
    }

    /// The Skills Store's owner upload and this lamp's key, for a made
    /// skill sent to the Store (`LAMP_SKILLS_SHARE=on` with the skills page,
    /// fourteen-P13, `crate::share`).
    fn share(&self) -> Option<crate::share::Store> {
        None
    }

    /// The owner's language, as the lines said to them are chosen
    /// (`system.info`'s `host.language`): `en` unless the lamp knows.
    fn owner_language(&self) -> &'static str {
        "en"
    }

    /// A skill added from a file in the owner's app
    /// (`LAMP_SKILL_UPLOAD=on` with the skills page, `crate::upload`).
    fn upload(&self) -> Option<std::sync::Arc<crate::upload::Uploads>> {
        None
    }

    /// A photo or a text from the owner's app for the spoken turn
    /// (`LAMP_ATTACHMENTS=on`, #7659, `crate::attach`).
    fn attachments(&self) -> Option<std::sync::Arc<crate::attach::Attachments>> {
        None
    }

    /// The lamp's timers and reminders (`LAMP_APP_SCHEDULE=on`, #2195,
    /// `crate::schedule`): there only with the switch.
    fn schedule(&self) -> Option<&lamp_actions::schedule::Adapter> {
        None
    }

    /// The owner's face expressions and room sounds yeses from the app
    /// (`LAMP_APP_CONSENT=on`, #5500, `crate::consent`): there only with the
    /// switch.
    fn consent(&self) -> Option<crate::consent::Place> {
        None
    }

    /// The owner's desk noticing switch in the app (#6543,
    /// `crate::consent::DESK_KINDS`): there only with `LAMP_SEEN_ACTIVITY=on`
    /// in `lamp-cloud`'s own unit.
    fn desk_noticing(&self) -> Option<crate::consent::Place> {
        None
    }

    /// The privacy light's look from the app (#8696,
    /// `crate::privacy_light`): there only with `LAMP_PRIVACY_LIGHT=on` and
    /// the settings change, on a lamp with a slide.
    fn privacy_light(&self) -> Option<crate::privacy_light::Place> {
        None
    }

    /// The person's own services linked from the app (`LAMP_SERVICES=on`,
    /// Queue #4710, `crate::services`): there only with the switch.
    fn services(&self) -> Option<std::sync::Arc<crate::services::Services>> {
        None
    }

    /// `lamp-services`' admin socket for an uploaded skill's keys
    /// (`LAMP_SKILL_SECRETS=on`, `crate::skill_secrets`): there only with
    /// the switch.
    fn skill_secrets(&self) -> Option<std::path::PathBuf> {
        None
    }

    /// Whether the app may read the lamp's software update
    /// (`LAMP_APP_UPDATE=on`, #2194, `crate::update`).
    fn update_page(&self) -> bool {
        false
    }

    /// lamp-update's kept `update/status`, if it has said one.
    fn update_status(&self) -> Option<lamp_bus::Message> {
        None
    }

    /// The file the app's `update.started` and `update.ended` are kept in
    /// (#6284, `crate::update_events`): there only with
    /// `LAMP_APP_UPDATE_EVENTS=on` and a state folder.
    fn update_events(&self) -> Option<std::path::PathBuf> {
        None
    }

    /// `update/status` as those events read it: fresh, and one lamp-update
    /// could have said.
    fn update_now(&self) -> Option<lamp_msgs::UpdateStatus> {
        crate::update_events::read(self.update_status())
    }

    /// Asks `lamp-update serve` for its next round now (`update.check`,
    /// #4153, `crate::update::Checks`), at `now`: at most once a minute, and
    /// only when a running lamp-update reads it. Only with
    /// `LAMP_APP_UPDATE=on`.
    /// With `retry` set to a refused build's sequence (#6266): lamp-update
    /// drops that refusal before the round.
    fn check_update(
        &mut self,
        _now: std::time::Instant,
        _retry: Option<u64>,
    ) -> Result<(), String> {
        Err(not_here("update.check"))
    }

    /// Whether the owner's Update now is answered (#7517, `LAMP_UPDATE_NOW=on`
    /// with `LAMP_APP_UPDATE=on`, `crate::update::Checks::ask_now`).
    fn update_now_page(&self) -> bool {
        false
    }

    /// The owner's Update now (#7517): lamp-cloud's mark, then one
    /// `update/check` with `now`, at `now`.
    fn ask_update_now(&mut self, _now: std::time::Instant) -> Result<(), String> {
        Err(not_here("update.now"))
    }

    /// Whether the setup walk is under way, as the voice's
    /// `onboarding/pending` says it (#4367): false while unknown.
    fn walk_under_way(&self) -> bool {
        false
    }

    /// Whether the app may see and install the lamp's agents
    /// (`LAMP_APP_ENGINES=on` with `LAMP_APP_UPDATE=on`, #6240,
    /// `crate::update`).
    fn engines_page(&self) -> bool {
        false
    }

    /// Asks `lamp-update serve` to install `engine` at its next round
    /// (`engines.install`, #6240, `crate::update::Checks::ask_install`), at
    /// `now`: at most once a minute, and only when a running lamp-update
    /// reads it.
    fn install_engine(&mut self, _engine: &str, _now: std::time::Instant) -> Result<(), String> {
        Err(not_here("engines.install"))
    }

    /// lamp-tasks' app socket, where the lamp's default agent is chosen
    /// and read (`engines.default`, #6492, `crate::engine_default`).
    fn tasks_app_socket(&self) -> std::path::PathBuf {
        crate::harness_sign_in::SOCKET.into()
    }

    /// Asks setup's change helper to restart the lamp (`system.reboot`, #2193): its
    /// answer, given before the lamp goes down, or why not. Only with
    /// `LAMP_APP_RESTART=on`.
    fn restart(&mut self) -> Result<Value, String> {
        Err(not_here("system.reboot"))
    }

    /// Whether `system.reboot` is answered (`LAMP_APP_RESTART=on`), asked
    /// of nobody.
    fn restarts(&self) -> bool {
        false
    }

    /// Asks setup's change helper to turn the lamp off (`system.shutdown`, #3697): its
    /// answer, given before the lamp goes down, or why not. Only with
    /// `LAMP_SHUTDOWN=on`.
    fn shut_down(&mut self) -> Result<Value, String> {
        Err(not_here("system.shutdown"))
    }

    /// Whether `system.shutdown` is answered (`LAMP_SHUTDOWN=on`), asked of
    /// nobody.
    fn shuts_down(&self) -> bool {
        false
    }

    /// lamp-control's admin socket and this lamp's device id, for the
    /// developer door from the owner's app (`--control-admin-socket`,
    /// #5299, `crate::control`).
    fn control(&self) -> Option<crate::control::Door> {
        None
    }

    /// The owner's dev monitor (`LAMP_APP_MONITOR=on`, #5883,
    /// `crate::monitor`): there only with the switch.
    fn monitor(&self) -> Option<crate::monitor::Place> {
        None
    }

    /// The owner's installed apps (`LAMP_STORE_APPS=on`, #7415 piece 4,
    /// `crate::apps`): there only with the switch.
    fn apps(&self) -> Option<std::sync::Arc<crate::apps::Apps>> {
        None
    }
}

/// Whether a kind is answered on `lamp` now: its switch, read without
/// asking any of the lamp's parts.
type Switch = fn(&dyn Lamp) -> bool;

const ALWAYS: Switch = |_| true;

/// Every kind the app may ask that this lamp can answer, with its switch,
/// in the order `system.info`'s `can` lists them (#2864).
pub const KINDS: [(&str, Switch); 103] = [
    ("system.info", ALWAYS),
    ("system.version", ALWAYS),
    ("system.network", ALWAYS),
    ("volume.get", ALWAYS),
    ("volume.set", ALWAYS),
    ("mic.get", ALWAYS),
    ("lamp.health", ALWAYS),
    ("environment.status", ALWAYS),
    ("led.resting.get", ALWAYS),
    ("led.resting.set", ALWAYS),
    ("led.resting.preview", ALWAYS),
    // The privacy light's look (#8696), beside the person's own light:
    // named only with its switch, on a lamp with a slide.
    (crate::privacy_light::KINDS[0], PRIVACY_LIGHT),
    (crate::privacy_light::KINDS[1], PRIVACY_LIGHT),
    ("chat.send", |lamp| lamp.texting()),
    ("reports.get", |lamp| lamp.reports().is_some()),
    ("reports.set", |lamp| lamp.reports().is_some()),
    // The owner's face expressions and room sounds yeses (#5500), as the
    // reports' choice: both kinds with the switch.
    (crate::consent::KINDS[0], CONSENT),
    (crate::consent::KINDS[1], CONSENT),
    // The owner's desk noticing switch (#6543), as mute's row: named only
    // while lamp-seen is switched on (`LAMP_SEEN_ACTIVITY=on`).
    (crate::consent::DESK_KINDS[0], DESK),
    (crate::consent::DESK_KINDS[1], DESK),
    ("skills.list", |lamp| lamp.skills().is_some()),
    ("skills.remove", |lamp| lamp.skills().is_some()),
    // Off, on and the camera's yes with the page (#4099), so `can` tells an
    // app the lamp that takes them from an older one.
    ("skills.off", |lamp| lamp.skills().is_some()),
    ("skills.on", |lamp| lamp.skills().is_some()),
    ("skills.camera", |lamp| lamp.skills().is_some()),
    // A skill's files read from its page (#8629): with the page, no
    // switch of its own, since it reads what the page already shows.
    (crate::skill_files::KIND, |lamp| lamp.skills().is_some()),
    // The owner's yes to tiredness, desk work and celebrating (#6543):
    // named only while the lamp says them (`LAMP_SEEN_MORE_DOINGS=on`).
    ("skills.seen_more", |lamp| {
        lamp.skills().is_some_and(|places| places.seen_more)
    }),
    ("skills.install", |lamp| {
        lamp.skills().is_some_and(|places| places.store)
    }),
    (crate::settings::WIFI_KIND, WIFI),
    (crate::settings::WIFI_CONFIRM_KIND, WIFI),
    (crate::settings::KEYS_KINDS[0], KEYS),
    (crate::settings::KEYS_KINDS[1], KEYS),
    (crate::settings::KEYS_KINDS[2], KEYS),
    (crate::settings::KINDS[0], SETTINGS),
    (crate::settings::KINDS[1], SETTINGS),
    (crate::settings::KINDS[2], SETTINGS),
    (crate::settings::KINDS[3], SETTINGS),
    (crate::settings::KINDS[4], SETTINGS),
    (crate::settings::KINDS[5], SETTINGS),
    (crate::settings::KINDS[6], SETTINGS),
    (crate::settings::PLACE_KINDS[0], PLACE),
    (crate::settings::PLACE_KINDS[1], PLACE),
    (crate::settings::VOICE_KINDS[0], VOICE),
    (crate::settings::VOICE_KINDS[1], VOICE),
    (crate::settings::VOICE_GET_KIND, VOICE),
    (crate::settings::PREVIEW_KIND, VOICE),
    ("faces.add_photo", |lamp| lamp.photos().is_some()),
    ("face.list", |lamp| lamp.faces().is_some()),
    ("face.remove", |lamp| lamp.faces().is_some()),
    (crate::onboarding_step::GET_KIND, |lamp| {
        lamp.onboarding_done().is_some()
    }),
    (crate::onboarding_step::APP_KINDS[0], |lamp| {
        lamp.onboarding_app_leads()
    }),
    (crate::onboarding_step::APP_KINDS[1], |lamp| {
        lamp.onboarding_app_leads()
    }),
    (crate::onboarding_step::APP_KINDS[2], |lamp| {
        lamp.onboarding_app_leads()
    }),
    (crate::onboarding_step::APP_KINDS[3], |lamp| {
        lamp.onboarding_app_leads()
    }),
    (crate::face_capture::KINDS[0], FACE_PHOTOS),
    (crate::face_capture::KINDS[1], FACE_PHOTOS),
    (crate::face_capture::KINDS[2], FACE_PHOTOS),
    ("schedule.list", |lamp| lamp.schedule().is_some()),
    ("schedule.cancel", |lamp| lamp.schedule().is_some()),
    ("guard.on", |lamp| lamp.guard().is_some()),
    ("guard.off", |lamp| lamp.guard().is_some()),
    ("skills.make", MAKE_SKILL),
    ("skills.made", MADE_SKILL),
    ("skills.write", WRITE_SKILL),
    (crate::share::KINDS[0], SHARE),
    (crate::share::KINDS[1], SHARE),
    (crate::share::KINDS[2], SHARE),
    (crate::share::KINDS[3], SHARE),
    (crate::upload::KIND, |lamp| lamp.upload().is_some()),
    // A photo or a text from the app for the spoken turn (#7659): the word
    // only, since the kind is `attach.<id>`, with `LAMP_ATTACHMENTS`.
    (crate::attach::CAN, |lamp| lamp.attachments().is_some()),
    // An uploaded skill's keys from the app (`LAMP_SKILL_SECRETS`): with
    // the skills page, while lamp-services' admin socket is there.
    (crate::skill_secrets::KINDS[0], SKILL_SECRETS),
    (crate::skill_secrets::KINDS[1], SKILL_SECRETS),
    (crate::skill_secrets::KINDS[2], SKILL_SECRETS),
    ("update.status", |lamp| lamp.update_page()),
    ("update.check", |lamp| lamp.update_page()),
    // The owner's Update now (#7517), with its own switch.
    ("update.now", |lamp| lamp.update_now_page()),
    // The lamp's agents (#6240): a missing one installed from the app.
    ("engines.install", |lamp| lamp.engines_page()),
    // The lamp's default agent, chosen in the app (#6492).
    (crate::engine_default::KIND, |lamp| lamp.engines_page()),
    ("system.reboot", |lamp| lamp.restarts()),
    ("system.shutdown", |lamp| lamp.shuts_down()),
    // The person's own services (Queue #4710): `services` says
    // `connector.set.<code>` and `connector.remove.<code>` are taken, and
    // both rows wait for lamp-services' admin socket as well.
    (crate::services::CAN, SERVICES),
    (crate::services::LIST_KIND, SERVICES),
    // Harness signed in from the app (#5198): the code shown there. The
    // feature's word first, as `services`: an app shows the screen only
    // on a lamp that names it.
    (crate::harness_sign_in::CAN, HARNESS_SIGN_IN),
    (crate::harness_sign_in::KINDS[0], HARNESS_SIGN_IN),
    (crate::harness_sign_in::KINDS[1], HARNESS_SIGN_IN),
    (crate::harness_sign_in::KINDS[2], HARNESS_SIGN_IN),
    // The developer door (#5299): named only while lamp-control's admin
    // socket is there, so the app never offers a door the lamp can't open.
    (crate::control::KINDS[0], CONTROL),
    (crate::control::KINDS[1], CONTROL),
    (crate::control::KINDS[2], CONTROL),
    (crate::control::KINDS[3], CONTROL),
    (crate::control::KINDS[4], CONTROL),
    (crate::control::KINDS[5], CONTROL),
    // The owner's dev monitor (#5883): its switch, and root's helper that
    // `monitor.set` goes to.
    (crate::monitor::KINDS[0], MONITOR),
    (crate::monitor::KINDS[1], MONITOR),
    (crate::monitor::KINDS[2], MONITOR),
    // The apps from the Store (#7415 piece 4): the word `apps`, then each
    // kind, with the switch.
    (crate::apps::CAN, APPS),
    (crate::apps::KINDS[0], APPS),
    (crate::apps::KINDS[1], APPS),
    (crate::apps::KINDS[2], APPS),
    (crate::apps::KINDS[3], APPS),
    (crate::apps::KINDS[4], APPS),
    (crate::apps::KINDS[5], APPS),
    (crate::apps::KINDS[6], APPS),
];

const PRIVACY_LIGHT: Switch = |lamp| lamp.privacy_light().is_some();
/// `LAMP_FACE_ANGLES=on` (`crate::face_capture`).
const FACE_PHOTOS: Switch = |lamp| lamp.face_photos().is_some();
const CONSENT: Switch = |lamp| lamp.consent().is_some();
const DESK: Switch = |lamp| lamp.desk_noticing().is_some();
const HARNESS_SIGN_IN: Switch = |lamp| lamp.harness_sign_in().is_some();

const WIFI: Switch = |lamp| lamp.changes().is_some_and(|c| c.wifi_on());
/// The switch, and a computer to make the skill on (fourteen-P15).
const MAKE_SKILL: Switch = |lamp| lamp.make_skill().is_some() && lamp.make_skill_ready();
/// A skill written in the app: its switch alone, since no computer and no
/// model writes it.
const WRITE_SKILL: Switch = |lamp| lamp.write_skill().is_some();
/// What became of the app's ask, made or written.
const MADE_SKILL: Switch = |lamp| MAKE_SKILL(lamp) || WRITE_SKILL(lamp);
/// The skills page and the Store's upload (fourteen-P13).
const SHARE: Switch = |lamp| lamp.skills().is_some() && lamp.share().is_some();
const KEYS: Switch = |lamp| lamp.changes().is_some_and(|c| c.keys_on());
const SETTINGS: Switch = |lamp| lamp.changes().is_some();
const PLACE: Switch = |lamp| lamp.changes().is_some_and(|c| c.place_on());
const VOICE: Switch = |lamp| lamp.changes().is_some_and(|c| c.voice_on());
/// The switch, and lamp-services there to ask.
const SERVICES: Switch = |lamp| lamp.services().is_some_and(|s| s.here());
/// The switch (`LAMP_STORE_APPS=on`).
const APPS: Switch = |lamp| lamp.apps().is_some();
/// The switch, and root's change helper for `monitor.set`.
const MONITOR: Switch = |lamp| lamp.monitor().is_some() && lamp.changes().is_some();
/// The switch, the skills page, and lamp-services there to ask.
const SKILL_SECRETS: Switch =
    |lamp| lamp.skills().is_some() && lamp.skill_secrets().is_some_and(|socket| socket.exists());
/// The socket given, and lamp-control there to ask.
const CONTROL: Switch = |lamp| lamp.control().is_some_and(|door| door.here());

/// Whether this lamp answers `kind` now, by its row in [`KINDS`]: the one
/// rule [`answer`] and `system.info`'s `can` both read (#2864), so the app
/// is never shown a row the lamp refuses.
pub fn on(lamp: &impl Lamp, kind: &str) -> bool {
    KINDS
        .iter()
        .any(|(name, switch)| *name == kind && switch(lamp))
}

/// `system.info`'s `can`: the kinds [`on`] now, read only.
pub fn can(lamp: &impl Lamp) -> Vec<&'static str> {
    KINDS
        .iter()
        .filter(|(_, switch)| switch(lamp))
        .map(|(name, _)| *name)
        .collect()
}

/// How long a preview is shown after the last one, as V1's: an abandoned
/// screen never leaves a colour behind.
pub const PREVIEW_HOLDS: std::time::Duration = std::time::Duration::from_secs(10);

/// The kinds answered only when they fail, as V1's: a drag sends a preview
/// five times a second, and a reply to each would flood `fd_channel`.
pub const QUIET_WHEN_DONE: [&str; 1] = ["led.resting.preview"];

/// Why `mic.set` is refused for anything but `muted: false` (#9036): the
/// app may clear the voice's software mute or sleep, never mute it, and
/// never open the privacy switch, which only a hand moves.
pub const MIC_SET_REFUSED: &str =
    "the app can only unmute this lamp; its privacy switch is moved by hand";

/// The answer to `kind` with `data`: its reply's `data`, or why not.
pub fn answer(lamp: &mut impl Lamp, kind: &str, data: &Value) -> Result<Option<Value>, String> {
    let some = |value: Value| Ok(Some(value));
    match kind {
        // `can`: the kinds the app may ask now (#2864); a lamp without it
        // is read as before.
        "system.info" => {
            let mut can = can(lamp);
            // `defaults_on` (#7767, slice 6): no kind, only a marker, so the
            // app reads a missing answer as on only on a lamp that says it.
            if lamp.consent().is_some_and(|place| place.by_default) {
                can.push(crate::consent::DEFAULTS_ON);
            }
            let mut info = json!({
                "versions": lamp.versions(),
                "network": lamp.network(),
                "host": lamp.host(),
                "can": can,
            });
            // `recovery` (#3020): only when it's on, so the app names the
            // hotspot only to a lamp that will open one.
            if lamp.recovery() {
                info["recovery"] = json!(true);
            }
            // `developer` (App Only's C): only while lamp-control's admin socket is
            // there (developer access on); whether a camera, microphone or speaker
            // stream is usable, so the app's grants screen can disable that tick.
            if let Some(door) = lamp.control()
                && let Some(developer) = crate::control::developer(&door)
            {
                info["developer"] = developer;
            }
            // `reset` (#2937): a lamp that can't tell says none, so the
            // app reads it as before, the 5 s hold.
            if let Some(reset) = lamp.reset() {
                info["reset"] = json!(reset);
            }
            // `account` (`LAMP_SIGNED_OUT`): only while signed out, so a
            // lamp signed in says what it always said.
            if let Some(account) = lamp.account() {
                info["account"] = json!(account);
            }
            // `onboarding_done_at` (#5812): the walk's end in Unix ms, only
            // when known, so an app that missed `onboarding.done` reads it.
            if let Some(at) = lamp.onboarding() {
                info["onboarding_done_at"] = json!(at);
            }
            // `onboarding_done_supported` (#5812, Mobile's ask): this lamp
            // will send `onboarding.done`, so the app may wait for it. Only
            // with the switch on (and a state folder); none otherwise.
            if lamp.onboarding_done().is_some() {
                info["onboarding_done_supported"] = json!(true);
                // And `onboarding.step` as each walk step ends (#5979),
                // behind the same switch.
                info["onboarding_step_supported"] = json!(true);
                // And `onboarding.page`, its page done pushed (#6076).
                info["onboarding_page_supported"] = json!(true);
                // Which page contract (#6366): 2 is per-tap Add and `done`.
                info["onboarding_page_version"] = json!(crate::onboarding_page::VERSION);
                // The walk Lamp leads by voice (#8871): only while the
                // voice's switch is on, with its steps after Wi-Fi.
                let walk = lamp.onboarding_walk_steps();
                if !walk.is_empty() {
                    info["onboarding_walk_version"] = json!(crate::onboarding_done::WALK_VERSION);
                    info["onboarding_walk_steps"] = json!(walk);
                }
            }
            // `update_events_supported` (#6284): this lamp sends
            // `update.started` and `update.ended`, so the app may show
            // "Updating". Only with its switch on (and a state folder).
            if lamp.update_events().is_some() {
                info["update_events_supported"] = json!(true);
            }
            // `character_energy_supported` (#6893): `character.set` takes
            // an `energy` and `voice.get` says it, whenever they are taken.
            if on(lamp, "character.set") {
                info["character_energy_supported"] = json!(true);
                // `character.energy_alone` (#7566, the first builder's 23:23):
                // `character.set` takes `{"energy"}` alone and keeps the
                // words, so the app sends a picked level at once. A field,
                // not a `can` kind: it's a new way to send a kind `can`
                // lists. Missing, the app keeps "save the words first".
                info["character"] = json!({"energy_alone": true});
            }
            // `make_skill_most_chars` (#7245, 19 Nov): the most characters
            // of words `skills.make` takes, the lamp's one safety bound
            // (7,500, #8630), which the app follows with no cap of its
            // own, and `make_skill_most_bytes` (18 Nov), those in bytes at
            // most, four a letter, only while `can` names it, so the app
            // holds a lamp that says neither, an older one, to 480 bytes.
            if on(lamp, "skills.make") {
                info[crate::make_skill::MOST_CHARS_FIELD] =
                    json!(crate::make_skill::MOST_WORDS_CHARS);
                info[crate::make_skill::MOST_WORDS_FIELD] =
                    json!(crate::make_skill::MOST_WORDS_BYTES);
            }
            some(info)
        }
        "system.version" => some(lamp.versions()),
        // The app's open onboarding page (#6076), with `onboarding.done`'s
        // switch.
        crate::onboarding_page::KIND if lamp.onboarding_done().is_some() => {
            lamp.onboarding_page(data).map(Some)
        }
        // Where the setup walk is now, for an app that opens or reconnects
        // mid-walk, with `onboarding.step`'s switch.
        crate::onboarding_step::GET_KIND if lamp.onboarding_done().is_some() => {
            // The app that leads the walk is there: told to the voice, which
            // pauses the walk once it hears nothing for 30 s (the owner, 10
            // Dec). Its answer is not this one's.
            if lamp.onboarding_app_leads() {
                let _ = lamp.onboarding_app_ask(&json!({"seen": {}}));
            }
            crate::onboarding_step::current(
                lamp.onboarding_steps(),
                lamp.onboarding_asking(),
                &lamp.onboarding_walk_steps(),
                lamp.onboarding_app_walk().as_ref(),
            )
            .map(Some)
        }
        // The walk led from the app: its asks handed to the voice, which
        // answers from the walk's own state.
        kind if crate::onboarding_step::APP_KINDS.contains(&kind) && on(lamp, kind) => {
            let ask = kind.trim_start_matches("onboarding.");
            lamp.onboarding_app_ask(&json!({ ask: data })).map(Some)
        }
        "system.network" => some(lamp.network()),
        "volume.get" => lamp.volume().map(|volume| Some(json!(volume))),
        "volume.set" => {
            let volume = data
                .get("volume")
                .and_then(Value::as_u64)
                .filter(|volume| *volume <= 100)
                .ok_or("volume must be a whole number from 0 to 100")?;
            lamp.set_volume(volume as u8)
                .map(|volume| Some(json!(volume)))
        }
        "mic.get" => lamp.mic().map(|mic| Some(json!(mic))),
        // The app may clear a sleep or the software mute (#9036, the first
        // builder's 09:20), never open the privacy switch: the voice's clear
        // changes only its own record. Answered once asked, not once open.
        "mic.set" => {
            if data.get("muted").and_then(Value::as_bool) != Some(false) {
                return Err(MIC_SET_REFUSED.to_owned());
            }
            lamp.clear_mute()?;
            some(json!({"asked": true}))
        }
        "lamp.health" => lamp.health().map(|mut health| {
            if let Some(account) = lamp.account() {
                health["account"] = json!(account);
            }
            Some(health)
        }),
        // The app's air readout (#9608): V1's snapshot, from `air/state`.
        "environment.status" => lamp.air().map(Some),
        // The app's Light row (Fourth on #1396, the first builder's 10:2x on
        // #705): the person's own light, in V1's shape (`crate::light`).
        "led.resting.get" => lamp.light().map(|shown| Some(light::snapshot(&shown))),
        "led.resting.set" => {
            let now = lamp.light().ok();
            let wanted = light::chosen(data, now.as_ref())?;
            lamp.set_light(&wanted)
                .map(|shown| Some(light::snapshot(&shown)))
        }
        "led.resting.preview" => {
            let now = lamp.light().ok();
            let wanted = light::previewed(data, now.as_ref())?;
            lamp.preview_light(&wanted).map(|()| None)
        }
        // A text from the app (#1673): acked with its run, and put on the
        // bus for the voice; the answer goes back as `chat.event`.
        "chat.send" if on(lamp, kind) => {
            let now_ms = crate::chat::now_ms();
            let run = lamp.new_run(now_ms);
            let text = crate::chat::text_in(data, run)?;
            lamp.send_text(&text, now_ms)?;
            some(json!({"run_id": text.run_id, "session_id": text.session_id}))
        }
        // Health and crash reports (#1683): whether the person's yes stands,
        // since when and how many wait; and the person's own choice, from
        // their account, the only way to turn them on after setup.
        "reports.get" | "reports.set" if on(lamp, kind) => {
            let shared = lamp.reports().ok_or_else(|| not_here(kind))?;
            if kind == "reports.set" {
                let share = data
                    .get("share")
                    .and_then(Value::as_bool)
                    .ok_or("share must be true or false")?;
                let now = crate::reports::now_s();
                shared
                    .with(|reports| reports.set(share, now))
                    .map_err(|_| "the choice could not be kept".to_owned())?;
                shared.wake.notify_one();
            }
            some(shared.with(|reports| reports.answer()))
        }
        // The privacy light's look (#8696): both through root's helper,
        // which takes them from this process alone; the reply is the look
        // the file then says, red when it says none.
        kind if crate::privacy_light::KINDS.contains(&kind) && on(lamp, kind) => {
            let place = lamp.privacy_light().ok_or_else(|| not_here(kind))?;
            if kind == crate::privacy_light::KINDS[0] {
                crate::privacy_light::get(&place).map(Some)
            } else {
                crate::privacy_light::set(&place, data).map(Some)
            }
        }
        // The owner's two yeses from the app (#5500): read where they are
        // kept, and set through root's helper, which answers at once; the
        // reply is what the files say after it. Room sounds only on a lamp
        // with no slide, where lamp-ears reads it.
        kind if crate::consent::KINDS.contains(&kind) && on(lamp, kind) => {
            let place = lamp.consent().ok_or_else(|| not_here(kind))?;
            if kind == crate::consent::KINDS[0] {
                some(crate::consent::get(&place))
            } else {
                crate::consent::set(&place, data).map(Some)
            }
        }
        // The owner's desk noticing switch (#6543): read where the yes is
        // kept, and set through root's helper as seen activity's yes, with
        // `"by":"app"` and the app's `request_id` (a yes not above the mark
        // is refused); off removes it, as the voice's stop does. The reply
        // is what the file says after it.
        kind if crate::consent::DESK_KINDS.contains(&kind) && on(lamp, kind) => {
            let place = lamp.desk_noticing().ok_or_else(|| not_here(kind))?;
            if kind == crate::consent::DESK_KINDS[0] {
                some(crate::consent::desk_now(&place))
            } else {
                crate::consent::desk_set(&place, data).map(Some)
            }
        }
        // The app's skills page (#1722): every skill on the lamp, its group,
        // whether it can be removed or turned off and what it may use. Read
        // only.
        "skills.list" if on(lamp, kind) => {
            let places = lamp.skills().ok_or_else(|| not_here(kind))?;
            crate::skills::list(&places).map(Some)
        }
        // A skill's files, listed or one read, whatever its group (#8629).
        // Read only, with the page.
        crate::skill_files::KIND if on(lamp, kind) => {
            let places = lamp.skills().ok_or_else(|| not_here(kind))?;
            crate::skill_files::files(&places, data).map(Some)
        }
        // Names and the time zone after setup (#1959): handed to root's
        // helper, answered `starting` now and its result later.
        // The Wi-Fi (#1959's second piece), with its own switch too.
        crate::settings::WIFI_KIND if on(lamp, kind) => {
            let changes = lamp.changes().ok_or_else(|| not_here(kind))?;
            changes.start_wifi(data)?;
            Ok(None)
        }
        // The app reached the lamp over its new network (#1959's P1): kept
        // only with this, within the helper's window, which starts when the
        // broker acks `wifi.joined` (#2617's P2-1 and P2-2).
        crate::settings::WIFI_CONFIRM_KIND if on(lamp, kind) => {
            let changes = lamp.changes().ok_or_else(|| not_here(kind))?;
            changes.confirm_wifi(data)?;
            Ok(None)
        }
        // A person's own keys (#2094), with LAMP_OWN_KEYS=on too: to root's
        // keys helper, which checks each once before it keeps it.
        kind if crate::settings::KEYS_KINDS.contains(&kind) && on(lamp, kind) => {
            let changes = lamp.changes().ok_or_else(|| not_here(kind))?;
            changes.start_keys(kind, data)?;
            Ok(None)
        }
        kind if crate::settings::KINDS.contains(&kind) && on(lamp, kind) => {
            let changes = lamp.changes().ok_or_else(|| not_here(kind))?;
            let line = crate::settings::line(kind, data)?;
            changes.start(kind, line, None);
            Ok(None)
        }
        // The owner's approximate place (#4333), with LAMP_OWNER_PLACE=on
        // too: rounded here, then to root's helper as the names go, which
        // rounds it again and keeps it beside the person's name. Its clear
        // is taken whenever the helper is here, the switch on or not, so a
        // place kept while it was on never outlives it (#4356); `can` lists
        // it only with the switch on.
        kind if crate::settings::PLACE_KINDS.contains(&kind)
            && (on(lamp, kind)
                || (kind == crate::settings::PLACE_CLEAR_KIND && lamp.changes().is_some())) =>
        {
            let changes = lamp.changes().ok_or_else(|| not_here(kind))?;
            let line = crate::settings::place_line(kind, data)?;
            changes.start(kind, line, None);
            Ok(None)
        }
        // The owner's chosen voice and character words (#5394), with
        // LAMP_CHOSEN_VOICE=on too: checked here, then to root's helper as
        // the names go, which checks them again and keeps them.
        kind if crate::settings::VOICE_KINDS.contains(&kind) && on(lamp, kind) => {
            let changes = lamp.changes().ok_or_else(|| not_here(kind))?;
            let line = crate::settings::voice_line(kind, data)?;
            changes.start(kind, line, None);
            Ok(None)
        }
        // The app's voice preview (#7485), with LAMP_CHOSEN_VOICE=on too:
        // checked here, then said by the voice's say service, nothing kept.
        crate::settings::PREVIEW_KIND if on(lamp, kind) => {
            let changes = lamp.changes().ok_or_else(|| not_here(kind))?;
            changes.start_preview(data)?;
            Ok(None)
        }
        // What the lamp keeps now (#5394's follow-up), read where the
        // helper writes it, as the language is: nothing is asked of it.
        crate::settings::VOICE_GET_KIND if on(lamp, kind) => {
            let file = std::path::Path::new(lamp_msgs::chosen_voice::VOICE_FILE);
            let dir = file.parent().ok_or_else(|| not_here(kind))?;
            Ok(Some(crate::settings::chosen_now(dir)))
        }
        // A face from a photo the app sends (#1968): handed to the eyes,
        // which keep it unconfirmed until its person says yes at the lamp.
        // It comes over the lamp's own account channel only.
        "faces.add_photo" if on(lamp, kind) => {
            let place = lamp.photos().ok_or_else(|| not_here(kind))?;
            let (name, photo) = crate::photos::asked(data)?;
            crate::photos::add(&place, &name, &photo, crate::chat::now_ms()).map(Some)
        }
        // The faces the lamp knows, and removing one (#2192): names only,
        // and the eyes' own forget. Over the lamp's own account channel only.
        "face.list" if on(lamp, kind) => {
            let eyes = lamp.faces().ok_or_else(|| not_here(kind))?;
            crate::faces::list(&eyes).map(Some)
        }
        "face.remove" if on(lamp, kind) => {
            let eyes = lamp.faces().ok_or_else(|| not_here(kind))?;
            crate::faces::remove(&eyes, data, lamp.schedule()).map(Some)
        }
        // The face photos at setup (`LAMP_FACE_ANGLES`): the awaiting
        // capture's fields, never its picture, and the app's choice and
        // reach handed to the voice on the bus.
        kind if crate::face_capture::KINDS.contains(&kind) && on(lamp, kind) => {
            let photos = lamp.face_photos().ok_or_else(|| not_here(kind))?;
            let now = crate::chat::now_ms();
            let said = match kind {
                "face.capture.get" => return photos.get(data, now).map(Some),
                "face.capture.choose" => photos.choose(data, now)?,
                _ => photos.reach(data)?,
            };
            lamp.face_app_said(&said)?;
            Ok(Some(json!({"taken": true})))
        }
        // The lamp's timers and reminders, for the app's Lamp 2 page
        // (#2195): only with `LAMP_APP_SCHEDULE=on`.
        "schedule.list" | "schedule.cancel" if on(lamp, kind) => {
            let adapter = lamp.schedule().ok_or_else(|| not_here(kind))?;
            if kind == "schedule.list" {
                crate::schedule::list(adapter, data)
            } else {
                crate::schedule::cancel(adapter, data)
            }
        }
        // An installed or made-here skill taken off on the person's tap
        // (#1722), never a core one: the page as it now is.
        "skills.remove" if on(lamp, kind) => {
            let places = lamp.skills().ok_or_else(|| not_here(kind))?;
            let removed = crate::skills::remove(&places, data)?;
            // Its keys go with it (`LAMP_SKILL_SECRETS`).
            if let (Some(socket), Some(skill)) = (lamp.skill_secrets(), data["name"].as_str()) {
                crate::skill_secrets::dropped(&socket, skill);
            }
            some(removed)
        }
        // An uploaded skill's keys from the owner's app
        // (`LAMP_SKILL_SECRETS`): to root's lamp-services, names back.
        kind if crate::skill_secrets::KINDS.contains(&kind) && on(lamp, kind) => {
            let socket = lamp.skill_secrets().ok_or_else(|| not_here(kind))?;
            crate::skill_secrets::answer(&socket, kind, data).map(Some)
        }
        // A skill turned off or on on the person's tap (#2815), kept as
        // their own choice: the page as it now is.
        "skills.off" | "skills.on" if on(lamp, kind) => {
            let places = lamp.skills().ok_or_else(|| not_here(kind))?;
            crate::skills::turn(&places, data, kind == "skills.off").map(Some)
        }
        // The owner's yes to a skill's camera, given or taken back
        // (#3504's piece C), kept as off and on are: the page as it now is.
        "skills.camera" if on(lamp, kind) => {
            let places = lamp.skills().ok_or_else(|| not_here(kind))?;
            crate::skills::camera(&places, data).map(Some)
        }
        // The owner's yes to a skill hearing tiredness, desk work and
        // celebrating (#6543), kept as the camera's: the page as it now is.
        "skills.seen_more" if on(lamp, kind) => {
            let places = lamp.skills().ok_or_else(|| not_here(kind))?;
            crate::skills::seen_more(&places, data).map(Some)
        }
        // Guard mode on or off from the owner's app (#2562), as
        // `skills.remove` goes: handed to lamp-skills' call socket, which
        // holds it to the watch's own rules, its mark among them.
        "guard.on" | "guard.off" if on(lamp, kind) => {
            let socket = lamp.guard().ok_or_else(|| not_here(kind))?;
            crate::guard::turn(&socket, kind)
        }
        // A skill typed in the owner's app (#2813): handed to lamp-voice,
        // which makes it as the voice's own; only a spoken yes at the lamp
        // puts it on, never anything from the app.
        // Taken on the switch alone: `can` waits for a computer as well
        // (fourteen-P15), but an app that asks anyway is told the voice's
        // own reason, as before.
        "skills.make" if lamp.make_skill().is_some() => {
            let socket = lamp.make_skill().ok_or_else(|| not_here(kind))?;
            crate::make_skill::make(&socket, data)
        }
        "skills.made" if lamp.make_skill().is_some() || lamp.write_skill().is_some() => {
            let socket = lamp
                .make_skill()
                .or_else(|| lamp.write_skill())
                .ok_or_else(|| not_here(kind))?;
            let told = crate::make_skill::made(&socket, data)?;
            // A made skill that needs a connector not linked: told to the
            // app once a make (`LAMP_SKILL_LINK_APP`).
            if lamp.skills().is_some_and(|places| places.link.is_some())
                && let Some(told) = &told
            {
                crate::skills::note_made(told);
            }
            Ok(told)
        }
        // A skill written in the app (`LAMP_SKILL_WRITTEN=on`): its text
        // goes to lamp-voice as written, kept there with no model; only a
        // spoken yes at the lamp puts it on.
        "skills.write" if on(lamp, kind) => {
            let socket = lamp.write_skill().ok_or_else(|| not_here(kind))?;
            crate::make_skill::write(&socket, data)
        }
        // A made skill sent to the Skills Store (fourteen-P13): packed here,
        // only a skill made on this lamp and on, and uploaded with the
        // lamp's key; a reviewer reads it before anyone can add it.
        "skills.share" if on(lamp, kind) => {
            let (places, store) = lamp
                .skills()
                .zip(lamp.share())
                .ok_or_else(|| not_here(kind))?;
            crate::share::share(
                &store,
                &places,
                data,
                &std::env::temp_dir(),
                lamp.owner_language(),
            )
            .map(Some)
        }
        "skills.shared" if on(lamp, kind) => {
            let store = lamp.share().ok_or_else(|| not_here(kind))?;
            crate::share::shared(&store).map(Some)
        }
        "skills.unshare" if on(lamp, kind) => {
            let store = lamp.share().ok_or_else(|| not_here(kind))?;
            crate::share::unshare(&store, data).map(Some)
        }
        // Who can see a sent skill, changed later (#5209): the mode on its
        // own, with no new review. It is also the `can` key that says
        // `skills.share` takes `visibility`.
        "skills.visibility" if on(lamp, kind) => {
            let store = lamp.share().ok_or_else(|| not_here(kind))?;
            crate::share::set_visibility(&store, data).map(Some)
        }
        // A skill added from a file in the owner's app (`LAMP_SKILL_UPLOAD`),
        // `skills.upload.<upload_id>`: no file inline. Taken `starting`; the
        // file fetched from the backend's message, checked and handed to
        // lamp-voice on a thread of its own; its result follows once a
        // spoken yes put it on, or it was refused or left off.
        kind if crate::upload::id_of(kind).is_some() && on(lamp, crate::upload::KIND) => {
            let uploads = lamp.upload().ok_or_else(|| not_here(kind))?;
            uploads.start(kind)?;
            Ok(None)
        }
        // A photo or a text from the app for the spoken turn
        // (`LAMP_ATTACHMENTS`, #7659), `attach.<id>`: nothing inline. Taken
        // `starting`; fetched, checked, kept and told on a thread of its
        // own; `success` or `failure` follows. Off, refused as any kind
        // this lamp doesn't take.
        kind if crate::attach::id_of(kind).is_some() && on(lamp, crate::attach::CAN) => {
            let attachments = lamp.attachments().ok_or_else(|| not_here(kind))?;
            attachments.start(kind)?;
            Ok(None)
        }
        // A package from the Skills Store, from a URL (#1722), with
        // `LAMP_SKILLS_STORE=on` too: root's manage helper fetches it and
        // installs it only signed with the Store's key.
        "skills.install" if on(lamp, kind) => {
            let places = lamp.skills().ok_or_else(|| not_here(kind))?;
            crate::skills::install(&places, data).map(Some)
        }
        // The lamp's software update, for the app's Lamp 2 page (#2194):
        // only with `LAMP_APP_UPDATE=on`.
        "update.status" if on(lamp, kind) => {
            let mut status = crate::update::status(lamp.update_status(), lamp.engines_page())?;
            // The default agent beside the agents (#6492), when lamp-tasks
            // says one; never a failure of the status.
            if let Some(status) = status.as_mut() {
                crate::engine_default::add_to(status, &lamp.tasks_app_socket());
                // The owner's Auto update (#8769), for the app's switch:
                // on unless setup's change helper kept the off mark.
                crate::update::add_auto(status, std::path::Path::new("/"));
            }
            Ok(status)
        }
        // The app's Check for update (#4153): `serve`'s next round now, not
        // after its wait. Refused while a round runs and within a minute of
        // the last; the round keeps its own lock and quiet moment.
        "update.check" if on(lamp, kind) => {
            let status = crate::update::status(lamp.update_status(), lamp.engines_page())?
                .unwrap_or_default();
            crate::update::idle(&status)?;
            // The owner's retry of a refused build (#6266): its sequence, a whole
            // number, which lamp-update drops the refusal of before the round.
            let retry = match data.get("retry") {
                None | Some(Value::Null) => None,
                Some(value) => Some(
                    value
                        .as_u64()
                        .ok_or("retry must be the refused build's sequence, a whole number")?,
                ),
            };
            lamp.check_update(std::time::Instant::now(), retry)?;
            some(crate::update::started(status))
        }
        // The owner's Update now (#7517): never during the setup walk; between
        // rounds a round starts, and a round waiting for its quiet moment is
        // taken over. lamp-update gives the voice its moment, then switches.
        "update.now" if on(lamp, kind) => {
            let status = crate::update::status(lamp.update_status(), lamp.engines_page())?
                .unwrap_or_default();
            crate::update::may_update_now(&status, lamp.walk_under_way())?;
            lamp.ask_update_now(std::time::Instant::now())?;
            some(crate::update::started(status))
        }
        // The app's install of a missing agent (#6240): only one lamp-update
        // says is missing or failed, at most once a minute; the install
        // waits for lamp-update's next round and keeps its own rules.
        "engines.install" if on(lamp, kind) => {
            let engine = data["engine"]
                .as_str()
                .ok_or("engine must be the agent's name")?;
            let status = crate::update::status(lamp.update_status(), true)?.unwrap_or_default();
            crate::update::installable(&status, engine)?;
            lamp.install_engine(engine, std::time::Instant::now())?;
            some(crate::update::install_started())
        }
        // The lamp's default agent chosen in the app (#6492): the name
        // checked here, the choice lamp-tasks' own; the reply says the
        // switch's gateway as `update.status` does (#9210).
        crate::engine_default::KIND if on(lamp, kind) => {
            let engines = crate::update::status(lamp.update_status(), true)
                .ok()
                .flatten()
                .map(|status| status["engines"].clone())
                .unwrap_or_default();
            crate::engine_default::choose(&lamp.tasks_app_socket(), data, &engines).map(Some)
        }
        // A restart from the app (#2193): asked of setup's change helper,
        // never done here; it answers first and refuses under an update.
        "system.reboot" if on(lamp, kind) => lamp.restart().map(Some),
        // The lamp turned off from the app (#3697): asked of the same helper,
        // which answers first and runs `lamp-setup shutdown`; never here.
        "system.shutdown" if on(lamp, kind) => lamp.shut_down().map(Some),
        // A service linked or unlinked from the app (Queue #4710): taken on
        // the switch alone, answered `starting` now and its result later
        // (`crate::services`); a set's connector is fetched from the backend,
        // never carried here.
        kind if crate::services::connector_kind(kind).is_some() && lamp.services().is_some() => {
            let services = lamp.services().ok_or_else(|| not_here(kind))?;
            services.start(kind)?;
            Ok(None)
        }
        crate::services::LIST_KIND if lamp.services().is_some() => {
            let services = lamp.services().ok_or_else(|| not_here(kind))?;
            services.list().map(Some)
        }
        // Harness's sign-in from the app (#5198): asked of lamp-tasks' app
        // route, which decides who may answer; its view comes back at once.
        kind if crate::harness_sign_in::KINDS.contains(&kind) && on(lamp, kind) => {
            let place = lamp.harness_sign_in().ok_or_else(|| not_here(kind))?;
            crate::harness_sign_in::ask(&place, kind, data)
        }
        // The developer door from the owner's app (#5299): taken with the
        // socket given, so an app that asks while lamp-control is off is told
        // so; a code goes back only sealed to the app's own key.
        kind if crate::control::KINDS.contains(&kind) && lamp.control().is_some() => {
            let door = lamp.control().ok_or_else(|| not_here(kind))?;
            crate::control::answer(&door, kind, data)
        }
        // The owner's dev monitor (#5883): on and off through root's
        // helper, answered `starting` and then its result, as `control.set`;
        // read where the helper writes it; and a one-time link sealed to the
        // app's own key.
        crate::monitor::SET_KIND if on(lamp, kind) => {
            let changes = lamp.changes().ok_or_else(|| not_here(kind))?;
            let (line, request_id) = crate::monitor::line(data)?;
            changes.start(kind, line, request_id);
            Ok(None)
        }
        kind if crate::monitor::KINDS.contains(&kind) && on(lamp, kind) => {
            let place = lamp.monitor().ok_or_else(|| not_here(kind))?;
            if kind == crate::monitor::LINK_KIND {
                let host = lamp.host()["hostname"].as_str().unwrap_or("").to_owned();
                crate::monitor::link(&place, &host, data).map(Some)
            } else {
                some(crate::monitor::get(&place))
            }
        }
        // An app installed from the Store (#7415 piece 4): its page's kinds,
        // answered from root's helper and lamp-control, never carried out here.
        kind if crate::apps::KINDS.contains(&kind) && on(lamp, kind) => {
            let apps = lamp.apps().ok_or_else(|| not_here(kind))?;
            apps.answer(kind, data)
        }
        "" => Err("no kind".to_owned()),
        // `device.soft_reset` too: a destructive act from anywhere is the
        // owner's call (the first builder on #1396, 21:52).
        other => Err(not_here(other)),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A lamp in memory: what each answer reads, and the volumes asked.
    #[derive(Default)]
    pub struct Fake {
        pub raw: u8,
        pub ceiling: u8,
        pub set: Vec<u8>,
        /// The person's light the ring shows; none while it is not running.
        pub shown: Option<Light>,
        pub lights: Vec<Light>,
        pub previews: Vec<Light>,
        /// Texts (#1673): taken when `texting`; those sent; and the
        /// `chat.event`s' `data` it gives once a text has been sent.
        pub texting: bool,
        /// Skills' lines carried with texts not taken (`LAMP_SKILL_MESSAGES`).
        pub skill_lines: bool,
        pub texts: Vec<lamp_msgs::ChatIn>,
        pub to_give: Vec<Value>,
        /// The skills' lines for the phone (`crate::unasked`): those to
        /// give, and those owed back.
        pub unasked: crate::unasked::Outbox,
        /// No line is given before this, if set: so a test's lines go after
        /// the connection's first publishes.
        pub unasked_from: Option<std::time::Instant>,
        /// Reports (#1683), with their switch.
        pub reports: Option<std::sync::Arc<crate::reports::Shared>>,
        /// The skills page (#1722), with its switch.
        pub skills: Option<crate::skills::Places>,
        /// Changes after setup (#1959), with their switch.
        pub changes: Option<std::sync::Arc<crate::settings::Changes>>,
        /// A will left with the broker (`LAMP_CLOUD_OFFLINE_WILL`).
        pub will: bool,
        /// The other switches `can` reads (#2864).
        pub photos: Option<crate::photos::Place>,
        pub faces: Option<crate::faces::Eyes>,
        /// The face photos at setup (`LAMP_FACE_ANGLES`), and what the app
        /// said of them, handed to the voice.
        pub face_photos: Option<std::sync::Arc<crate::face_capture::Photos>>,
        pub face_app: Vec<lamp_msgs::face_angles::FaceApp>,
        pub schedule: Option<lamp_actions::schedule::Adapter>,
        pub guard: Option<std::path::PathBuf>,
        pub harness_sign_in: Option<crate::harness_sign_in::Place>,
        /// lamp-tasks' app socket for the default agent (#6492); none is a
        /// path where nothing listens.
        pub tasks_app: Option<std::path::PathBuf>,
        pub make_skill: Option<std::path::PathBuf>,
        pub make_skill_ready: bool,
        pub write_skill: Option<std::path::PathBuf>,
        pub share: Option<crate::share::Store>,
        pub upload: Option<std::sync::Arc<crate::upload::Uploads>>,
        pub attachments: Option<std::sync::Arc<crate::attach::Attachments>>,
        pub update_page: bool,
        /// The bus lamp-update's `update/status` is read from (#2194) and
        /// `update.check` asks on, and the checks asked (#4153).
        pub update_bus: Option<lamp_bus::Bus>,
        pub update_checks: crate::update::Checks,
        /// The setup walk under way, as `onboarding/pending` would say (#7517).
        pub walk: bool,
        pub restart: bool,
        pub shutdown: bool,
        /// What `account` says (`LAMP_SIGNED_OUT`).
        pub account: Option<&'static str>,
        /// What `recovery` says (#3020).
        pub recovery: bool,
        /// What `reset` says (#2937).
        pub reset: Option<&'static str>,
        /// The person's own services (Queue #4710), with their switch.
        pub services: Option<std::sync::Arc<crate::services::Services>>,
        /// The owner's installed apps (#7415 piece 4), with their switch.
        pub apps: Option<std::sync::Arc<crate::apps::Apps>>,
        /// lamp-services' admin socket for a skill's keys, with their switch.
        pub skill_secrets: Option<std::path::PathBuf>,
        /// lamp-control's admin socket (#5299).
        pub control: Option<crate::control::Door>,
        /// The owner's two yeses from the app (#5500), with their switch.
        pub consent: Option<crate::consent::Place>,
        /// The owner's desk noticing switch (#6543), with lamp-seen's.
        pub desk_noticing: Option<crate::consent::Place>,
        /// The privacy light's look (#8696), with its switch.
        pub privacy_light: Option<crate::privacy_light::Place>,
        /// What `onboarding` says, and the switch's file (#5812).
        pub onboarding: Option<u64>,
        pub onboarding_done: Option<std::path::PathBuf>,
        pub onboarding_walk: Vec<String>,
        /// What `onboarding_steps` says (#5979).
        pub onboarding_steps: Option<(u64, Vec<lamp_msgs::OnboardingStepEnded>)>,
        /// The switch's file for the update's events (#6284), and the
        /// `update/status` they read in place of the bus's.
        pub update_events: Option<std::path::PathBuf>,
        pub update_now: Option<lamp_msgs::UpdateStatus>,
        /// The `mic.set` clears asked (#9036).
        pub cleared: u32,
    }

    impl Lamp for Fake {
        fn account(&mut self) -> Option<&'static str> {
            self.account
        }
        fn recovery(&self) -> bool {
            self.recovery
        }
        fn reset(&self) -> Option<&'static str> {
            self.reset
        }
        fn versions(&mut self) -> Value {
            json!({"lamp-voice": "0.1.0+abc"})
        }
        fn network(&mut self) -> Value {
            json!({"private_ip": "192.168.1.42", "interface": "wlan0"})
        }
        fn host(&mut self) -> Value {
            json!({"hostname": "lamp-7f72", "device_id": "d-42"})
        }
        fn volume(&mut self) -> Result<Volume, String> {
            Ok(Volume {
                volume: (u16::from(self.raw) * 100 / u16::from(self.ceiling.max(1))) as u8,
                raw: self.raw,
                max_volume: self.ceiling,
            })
        }
        fn set_volume(&mut self, volume: u8) -> Result<Volume, String> {
            self.set.push(volume);
            self.raw = (u16::from(volume) * u16::from(self.ceiling) / 100) as u8;
            self.volume()
        }
        fn clear_mute(&mut self) -> Result<(), String> {
            self.cleared += 1;
            Ok(())
        }
        fn mic(&mut self) -> Result<Mic, String> {
            Ok(Mic {
                muted: true,
                hw_switch_muted: Some(true),
                available: true,
                muted_by: Some(MutedBy::Button),
                hears_name: false,
            })
        }
        fn health(&mut self) -> Result<Value, String> {
            Ok(json!({"level": "ok", "message": ""}))
        }
        fn light(&mut self) -> Result<Light, String> {
            self.shown
                .clone()
                .ok_or("the ring is not running".to_owned())
        }
        fn set_light(&mut self, light: &Light) -> Result<Light, String> {
            self.lights.push(light.clone());
            self.shown = Some(light.clone());
            self.light()
        }
        fn preview_light(&mut self, light: &Light) -> Result<(), String> {
            self.previews.push(light.clone());
            Ok(())
        }
        fn texting(&self) -> bool {
            self.texting
        }
        fn skill_lines(&self) -> bool {
            self.texting || self.skill_lines
        }
        fn reports(&self) -> Option<std::sync::Arc<crate::reports::Shared>> {
            self.reports.clone()
        }
        fn skills(&self) -> Option<crate::skills::Places> {
            self.skills.clone()
        }
        fn changes(&self) -> Option<std::sync::Arc<crate::settings::Changes>> {
            self.changes.clone()
        }
        fn offline_will(&self) -> bool {
            self.will
        }
        fn photos(&self) -> Option<crate::photos::Place> {
            self.photos.clone()
        }
        fn faces(&self) -> Option<crate::faces::Eyes> {
            self.faces.clone()
        }
        fn face_photos(&self) -> Option<std::sync::Arc<crate::face_capture::Photos>> {
            self.face_photos.clone()
        }
        fn face_app_said(&mut self, said: &lamp_msgs::face_angles::FaceApp) -> Result<(), String> {
            self.face_app.push(said.clone());
            Ok(())
        }
        fn schedule(&self) -> Option<&lamp_actions::schedule::Adapter> {
            self.schedule.as_ref()
        }
        fn guard(&self) -> Option<std::path::PathBuf> {
            self.guard.clone()
        }
        fn harness_sign_in(&self) -> Option<crate::harness_sign_in::Place> {
            self.harness_sign_in.clone()
        }
        fn onboarding(&self) -> Option<u64> {
            self.onboarding
        }
        fn onboarding_done(&self) -> Option<std::path::PathBuf> {
            self.onboarding_done.clone()
        }
        fn onboarding_steps(&self) -> Option<(u64, Vec<lamp_msgs::OnboardingStepEnded>)> {
            self.onboarding_steps.clone()
        }
        fn onboarding_walk_steps(&self) -> Vec<String> {
            self.onboarding_walk.clone()
        }
        fn make_skill(&self) -> Option<std::path::PathBuf> {
            self.make_skill.clone()
        }
        fn make_skill_ready(&self) -> bool {
            self.make_skill_ready
        }
        fn write_skill(&self) -> Option<std::path::PathBuf> {
            self.write_skill.clone()
        }
        fn share(&self) -> Option<crate::share::Store> {
            self.share.clone()
        }
        fn upload(&self) -> Option<std::sync::Arc<crate::upload::Uploads>> {
            self.upload.clone()
        }
        fn attachments(&self) -> Option<std::sync::Arc<crate::attach::Attachments>> {
            self.attachments.clone()
        }
        fn update_page(&self) -> bool {
            self.update_page
        }
        fn services(&self) -> Option<std::sync::Arc<crate::services::Services>> {
            self.services.clone()
        }
        fn apps(&self) -> Option<std::sync::Arc<crate::apps::Apps>> {
            self.apps.clone()
        }
        fn skill_secrets(&self) -> Option<std::path::PathBuf> {
            self.skill_secrets.clone()
        }
        fn control(&self) -> Option<crate::control::Door> {
            self.control.clone()
        }
        fn consent(&self) -> Option<crate::consent::Place> {
            self.consent.clone()
        }
        fn desk_noticing(&self) -> Option<crate::consent::Place> {
            self.desk_noticing.clone()
        }
        fn privacy_light(&self) -> Option<crate::privacy_light::Place> {
            self.privacy_light.clone()
        }
        fn update_events(&self) -> Option<std::path::PathBuf> {
            self.update_events.clone()
        }
        fn update_now(&self) -> Option<lamp_msgs::UpdateStatus> {
            self.update_now
                .clone()
                .or_else(|| crate::update_events::read(self.update_status()))
        }
        fn update_status(&self) -> Option<lamp_bus::Message> {
            self.update_bus
                .as_ref()?
                .latest(lamp_msgs::UpdateStatus::TOPIC)
                .ok()
                .flatten()
        }
        fn check_update(
            &mut self,
            now: std::time::Instant,
            retry: Option<u64>,
        ) -> Result<(), String> {
            self.update_checks.ask(self.update_bus.as_ref(), now, retry)
        }
        fn update_now_page(&self) -> bool {
            self.update_page && self.update_checks.now()
        }
        fn ask_update_now(&mut self, now: std::time::Instant) -> Result<(), String> {
            self.update_checks
                .ask_now(self.update_bus.as_ref(), now, 1_000)
        }
        fn walk_under_way(&self) -> bool {
            self.walk
        }
        fn engines_page(&self) -> bool {
            self.update_page && self.update_checks.engines()
        }
        fn install_engine(&mut self, engine: &str, now: std::time::Instant) -> Result<(), String> {
            self.update_checks
                .ask_install(self.update_bus.as_ref(), engine, now)
        }
        fn tasks_app_socket(&self) -> std::path::PathBuf {
            self.tasks_app
                .clone()
                .unwrap_or_else(|| "/nowhere/app.sock".into())
        }
        fn restarts(&self) -> bool {
            self.restart
        }
        fn shuts_down(&self) -> bool {
            self.shutdown
        }
        fn send_text(&mut self, text: &lamp_msgs::ChatIn, _now_ms: u64) -> Result<(), String> {
            self.texts.push(text.clone());
            Ok(())
        }
        fn unasked(&mut self, _now_ms: u64, give: bool) -> crate::unasked::Heard {
            crate::unasked::Heard {
                // The eyes' word is Real's to check: here each yes stands.
                due: if give
                    && self
                        .unasked_from
                        .is_none_or(|from| std::time::Instant::now() >= from)
                {
                    self.unasked.due_checked(|_| true)
                } else {
                    Vec::new()
                },
                lines: Vec::new(),
            }
        }
        fn owe_unasked(&mut self, pieces: Vec<crate::unasked::Piece>) {
            self.unasked.owe(pieces);
        }
        fn unasked_sent(&mut self) -> u64 {
            self.unasked.sent()
        }
        fn chat_events(&mut self, _now_ms: u64) -> Vec<Value> {
            if self.texts.is_empty() {
                Vec::new()
            } else {
                std::mem::take(&mut self.to_give)
            }
        }
    }

    /// A stand-in for root's change helper on `socket`: each line's
    /// `consent` made in `folder` as `lamp-setup change` makes it (a
    /// compare-and-set on the key's revision, through
    /// `lamp_msgs::consent::hold`), and the lines kept; `{"refused": ..}`
    /// for anything else.
    fn consent_helper(
        socket: &std::path::Path,
        folder: &std::path::Path,
    ) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
        use std::io::{BufRead, Write};
        let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();
        let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (kept, folder) = (lines.clone(), folder.to_path_buf());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut line = String::new();
                let _ = std::io::BufReader::new(&stream).read_line(&mut line);
                kept.lock().unwrap().push(line.trim().to_owned());
                let mut asked: Value = serde_json::from_str(&line).unwrap_or_default();
                // The desk noticing switch's line is seen activity's yes,
                // checked against its mark, never a revision: made as the
                // helper makes it, against the key's revision now.
                if let Some(allow) = asked["desk_noticing"].get("allow").cloned() {
                    let now = lamp_msgs::consent::hold(&folder)
                        .unwrap()
                        .rev("seen_activity")
                        .unwrap();
                    asked = json!({"consent": {"seen_activity": allow}, "if": now});
                }
                let reply = match asked["consent"].as_object().and_then(|c| c.iter().next()) {
                    Some((key, yes)) => {
                        let held = lamp_msgs::consent::hold(&folder).unwrap();
                        let now = held.rev(key).unwrap();
                        let file = lamp_msgs::consent::file_in(&folder, key).unwrap();
                        let before = lamp_msgs::consent::read(&file, key).yes;
                        if asked["if"] != now.as_str() {
                            json!({"stale": {key.as_str(): before}, "rev": {key.as_str(): now}})
                        } else {
                            let rev = if yes.as_bool() == Some(true) {
                                held.keep_yes(key, 9, "app").unwrap()
                            } else {
                                held.take_back(key).unwrap()
                            };
                            json!({"done": {key.as_str(): yes}, "rev": {key.as_str(): rev}})
                        }
                    }
                    None => json!({"refused": "the request names no change this lamp makes"}),
                };
                let _ = writeln!(stream, "{reply}");
            }
        });
        lines
    }

    /// #8696: the privacy light's look, get and set both through root's
    /// helper (a stand-in here, keeping the file as `lamp-setup change`
    /// does); red with no file; a look it does not know refused before the
    /// helper, which is never asked.
    #[test]
    fn led_privacy_get_and_set_answer_the_look() {
        use std::io::{BufRead, Write};
        let folder = std::path::PathBuf::from(format!("/tmp/lcpl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("change.sock");
        let file = folder.join("privacy.json");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        {
            let (lines, file) = (lines.clone(), file.clone());
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { return };
                    let mut line = String::new();
                    let _ = std::io::BufReader::new(&stream).read_line(&mut line);
                    lines.lock().unwrap().push(line.trim().to_owned());
                    let asked: Value = serde_json::from_str(&line).unwrap_or_default();
                    let look = match asked["privacy_light"].as_str() {
                        Some(name) => {
                            let look = lamp_msgs::privacy_light::Look::named(name).unwrap();
                            std::fs::write(&file, lamp_msgs::privacy_light::bytes(look)).unwrap();
                            look
                        }
                        None => lamp_msgs::privacy_light::read(&file),
                    };
                    let _ = writeln!(stream, "{}", json!({"done": {"look": look.name()}}));
                }
            });
        }
        let mut off = lamp();
        let can_now = can(&off);
        for kind in crate::privacy_light::KINDS {
            assert!(!can_now.contains(&kind));
            assert_eq!(
                answer(&mut off, kind, &json!({"look": "off"})),
                Err(not_here(kind))
            );
        }
        let mut lamp = Fake {
            privacy_light: Some(crate::privacy_light::Place {
                socket: socket.clone(),
                wait: crate::privacy_light::WAIT,
            }),
            ..lamp()
        };
        assert_eq!(
            answer(&mut lamp, "led.privacy.get", &json!({})),
            Ok(Some(json!({"look": "red"})))
        );
        for look in ["dim", "off", "red"] {
            assert_eq!(
                answer(&mut lamp, "led.privacy.set", &json!({ "look": look })),
                Ok(Some(json!({ "look": look })))
            );
            assert_eq!(
                answer(&mut lamp, "led.privacy.get", &Value::Null),
                Ok(Some(json!({ "look": look })))
            );
        }
        let asked = lines.lock().unwrap().len();
        for data in [
            json!({"look": "blue"}),
            json!({"look": "dim", "x": 1}),
            json!({}),
        ] {
            assert_eq!(
                answer(&mut lamp, "led.privacy.set", &data),
                Err(crate::privacy_light::REFUSED.to_owned())
            );
        }
        assert_eq!(lines.lock().unwrap().len(), asked, "never handed on");
        assert_eq!(
            lines.lock().unwrap()[..2],
            [
                r#"{"privacy_light_get":true}"#.to_owned(),
                r#"{"privacy_light":"dim"}"#.to_owned()
            ]
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// #5500: the owner's two yeses, with `LAMP_APP_CONSENT=on` only.
    /// Off: neither kind in `can`, each "not on this lamp". On a lamp with a
    /// slide: face expressions alone, read from its file with its `rev` and
    /// set through the helper against the `rev` the app saw, the reply what
    /// the files then say; room sounds refused and never sent. With no
    /// slide, room sounds too. A set against an old `rev` changes nothing
    /// and says `stale`. Anything but one key this lamp has as true or
    /// false, with `if`, is refused before the helper.
    #[test]
    fn the_owners_yeses_are_read_and_set_through_the_helper_with_their_switch() {
        let folder = std::path::PathBuf::from(format!("/tmp/lcc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("change.sock");
        let lines = consent_helper(&socket, &folder);
        let kinds = ["consent.get", "consent.set"];

        let mut off = lamp();
        let can = can(&off);
        assert!(kinds.iter().all(|kind| !can.contains(kind)));
        for kind in kinds {
            assert_eq!(
                answer(&mut off, kind, &json!({"face_expressions": true})),
                Err(format!("not on this lamp: {kind}"))
            );
        }

        let mut slide = Fake {
            consent: Some(crate::consent::place_in(&folder, &socket, false)),
            ..lamp()
        };
        let can = super::can(&slide);
        assert!(kinds.iter().all(|kind| can.contains(kind)));
        let get = |lamp: &mut Fake| answer(lamp, "consent.get", &json!({})).unwrap().unwrap();
        // Before any root writer kept the revisions: `unknown`, stale.
        assert_eq!(
            get(&mut slide),
            json!({"face_expressions": false, "rev": {"face_expressions": "unknown"}})
        );
        // As the voice's start keeps them on a lamp.
        lamp_msgs::consent::hold(&folder).unwrap().revs().unwrap();
        let first = get(&mut slide);
        let t0 = first["rev"]["face_expressions"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(t0.starts_with("gone-"), "{first}");
        let room0 = lamp_msgs::consent::rev(
            &folder,
            "room_sounds",
            &lamp_msgs::consent::Revs::read(&folder),
        );
        let set = |lamp: &mut Fake, data: Value| answer(lamp, "consent.set", &data);
        let on = set(&mut slide, json!({"face_expressions": true, "if": t0}))
            .unwrap()
            .unwrap();
        assert_eq!(on["face_expressions"], true);
        assert!(on.get("stale").is_none());
        let r1 = on["rev"]["face_expressions"].as_str().unwrap().to_owned();
        assert_eq!(r1.len(), 32);
        assert_eq!(get(&mut slide), on);
        // The same tap again: stale, what the lamp keeps said.
        assert_eq!(
            set(&mut slide, json!({"face_expressions": true, "if": t0})),
            Ok(Some(
                json!({"face_expressions": true, "rev": {"face_expressions": r1}, "stale": true})
            ))
        );
        assert!(
            set(&mut slide, json!({"room_sounds": true, "if": t0}))
                .unwrap_err()
                .contains("privacy slide")
        );
        assert!(!folder.join("room-sounds.json").exists());
        for data in [
            json!({}),
            json!({"if": "a3"}),
            json!({"face_expressions": true}),
            json!({"face_expressions": true, "ask": "a3"}),
            json!({"face_expressions": "yes", "if": "a3"}),
            json!({"face_expressions": true, "room_sounds": true, "if": "a3"}),
            json!({"camera": false, "if": "a3"}),
        ] {
            assert!(set(&mut slide, data.clone()).is_err(), "{data}");
        }
        let off = set(&mut slide, json!({"face_expressions": false, "if": r1}))
            .unwrap()
            .unwrap();
        assert_eq!(off["face_expressions"], false);
        let gone = off["rev"]["face_expressions"].as_str().unwrap().to_owned();
        assert!(gone.starts_with("gone-"));
        assert!(!folder.join("face-expressions.json").exists());

        let mut no_slide = Fake {
            consent: Some(crate::consent::place_in(&folder, &socket, true)),
            ..lamp()
        };
        assert_eq!(
            get(&mut no_slide),
            json!({"face_expressions": false, "room_sounds": false,
                   "rev": {"face_expressions": gone, "room_sounds": room0}})
        );
        let room = set(&mut no_slide, json!({"room_sounds": true, "if": room0}))
            .unwrap()
            .unwrap();
        assert_eq!(room["face_expressions"], false);
        assert_eq!(room["room_sounds"], true);
        assert_eq!(room["rev"]["face_expressions"], gone.as_str());
        // Only what passed the checks reached the helper.
        assert_eq!(
            *lines.lock().unwrap(),
            [
                format!(r#"{{"consent":{{"face_expressions":true}},"if":"{t0}"}}"#),
                format!(r#"{{"consent":{{"face_expressions":true}},"if":"{t0}"}}"#),
                format!(r#"{{"consent":{{"face_expressions":false}},"if":"{r1}"}}"#),
                format!(r#"{{"consent":{{"room_sounds":true}},"if":"{room0}"}}"#),
            ]
        );
        // The helper not there: said, nothing claimed.
        let mut gone = Fake {
            consent: Some(crate::consent::place_in(
                &folder,
                &folder.join("none.sock"),
                true,
            )),
            ..lamp()
        };
        assert_eq!(
            set(&mut gone, json!({"room_sounds": false, "if": "a6"})),
            Err("the lamp's settings are not running".to_owned())
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// #7767, slice 6: `system.info`'s `can` carries
    /// [`crate::consent::DEFAULTS_ON`] only with the app's yeses taken
    /// (`LAMP_APP_CONSENT=on`) and `LAMP_NOTICING_BY_DEFAULT=on`, so the app
    /// reads a missing answer as on only on a lamp that ships the default.
    /// It is no kind: asked, it is refused as any unknown one.
    #[test]
    fn system_info_can_carries_defaults_on_only_with_the_default() {
        let place = crate::consent::place_in(
            std::path::Path::new("/nowhere"),
            std::path::Path::new("/nowhere.sock"),
            false,
        );
        let info_can = |lamp: &mut Fake| {
            answer(lamp, "system.info", &json!({})).unwrap().unwrap()["can"]
                .as_array()
                .unwrap()
                .clone()
        };
        let marker = json!(crate::consent::DEFAULTS_ON);
        let mut off = lamp();
        let mut opt_in = Fake {
            consent: Some(place.clone()),
            ..lamp()
        };
        // The default alone, on the desk noticing switch's place: not said.
        let mut desk_alone = Fake {
            desk_noticing: Some(crate::consent::Place {
                by_default: true,
                ..place.clone()
            }),
            ..lamp()
        };
        let mut on = Fake {
            consent: Some(crate::consent::Place {
                by_default: true,
                ..place
            }),
            ..lamp()
        };
        assert!(!info_can(&mut off).contains(&marker));
        assert!(!info_can(&mut opt_in).contains(&marker));
        assert!(!info_can(&mut desk_alone).contains(&marker));
        let with = info_can(&mut on);
        assert!(with.contains(&marker));
        let without: Vec<Value> = with.into_iter().filter(|kind| *kind != marker).collect();
        assert_eq!(without, info_can(&mut opt_in));
        assert!(!can(&on).contains(&crate::consent::DEFAULTS_ON));
        assert!(answer(&mut on, crate::consent::DEFAULTS_ON, &json!({})).is_err());
    }

    /// #6543: the owner's desk noticing switch in the app. Off (no
    /// `LAMP_SEEN_ACTIVITY=on`): neither kind in `can`, `can` and
    /// `system.info` byte for byte as before, each "not on this lamp". On:
    /// a yes kept through the helper as seen activity's with `"by":"app"`,
    /// the app's `request_id` handed on, read back with who gave it and
    /// whether posture is on; off removes the file, as the voice's stop
    /// does; a voice's yes reads as the voice's; no `request_id`, refused
    /// before the helper.
    #[test]
    fn the_owners_desk_noticing_is_set_and_read_from_the_app_with_lamp_seens_switch() {
        let folder = std::path::PathBuf::from(format!("/tmp/lcd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("change.sock");
        let lines = consent_helper(&socket, &folder);
        let kinds = crate::consent::DESK_KINDS;
        let file = folder.join("seen-activity.json");

        let mut off = lamp();
        let before = answer(&mut off, "system.info", &json!({}))
            .unwrap()
            .unwrap();
        let before = serde_json::to_vec(&before).unwrap();
        assert!(kinds.iter().all(|kind| !can(&off).contains(kind)));
        for kind in kinds {
            assert_eq!(
                answer(&mut off, kind, &json!({"allow": true})),
                Err(format!("not on this lamp: {kind}"))
            );
        }
        assert!(lines.lock().unwrap().is_empty() && !file.exists());

        let mut on = Fake {
            desk_noticing: Some(crate::consent::desk_in(&folder, &socket)),
            ..lamp()
        };
        // With the switch on, `can` gains exactly the two kinds; the rest of
        // system.info is unchanged.
        let with = can(&on);
        assert!(kinds.iter().all(|kind| with.contains(kind)));
        let without: Vec<&str> = with
            .into_iter()
            .filter(|kind| !kinds.contains(kind))
            .collect();
        assert_eq!(without, can(&off));
        let mut info = answer(&mut on, "system.info", &json!({})).unwrap().unwrap();
        info["can"] = json!(can(&off));
        assert_eq!(serde_json::to_vec(&info).unwrap(), before);

        let get = |lamp: &mut Fake| answer(lamp, kinds[0], &json!({})).unwrap().unwrap();
        let set = |lamp: &mut Fake, data: Value| answer(lamp, kinds[1], &data);
        let state =
            |on: bool, by: Value| json!({"desk_noticing": {"on": on, "by": by, "posture": false}});
        assert_eq!(get(&mut on), state(false, Value::Null));
        assert_eq!(
            set(&mut on, json!({"allow": true})),
            Err(crate::consent::DESK_REQUEST_ID.to_owned())
        );
        assert_eq!(
            set(&mut on, json!({"allow": true, "request_id": 10})),
            Ok(Some(state(true, json!("app"))))
        );
        assert_eq!(get(&mut on), state(true, json!("app")));
        // The file is the voice's but for `by`.
        let mut kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        // With its fresh revision (#5500), as every held yes is kept.
        assert!(
            kept["rev"].as_str().is_some_and(|rev| rev.len() == 32),
            "{kept}"
        );
        kept.as_object_mut().unwrap().remove("rev");
        assert_eq!(
            kept,
            json!({"version": 1, "seen_activity": "yes", "at_unix_s": 9, "by": "app"})
        );
        assert_eq!(
            set(&mut on, json!({"allow": false, "request_id": 11})),
            Ok(Some(state(false, Value::Null)))
        );
        assert!(!file.exists());
        // A spoken yes reads as the voice's, and the app's off takes it back
        // as the voice's stop does: the file gone.
        std::fs::write(
            &file,
            lamp_msgs::consent::bytes("seen_activity", 5, lamp_msgs::consent::BY_VOICE),
        )
        .unwrap();
        assert_eq!(get(&mut on), state(true, json!("voice")));
        assert_eq!(
            set(&mut on, json!({"allow": false, "request_id": 11})),
            Ok(Some(state(false, Value::Null)))
        );
        assert!(!file.exists());
        for data in [
            json!({"request_id": 12}),
            json!({"allow": "yes", "request_id": 12}),
            json!({"allow": 1, "request_id": 12}),
            json!(null),
        ] {
            assert_eq!(
                set(&mut on, data.clone()),
                Err("allow must be true or false".to_owned()),
                "{data}"
            );
        }
        // Only what passed the check reached the helper, as consent.set's line.
        assert_eq!(
            *lines.lock().unwrap(),
            [
                r#"{"desk_noticing":{"allow":true,"request_id":10}}"#,
                r#"{"desk_noticing":{"allow":false,"request_id":11}}"#,
                r#"{"desk_noticing":{"allow":false,"request_id":11}}"#,
            ]
        );
        // Posture said as its switch is (`LAMP_SEEN_POSTURE`).
        let mut posture = Fake {
            desk_noticing: Some(crate::consent::Place {
                posture: true,
                ..crate::consent::desk_in(&folder, &socket)
            }),
            ..lamp()
        };
        assert_eq!(get(&mut posture)["desk_noticing"]["posture"], json!(true));
        let mut gone = Fake {
            desk_noticing: Some(crate::consent::desk_in(&folder, &folder.join("none.sock"))),
            ..lamp()
        };
        assert_eq!(
            set(&mut gone, json!({"allow": true, "request_id": 13})),
            Err("the lamp's settings are not running".to_owned())
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    fn lamp() -> Fake {
        Fake {
            raw: 60,
            ceiling: 80,
            shown: Some(crate::light::first()),
            ..Fake::default()
        }
    }

    /// The voice heartbeat is the walk switch's authority: app support
    /// alone does not advertise v2, and the fields vanish when it turns off.
    #[test]
    fn system_info_walk_contract_follows_the_voice_walk_switch() {
        let mut lamp = Fake {
            onboarding_done: Some("/nonexistent/onboarding-done".into()),
            ..Fake::default()
        };
        let off = answer(&mut lamp, "system.info", &Value::Null)
            .unwrap()
            .unwrap();
        assert!(off.get("onboarding_walk_version").is_none());
        assert!(off.get("onboarding_walk_steps").is_none());
        lamp.onboarding_walk = [
            "where_you_sit",
            "who_you_are",
            "touch",
            "how_you_sound",
            "try_skill",
            "make_skill",
        ]
        .map(String::from)
        .to_vec();
        let mut on = answer(&mut lamp, "system.info", &Value::Null)
            .unwrap()
            .unwrap();
        assert_eq!(on["onboarding_walk_version"], 2);
        assert_eq!(on["onboarding_walk_steps"], json!(lamp.onboarding_walk));
        on.as_object_mut()
            .unwrap()
            .remove("onboarding_walk_version");
        on.as_object_mut().unwrap().remove("onboarding_walk_steps");
        assert_eq!(on, off, "only the public walk fields are added");
        lamp.onboarding_walk.clear();
        assert_eq!(
            answer(&mut lamp, "system.info", &Value::Null)
                .unwrap()
                .unwrap(),
            off,
            "switch off restores the old system.info shape"
        );
    }

    #[test]
    fn the_kinds_this_lamp_has_are_answered_by_its_parts() {
        let mut lamp = lamp();
        let info = answer(&mut lamp, "system.info", &Value::Null)
            .unwrap()
            .unwrap();
        assert_eq!(info["host"]["hostname"], "lamp-7f72");
        assert_eq!(info["versions"]["lamp-voice"], "0.1.0+abc");
        assert_eq!(info["network"]["interface"], "wlan0");
        // `account` only while signed out; a lamp signed in says what it did.
        assert!(info.get("account").is_none(), "{info}");
        // `developer` only where lamp-control's admin socket is: none here.
        assert!(info.get("developer").is_none(), "{info}");
        let mut out = Fake {
            account: Some("signed_out"),
            ..Fake::default()
        };
        let told = answer(&mut out, "system.info", &Value::Null)
            .unwrap()
            .unwrap();
        assert_eq!(told["account"], "signed_out");
        // #3020: `recovery` only while it's on.
        assert!(info.get("recovery").is_none(), "{info}");
        let mut recovering = Fake {
            recovery: true,
            ..Fake::default()
        };
        let told = answer(&mut recovering, "system.info", &Value::Null)
            .unwrap()
            .unwrap();
        assert_eq!(told["recovery"], true);
        // #5812: `onboarding_done_at` only once the walk's end is known.
        assert!(info.get("onboarding_done_at").is_none(), "{info}");
        let mut done = Fake {
            onboarding: Some(1_762_675_200_000),
            ..Fake::default()
        };
        let told = answer(&mut done, "system.info", &Value::Null)
            .unwrap()
            .unwrap();
        assert_eq!(told["onboarding_done_at"], 1_762_675_200_000u64);
        // Mobile's ask: `onboarding_done_supported` only with the switch on.
        assert!(info.get("onboarding_done_supported").is_none(), "{info}");
        assert!(told.get("onboarding_done_supported").is_none(), "{told}");
        let mut will = Fake {
            onboarding_done: Some("/nonexistent/onboarding-done".into()),
            ..Fake::default()
        };
        let told = answer(&mut will, "system.info", &Value::Null)
            .unwrap()
            .unwrap();
        assert_eq!(told["onboarding_done_supported"], true);
        // #5979: `onboarding_step_supported` beside it, with the same switch.
        assert_eq!(told["onboarding_step_supported"], true);
        assert!(info.get("onboarding_step_supported").is_none(), "{info}");
        // #6076: `onboarding_page_supported` beside them, with the same
        // switch, and `onboarding.page` answered only then.
        assert_eq!(told["onboarding_page_supported"], true);
        assert!(info.get("onboarding_page_supported").is_none(), "{info}");
        // #6366: the page contract's version beside it, same switch.
        assert_eq!(told["onboarding_page_version"], 2);
        assert!(info.get("onboarding_page_version").is_none(), "{info}");
        // #8871: the walk Lamp leads by voice only while the voice says it,
        // its steps beside it.
        assert!(told.get("onboarding_walk_version").is_none(), "{told}");
        assert!(told.get("onboarding_walk_steps").is_none(), "{told}");
        let mut walking = Fake {
            onboarding_done: Some("/nonexistent/onboarding-done".into()),
            onboarding_walk: vec!["where_you_sit".into(), "make_skill".into()],
            ..Fake::default()
        };
        let told = answer(&mut walking, "system.info", &Value::Null)
            .unwrap()
            .unwrap();
        assert_eq!(told["onboarding_walk_version"], 2);
        assert_eq!(
            told["onboarding_walk_steps"],
            json!(["where_you_sit", "make_skill"])
        );
        // #6284: `update_events_supported` only with its own switch.
        assert!(info.get("update_events_supported").is_none(), "{info}");
        assert!(told.get("update_events_supported").is_none(), "{told}");
        let mut updating = Fake {
            update_events: Some("/nonexistent/update-events".into()),
            ..Fake::default()
        };
        let updated = answer(&mut updating, "system.info", &Value::Null)
            .unwrap()
            .unwrap();
        assert_eq!(updated["update_events_supported"], true);
        // #6893: `character_energy_supported` whenever `character.set` is taken.
        assert!(info.get("character_energy_supported").is_none(), "{info}");
        let mut chosen = Fake {
            changes: changes_of(false, false).map(|changes| changes.taking_the_voice(true)),
            ..Fake::default()
        };
        let told = answer(&mut chosen, "system.info", &Value::Null)
            .unwrap()
            .unwrap();
        assert_eq!(told["character_energy_supported"], true);
        // #7566: the level alone is taken, said with the same switches.
        assert!(info.get("character").is_none(), "{info}");
        assert_eq!(told["character"], json!({"energy_alone": true}));
        assert!(answer(&mut will, "onboarding.page", &json!({"page": "create"})).is_ok());
        assert!(
            answer(
                &mut Fake::default(),
                "onboarding.page",
                &json!({"page": "create"})
            )
            .is_err()
        );
        // #2937: a lamp that can't tell its reset says nothing of it; one
        // that can says hold or none.
        assert!(info.get("reset").is_none(), "{info}");
        for said in ["hold", "none"] {
            let mut told = Fake {
                reset: Some(said),
                ..Fake::default()
            };
            let info = answer(&mut told, "system.info", &Value::Null)
                .unwrap()
                .unwrap();
            assert_eq!(info["reset"], said);
        }
        assert_eq!(
            answer(&mut lamp, "system.network", &Value::Null).unwrap(),
            Some(json!({"private_ip": "192.168.1.42", "interface": "wlan0"}))
        );
        assert_eq!(
            answer(&mut lamp, "volume.get", &Value::Null).unwrap(),
            Some(json!({"volume": 75, "raw": 60, "max_volume": 80}))
        );
        assert_eq!(
            answer(&mut lamp, "volume.set", &json!({"volume": 50})).unwrap(),
            Some(json!({"volume": 50, "raw": 40, "max_volume": 80}))
        );
        assert_eq!(lamp.set, [50]);
        assert_eq!(
            answer(&mut lamp, "mic.get", &Value::Null).unwrap(),
            Some(
                json!({"muted": true, "hw_switch_muted": true, "available": true, "muted_by": "button"})
            )
        );
        assert_eq!(
            answer(&mut lamp, "lamp.health", &Value::Null).unwrap(),
            Some(json!({"level": "ok", "message": ""}))
        );
        // A part that has no air of its own says so; the real lamp's is
        // `lamp::tests`' (#9608).
        assert_eq!(
            answer(&mut lamp, "environment.status", &Value::Null),
            Err(not_here("environment.status"))
        );
    }

    /// The app's Light row (the first builder's 10:2x on #705): V1's
    /// envelopes, `docs/mqtt.md`'s own examples, on the person's light.
    #[test]
    fn the_light_row_reads_sets_and_previews_the_persons_light() {
        let mut lamp = lamp();
        let got = answer(&mut lamp, "led.resting.get", &Value::Null)
            .unwrap()
            .unwrap();
        assert_eq!(got["mode"], "default");
        assert_eq!(got["effective"]["color"], json!([51, 28, 0]));
        // A drag: each preview is shown, none kept, and none answered.
        assert_eq!(
            answer(
                &mut lamp,
                "led.resting.preview",
                &json!({"color": [20, 0, 10]})
            ),
            Ok(None)
        );
        assert_eq!(lamp.previews, [Light::new(true, "pink", 1).unwrap()]);
        assert!(lamp.lights.is_empty());
        // Save: kept, and the light read back in V1's snapshot.
        let saved = answer(
            &mut lamp,
            "led.resting.set",
            &json!({"mode": "custom", "color": [8, 4, 1]}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(lamp.lights, [Light::new(true, "warm", 1).unwrap()]);
        assert_eq!(saved["mode"], "default");
        answer(
            &mut lamp,
            "led.resting.set",
            &json!({"mode": "custom", "color": [0, 0, 200]}),
        )
        .unwrap();
        let off = answer(&mut lamp, "led.resting.set", &json!({"mode": "off"}))
            .unwrap()
            .unwrap();
        assert_eq!(off["mode"], "off");
        assert_eq!(
            off["light"],
            json!({"on": false, "colour": "blue", "level": 4})
        );
        // Bad input is refused before anything is asked; a ring that is not
        // running is said.
        let asked = lamp.lights.len();
        for (kind, data) in [
            (
                "led.resting.set",
                json!({"mode": "custom", "color": [1, 2]}),
            ),
            ("led.resting.set", json!({"mode": "bright"})),
            ("led.resting.preview", json!({"color": [1, 2, 300]})),
        ] {
            assert!(answer(&mut lamp, kind, &data).is_err(), "{kind} {data}");
        }
        assert_eq!((lamp.lights.len(), lamp.previews.len()), (asked, 1));
        lamp.shown = None;
        assert_eq!(
            answer(&mut lamp, "led.resting.get", &Value::Null),
            Err("the ring is not running".to_owned())
        );
    }

    /// #1683: the app reads and sets the person's choice, only with the
    /// switch; a no deletes what waits.
    #[test]
    fn reports_are_read_and_set_from_the_app_only_with_their_switch() {
        let mut lamp = lamp();
        for kind in ["reports.get", "reports.set"] {
            assert_eq!(
                answer(&mut lamp, kind, &json!({"share": true})),
                Err(not_here(kind))
            );
        }
        let places = crate::reports::tests::places("answer");
        lamp.reports = Some(crate::reports::Shared::new(crate::reports::Reports::open(
            places.clone(),
        )));
        let got = answer(&mut lamp, "reports.get", &Value::Null)
            .unwrap()
            .unwrap();
        // No record: on, a yes nobody gave (the product owner, 25 Nov 2026).
        assert_eq!(
            got,
            json!({"share": true, "since": null, "queued": 0, "by": null, "held": false, "at": null})
        );
        let on = answer(&mut lamp, "reports.set", &json!({"share": true}))
            .unwrap()
            .unwrap();
        assert_eq!(on["share"], true);
        assert!(on["since"].is_string());
        for data in [json!({"share": "true"}), json!({"share": 1}), json!({})] {
            assert_eq!(
                answer(&mut lamp, "reports.set", &data),
                Err("share must be true or false".to_owned()),
                "{data}"
            );
        }
        let off = answer(&mut lamp, "reports.set", &json!({"share": false}))
            .unwrap()
            .unwrap();
        assert_eq!((&off["share"], &off["queued"]), (&json!(false), &json!(1)));
        // How and when, for the app's row: the app's own no, never held.
        assert_eq!((&off["by"], &off["held"]), (&json!("app"), &json!(false)));
        assert_eq!(off["at"], off["since"]);
        assert!(off["at"].is_string());
    }

    /// `LAMP_SKILL_SECRETS`: a skill's keys are kinds only with the switch,
    /// the page and lamp-services there; then each is asked of it inline,
    /// and a removed skill's keys are dropped there.
    #[test]
    fn a_skills_keys_are_kinds_only_with_their_switch_and_the_page() {
        use std::io::{BufRead, BufReader, Write};
        let mut lamp = lamp();
        let can = |lamp: &Fake| {
            KINDS
                .iter()
                .filter(|(_, switch)| switch(lamp))
                .map(|(kind, _)| *kind)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            answer(&mut lamp, "skills.secrets", &json!({"skill": "tutor"})),
            Err("not on this lamp: skills.secrets".to_owned())
        );
        let places = crate::skills::tests::places("secrets");
        crate::skills::tests::helper(&places);
        lamp.skills = Some(places);
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("admin.sock");
        lamp.skill_secrets = Some(socket.clone());
        // No lamp-services there: not named.
        assert!(!can(&lamp).contains(&"skills.secrets"));
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        assert!(
            crate::skill_secrets::KINDS
                .iter()
                .all(|kind| can(&lamp).contains(kind))
        );
        let served = std::thread::spawn(move || {
            let mut lines = Vec::new();
            for reply in [
                json!({"ok": true, "result": {"skill": "tutor", "needed": ["GEMINI_API_KEY"], "set": []}}),
                json!({"ok": true, "result": {"skill": "tutor"}}),
            ] {
                let (stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                writeln!(&stream, "{reply}").unwrap();
                lines.push(serde_json::from_str::<Value>(&line).unwrap());
            }
            lines
        });
        let listed = answer(&mut lamp, "skills.secrets", &json!({"skill": "tutor"}))
            .unwrap()
            .unwrap();
        assert_eq!(
            listed,
            json!({"skill": "tutor", "needed": ["GEMINI_API_KEY"], "set": []})
        );
        crate::skills::tests::skill(
            lamp.skills.as_ref().unwrap(),
            "tutor",
            "Desk tutor",
            "",
            "[permissions]\nbody = true",
        );
        answer(&mut lamp, "skills.remove", &json!({"name": "tutor"})).unwrap();
        let lines = served.join().unwrap();
        assert_eq!(lines[0], json!({"op": "skill_secrets", "skill": "tutor"}));
        assert_eq!(
            lines[1],
            json!({"op": "skill_secrets_drop", "skill": "tutor"})
        );
    }

    /// #1722: the skills page is answered only with its switch, and
    /// without it refused as every kind this lamp lacks.
    #[test]
    fn the_skills_are_listed_for_the_app_only_with_their_switch() {
        let mut lamp = lamp();
        assert_eq!(
            answer(&mut lamp, "skills.list", &Value::Null),
            Err("not on this lamp: skills.list".to_owned())
        );
        let places = crate::skills::tests::places("answer");
        crate::skills::tests::helper(&places);
        crate::skills::tests::skill(
            &places,
            "dance",
            "Dance",
            "",
            "kind = \"core\"\n[permissions]\nbody = true",
        );
        lamp.skills = Some(places);
        let listed = answer(&mut lamp, "skills.list", &Value::Null)
            .unwrap()
            .unwrap();
        assert_eq!(listed["version"], 1);
        assert_eq!(listed["skills"][0]["name"], "dance");
        assert_eq!(listed["skills"][0]["can_remove"], false);
        // A core skill is not removed, and an installed one is.
        assert_eq!(
            answer(&mut lamp, "skills.remove", &json!({"name": "dance"})),
            Err("dance is a core skill: it comes with the lamp, so it can't be removed".to_owned())
        );
        crate::skills::tests::skill(
            lamp.skills.as_ref().unwrap(),
            "tutor",
            "Desk tutor",
            "",
            "[permissions]\nbody = true",
        );
        let after = answer(&mut lamp, "skills.remove", &json!({"name": "tutor"}))
            .unwrap()
            .unwrap();
        // The Store's switch off, with the page's on: an install is a kind
        // this lamp lacks, and nothing is asked of the helper.
        lamp.skills.as_mut().unwrap().store = false;
        assert_eq!(
            answer(
                &mut lamp,
                "skills.install",
                &json!({"url": "https://store.example/x.tar"})
            ),
            Err("not on this lamp: skills.install".to_owned())
        );
        lamp.skills.as_mut().unwrap().store = true;
        assert_eq!(
            answer(
                &mut lamp,
                "skills.install",
                &json!({"url": "http://x/y.tar"})
            ),
            Err(lamp_skills::package::NOT_A_STORE_URL.to_owned())
        );
        assert_eq!(after["skills"].as_array().unwrap().len(), 1);
        assert_eq!(after["skills"][0]["name"], "dance");
        // Off, removing is refused as any kind this lamp lacks.
        lamp.skills = None;
        assert_eq!(
            answer(&mut lamp, "skills.remove", &json!({"name": "dance"})),
            Err("not on this lamp: skills.remove".to_owned())
        );
        // The other skills kinds are not built: refused as before.
        for kind in ["skills.catalog", "skills.install"] {
            assert_eq!(
                answer(&mut lamp, kind, &json!({"name": "dance"})),
                Err(not_here(kind))
            );
        }
    }

    #[test]
    fn a_volume_out_of_range_is_refused_before_anything_is_asked() {
        let mut lamp = lamp();
        for data in [
            json!({"volume": 101}),
            json!({"volume": -1}),
            json!({"volume": "90"}),
            json!({}),
            Value::Null,
        ] {
            assert!(answer(&mut lamp, "volume.set", &data).is_err(), "{data}");
        }
        assert!(lamp.set.is_empty());
    }

    #[test]
    fn muting_from_the_app_and_what_this_lamp_lacks_are_refused_plainly() {
        let mut lamp = lamp();
        // The app may clear a sleep or the software mute (#9036), never mute.
        assert_eq!(
            answer(&mut lamp, "mic.set", &json!({"muted": false})),
            Ok(Some(json!({"asked": true})))
        );
        assert_eq!(lamp.cleared, 1);
        for data in [json!({"muted": true}), json!({}), Value::Null] {
            assert_eq!(
                answer(&mut lamp, "mic.set", &data),
                Err(MIC_SET_REFUSED.to_owned())
            );
        }
        assert_eq!(lamp.cleared, 1);
        for kind in [
            "device.soft_reset",
            "device.rename",
            "control.set",
            "control.set_agent",
            "add_channel",
            "skills.install_store",
            "face.enroll",
            "led.state.set",
            "system.reboot",
            "system.shutdown",
            // Without LAMP_GUARD_FROM_APP=on (#2562).
            "guard.on",
            "guard.off",
            // Without LAMP_APP_MAKE_SKILL=on (#2813).
            "skills.make",
            "skills.made",
            // Without LAMP_SKILL_WRITTEN=on.
            "skills.write",
            // Without LAMP_TASKS_SIGN_IN_APP=on (#5198).
            "harness.sign_in.start",
            "harness.sign_in.state",
            "harness.sign_in.answer",
        ] {
            assert_eq!(
                answer(&mut lamp, kind, &Value::Null),
                Err(format!("not on this lamp: {kind}"))
            );
        }
        assert!(answer(&mut lamp, "", &Value::Null).is_err());
    }

    /// Making a skill (fourteen-P15): with the switch on and no computer
    /// yet, `can` names neither kind, but a make asked anyway still reaches
    /// lamp-voice for its own answer; with a computer, both are named.
    #[test]
    fn make_skill_is_named_only_while_a_computer_is_ready() {
        let named = |lamp: &mut Fake| -> Vec<String> {
            let info = answer(lamp, "system.info", &Value::Null).unwrap().unwrap();
            serde_json::from_value(info["can"].clone()).unwrap()
        };
        let mut lamp = lamp();
        lamp.make_skill = Some(std::path::PathBuf::from("/nowhere/make.sock"));
        let can = named(&mut lamp);
        assert!(
            !can.iter().any(|kind| kind.starts_with("skills.ma")),
            "{can:?}"
        );
        assert_eq!(
            answer(&mut lamp, "skills.made", &json!({"request_id": "r1"})),
            Err(crate::make_skill::UNREACHED.to_owned()),
            "asked anyway: lamp-voice is asked, here unreached"
        );
        lamp.make_skill_ready = true;
        let can = named(&mut lamp);
        assert!(can.contains(&"skills.make".to_owned()) && can.contains(&"skills.made".to_owned()));
    }

    /// 18 Nov: `system.info` says how many characters (and bytes) of words
    /// `skills.make` takes, the lamp's one safety bound (#8630), only while
    /// `can` names it; so the app holds a lamp that says nothing, an older
    /// one, to its old 480.
    #[test]
    fn system_info_says_the_words_bound_only_while_make_skill_is_named() {
        let bound = |lamp: &mut Fake| {
            let info = answer(lamp, "system.info", &Value::Null).unwrap().unwrap();
            (
                info.get("make_skill_most_chars").cloned(),
                info.get("make_skill_most_bytes").cloned(),
            )
        };
        let mut lamp = lamp();
        assert_eq!(bound(&mut lamp), (None, None));
        lamp.make_skill = Some(std::path::PathBuf::from("/nowhere/make.sock"));
        assert_eq!(
            bound(&mut lamp),
            (None, None),
            "not ready: not named, not said"
        );
        lamp.make_skill_ready = true;
        // #8630: the one large safety bound both paths hold, which the app
        // follows in place of a cap of its own.
        assert_eq!(bound(&mut lamp), (Some(json!(7_500)), Some(json!(30_000))));
        assert_eq!(crate::make_skill::MOST_WORDS_FIELD, "make_skill_most_bytes");
        assert_eq!(crate::make_skill::MOST_CHARS_FIELD, "make_skill_most_chars");
    }

    /// #1685: with only skills' lines carried (`LAMP_SKILL_MESSAGES=on`,
    /// `LAMP_MESSAGES` unset), a text from the app is refused as with both
    /// off, and nothing is put on `chat/in`.
    #[test]
    fn with_only_skills_lines_carried_a_text_is_refused_as_with_both_off() {
        for (texting, skill_lines) in [(false, true), (false, false)] {
            let mut lamp = Fake {
                texting,
                skill_lines,
                ..lamp()
            };
            assert!(!lamp.texting());
            assert_eq!(
                answer(&mut lamp, "chat.send", &json!({"message": "hi"})),
                Err(not_here("chat.send")),
                "skill lines {skill_lines}"
            );
            assert!(lamp.texts.is_empty(), "skill lines {skill_lines}");
        }
    }

    /// #2864: `system.info`'s `can` holds each switch's kinds only while it
    /// is on, as [`answer`] takes them; the always-answered kinds are in it
    /// with every switch off.
    #[test]
    fn system_info_says_each_switchs_kinds_only_while_it_is_on() {
        let switches: Vec<Switch> = vec![
            ("texting", |f| f.texting = true, &["chat.send"]),
            // Skills' lines alone (#1685) open no kind: `chat.send` stays
            // refused.
            ("skill lines", |f| f.skill_lines = true, &[]),
            (
                "reports",
                |f| {
                    let places = crate::reports::tests::places("can");
                    f.reports = Some(crate::reports::Shared::new(crate::reports::Reports::open(
                        places,
                    )));
                },
                &["reports.get", "reports.set"],
            ),
            (
                "skills page",
                |f| f.skills = Some(places_of(false)),
                &[
                    "skills.list",
                    "skills.remove",
                    "skills.off",
                    "skills.on",
                    "skills.camera",
                    "skills.files",
                ],
            ),
            (
                "skills store",
                |f| f.skills = Some(places_of(true)),
                &[
                    "skills.list",
                    "skills.remove",
                    "skills.off",
                    "skills.on",
                    "skills.camera",
                    "skills.files",
                    "skills.install",
                ],
            ),
            (
                "settings",
                |f| f.changes = changes_of(false, false),
                &crate::settings::KINDS,
            ),
            (
                "wifi",
                |f| f.changes = changes_of(true, false),
                &[
                    "timezone.set",
                    "person.name.set",
                    "device.rename",
                    "language.set",
                    "control.set",
                    "control.set_agent",
                    "update.auto",
                    "wifi.set",
                    "wifi.confirm",
                ],
            ),
            (
                "keys",
                |f| f.changes = changes_of(false, true),
                &[
                    "timezone.set",
                    "person.name.set",
                    "device.rename",
                    "language.set",
                    "control.set",
                    "control.set_agent",
                    "update.auto",
                    "keys.set",
                    "keys.remove",
                    "keys.get",
                ],
            ),
            (
                "owner place",
                |f| {
                    f.changes =
                        changes_of(false, false).map(|changes| changes.taking_the_place(true))
                },
                &[
                    "timezone.set",
                    "person.name.set",
                    "device.rename",
                    "language.set",
                    "control.set",
                    "control.set_agent",
                    "update.auto",
                    "owner.place",
                    "owner.place.clear",
                ],
            ),
            (
                "chosen voice",
                |f| {
                    f.changes =
                        changes_of(false, false).map(|changes| changes.taking_the_voice(true))
                },
                &[
                    "timezone.set",
                    "person.name.set",
                    "device.rename",
                    "language.set",
                    "control.set",
                    "control.set_agent",
                    "update.auto",
                    "voice.set",
                    "character.set",
                    "voice.get",
                    "tts.preview",
                ],
            ),
            (
                "photos",
                |f| {
                    f.photos = Some(crate::photos::Place {
                        dir: std::path::PathBuf::from("/nowhere/photos"),
                        socket: std::path::PathBuf::from("/nowhere/eyes.sock"),
                    })
                },
                &["faces.add_photo"],
            ),
            (
                "faces page",
                |f| {
                    f.faces = Some(crate::faces::Eyes {
                        socket: std::path::PathBuf::from("/nowhere/eyes.sock"),
                        memory: None,
                    })
                },
                &["face.list", "face.remove"],
            ),
            (
                "face photos",
                |f| {
                    f.face_photos = Some(std::sync::Arc::new(crate::face_capture::Photos::new(
                        std::path::PathBuf::from("/nowhere/eyes.sock"),
                        Box::new(crate::face_capture::Closed),
                    )))
                },
                &[
                    "face.capture.get",
                    "face.capture.choose",
                    "face.capture.reach",
                ],
            ),
            (
                "schedule",
                |f| {
                    f.schedule = Some(
                        lamp_actions::schedule::Adapter::new(std::path::PathBuf::from(
                            "/run/lampos-schedule/call.sock",
                        ))
                        .unwrap(),
                    )
                },
                &["schedule.list", "schedule.cancel"],
            ),
            (
                "guard",
                |f| f.guard = Some(std::path::PathBuf::from("/nowhere/call.sock")),
                &["guard.on", "guard.off"],
            ),
            (
                // A made skill sent to the Store (fourteen-P13): its three
                // kinds only with the page and the Store's upload.
                "skills share",
                |f| {
                    f.skills = Some(places_of(false));
                    f.share = Some(crate::share::Store {
                        base: "https://api.test".into(),
                        key: "k".into(),
                    });
                },
                &[
                    "skills.list",
                    "skills.remove",
                    "skills.off",
                    "skills.on",
                    "skills.camera",
                    "skills.files",
                    "skills.share",
                    "skills.shared",
                    "skills.unshare",
                    "skills.visibility",
                ],
            ),
            (
                "make skill",
                |f| {
                    f.make_skill = Some(std::path::PathBuf::from("/nowhere/make.sock"));
                    f.make_skill_ready = true;
                },
                &["skills.make", "skills.made"],
            ),
            (
                // A skill added from a file (`LAMP_SKILL_UPLOAD`).
                "skill upload",
                |f| {
                    f.upload = Some(std::sync::Arc::new(crate::upload::Uploads::new(
                        "https://api.test",
                        "k",
                        "d",
                        std::path::Path::new("/nowhere/skills"),
                        std::path::Path::new("/nowhere/pushed"),
                        std::path::Path::new("/nowhere/key.pub"),
                        std::path::Path::new("/nowhere/make.sock"),
                    )))
                },
                &["skills.upload"],
            ),
            (
                // A photo or a text from the app (`LAMP_ATTACHMENTS`, #7659):
                // `attach` named only with the switch.
                "attachments",
                |f| {
                    f.attachments = Some(std::sync::Arc::new(crate::attach::Attachments::new(
                        "https://api.test",
                        "k",
                        "d",
                        std::path::Path::new("/nowhere/attachments"),
                    )))
                },
                &["attach"],
            ),
            (
                // A skill written in the app: its switch alone, no
                // computer needed; `skills.made` tells what became of it.
                "write skill",
                |f| f.write_skill = Some(std::path::PathBuf::from("/nowhere/make.sock")),
                &["skills.made", "skills.write"],
            ),
            (
                "update page",
                |f| f.update_page = true,
                &["update.status", "update.check"],
            ),
            (
                // The lamp's agents (#6240): with the update page's switch.
                "engines",
                |f| {
                    f.update_page = true;
                    f.update_checks = crate::update::Checks::with_engines(true);
                },
                &[
                    "update.status",
                    "update.check",
                    "engines.install",
                    "engines.default",
                ],
            ),
            (
                "harness sign-in",
                |f| {
                    f.harness_sign_in = Some(crate::harness_sign_in::tests::place(
                        std::path::Path::new("/nowhere"),
                        Default::default(),
                    ))
                },
                &[
                    "harness.sign_in",
                    "harness.sign_in.start",
                    "harness.sign_in.state",
                    "harness.sign_in.answer",
                ],
            ),
            ("restart", |f| f.restart = true, &["system.reboot"]),
            ("shutdown", |f| f.shutdown = true, &["system.shutdown"]),
            (
                // lamp-services' socket there: a folder that is.
                "services",
                |f| {
                    f.services = Some(crate::services::tests::services(
                        std::env::temp_dir(),
                        Err("never fetched".into()),
                    ))
                },
                &["services", "services.list"],
            ),
            (
                // The privacy light's look (#8696): its own switch, the
                // settings change and a slide make the place.
                "privacy light",
                |f| {
                    f.privacy_light = Some(crate::privacy_light::Place {
                        socket: "/nowhere/change.sock".into(),
                        wait: crate::privacy_light::WAIT,
                    })
                },
                &crate::privacy_light::KINDS,
            ),
            (
                // lamp-control's admin socket there: a path that is.
                "developer door",
                |f| {
                    f.control = Some(crate::control::Door {
                        socket: std::env::temp_dir(),
                        device_id: "d-42".into(),
                    })
                },
                &crate::control::KINDS,
            ),
        ];
        let always = [
            "system.info",
            "system.version",
            "system.network",
            "volume.get",
            "volume.set",
            "mic.get",
            "lamp.health",
            "environment.status",
            "led.resting.get",
            "led.resting.set",
            "led.resting.preview",
        ];
        let said = |lamp: &mut Fake| -> Vec<String> {
            let info = answer(lamp, "system.info", &Value::Null).unwrap().unwrap();
            serde_json::from_value(info["can"].clone()).unwrap()
        };
        let mut off = lamp();
        assert_eq!(said(&mut off), always, "every switch off");
        for (name, turn_on, kinds) in switches {
            let mut lamp = lamp();
            for kind in kinds {
                assert!(!on(&lamp, kind), "{name} off: {kind}");
                assert_eq!(
                    answer(&mut lamp, kind, &Value::Null),
                    Err(not_here(kind)),
                    "{name} off"
                );
            }
            turn_on(&mut lamp);
            let mut wanted: Vec<&str> = always.to_vec();
            wanted.extend(
                KINDS
                    .iter()
                    .map(|(kind, _)| *kind)
                    .filter(|kind| kinds.contains(kind)),
            );
            assert_eq!(said(&mut lamp), wanted, "{name} on");
            // Read only: asking again says the same.
            assert_eq!(said(&mut lamp), wanted, "{name} read again");
        }
    }

    /// #7517: `update.now` is answered only with both switches on, is never
    /// taken during the setup walk, writes lamp-cloud's mark before its one
    /// `update/check` with `now`, takes over a round waiting for quiet, and
    /// answers a second tap while an Update now round runs with
    /// `a round is running`.
    #[test]
    fn the_owners_update_now_is_marked_and_asked_once_and_never_during_the_walk() {
        let root = tempfile::tempdir().unwrap();
        let bus = lamp_bus::Bus::new(root.path()).unwrap();
        let state = tempfile::tempdir().unwrap();
        let mark = state.path().join("update-now");
        let mut lamp = Fake {
            update_bus: Some(lamp_bus::Bus::new(root.path()).unwrap()),
            update_page: true,
            ..lamp()
        };
        // Its own switch off: not on this lamp, and not in `can`.
        assert_eq!(
            answer(&mut lamp, "update.now", &json!({})),
            Err(not_here("update.now"))
        );
        lamp.update_checks = crate::update::Checks::default().with_now(mark.clone());
        let mut update = bus
            .subscribe_typed(
                lamp_msgs::UpdateCheck::TOPIC,
                "update",
                lamp_msgs::UpdateCheck::TYPE,
            )
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(250));
        // During the setup walk: refused, nothing marked or said.
        lamp.walk = true;
        assert_eq!(
            answer(&mut lamp, "update.now", &json!({})),
            Err(crate::update::WALK.to_owned())
        );
        assert!(!mark.exists());
        assert!(update.recv(std::time::Duration::ZERO).unwrap().is_none());
        lamp.walk = false;
        // Between rounds: marked, then one check with `now`.
        let started = answer(&mut lamp, "update.now", &json!({}))
            .unwrap()
            .unwrap();
        assert_eq!(started["check"], "started");
        let marked: Value = serde_json::from_slice(&std::fs::read(&mark).unwrap()).unwrap();
        assert_eq!(marked, json!({"at_unix_ms": 1_000}));
        let heard = update
            .recv(std::time::Duration::from_secs(1))
            .unwrap()
            .expect("one check on the bus");
        assert_eq!(
            heard.parse::<lamp_msgs::UpdateCheck>().unwrap(),
            lamp_msgs::UpdateCheck {
                retry: None,
                now: Some(true)
            }
        );
        // A round waiting for its quiet moment is taken over, not held to
        // the minute; one already asked now is running.
        let mut says = bus
            .publisher_declared(
                lamp_msgs::UpdateStatus::TOPIC,
                &lamp_msgs::UpdateStatus::declaration(),
                "update",
            )
            .unwrap();
        let mut round = lamp_msgs::UpdateRound {
            started_at_unix_ms: 1,
            step_started_at_unix_ms: 2,
            waiting: Some(lamp_msgs::UpdateRound::WAITING_QUIET.into()),
            ..Default::default()
        };
        let switching = |round: &lamp_msgs::UpdateRound| lamp_msgs::UpdateStatus {
            running: None,
            now: "switching".into(),
            last: None,
            harness: None,
            round: Some(round.clone()),
            engines: None,
            refused: None,
        };
        says.publish_json(0, &switching(&round)).unwrap();
        assert!(answer(&mut lamp, "update.now", &json!({})).is_ok());
        round.asked = Some(lamp_msgs::UpdateRound::ASKED_NOW.into());
        says.publish_json(0, &switching(&round)).unwrap();
        assert_eq!(
            answer(&mut lamp, "update.now", &json!({})),
            Err(crate::update::RUNNING.to_owned())
        );
        // A round switching (no longer waiting) is running too.
        round.asked = None;
        round.waiting = None;
        says.publish_json(0, &switching(&round)).unwrap();
        assert_eq!(
            answer(&mut lamp, "update.now", &json!({})),
            Err(crate::update::RUNNING.to_owned())
        );
    }

    /// #4153: `update.check` is answered only with `LAMP_APP_UPDATE=on`,
    /// with `update.status`'s object and `"check": "started"` once a
    /// running lamp-update has the check. Refused, with what the app shows,
    /// while a round runs, within a minute of the last, and when no
    /// lamp-update reads checks; nothing is sent then.
    #[test]
    fn the_app_asks_for_a_round_now_between_rounds_and_once_a_minute() {
        let root = tempfile::tempdir().unwrap();
        let bus = lamp_bus::Bus::new(root.path()).unwrap();
        let mut lamp = Fake {
            update_bus: Some(lamp_bus::Bus::new(root.path()).unwrap()),
            ..lamp()
        };
        assert_eq!(
            answer(&mut lamp, "update.check", &json!({})),
            Err(not_here("update.check"))
        );
        lamp.update_page = true;
        // No lamp-update reads checks (an older one, or none running): said,
        // and not counted as asked.
        assert_eq!(
            answer(&mut lamp, "update.check", &json!({})),
            Err(crate::update::NOT_LISTENING.to_owned())
        );
        let mut update = bus
            .subscribe_typed(
                lamp_msgs::UpdateCheck::TOPIC,
                "update",
                lamp_msgs::UpdateCheck::TYPE,
            )
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(250));
        let started = answer(&mut lamp, "update.check", &json!({}))
            .unwrap()
            .unwrap();
        assert_eq!(
            started,
            json!({"running": null, "now": "unknown", "last": null, "stale": false, "check": "started"})
        );
        let heard = update
            .recv(std::time::Duration::from_secs(1))
            .unwrap()
            .expect("one check on the bus");
        assert_eq!(
            heard.header.type_name.as_deref(),
            Some(lamp_msgs::UpdateCheck::TYPE)
        );
        assert_eq!(
            answer(&mut lamp, "update.check", &json!({})),
            Err(crate::update::TOO_SOON.to_owned())
        );
        // A round under way is said first, whatever the minute.
        let mut says = bus
            .publisher_declared(
                lamp_msgs::UpdateStatus::TOPIC,
                &lamp_msgs::UpdateStatus::declaration(),
                "update",
            )
            .unwrap();
        says.publish_json(
            0,
            &lamp_msgs::UpdateStatus {
                running: None,
                now: "switching".into(),
                last: None,
                harness: None,
                round: None,
                refused: None,
                engines: None,
            },
        )
        .unwrap();
        assert_eq!(
            answer(&mut lamp, "update.check", &json!({})),
            Err(crate::update::RUNNING.to_owned())
        );
        assert!(
            update
                .recv(std::time::Duration::from_millis(100))
                .unwrap()
                .is_none(),
            "a refused ask sends nothing"
        );
        // Off again: the kind is not here, as before.
        lamp.update_page = false;
        assert_eq!(
            answer(&mut lamp, "update.check", &json!({})),
            Err(not_here("update.check"))
        );
    }

    /// The owner's retry of a refused build (#6266) is `update.check`'s `retry`:
    /// a whole number, else refused and nothing is sent.
    #[test]
    fn a_retry_is_a_whole_number_or_refused() {
        let root = tempfile::tempdir().unwrap();
        let bus = lamp_bus::Bus::new(root.path()).unwrap();
        let mut lamp = Fake {
            update_bus: Some(lamp_bus::Bus::new(root.path()).unwrap()),
            update_page: true,
            ..lamp()
        };
        let mut update = bus
            .subscribe_typed(
                lamp_msgs::UpdateCheck::TOPIC,
                "update",
                lamp_msgs::UpdateCheck::TYPE,
            )
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(250));
        for bad in [json!("12226"), json!(1.5), json!(-3), json!(true)] {
            assert_eq!(
                answer(&mut lamp, "update.check", &json!({"retry": bad})),
                Err("retry must be the refused build's sequence, a whole number".to_owned()),
                "{bad}"
            );
        }
        assert!(
            update
                .recv(std::time::Duration::from_millis(100))
                .unwrap()
                .is_none()
        );
        assert!(
            answer(&mut lamp, "update.check", &json!({"retry": 12226})).is_ok(),
            "a whole number is taken"
        );
        let heard = update
            .recv(std::time::Duration::from_secs(1))
            .unwrap()
            .expect("the retry is on the bus");
        assert_eq!(
            heard.parse::<lamp_msgs::UpdateCheck>().unwrap(),
            lamp_msgs::UpdateCheck {
                retry: Some(12226),
                now: None
            }
        );
    }

    /// #6240: `engines.install` is answered only with both switches, for
    /// an agent lamp-update says is missing or failed; refused otherwise,
    /// within a minute of the last, and when no lamp-update reads it.
    #[test]
    fn the_app_installs_a_missing_agent_only_when_lamp_update_says_it_is_missing() {
        let root = tempfile::tempdir().unwrap();
        let bus = lamp_bus::Bus::new(root.path()).unwrap();
        let mut lamp = Fake {
            update_bus: Some(lamp_bus::Bus::new(root.path()).unwrap()),
            update_page: true,
            ..lamp()
        };
        let hermes = json!({"engine": "hermes"});
        assert_eq!(
            answer(&mut lamp, "engines.install", &hermes),
            Err(not_here("engines.install"))
        );
        lamp.update_checks = crate::update::Checks::with_engines(true);
        // lamp-update has said nothing: no such agent.
        assert_eq!(
            answer(&mut lamp, "engines.install", &hermes),
            Err(crate::update::NO_ENGINE.to_owned())
        );
        let mut says = bus
            .publisher_declared(
                lamp_msgs::UpdateStatus::TOPIC,
                &lamp_msgs::UpdateStatus::declaration(),
                "update",
            )
            .unwrap();
        let with = |state: &str| lamp_msgs::UpdateStatus {
            running: None,
            now: "idle".into(),
            last: None,
            harness: None,
            round: None,
            refused: None,
            engines: Some(std::collections::BTreeMap::from([(
                "hermes".to_owned(),
                lamp_msgs::EngineInstall {
                    state: state.into(),
                    version: None,
                    reason: (state == "failed").then(|| "no_space".into()),
                    at_unix_ms: Some(3),
                },
            )])),
        };
        for state in ["off", "waiting", "installing", "frozen"] {
            says.publish_json(0, &with(state)).unwrap();
            assert_eq!(
                answer(&mut lamp, "engines.install", &hermes),
                Err(crate::update::NOT_MISSING.to_owned()),
                "{state}"
            );
        }
        says.publish_json(0, &with("not_installed")).unwrap();
        let status = answer(&mut lamp, "update.status", &json!({}))
            .unwrap()
            .unwrap();
        assert_eq!(status["engines"]["hermes"]["state"], "not_installed");
        assert_eq!(
            answer(&mut lamp, "engines.install", &json!({"engine": "openclaw"})),
            Err(crate::update::NO_ENGINE.to_owned())
        );
        assert!(answer(&mut lamp, "engines.install", &json!({})).is_err());
        // No lamp-update reads asks: said, and not counted.
        assert_eq!(
            answer(&mut lamp, "engines.install", &hermes),
            Err(crate::update::NOT_LISTENING.to_owned())
        );
        let mut update = bus
            .subscribe_typed(
                lamp_msgs::EngineInstallAsk::TOPIC,
                "update",
                lamp_msgs::EngineInstallAsk::TYPE,
            )
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(250));
        assert_eq!(
            answer(&mut lamp, "engines.install", &hermes),
            Ok(Some(json!({"install": "started"})))
        );
        let heard = update
            .recv(std::time::Duration::from_secs(1))
            .unwrap()
            .expect("one ask on the bus");
        assert_eq!(
            heard.parse::<lamp_msgs::EngineInstallAsk>().unwrap().engine,
            "hermes"
        );
        says.publish_json(0, &with("failed")).unwrap();
        assert_eq!(
            answer(&mut lamp, "engines.install", &hermes),
            Err(crate::update::TOO_SOON.to_owned())
        );
        // The update page's switch off: neither is here.
        lamp.update_page = false;
        assert_eq!(
            answer(&mut lamp, "engines.install", &hermes),
            Err(not_here("engines.install"))
        );
    }

    /// #6492: `engines.default` is answered only with both switches; the
    /// engine goes to lamp-tasks and its answer comes back; an empty one
    /// is refused before lamp-tasks is asked; lamp-tasks' refusal passes
    /// through; `update.status` carries the default lamp-tasks says, and
    /// leaves it out when lamp-tasks is not reached.
    #[test]
    fn the_app_chooses_the_default_agent_through_lamp_tasks() {
        let dir = crate::harness_sign_in::tests::folder("ead");
        let asked = crate::harness_sign_in::tests::tasks(
            &dir,
            vec![
                r#"{"ok":true,"default":"openclaw","chosen_in_app":true}"#,
                r#"{"ok":false,"error":"engine_not_installed"}"#,
                r#"{"ok":true,"default":"openclaw","chosen_in_app":true}"#,
            ],
        );
        let root = tempfile::tempdir().unwrap();
        let bus = lamp_bus::Bus::new(root.path()).unwrap();
        let mut lamp = Fake {
            update_bus: Some(lamp_bus::Bus::new(root.path()).unwrap()),
            update_page: true,
            tasks_app: Some(dir.join("app.sock")),
            ..lamp()
        };
        let openclaw = json!({"engine": "openclaw"});
        // The agents' switch off: not here, nothing asked.
        assert_eq!(
            answer(&mut lamp, "engines.default", &openclaw),
            Err(not_here("engines.default"))
        );
        lamp.update_checks = crate::update::Checks::with_engines(true);
        assert_eq!(
            answer(&mut lamp, "engines.default", &openclaw),
            Ok(Some(json!({"default": "openclaw", "chosen_in_app": true})))
        );
        assert_eq!(
            serde_json::from_str::<Value>(&asked.recv().unwrap()).unwrap(),
            json!({"op": "app_engine_default", "engine": "openclaw"})
        );
        assert_eq!(
            answer(&mut lamp, "engines.default", &json!({"engine": ""})),
            Err(crate::engine_default::ENGINE_UNKNOWN.to_owned())
        );
        assert_eq!(
            answer(&mut lamp, "engines.default", &json!({"engine": "hermes"})),
            Err(crate::engine_default::ENGINE_NOT_INSTALLED.to_owned())
        );
        assert_eq!(
            serde_json::from_str::<Value>(&asked.recv().unwrap()).unwrap(),
            json!({"op": "app_engine_default", "engine": "hermes"}),
            "the empty name was never forwarded"
        );
        // update.status: the default beside the agents.
        let mut says = bus
            .publisher_declared(
                lamp_msgs::UpdateStatus::TOPIC,
                &lamp_msgs::UpdateStatus::declaration(),
                "update",
            )
            .unwrap();
        says.publish_json(
            0,
            &lamp_msgs::UpdateStatus {
                running: None,
                now: "idle".into(),
                last: None,
                harness: None,
                round: None,
                refused: None,
                engines: Some(std::collections::BTreeMap::from([(
                    "hermes".to_owned(),
                    lamp_msgs::EngineInstall {
                        state: "installed".into(),
                        version: Some("1.0.0".into()),
                        reason: None,
                        at_unix_ms: Some(3),
                    },
                )])),
            },
        )
        .unwrap();
        let status = answer(&mut lamp, "update.status", &json!({}))
            .unwrap()
            .unwrap();
        assert_eq!(status["engines"]["default"], "openclaw", "{status}");
        assert_eq!(status["engines"]["default_chosen_in_app"], true);
        assert_eq!(status["engines"]["hermes"]["state"], "installed");
        assert_eq!(
            serde_json::from_str::<Value>(&asked.recv().unwrap()).unwrap(),
            json!({"op": "app_engine_default_state"})
        );
        // lamp-tasks not reached: the status still answers, no default.
        lamp.tasks_app = Some(dir.join("none.sock"));
        let status = answer(&mut lamp, "update.status", &json!({}))
            .unwrap()
            .unwrap();
        assert!(status["engines"].get("default").is_none(), "{status}");
        assert_eq!(status["engines"]["hermes"]["state"], "installed");
        // The update page's switch off: not here.
        lamp.update_page = false;
        assert_eq!(
            answer(&mut lamp, "engines.default", &openclaw),
            Err(not_here("engines.default"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A switch's name, how it is turned on, and the kinds it brings.
    type Switch = (&'static str, fn(&mut Fake), &'static [&'static str]);

    fn places_of(store: bool) -> crate::skills::Places {
        crate::skills::Places {
            folder: std::path::PathBuf::from("/nowhere/skills"),
            off: std::path::PathBuf::from("/nowhere/off"),
            manage: std::path::PathBuf::from("/nowhere/manage.sock"),
            store,
            addons: false,
            seen_more: false,
            desk_noticing: std::path::PathBuf::from("/nowhere/seen-activity.json"),
            link: None,
            lacked: Default::default(),
        }
    }

    fn changes_of(wifi: bool, keys: bool) -> Option<std::sync::Arc<crate::settings::Changes>> {
        let wait = std::time::Duration::from_secs(1);
        Some(crate::settings::Changes::with_helpers(
            "/nowhere/settings.sock",
            wait,
            wifi.then(|| (std::path::PathBuf::from("/nowhere/wifi.sock"), wait)),
            keys.then(|| (std::path::PathBuf::from("/nowhere/keys.sock"), wait)),
        ))
    }

    /// #7659: `attach.<id>` is taken, and `can` names `attach`, only with
    /// `LAMP_ATTACHMENTS`; off, the kind is refused as any kind this lamp
    /// doesn't take, and `chat.send` refuses a photo as before.
    #[test]
    fn an_attachment_is_taken_and_named_only_with_the_switch() {
        let kind = "attach.0123456789abcdef";
        let mut off = Fake::default();
        assert!(!can(&off).contains(&crate::attach::CAN));
        assert_eq!(answer(&mut off, kind, &Value::Null), Err(not_here(kind)));
        let mut on = Fake {
            attachments: Some(std::sync::Arc::new(crate::attach::Attachments::new(
                "https://api.test",
                "k",
                "d",
                std::path::Path::new("/nowhere/attachments"),
            ))),
            ..Fake::default()
        };
        assert!(can(&on).contains(&crate::attach::CAN));
        // Not an id: refused before anything is fetched.
        assert_eq!(
            answer(&mut on, "attach.NOT-AN-ID", &Value::Null),
            Err(not_here("attach.NOT-AN-ID"))
        );
    }

    /// The apps' kinds (#7415 piece 4) are answered, and in `can`, only with
    /// the switch; without it each is "not on this lamp".
    #[test]
    fn the_apps_kinds_and_their_can_word_need_the_switch() {
        let mut lamp = Fake::default();
        for kind in crate::apps::KINDS {
            assert!(!on(&lamp, kind), "{kind}");
            assert!(
                answer(&mut lamp, kind, &json!({"id": "x1"})).is_err(),
                "{kind}"
            );
        }
        assert!(!can(&lamp).contains(&crate::apps::CAN));
        lamp.apps = Some(std::sync::Arc::new(crate::apps::Apps::new(Box::new(
            crate::apps::tests::Fake::default(),
        ))));
        for kind in crate::apps::KINDS {
            assert!(on(&lamp, kind), "{kind}");
        }
        assert!(can(&lamp).contains(&crate::apps::CAN));
        assert_eq!(
            answer(&mut lamp, crate::apps::LIST_KIND, &Value::Null),
            Ok(Some(json!({"apps": []})))
        );
        assert!(
            answer(
                &mut lamp,
                crate::apps::START_KIND,
                &json!({"id": "nothing"})
            )
            .is_err()
        );
    }

    /// A skills folder with one skill of each group (#8629): a core one, a
    /// Store one, a made one and a pushed one, each a tool with its
    /// `SKILL.md` and `skill.toml`. The places, and each skill's name, where
    /// it came from as `skills.files` says it, and its folder.
    fn every_group(
        name: &str,
    ) -> (
        crate::skills::Places,
        Vec<(&'static str, &'static str, std::path::PathBuf)>,
    ) {
        let places = crate::skills::tests::places(name);
        const INSTALLABLE: &str =
            "kind = \"installable\"\nversion = \"1.0.0\"\n[permissions]\nbody = true";
        crate::skills::tests::skill(
            &places,
            "dance",
            "Dance",
            "",
            "kind = \"core\"\n[permissions]\nbody = true",
        );
        crate::skills::tests::skill(&places, "sip", "Sip", "", INSTALLABLE);
        crate::skills::tests::skill(&places, "water", "Water", "made: here\n", INSTALLABLE);
        let dev = places.folder.with_file_name("skills-dev");
        std::fs::create_dir_all(&dev).unwrap();
        crate::skills::tests::skill(
            &crate::skills::Places {
                folder: dev.clone(),
                ..places.clone()
            },
            "wave",
            "Wave",
            "",
            INSTALLABLE,
        );
        std::fs::write(
            dev.join("wave").join(".pushed.json"),
            r#"{"computer":"laptop","client":"c_1","sha256":"ab","at_unix_ms":1}"#,
        )
        .unwrap();
        let skills = vec![
            ("dance", "built-in", places.folder.join("dance")),
            ("sip", "store", places.folder.join("sip")),
            ("water", "made", places.folder.join("water")),
            ("wave", "pushed", dev.join("wave")),
        ];
        (places, skills)
    }

    /// `skills.files {"name"}`'s `files`, as the app reads it.
    fn files_of(lamp: &mut Fake, name: &str) -> Value {
        answer(lamp, "skills.files", &json!({"name": name}))
            .unwrap()
            .unwrap()["files"]
            .clone()
    }

    /// `skills.files {"name", "path"}`: the file, or the refusal.
    fn file_of(lamp: &mut Fake, name: &str, path: &str) -> Result<Value, String> {
        answer(lamp, "skills.files", &json!({"name": name, "path": path}))
            .map(|answer| answer.unwrap()["file"].clone())
    }

    /// #8629 (the owner: every skill's files readable from its page, the
    /// first builder's three conditions): `skills.files {"name"}` lists a
    /// skill's plain files whatever its group, with where it came from,
    /// sorted by path, subfolders walked, dot files and `lamp-skill.sig`
    /// left out, a link shown as one and never read through; `{"name",
    /// "path"}` reads one UTF-8 text file; `..`, a dot part, an absolute
    /// path, a link and a path under one are refused in the same words, and
    /// a binary, an unknown skill and an unknown path each in their own.
    #[test]
    fn the_skills_files_list_and_read_every_group_never_through_a_link() {
        let mut lamp = lamp();
        assert_eq!(
            answer(&mut lamp, "skills.files", &json!({"name": "dance"})),
            Err(not_here("skills.files"))
        );
        let (places, skills) = every_group("files");
        lamp.skills = Some(places.clone());
        let size = |path: &std::path::Path| std::fs::metadata(path).unwrap().len();
        for (name, source, folder) in &skills {
            let listed = files_of(&mut lamp, name);
            assert_eq!(listed["name"], *name, "{name}");
            assert_eq!(listed["source"], *source, "{name}");
            assert_eq!(
                listed["files"],
                json!([
                    {"path": "SKILL.md", "size": size(&folder.join("SKILL.md"))},
                    {"path": "skill.toml", "size": size(&folder.join("skill.toml"))},
                ]),
                "{name}"
            );
            assert!(listed.get("cut").is_none(), "{name}");
            assert_eq!(
                file_of(&mut lamp, name, "skill.toml").unwrap(),
                json!({"path": "skill.toml", "text": std::fs::read_to_string(folder.join("skill.toml")).unwrap()}),
                "{name}"
            );
        }
        // A subfolder, a binary, a dot file, the signature, a link to a
        // file outside the skill and a link to a folder outside it.
        let dance = places.folder.join("dance");
        std::fs::create_dir_all(dance.join("moves")).unwrap();
        std::fs::write(dance.join("moves/wave.json"), "{\"frames\": []}\n").unwrap();
        std::fs::create_dir_all(dance.join("sounds")).unwrap();
        std::fs::write(dance.join("sounds/hello.wav"), [0xff, 0xfe, 0x00, 0x01]).unwrap();
        std::fs::write(dance.join(".package.json"), "{}").unwrap();
        std::fs::write(dance.join("lamp-skill.sig"), "sig").unwrap();
        let outside = places.off.parent().unwrap().to_path_buf();
        std::fs::write(outside.join("secret.txt"), "the lamp's own").unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), dance.join("link.txt")).unwrap();
        std::os::unix::fs::symlink(&outside, dance.join("elsewhere")).unwrap();
        let listed = files_of(&mut lamp, "dance");
        let files = listed["files"].as_array().unwrap();
        let paths: Vec<&str> = files
            .iter()
            .map(|file| file["path"].as_str().unwrap())
            .collect();
        assert_eq!(
            paths,
            [
                "SKILL.md",
                "elsewhere",
                "link.txt",
                "moves/wave.json",
                "skill.toml",
                "sounds/hello.wav"
            ]
        );
        assert_eq!(files[1], json!({"path": "elsewhere", "link": true}));
        assert_eq!(files[2], json!({"path": "link.txt", "link": true}));
        assert_eq!(files[5], json!({"path": "sounds/hello.wav", "size": 4}));
        // One file read, as it is.
        assert_eq!(
            file_of(&mut lamp, "dance", "moves/wave.json"),
            Ok(json!({"path": "moves/wave.json", "text": "{\"frames\": []}\n"}))
        );
        // The refusals, each in its own words.
        assert_eq!(
            file_of(&mut lamp, "dance", "sounds/hello.wav"),
            Err("not a text file: sounds/hello.wav".to_owned())
        );
        for tricky in [
            "link.txt",
            "elsewhere/secret.txt",
            "../sip/skill.toml",
            "moves/../../sip/skill.toml",
            "/etc/hostname",
            ".package.json",
            "./SKILL.md",
            "",
        ] {
            assert_eq!(
                file_of(&mut lamp, "dance", tricky),
                Err("not a path in the skill".to_owned()),
                "{tricky}"
            );
        }
        assert_eq!(
            file_of(&mut lamp, "dance", "lamp-skill.sig"),
            Err("no file lamp-skill.sig in dance".to_owned())
        );
        assert_eq!(
            file_of(&mut lamp, "dance", "moves"),
            Err("no file moves in dance".to_owned())
        );
        assert_eq!(
            file_of(&mut lamp, "dance", "nothing.txt"),
            Err("no file nothing.txt in dance".to_owned())
        );
        assert_eq!(
            answer(&mut lamp, "skills.files", &json!({"name": "nobody"})),
            Err("no skill named nobody on this lamp".to_owned())
        );
        assert_eq!(
            answer(&mut lamp, "skills.files", &json!({"name": "../sip"})),
            Err(crate::skills::NOT_A_NAME.to_owned())
        );
        assert_eq!(
            answer(&mut lamp, "skills.files", &json!({})),
            Err(crate::skills::NOT_A_NAME.to_owned())
        );
    }

    /// #8629, the first builder's second and third conditions: a list stops
    /// at 500 entries with `"cut": true`, and a text over 65,536 characters
    /// comes back cut at the cap with `"cut": true`, never refused; one at
    /// the cap is whole.
    #[test]
    fn the_skills_files_are_cut_at_500_entries_and_64_kb_of_text() {
        let mut lamp = lamp();
        let (places, _) = every_group("files-cut");
        lamp.skills = Some(places.clone());
        let dance = places.folder.join("dance");
        std::fs::create_dir_all(dance.join("tests")).unwrap();
        std::fs::write(
            dance.join("tests/long.txt"),
            "é".repeat(crate::share::PREVIEW_MOST + 1),
        )
        .unwrap();
        std::fs::write(
            dance.join("tests/whole.txt"),
            "é".repeat(crate::share::PREVIEW_MOST),
        )
        .unwrap();
        let long = file_of(&mut lamp, "dance", "tests/long.txt").unwrap();
        assert_eq!(
            long["text"].as_str().unwrap().chars().count(),
            crate::share::PREVIEW_MOST
        );
        assert_eq!(long["cut"], true);
        let whole = file_of(&mut lamp, "dance", "tests/whole.txt").unwrap();
        assert_eq!(
            whole["text"].as_str().unwrap().chars().count(),
            crate::share::PREVIEW_MOST
        );
        assert!(whole.get("cut").is_none());
        // 503 entries in the skill: 500 listed, then cut.
        let many = places.folder.join("sip").join("many");
        std::fs::create_dir_all(&many).unwrap();
        for n in 0..501 {
            std::fs::write(many.join(format!("{n:03}.txt")), "x").unwrap();
        }
        let listed = files_of(&mut lamp, "sip");
        assert_eq!(listed["files"].as_array().unwrap().len(), 500);
        assert_eq!(listed["cut"], true);
        assert!(files_of(&mut lamp, "dance").get("cut").is_none());
    }

    /// #8629: `skills.files` is named in `can` with the skills page and
    /// with nothing more, as `skills.list` is.
    #[test]
    fn skills_files_is_named_in_can_only_with_the_skills_page() {
        let mut lamp = lamp();
        assert!(!can(&lamp).contains(&"skills.files"));
        assert!(!on(&lamp, "skills.files"));
        lamp.skills = Some(places_of(false));
        assert!(can(&lamp).contains(&"skills.files"));
        assert!(on(&lamp, "skills.files"));
        assert_eq!(
            can(&lamp)
                .iter()
                .filter(|kind| **kind == "skills.files")
                .count(),
            1
        );
    }

    /// #8629, round 2: a skill whose folder is itself a link in the lamp's
    /// folder is no skill for `skills.files`, listing or reading, as a
    /// pushed row is no row; nothing is read through it.
    #[test]
    fn a_skill_whose_folder_is_a_link_is_no_skill_for_skills_files() {
        let mut lamp = lamp();
        let (places, _) = every_group("files-link");
        std::os::unix::fs::symlink(places.folder.join("dance"), places.folder.join("ghost"))
            .unwrap();
        lamp.skills = Some(places.clone());
        assert_eq!(
            answer(&mut lamp, "skills.files", &json!({"name": "ghost"})),
            Err("no skill named ghost on this lamp".to_owned())
        );
        assert_eq!(
            file_of(&mut lamp, "ghost", "SKILL.md"),
            Err("no skill named ghost on this lamp".to_owned())
        );
        // The real folder is still a skill.
        assert_eq!(files_of(&mut lamp, "dance")["source"], "built-in");
    }

    /// #8629, round 2: the walk itself is bounded, not only the entries: 600
    /// empty subfolders stop it at 500 with `"cut": true`, so a file in a
    /// folder sorted after them is never reached.
    #[test]
    fn the_skills_files_walk_stops_at_500_folders() {
        let mut lamp = lamp();
        let (places, _) = every_group("files-folders");
        lamp.skills = Some(places.clone());
        let water = places.folder.join("water");
        for n in 0..600 {
            std::fs::create_dir_all(water.join(format!("empty-{n:03}"))).unwrap();
        }
        std::fs::create_dir_all(water.join("zzz")).unwrap();
        std::fs::write(water.join("zzz/last.txt"), "x").unwrap();
        let listed = files_of(&mut lamp, "water");
        assert_eq!(listed["cut"], true);
        let paths: Vec<&str> = listed["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|file| file["path"].as_str().unwrap())
            .collect();
        assert_eq!(paths, ["SKILL.md", "skill.toml"]);
    }
}
