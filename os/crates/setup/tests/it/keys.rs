//! A person's own keys (#2094): root's helper keeps a key only once its
//! service took it, removes it on "use the lamp's own again", and never says
//! a key in a reply or a journal line.
use pai_setup::{
    keys::{self, Check, Given, Service, Store, Verdict},
    serve::{self, SetupRequest},
};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

const PLANTED: &str = "sk-planted-2094-aaaaaaaaaaaaaaaaaaaa";

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "lamp-setup-keys-{name}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&folder);
    folder.join("own")
}

/// A check that answers as told and remembers what it was asked.
struct Told(Verdict, Vec<Given>);

impl Check for Told {
    fn check(&mut self, given: &Given) -> Verdict {
        self.1.push(given.clone());
        self.0
    }
}

fn set(service: &str, extra: &str) -> String {
    format!(r#"{{"set":"{service}","key":"{PLANTED}"{extra}}}"#)
}

/// Neither a reply nor the journal's line holds the key.
fn never_said(reply: &Value, done: &Option<keys::Done>) {
    assert!(!reply.to_string().contains(PLANTED), "{reply}");
    assert!(!reply.to_string().contains("sk-"), "{reply}");
    if let Some(done) = done {
        assert!(!done.said.contains(PLANTED), "{}", done.said);
    }
}

#[test]
fn a_key_absent_present_and_removed() {
    let store = Store(folder("cycle"));
    let mut works = Told(Verdict::Works, vec![]);
    let (reply, _) = keys::answer_speaking(
        r#"{"which":true}"#,
        &store,
        &mut works,
        true,
        keys::PhononHere::Offered,
    );
    // With #8367's, #8362's and #8754's fields beside today's (`offers` is
    // pinned below).
    let none = json!({"deepseek": null, "deepgram": null, "elevenlabs": null, "openai_compatible": null, "openrouter": null, "gemini": null, "anthropic": null, "gemini_voice": null, "gradium": null, "heygen": null});
    assert_eq!(
        reply,
        json!({"done": {"deepseek": "lamp", "deepgram": "lamp", "elevenlabs": "lamp", "openai_compatible": "lamp", "openrouter": "lamp", "gemini": "lamp", "anthropic": "lamp", "gemini_voice": "lamp", "gradium": "lamp", "heygen": "lamp", "since": none, "deepseek_host": null, "voice_id": {"elevenlabs": null, "gemini_voice": null, "gradium": null, "heygen": null}, "openai_compatible_host": null, "model": none, "checked": none, "in_use": {"model": null, "agent": "relay", "agent_why": "no_model_key", "voice": null}, "offers": reply["done"]["offers"], "phonon": null}})
    );
    for service in ["deepseek", "deepgram"] {
        let (reply, done) = keys::answer(&set(service, ""), &store, &mut works, true);
        never_said(&reply, &done);
        let answer = reply["done"]["answer"].as_str().unwrap();
        assert_eq!(
            answer,
            match service {
                "deepseek" =>
                    "that key works: your conversations now go to api.deepseek.com with your key: your words, what the lamp remembers that's sent with them, and what it sees when asked to look",
                _ =>
                    "that key works: your speech now goes to Deepgram under your account and its retention terms",
            }
        );
        assert_eq!(reply["done"]["uses"], "own");
        assert_eq!(reply["done"]["code"], "works");
        assert_eq!(reply["done"]["service"], service);
        assert!(done.unwrap().restart_voice);
    }
    // DeepSeek's endpoint when none was given: DeepSeek's own API.
    assert_eq!(
        works.1[0].base_url.as_deref(),
        Some("https://api.deepseek.com")
    );
    for file in ["deepseek.key", "deepgram.key", "deepseek.url"] {
        let mode = fs::metadata(store.0.join(file))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{file}");
    }
    assert_eq!(
        fs::metadata(&store.0).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::read_to_string(store.0.join("deepseek.key")).unwrap(),
        PLANTED
    );
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    let which = &reply["done"];
    assert_eq!(
        (&which["deepseek"], &which["deepgram"]),
        (&json!("own"), &json!("own"))
    );
    assert_eq!(which["deepseek_host"], "api.deepseek.com");
    for service in ["deepseek", "deepgram"] {
        let since = which["since"][service].as_str().unwrap();
        assert!(since.ends_with('Z') && since.len() == 20, "{since}");
    }
    never_said(&reply, &None);
    let (reply, done) = keys::answer(r#"{"remove":"deepseek"}"#, &store, &mut works, true);
    assert_eq!(
        reply,
        json!({"done": {"service": "deepseek", "uses": "lamp"}})
    );
    assert!(done.unwrap().restart_voice);
    assert!(!store.0.join("deepseek.key").exists());
    assert!(!store.0.join("deepseek.url").exists());
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    let which = &reply["done"];
    assert_eq!(
        (&which["deepseek"], &which["deepgram"]),
        (&json!("lamp"), &json!("own"))
    );
    assert_eq!(which["deepseek_host"], Value::Null);
    assert_eq!(which["since"]["deepseek"], Value::Null);
    // Removing one that is not there is done all the same.
    let (reply, _) = keys::answer(r#"{"remove":"deepseek"}"#, &store, &mut works, true);
    assert!(reply.get("done").is_some(), "{reply}");
}

#[test]
fn a_refused_or_unchecked_key_is_not_kept() {
    let store = Store(folder("refused"));
    for (verdict, words, code) in [
        (Verdict::Refused, "that key was refused", "refused"),
        (
            Verdict::Unreached,
            "the lamp couldn't reach DeepSeek to check that key; nothing changed",
            "unreached",
        ),
    ] {
        let mut check = Told(verdict, vec![]);
        let (reply, done) = keys::answer(
            &set(
                "deepseek",
                r#","base_url":"https://deepseek.example.invalid/v1/""#,
            ),
            &store,
            &mut check,
            true,
        );
        never_said(&reply, &done);
        assert_eq!(reply, json!({"refused": words, "code": code}));
        assert!(!done.unwrap().restart_voice);
        assert!(!store.0.join("deepseek.key").exists());
        assert!(!store.0.join("deepseek.url").exists());
        assert_eq!(
            check.1[0].base_url.as_deref(),
            Some("https://deepseek.example.invalid/v1")
        );
    }
    // A refused key leaves the one kept before as it was.
    let mut works = Told(Verdict::Works, vec![]);
    keys::answer(&set("deepgram", ""), &store, &mut works, true);
    let mut refused = Told(Verdict::Refused, vec![]);
    let other = r#"{"set":"deepgram","key":"dg-other-key"}"#;
    keys::answer(other, &store, &mut refused, true);
    assert_eq!(
        fs::read_to_string(store.0.join("deepgram.key")).unwrap(),
        PLANTED
    );
}

/// The reviewer's P3 2 on #2167: a key that worked but couldn't be written
/// is never said as "nothing changed". Keeping DeepSeek's takes the old key
/// away first, so the answer is `not_kept`, the lamp's own, with the old
/// key gone and the voice restarted.
#[test]
fn a_key_that_worked_but_could_not_be_written_is_not_kept() {
    let store = Store(folder("not-kept"));
    let mut works = Told(Verdict::Works, vec![]);
    let (_, done) = keys::answer(&set("deepseek", ""), &store, &mut works, true);
    assert!(done.unwrap().restart_voice);
    assert!(store.0.join("deepseek.key").is_file());
    // The endpoint's place made unwritable: a folder with a file in it,
    // which no rename can put a file over.
    fs::remove_file(store.0.join("deepseek.url")).unwrap();
    fs::create_dir_all(store.0.join("deepseek.url/held")).unwrap();
    let (reply, done) = keys::answer(
        r#"{"set":"deepseek","key":"sk-planted-2094-new"}"#,
        &store,
        &mut works,
        true,
    );
    assert!(!reply.to_string().contains("sk-"), "{reply}");
    assert_eq!(
        reply,
        json!({"refused": "the key could not be kept; the lamp uses its own now", "code": "not_kept"})
    );
    let done = done.unwrap();
    assert!(done.restart_voice, "{done:?}");
    assert!(!done.said.contains("sk-"), "{}", done.said);
    assert!(!store.0.join("deepseek.key").exists());
    assert_eq!(
        keys::answer(r#"{"which":true}"#, &store, &mut works, true).0["done"]["deepseek"],
        "lamp"
    );
}

#[test]
fn a_bad_request_is_refused_before_any_check_and_never_quoted() {
    let store = Store(folder("bad"));
    for line in [
        format!(r#"{{"set":"openai","key":"{PLANTED}"}}"#),
        format!(r#"{{"set":"deepseek","key":"{PLANTED} x"}}"#),
        format!(r#"{{"set":"deepseek","key":"{PLANTED}","base_url":"http://plain.invalid"}}"#),
        format!(r#"{{"set":"deepgram","key":"{PLANTED}","base_url":"https://x.invalid"}}"#),
        format!(r#"{{"set":"deepseek","key":"{PLANTED}","model":"x"}}"#),
        format!(r#"{{"set":"deepseek","key":"{}"}}"#, "k".repeat(513)),
        r#"{"set":"deepseek","key":""}"#.to_owned(),
        r#"{"remove":"deepseek","which":true}"#.to_owned(),
        r#"{"which":false}"#.to_owned(),
        format!("not json {PLANTED}"),
    ] {
        let mut check = Told(Verdict::Works, vec![]);
        let (reply, done) = keys::answer(&line, &store, &mut check, true);
        assert!(reply.get("refused").is_some(), "{line}: {reply}");
        assert_eq!(reply["code"], "bad_field", "{line}");
        never_said(&reply, &done);
        assert!(check.1.is_empty(), "{line}");
        assert!(done.is_none());
    }
    assert!(!store.0.exists());
}

/// An endpoint with a user, a query or a fragment could carry a key past
/// its header, so it is refused before any check, in the same fixed words
/// from the helper and from setup's page, and no part of it is said back.
#[test]
fn an_endpoint_with_a_user_query_or_fragment_is_refused_and_never_quoted() {
    let store = Store(folder("endpoint"));
    for url in [
        "https://user:secret@api.deepseek.com",
        "https://api.deepseek.com/v1?api_key=sk-made-up-query-2094",
        "https://api.deepseek.com/#sk-made-up-fragment-2094",
    ] {
        assert_eq!(
            keys::fit_url(url),
            Err("the endpoint must be an https address"),
            "{url}"
        );
        let line = json!({"set": "deepseek", "key": PLANTED, "base_url": url}).to_string();
        let mut check = Told(Verdict::Works, vec![]);
        let (reply, done) = keys::answer(&line, &store, &mut check, true);
        assert_eq!(
            reply,
            json!({"refused": "the endpoint must be an https address", "code": "bad_field"}),
            "{url}"
        );
        never_said(&reply, &done);
        for part in [
            "user",
            "secret",
            "deepseek.com",
            "api_key",
            "made-up",
            "?",
            "#",
            "@",
        ] {
            assert!(
                !reply.to_string().contains(part),
                "{url}: {part} in {reply}"
            );
        }
        assert!(check.1.is_empty(), "{url}");
        assert!(done.is_none(), "{url}");
        // Setup's page: the same check, and the relay stays.
        let request: SetupRequest =
            serde_json::from_value(json!({"deepseek_api_key": PLANTED, "deepseek_base_url": url}))
                .unwrap();
        match serve::own_keys(&request).as_slice() {
            [Err((Service::DeepSeek, why))] => {
                assert_eq!(*why, "the endpoint must be an https address", "{url}")
            }
            other => panic!("{url}: {}", other.len()),
        }
    }
    assert!(!store.0.exists());
}

/// A plain endpoint, with a path or without, is still taken and checked.
#[test]
fn a_plain_endpoint_is_still_taken() {
    for url in ["https://api.deepseek.com", "https://api.deepseek.com/v1"] {
        assert_eq!(keys::fit_url(url).as_deref(), Ok(url));
        let store = Store(folder("plain"));
        let line = json!({"set": "deepseek", "key": PLANTED, "base_url": url}).to_string();
        let mut check = Told(Verdict::Refused, vec![]);
        let (reply, done) = keys::answer(&line, &store, &mut check, true);
        assert_eq!(reply["code"], "refused", "{url}: {reply}");
        never_said(&reply, &done);
        assert_eq!(check.1.len(), 1, "{url}");
        assert_eq!(check.1[0].base_url.as_deref(), Some(url));
        let request: SetupRequest =
            serde_json::from_value(json!({"deepseek_api_key": PLANTED, "deepseek_base_url": url}))
                .unwrap();
        match serve::own_keys(&request).as_slice() {
            [Ok(given)] => assert_eq!(given.base_url.as_deref(), Some(url)),
            other => panic!("{url}: {}", other.len()),
        }
    }
}

/// Off: nothing is checked, kept or read.
#[test]
fn with_the_switch_off_nothing_changes() {
    let store = Store(folder("off"));
    let mut check = Told(Verdict::Works, vec![]);
    for line in [set("deepseek", ""), r#"{"which":true}"#.into()] {
        let (reply, done) = keys::answer(&line, &store, &mut check, false);
        assert_eq!(
            reply,
            json!({"refused": "own keys are off on this lamp", "code": "unavailable"})
        );
        assert!(done.is_none());
    }
    assert!(check.1.is_empty());
    assert!(!store.0.exists());
    assert!(keys::on(Some("on")));
    for off in [None, Some(""), Some("1"), Some("ON")] {
        assert!(!keys::on(off));
    }
}

/// `Debug` hides the key.
#[test]
fn a_given_key_is_never_shown_by_debug() {
    let given = keys::given(Service::Deepgram, PLANTED, None).unwrap();
    assert!(!format!("{given:?}").contains(PLANTED));
}

/// Only `pai-cloud`'s processes may ask (Third's privacy read): by the
/// cgroup only root can put a process in, never by the user all parts share.
#[test]
fn only_lamp_clouds_processes_are_the_asker() {
    for cgroup in [
        "0::/pai.slice/pai-parts.slice/pai-cloud.service\n",
        "0::/pai.slice/pai-parts.slice/pai-cloud.service/worker\n",
        "12:cpu:/x\n1:name=systemd:/pai.slice/pai-parts.slice/pai-cloud.service\n0::/\n",
    ] {
        assert!(keys::from_asker(cgroup), "{cgroup}");
    }
    for cgroup in [
        "0::/pai.slice/pai-parts.slice/pai-skills.service\n",
        "0::/system.slice/pai-cloud.service.d\n",
        // Only the system's place for it (the reviewer's P3 1 on #2167): not
        // a pai-cloud.service a user's own manager made, nor one elsewhere.
        "0::/user.slice/user-1001.slice/user@1001.service/app.slice/pai-cloud.service\n",
        "0::/system.slice/pai-cloud.service\n",
        "0::/pai.slice/pai-parts.slice/pai-cloud.service2\n",
        "0::/pai.slice/pai-parts.slice/x.service/pai-cloud.service\n",
        "0::/system.slice/not-pai-cloud.service\n",
        "0::/user.slice/user-1000.slice/pai-cloud.services\n",
        "4:memory:/system.slice/pai-cloud.service\n0::/system.slice/pai-eyes.service\n",
        "",
        "garbage",
    ] {
        assert!(!keys::from_asker(cgroup), "{cgroup}");
    }
}

/// The language asked out loud: pai-voice's processes, by
/// their cgroup only, never pai-cloud's or pai-skills' as it.
#[test]
fn only_lamp_voices_processes_are_the_voice_asker() {
    for cgroup in [
        "0::/pai.slice/pai-voice.slice/pai-voice.service\n",
        "1:name=systemd:/pai.slice/pai-voice.slice/pai-voice.service\n0::/\n",
    ] {
        assert!(keys::from_voice_asker(cgroup), "{cgroup}");
        assert!(!keys::from_asker(cgroup), "{cgroup}");
        assert!(!keys::from_turn_off_asker(cgroup), "{cgroup}");
    }
    for cgroup in [
        "0::/pai.slice/pai-parts.slice/pai-cloud.service\n",
        "0::/pai.slice/pai-parts.slice/pai-skills.service\n",
        "0::/system.slice/pai-voice.service\n",
        "0::/user.slice/user-1001.slice/user@1001.service/app.slice/pai-voice.service\n",
        "0::/pai.slice/pai-voice.slice/pai-voice.service2\n",
        "",
    ] {
        assert!(!keys::from_voice_asker(cgroup), "{cgroup}");
    }
    const UNIT: &str = include_str!("../../../../deploy/product/pai-voice.service");
    assert!(UNIT.lines().any(|line| line == "Slice=pai-voice.slice"));
}

/// The unplug's turn-off (#5747): pai-skills' processes are the change
/// helper's one other peer, by their cgroup only, never pai-cloud's as
/// it nor it as pai-cloud.
#[test]
fn only_lamp_skills_processes_are_the_turn_off_asker() {
    for cgroup in [
        "0::/pai.slice/pai-parts.slice/pai-skills.service\n",
        "1:name=systemd:/pai.slice/pai-parts.slice/pai-skills.service\n0::/\n",
    ] {
        assert!(keys::from_turn_off_asker(cgroup), "{cgroup}");
        assert!(!keys::from_asker(cgroup), "{cgroup}");
    }
    for cgroup in [
        "0::/pai.slice/pai-parts.slice/pai-cloud.service\n",
        "0::/system.slice/pai-skills.service\n",
        "0::/user.slice/user-1001.slice/user@1001.service/app.slice/pai-skills.service\n",
        "0::/pai.slice/pai-parts.slice/pai-skills.service2\n",
        "0::/pai.slice/pai-voice.slice/pai-voice.service\n",
        "",
    ] {
        assert!(!keys::from_turn_off_asker(cgroup), "{cgroup}");
    }
    // Where the product unit puts pai-skills, as for pai-cloud above.
    const UNIT: &str = include_str!("../../../../deploy/product/pai-skills.service");
    assert!(UNIT.contains("\nSlice=pai-parts.slice\n"));
    assert_eq!(
        keys::TURN_OFF_CGROUP,
        format!("/pai.slice/pai-parts.slice/{}", keys::TURN_OFF_UNIT)
    );
    // It asks on the change helper's socket.
    let socket = include_str!("../../../../deploy/product/pai-setup-change.socket");
    let path = socket
        .lines()
        .find_map(|line| line.strip_prefix("ListenStream="))
        .unwrap();
    assert!(UNIT.contains(&format!("\nEnvironment=PAI_UNPLUG_OFF_SOCKET={path}\n")));
}

/// The helper's units: its socket, root with the network for the one
/// check, writing only the keys' folder, which the reset plan wipes whole,
/// and lamp-update's lock.
#[test]
fn the_helpers_units_are_as_the_helper_reads_them() {
    let unit = include_str!("../../../../deploy/product/pai-setup-keys@.service");
    assert!(unit.contains(&format!(
        "pai-setup keys --folder {} --bus-root /run/pai-bus --enable\n",
        keys::FOLDER
    )));
    assert!(unit.contains("User=root\n"));
    assert!(unit.contains("ConfigurationDirectory=pai/voice/own\n"));
    assert!(unit.contains("ConfigurationDirectoryMode=0700\n"));
    assert!(unit.contains("RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6\n"));
    assert!(!unit.contains("PrivateNetwork=yes"));
    assert!(!unit.contains("ReadWritePaths=/etc"));
    // lamp-update's records, only for the lock held through the voice's
    // restart (`change::quiet_and_unlocked`).
    // and the socket's folder, only for the restart owed (`keys::OWED_FILE`).
    assert!(
        unit.contains("ReadWritePaths=/run/pai-bus -/var/lib/lampos-update -/run/pai-setup-keys\n")
    );
    assert!(keys::OWED_FILE.starts_with("/run/pai-setup-keys/"));
    assert!(!keys::OWED_FILE.starts_with(keys::FOLDER));
    // Its lock beside it, in the same folder the unit may write.
    assert_eq!(
        keys::owed_lock(std::path::Path::new(keys::OWED_FILE)),
        std::path::Path::new("/run/pai-setup-keys/restart-owed.lock")
    );
    let socket = include_str!("../../../../deploy/product/pai-setup-keys.socket");
    assert!(socket.contains("ListenStream=/run/pai-setup-keys/keys.sock\n"));
    assert!(socket.contains("SocketMode=0660\n"));
    assert_eq!(keys::ASKER_UNIT, "pai-cloud.service");
}

/// The reviewer's P3 (15:07): the asker's cgroup is where the product unit
/// puts `pai-cloud`. systemd nests a dashed slice under each of its
/// prefixes, so a moved `Slice=` would refuse every `keys.*` quietly.
#[test]
fn the_asker_cgroup_is_the_product_units_slice() {
    const UNIT: &str = include_str!("../../../../deploy/product/pai-cloud.service");
    let slice = UNIT
        .lines()
        .find_map(|line| line.strip_prefix("Slice="))
        .expect("pai-cloud.service names its slice")
        .trim();
    let name = slice.strip_suffix(".slice").unwrap();
    let mut path = String::new();
    for (at, _) in name.match_indices('-').chain([(name.len(), "")]) {
        path.push_str(&format!("/{}.slice", &name[..at]));
    }
    assert_eq!(format!("{path}/pai-cloud.service"), keys::ASKER_CGROUP);
}

const VOICE: &str = "PersonVoice8367abcdef";

/// #8367: `keys.get` lists what the lamp takes a person's key for, the
/// model services and the voice apart (`kind`), and the voice ID in use;
/// the key itself never comes back.
#[test]
fn elevenlabs_is_offered_beside_the_model_services() {
    let store = Store(folder("offers"));
    let mut works = Told(Verdict::Works, vec![]);
    let (reply, _) = keys::answer_speaking(
        r#"{"which":true}"#,
        &store,
        &mut works,
        true,
        keys::PhononHere::Offered,
    );
    let which = &reply["done"];
    assert_eq!(
        which["offers"],
        json!([
            {"service": "deepseek", "name": "DeepSeek", "kind": "model", "models": [], "base_url": true, "fields": [], "agent": true},
            {"service": "deepgram", "name": "Deepgram", "kind": "model", "models": [], "base_url": false, "fields": [], "agent": false},
            {"service": "elevenlabs", "name": "ElevenLabs", "kind": "voice", "models": [], "base_url": false, "fields": ["voice_id"], "agent": false},
            {"service": "openai_compatible", "name": "OpenAI-compatible", "kind": "model", "models": [], "base_url": true, "fields": ["model"], "agent": true},
            {"service": "openrouter", "name": "OpenRouter", "kind": "model", "models": [], "base_url": false, "fields": ["model"], "endpoint": "https://openrouter.ai/api/v1", "agent": true},
            {"service": "gemini", "name": "Gemini", "kind": "model", "models": [], "base_url": false, "fields": ["model"], "endpoint": "https://generativelanguage.googleapis.com/v1beta/openai", "agent": true},
            {"service": "anthropic", "name": "Anthropic", "kind": "model", "models": [], "base_url": false, "fields": ["model"], "endpoint": "https://api.anthropic.com/v1", "agent": true},
            {"service": "gemini_voice", "name": "Gemini", "kind": "voice", "models": [], "base_url": false, "fields": ["voice_id"], "voices": keys_voices(), "agent": false},
            {"service": "gradium", "name": "Gradium", "kind": "voice", "models": [], "base_url": false, "fields": ["voice_id"], "languages": pai_msgs::own_voice::GRADIUM_LANGUAGES.as_slice(), "agent": false},
            {"service": "heygen", "name": "HeyGen", "kind": "voice", "models": [], "base_url": false, "fields": ["voice_id"], "languages": pai_msgs::own_voice::HEYGEN_LANGUAGES.as_slice(), "note": "The key needs the voices:write permission and HeyGen API credit, bought separately.", "agent": false},
            {"service": "phonon", "name": "On this lamp", "kind": "voice", "runs": "lamp", "models": [], "base_url": false, "fields": ["voice_id"], "voices": pai_msgs::phonon::voice_names(), "agent": false},
        ])
    );
    assert_eq!(which["elevenlabs"], "lamp");
    assert_eq!(which["gemini_voice"], "lamp");
    assert_eq!(
        which["voice_id"],
        json!({"elevenlabs": null, "gemini_voice": null, "gradium": null, "heygen": null})
    );
    // Today's fields stay as they are, for an older app.
    assert_eq!(which["deepseek"], "lamp");
    assert_eq!(which["deepgram"], "lamp");
}

/// #8367: a key and voice ID that ElevenLabs takes are kept beside the
/// others, 0600, said in the lamp's own words, and the voice restarts to
/// speak in it from the next thing it says; neither the reply nor the
/// journal's line holds the key.
#[test]
fn an_elevenlabs_key_and_voice_are_checked_kept_and_never_said() {
    let store = Store(folder("voice"));
    let mut works = Told(Verdict::Works, vec![]);
    let line = set("elevenlabs", &format!(r#","voice_id":"{VOICE}""#));
    let (reply, done) = keys::answer(&line, &store, &mut works, true);
    never_said(&reply, &done);
    assert_eq!(
        reply,
        json!({"done": {"service": "elevenlabs", "uses": "own", "code": "works", "answer":
            "that key and voice work: the lamp now speaks in your ElevenLabs voice, and what it says goes to ElevenLabs under your account and its terms"}})
    );
    let done = done.unwrap();
    assert!(done.restart_voice);
    assert_eq!(done.said, "the person's ElevenLabs key: it works, kept");
    assert_eq!(works.1.len(), 1, "one check");
    assert_eq!(
        fs::read_to_string(store.0.join("elevenlabs.key")).unwrap(),
        PLANTED
    );
    assert_eq!(
        fs::read_to_string(store.0.join("elevenlabs.voice")).unwrap(),
        format!("{VOICE}\n")
    );
    for file in ["elevenlabs.key", "elevenlabs.voice"] {
        let mode = fs::metadata(store.0.join(file))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{file}");
    }
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    never_said(&reply, &None);
    assert_eq!(reply["done"]["elevenlabs"], "own");
    assert_eq!(
        reply["done"]["voice_id"],
        json!({"elevenlabs": VOICE, "gemini_voice": null, "gradium": null, "heygen": null})
    );
    assert_eq!(
        reply["done"]["in_use"],
        json!({"model": null, "agent": "relay", "agent_why": "tts_only", "voice": "elevenlabs"})
    );
    // "Use the lamp's own again": both files gone, the lamp's voice back.
    let (reply, done) = keys::answer(r#"{"remove":"elevenlabs"}"#, &store, &mut works, true);
    assert_eq!(
        reply,
        json!({"done": {"service": "elevenlabs", "uses": "lamp"}})
    );
    assert!(done.unwrap().restart_voice);
    assert!(!store.0.join("elevenlabs.key").exists());
    assert!(!store.0.join("elevenlabs.voice").exists());
}

/// #8367: with no `key`, `keys.set` changes only the voice, checked with
/// the kept key, and only when one is kept; a refused key leaves the one
/// kept before.
#[test]
fn a_voice_alone_changes_only_the_voice_beside_a_kept_key() {
    let store = Store(folder("voice-alone"));
    let mut works = Told(Verdict::Works, vec![]);
    let alone = format!(r#"{{"set":"elevenlabs","voice_id":"{VOICE}"}}"#);
    let (reply, done) = keys::answer(&alone, &store, &mut works, true);
    assert_eq!(
        reply,
        json!({"refused": "a voice ID is changed beside a kept ElevenLabs key: give the key too", "code": "bad_field"})
    );
    assert!(done.is_none());
    assert!(works.1.is_empty(), "nothing checked");
    let first = set("elevenlabs", r#","voice_id":"FirstVoice8367""#);
    let (reply, _) = keys::answer(&first, &store, &mut works, true);
    assert_eq!(reply["done"]["code"], "works", "{reply}");
    let (reply, done) = keys::answer(&alone, &store, &mut works, true);
    never_said(&reply, &done);
    assert_eq!(reply["done"]["code"], "works", "{reply}");
    assert!(done.unwrap().restart_voice);
    assert_eq!(works.1.len(), 2, "the new voice checked with the kept key");
    assert_eq!(
        fs::read_to_string(store.0.join("elevenlabs.key")).unwrap(),
        PLANTED
    );
    assert_eq!(
        fs::read_to_string(store.0.join("elevenlabs.voice")).unwrap(),
        format!("{VOICE}\n")
    );
    // A voice ID is letters and digits only, never quoted back.
    let bad = format!(r#"{{"set":"elevenlabs","key":"{PLANTED}","voice_id":"../x"}}"#);
    let (reply, _) = keys::answer(&bad, &store, &mut works, true);
    assert_eq!(reply["code"], "bad_field");
    assert!(!reply.to_string().contains("../x"), "{reply}");
    never_said(&reply, &None);
}

/// #8367: off, an ElevenLabs line changes nothing, as every other.
#[test]
fn with_the_switch_off_an_elevenlabs_key_changes_nothing() {
    let store = Store(folder("voice-off"));
    let mut check = Told(Verdict::Works, vec![]);
    let line = set("elevenlabs", &format!(r#","voice_id":"{VOICE}""#));
    let (reply, done) = keys::answer(&line, &store, &mut check, false);
    assert_eq!(
        reply,
        json!({"refused": "own keys are off on this lamp", "code": "unavailable"})
    );
    assert!(done.is_none());
    assert!(check.1.is_empty());
    assert!(!store.0.exists());
}

/// The Gemini voices `keys.get` offers (#8754), as Google's guide lists
/// them: pinned here by name, so a change to the list is seen.
fn keys_voices() -> Value {
    json!([
        "Zephyr",
        "Puck",
        "Charon",
        "Kore",
        "Fenrir",
        "Leda",
        "Orus",
        "Aoede",
        "Callirrhoe",
        "Autonoe",
        "Enceladus",
        "Iapetus",
        "Umbriel",
        "Algieba",
        "Despina",
        "Erinome",
        "Algenib",
        "Rasalgethi",
        "Laomedeia",
        "Achernar",
        "Alnilam",
        "Schedar",
        "Gacrux",
        "Pulcherrima",
        "Achird",
        "Zubenelgenubi",
        "Vindemiatrix",
        "Sadachbia",
        "Sadaltager",
        "Sulafat"
    ])
}

/// #8754: a Gemini key and voice name that Google takes are kept beside the
/// others as `gemini_voice.*`, 0600, said in the lamp's own words, and the
/// voice restarts to speak in it; neither the reply nor the journal's line
/// holds the key, and "use the lamp's own again" removes every file of it.
#[test]
fn a_gemini_voice_key_and_voice_are_checked_kept_and_never_said() {
    let store = Store(folder("gemini-voice"));
    let mut works = Told(Verdict::Works, vec![]);
    let line = set("gemini_voice", r#","voice_id":"Kore""#);
    let (reply, done) = keys::answer(&line, &store, &mut works, true);
    never_said(&reply, &done);
    assert_eq!(
        reply,
        json!({"done": {"service": "gemini_voice", "uses": "own", "code": "works", "answer":
            "that key and voice work: the lamp now speaks in your Gemini voice, and what it says goes to Google's Gemini API under your account and its terms"}})
    );
    let done = done.unwrap();
    assert!(done.restart_voice);
    assert_eq!(done.said, "the person's Gemini voice key: it works, kept");
    assert_eq!(works.1.len(), 1, "one check");
    assert_eq!(works.1[0].service, Service::GeminiVoice);
    assert_eq!(works.1[0].voice_id.as_deref(), Some("Kore"));
    assert_eq!(works.1[0].base_url, None);
    assert_eq!(
        fs::read_to_string(store.0.join("gemini_voice.key")).unwrap(),
        PLANTED
    );
    assert_eq!(
        fs::read_to_string(store.0.join("gemini_voice.voice")).unwrap(),
        "Kore\n"
    );
    for file in [
        "gemini_voice.key",
        "gemini_voice.voice",
        "gemini_voice.checked",
    ] {
        let mode = fs::metadata(store.0.join(file))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{file}");
    }
    assert_eq!(
        fs::metadata(&store.0).unwrap().permissions().mode() & 0o777,
        0o700
    );
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    never_said(&reply, &None);
    assert_eq!(reply["done"]["gemini_voice"], "own");
    assert_eq!(reply["done"]["gemini"], "lamp");
    assert_eq!(
        reply["done"]["voice_id"],
        json!({"elevenlabs": null, "gemini_voice": "Kore", "gradium": null, "heygen": null})
    );
    assert_eq!(reply["done"]["checked"]["gemini_voice"], "works");
    assert_eq!(
        reply["done"]["in_use"],
        json!({"model": null, "agent": "relay", "agent_why": "tts_only", "voice": "gemini_voice"})
    );
    let (reply, done) = keys::answer(r#"{"remove":"gemini_voice"}"#, &store, &mut works, true);
    assert_eq!(
        reply,
        json!({"done": {"service": "gemini_voice", "uses": "lamp"}})
    );
    let done = done.unwrap();
    assert!(done.restart_voice);
    assert_eq!(done.said, "the person's Gemini voice key was removed");
    for file in [
        "gemini_voice.key",
        "gemini_voice.voice",
        "gemini_voice.checked",
    ] {
        assert!(!store.0.join(file).exists(), "{file}");
    }
}

/// #8754: with no `key`, `keys.set` for Gemini's voice changes only the
/// voice, checked with the kept key, and only when one is kept; ElevenLabs'
/// kept key is never used for it.
#[test]
fn a_gemini_voice_alone_changes_only_the_voice_beside_a_kept_key() {
    let store = Store(folder("gemini-voice-alone"));
    let mut works = Told(Verdict::Works, vec![]);
    let alone = r#"{"set":"gemini_voice","voice_id":"Puck"}"#;
    let (reply, done) = keys::answer(alone, &store, &mut works, true);
    assert_eq!(
        reply,
        json!({"refused": "a voice is changed beside a kept Gemini voice key: give the key too", "code": "bad_field"})
    );
    assert!(done.is_none());
    assert!(works.1.is_empty(), "nothing checked");
    // A key with no voice, none kept: refused before any check.
    let (reply, _) = keys::answer(&set("gemini_voice", ""), &store, &mut works, true);
    assert_eq!(
        reply,
        json!({"refused": "Gemini's voice needs a voice name with its key", "code": "bad_field"})
    );
    assert!(works.1.is_empty(), "nothing checked");
    let (reply, _) = keys::answer(
        &set("gemini_voice", r#","voice_id":"Kore""#),
        &store,
        &mut works,
        true,
    );
    assert_eq!(reply["done"]["code"], "works", "{reply}");
    let (reply, done) = keys::answer(alone, &store, &mut works, true);
    never_said(&reply, &done);
    assert_eq!(reply["done"]["code"], "works", "{reply}");
    assert!(done.unwrap().restart_voice);
    assert_eq!(works.1.len(), 2, "the new voice checked with the kept key");
    assert_eq!(works.1[1].service, Service::GeminiVoice);
    assert_eq!(works.1[1].key, PLANTED);
    assert_eq!(
        fs::read_to_string(store.0.join("gemini_voice.voice")).unwrap(),
        "Puck\n"
    );
    // A key alone keeps the kept voice.
    let (reply, _) = keys::answer(&set("gemini_voice", ""), &store, &mut works, true);
    assert_eq!(reply["done"]["code"], "works", "{reply}");
    assert_eq!(works.1[2].voice_id.as_deref(), Some("Puck"));
    // A voice name is letters and digits only, never quoted back; no
    // endpoint and no model are taken.
    for bad in [
        r#","voice_id":"../x""#,
        r#","base_url":"https://x.invalid""#,
        r#","voice_id":"Kore","model":"m""#,
    ] {
        let (reply, _) = keys::answer(&set("gemini_voice", bad), &store, &mut works, true);
        assert_eq!(reply["code"], "bad_field", "{bad}: {reply}");
        assert!(!reply.to_string().contains("../x"), "{reply}");
        never_said(&reply, &None);
    }
    assert_eq!(works.1.len(), 3, "none of those checked");
}

/// #8754: a voice Google refuses by name leaves the kept voice as it was,
/// said plainly; a key it refuses is not kept.
#[test]
fn a_refused_gemini_voice_or_key_is_not_kept() {
    let store = Store(folder("gemini-voice-refused"));
    let line = set("gemini_voice", r#","voice_id":"Nobody""#);
    let (reply, done) = keys::answer(
        &line,
        &store,
        &mut Told(Verdict::VoiceRefused, vec![]),
        true,
    );
    never_said(&reply, &done);
    assert_eq!(
        reply,
        json!({"refused": "that key works, but Gemini has no voice by that name; nothing changed", "code": "voice_refused"})
    );
    assert!(!done.unwrap().restart_voice);
    assert!(!store.0.join("gemini_voice.key").exists());
    let (reply, _) = keys::answer(&line, &store, &mut Told(Verdict::Refused, vec![]), true);
    assert_eq!(
        reply,
        json!({"refused": "that key was refused", "code": "refused"})
    );
    assert!(!store.0.join("gemini_voice.key").exists());
}

/// #8754: one own voice at a time, as one own model: keeping Gemini's
/// voice takes ElevenLabs' away, key and voice ID, and keeping ElevenLabs'
/// takes Gemini's away, so the voice in use is never a guess.
#[test]
fn keeping_one_own_voice_removes_the_other() {
    let store = Store(folder("one-voice"));
    let mut works = Told(Verdict::Works, vec![]);
    keys::answer(
        &set("elevenlabs", &format!(r#","voice_id":"{VOICE}""#)),
        &store,
        &mut works,
        true,
    );
    assert!(store.0.join("elevenlabs.key").is_file());
    let (reply, _) = keys::answer(
        &set("gemini_voice", r#","voice_id":"Kore""#),
        &store,
        &mut works,
        true,
    );
    assert_eq!(reply["done"]["code"], "works", "{reply}");
    for file in ["elevenlabs.key", "elevenlabs.voice", "elevenlabs.checked"] {
        assert!(!store.0.join(file).exists(), "{file}");
    }
    assert!(store.0.join("gemini_voice.key").is_file());
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    assert_eq!(
        (&reply["done"]["elevenlabs"], &reply["done"]["gemini_voice"]),
        (&json!("lamp"), &json!("own"))
    );
    keys::answer(
        &set("elevenlabs", &format!(r#","voice_id":"{VOICE}""#)),
        &store,
        &mut works,
        true,
    );
    for file in [
        "gemini_voice.key",
        "gemini_voice.voice",
        "gemini_voice.checked",
    ] {
        assert!(!store.0.join(file).exists(), "{file}");
    }
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    assert_eq!(
        reply["done"]["in_use"],
        json!({"model": null, "agent": "relay", "agent_why": "tts_only", "voice": "elevenlabs"})
    );
}

/// #8754: Gemini's model and Gemini's voice are two services: a key for
/// each lives side by side, and removing one leaves the other.
#[test]
fn a_gemini_chat_key_and_a_gemini_voice_key_live_side_by_side() {
    let store = Store(folder("gemini-both"));
    let mut works = Told(Verdict::Works, vec![]);
    let chat = json!({"set": "gemini", "key": PLANTED, "model": "gemini-2.5-flash"}).to_string();
    keys::answer(&chat, &store, &mut works, true);
    keys::answer(
        &set("gemini_voice", r#","voice_id":"Kore""#),
        &store,
        &mut works,
        true,
    );
    for file in [
        "gemini.key",
        "gemini.model",
        "gemini_voice.key",
        "gemini_voice.voice",
    ] {
        assert!(store.0.join(file).is_file(), "{file}");
    }
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    assert_eq!(
        reply["done"]["in_use"],
        json!({"model": "gemini", "agent": "own", "agent_why": null, "voice": "gemini_voice"})
    );
    keys::answer(r#"{"remove":"gemini"}"#, &store, &mut works, true);
    assert!(!store.0.join("gemini.key").exists());
    assert!(store.0.join("gemini_voice.key").is_file());
    keys::answer(&chat, &store, &mut works, true);
    keys::answer(r#"{"remove":"gemini_voice"}"#, &store, &mut works, true);
    assert!(store.0.join("gemini.key").is_file());
    assert!(!store.0.join("gemini_voice.key").exists());
}

/// #8754: off, a Gemini voice line changes nothing, as every other.
#[test]
fn with_the_switch_off_a_gemini_voice_key_changes_nothing() {
    let store = Store(folder("gemini-voice-off"));
    let mut check = Told(Verdict::Works, vec![]);
    let line = set("gemini_voice", r#","voice_id":"Kore""#);
    let (reply, done) = keys::answer(&line, &store, &mut check, false);
    assert_eq!(
        reply,
        json!({"refused": "own keys are off on this lamp", "code": "unavailable"})
    );
    assert!(done.is_none());
    assert!(check.1.is_empty());
    assert!(!store.0.exists());
}

/// #8754 (the first builder's rule on #7814): a person's own voice keys,
/// ElevenLabs' and Gemini's, live only in root's 0700 folder, which only
/// the voice loads whole (`LoadCredential=own:`) and only root's keys helper
/// writes: no other product unit loads the folder whole or names a voice's
/// file, so no agent runtime and no other part running as `lampos`
/// (`pai-cloud`, `pai-tasks`, the skills) can read them. Another unit may
/// load a model service's own files one by one (#8742, pai-cloud), never a
/// voice's.
#[test]
fn the_own_voice_keys_are_read_by_the_voice_alone() {
    for service in Service::VOICES {
        assert!(!service.key_file().contains('/'), "{service:?}");
        assert!(!service.voice_file().unwrap().contains('/'), "{service:?}");
    }
    assert_eq!(keys::FOLDER, "/etc/pai/voice/own");
    let product = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    let mut naming = Vec::new();
    for entry in fs::read_dir(&product).unwrap() {
        let path = entry.unwrap().path();
        if !matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("service" | "socket" | "conf")
        ) {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        let voice_files = Service::VOICES.iter().flat_map(|service| {
            [
                service.key_file(),
                service.voice_file().unwrap(),
                service.checked_file(),
            ]
        });
        if voice_files.into_iter().any(|file| text.contains(file))
            || text.contains(&format!("own:{}", keys::FOLDER))
        {
            naming.push(name.clone());
        }
        if text.contains("LoadCredential=own:") {
            assert!(
                ["pai-voice.service", "own-keys-voice.conf"].contains(&name.as_str()),
                "{name} loads the own keys"
            );
        }
    }
    naming.sort();
    assert_eq!(naming, ["own-keys-voice.conf", "pai-voice.service"]);
    let keys_unit = include_str!("../../../../deploy/product/pai-setup-keys@.service");
    assert!(keys_unit.contains("User=root\n"));
    assert!(keys_unit.contains("ConfigurationDirectoryMode=0700\n"));
}

const GRADIUM_VOICE: &str = "NoJdNY6JTz-VJLwz";
const HEYGEN_VOICE: &str = "83548de556df48ba8c09c42a57c51d85";

/// A Gradium or HeyGen key and voice ID the service takes are kept beside
/// the others as `<service>.*`, 0600, said in the lamp's own words, and the
/// voice restarts to speak in it; neither the reply nor the journal's line
/// holds the key, and "use the lamp's own again" removes every file of it.
#[test]
fn a_gradium_or_heygen_key_and_voice_are_checked_kept_and_never_said() {
    for (service, name, voice, host) in [
        ("gradium", "Gradium", GRADIUM_VOICE, "Gradium"),
        ("heygen", "HeyGen", HEYGEN_VOICE, "HeyGen"),
    ] {
        let store = Store(folder(&format!("{service}-voice")));
        let mut works = Told(Verdict::Works, vec![]);
        let line = set(service, &format!(r#","voice_id":"{voice}""#));
        let (reply, done) = keys::answer(&line, &store, &mut works, true);
        never_said(&reply, &done);
        assert_eq!(
            reply,
            json!({"done": {"service": service, "uses": "own", "code": "works", "answer":
                format!("that key and voice work: the lamp now speaks in your {name} voice, and what it says goes to {host} under your account and its terms")}})
        );
        let done = done.unwrap();
        assert!(done.restart_voice && !done.restart_cloud && !done.restart_phonon);
        assert_eq!(
            done.said,
            format!("the person's {name} voice key: it works, kept")
        );
        assert_eq!(works.1.len(), 1, "one check");
        assert_eq!(works.1[0].voice_id.as_deref(), Some(voice));
        assert_eq!(works.1[0].base_url, None);
        assert_eq!(
            fs::read_to_string(store.0.join(format!("{service}.key"))).unwrap(),
            PLANTED
        );
        assert_eq!(
            fs::read_to_string(store.0.join(format!("{service}.voice"))).unwrap(),
            format!("{voice}\n")
        );
        for file in ["key", "voice", "checked"] {
            let mode = fs::metadata(store.0.join(format!("{service}.{file}")))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "{service}.{file}");
        }
        let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
        never_said(&reply, &None);
        assert_eq!(reply["done"][service], "own");
        assert_eq!(reply["done"]["voice_id"][service], voice);
        assert_eq!(reply["done"]["checked"][service], "works");
        assert_eq!(
            reply["done"]["in_use"],
            json!({"model": null, "agent": "relay", "agent_why": "tts_only", "voice": service})
        );
        let (reply, done) = keys::answer(
            &format!(r#"{{"remove":"{service}"}}"#),
            &store,
            &mut works,
            true,
        );
        assert_eq!(reply, json!({"done": {"service": service, "uses": "lamp"}}));
        assert_eq!(
            done.unwrap().said,
            format!("the person's {name} voice key was removed")
        );
        for file in ["key", "voice", "checked"] {
            assert!(!store.0.join(format!("{service}.{file}")).exists());
        }
    }
}

/// The offers of Gradium and HeyGen carry the `languages` each speaks, and
/// only HeyGen's carries a `note`, one plain sentence; no other offer has
/// the field at all, never `null`, so an app that ignores it sees nothing
/// new. Gradium lacks Vietnamese, Chinese and Danish; HeyGen has them.
#[test]
fn the_offers_carry_languages_and_only_heygens_a_note() {
    let store = Store(folder("offers-note"));
    let mut works = Told(Verdict::Works, vec![]);
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    let offers = reply["done"]["offers"].as_array().unwrap();
    for offer in offers {
        let service = offer["service"].as_str().unwrap();
        assert_eq!(
            offer.get("note").is_some(),
            service == "heygen",
            "{service}: {offer}"
        );
        assert_eq!(
            offer.get("languages").is_some(),
            ["gradium", "heygen"].contains(&service),
            "{service}: {offer}"
        );
    }
    let find = |service: &str| {
        offers
            .iter()
            .find(|offer| offer["service"] == service)
            .unwrap()
    };
    assert_eq!(
        find("heygen")["note"],
        "The key needs the voices:write permission and HeyGen API credit, bought separately."
    );
    let languages = |service: &str| -> Vec<String> {
        find(service)["languages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|code| code.as_str().unwrap().to_owned())
            .collect()
    };
    let (gradium, heygen) = (languages("gradium"), languages("heygen"));
    assert_eq!((gradium.len(), heygen.len()), (15, 39));
    for lacking in ["vi", "zh", "da"] {
        assert!(!gradium.iter().any(|code| code == lacking), "{lacking}");
        assert!(heygen.iter().any(|code| code == lacking), "{lacking}");
    }
    for service in ["gradium", "heygen"] {
        let offer = find(service);
        assert_eq!(offer["kind"], "voice");
        assert_eq!(offer["fields"], json!(["voice_id"]));
        assert_eq!(offer["agent"], false);
    }
}

/// A Gradium or HeyGen voice the service refuses leaves what was kept as it
/// was, said plainly and by its own code: the key refused, a voice the
/// service has no such ID for, and for HeyGen a key without the
/// `voices:write` permission and an account with no API credit.
#[test]
fn a_refused_gradium_or_heygen_voice_or_key_is_not_kept_and_says_why() {
    for (service, name, voice) in [
        ("gradium", "Gradium", GRADIUM_VOICE),
        ("heygen", "HeyGen", HEYGEN_VOICE),
    ] {
        let store = Store(folder(&format!("{service}-refused")));
        let line = set(service, &format!(r#","voice_id":"{voice}""#));
        let mut cases = vec![
            (
                Verdict::VoiceRefused,
                format!("that key works, but {name} has no voice by that ID; nothing changed"),
                "voice_refused",
            ),
            (Verdict::Refused, "that key was refused".into(), "refused"),
            (
                Verdict::Unreached,
                format!("the lamp couldn't reach {name} to check that key; nothing changed"),
                "unreached",
            ),
        ];
        if service == "heygen" {
            cases.extend([
                (
                    Verdict::NoPermission,
                    "that HeyGen key does not have the voices:write permission; nothing changed"
                        .into(),
                    "refused",
                ),
                (
                    Verdict::NoCredit,
                    "the HeyGen account has no API credit; nothing changed".into(),
                    "refused",
                ),
            ]);
        }
        for (verdict, words, code) in cases {
            let (reply, done) = keys::answer(&line, &store, &mut Told(verdict, vec![]), true);
            never_said(&reply, &done);
            assert_eq!(
                reply,
                json!({"refused": words, "code": code}),
                "{verdict:?}"
            );
            assert!(!done.unwrap().restart_voice, "{verdict:?}");
            assert!(!store.0.join(format!("{service}.key")).exists());
        }
    }
}

/// A Gradium or HeyGen voice alone changes only the voice beside a kept key,
/// checked with it; Gradium's ID may hold `-` and `_`, HeyGen's is letters and
/// digits; no endpoint and no model are taken.
#[test]
fn a_gradium_or_heygen_voice_alone_changes_only_the_voice_beside_a_kept_key() {
    for (service, name, first, second) in [
        ("gradium", "Gradium", GRADIUM_VOICE, "Eu9iL_CYe8N-Gkx_"),
        (
            "heygen",
            "HeyGen",
            HEYGEN_VOICE,
            "0123456789abcdef0123456789abcdef",
        ),
    ] {
        let store = Store(folder(&format!("{service}-alone")));
        let mut works = Told(Verdict::Works, vec![]);
        let alone = format!(r#"{{"set":"{service}","voice_id":"{second}"}}"#);
        let (reply, done) = keys::answer(&alone, &store, &mut works, true);
        assert_eq!(
            reply,
            json!({"refused": format!("a voice ID is changed beside a kept {name} key: give the key too"), "code": "bad_field"})
        );
        assert!(done.is_none() && works.1.is_empty());
        let (reply, _) = keys::answer(&set(service, ""), &store, &mut works, true);
        assert_eq!(
            reply,
            json!({"refused": format!("{name} needs a voice ID with its key"), "code": "bad_field"})
        );
        keys::answer(
            &set(service, &format!(r#","voice_id":"{first}""#)),
            &store,
            &mut works,
            true,
        );
        let (reply, done) = keys::answer(&alone, &store, &mut works, true);
        never_said(&reply, &done);
        assert_eq!(reply["done"]["code"], "works", "{reply}");
        assert!(done.unwrap().restart_voice);
        assert_eq!(works.1.len(), 2, "the new voice checked with the kept key");
        assert_eq!(works.1[1].key, PLANTED);
        assert_eq!(
            fs::read_to_string(store.0.join(format!("{service}.voice"))).unwrap(),
            format!("{second}\n")
        );
        for bad in [
            r#","voice_id":"../x""#,
            r#","base_url":"https://x.invalid""#,
            r#","voice_id":"abc","model":"m""#,
        ] {
            let (reply, _) = keys::answer(&set(service, bad), &store, &mut works, true);
            assert_eq!(reply["code"], "bad_field", "{bad}: {reply}");
            assert!(!reply.to_string().contains("../x"), "{reply}");
            never_said(&reply, &None);
        }
        assert_eq!(works.1.len(), 2, "none of those checked");
    }
    // HeyGen's IDs take no `-`, Gradium's do.
    let store = Store(folder("heygen-dash"));
    let mut works = Told(Verdict::Works, vec![]);
    let (reply, _) = keys::answer(
        &set("heygen", r#","voice_id":"ab-cd""#),
        &store,
        &mut works,
        true,
    );
    assert_eq!(reply["code"], "bad_field");
    assert!(works.1.is_empty());
}

/// One own voice at a time across ElevenLabs, Gemini, Phonon, Gradium and
/// HeyGen: keeping any one removes every other, key, voice ID and check, so
/// the voice in use is never a guess, and Phonon's choice goes the same way.
#[test]
fn keeping_one_own_voice_removes_every_other_of_the_five() {
    let all = [
        (
            "elevenlabs",
            format!(r#","voice_id":"{VOICE}""#),
            "elevenlabs",
        ),
        (
            "gemini_voice",
            r#","voice_id":"Kore""#.to_owned(),
            "gemini_voice",
        ),
        (
            "gradium",
            format!(r#","voice_id":"{GRADIUM_VOICE}""#),
            "gradium",
        ),
        (
            "heygen",
            format!(r#","voice_id":"{HEYGEN_VOICE}""#),
            "heygen",
        ),
    ];
    let store = Store(folder("five-voices"));
    let mut works = Told(Verdict::Works, vec![]);
    let kept = |service: &str| store.0.join(format!("{service}.key")).is_file();
    // Each service kept in turn takes the others' files away.
    for (service, extra, _) in &all {
        let (reply, _) = keys::answer(&set(service, extra), &store, &mut works, true);
        assert_eq!(reply["done"]["code"], "works", "{service}: {reply}");
        for (other, _, _) in &all {
            assert_eq!(kept(other), other == service, "{service} kept, {other}");
            for file in ["voice", "checked"] {
                assert_eq!(
                    store.0.join(format!("{other}.{file}")).exists(),
                    other == service,
                    "{other}.{file} with {service} kept"
                );
            }
        }
        assert!(store.phonon().is_none());
        let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
        assert_eq!(reply["done"]["in_use"]["voice"], *service);
    }
    // Phonon chosen takes all four away; each of them takes Phonon away.
    for (service, extra, _) in &all {
        keys::answer_speaking(
            r#"{"set":"phonon","voice_id":"Freya"}"#,
            &store,
            &mut works,
            true,
            keys::PhononHere::Offered,
        );
        assert!(store.phonon().is_some());
        for (other, _, _) in &all {
            assert!(!kept(other), "{other} after Phonon");
            assert!(!store.0.join(format!("{other}.voice")).exists());
        }
        let (reply, done) = keys::answer_speaking(
            &set(service, extra),
            &store,
            &mut works,
            true,
            keys::PhononHere::Offered,
        );
        assert_eq!(reply["done"]["code"], "works", "{service}: {reply}");
        let done = done.unwrap();
        assert!(done.restart_voice && done.restart_phonon, "{service}");
        assert!(store.phonon().is_none(), "Phonon off after {service}");
        assert!(kept(service));
    }
}

/// A refused Gradium or HeyGen check keeps the voice already kept, so a
/// failed change never leaves two own voices or none.
#[test]
fn a_refused_gradium_or_heygen_change_keeps_the_voice_already_kept() {
    let store = Store(folder("pcm-refused-keeps"));
    let mut works = Told(Verdict::Works, vec![]);
    keys::answer(
        &set("gemini_voice", r#","voice_id":"Kore""#),
        &store,
        &mut works,
        true,
    );
    for (service, voice) in [("gradium", GRADIUM_VOICE), ("heygen", HEYGEN_VOICE)] {
        keys::answer(
            &set(service, &format!(r#","voice_id":"{voice}""#)),
            &store,
            &mut Told(Verdict::NoPermission, vec![]),
            true,
        );
        assert!(store.has(Service::GeminiVoice), "{service}");
        assert!(
            !store.0.join(format!("{service}.key")).exists(),
            "{service}"
        );
    }
}

/// Off, a Gradium or HeyGen line changes nothing, as every other.
#[test]
fn with_the_switch_off_a_gradium_or_heygen_key_changes_nothing() {
    for (service, voice) in [("gradium", GRADIUM_VOICE), ("heygen", HEYGEN_VOICE)] {
        let store = Store(folder(&format!("{service}-off")));
        let mut check = Told(Verdict::Works, vec![]);
        let line = set(service, &format!(r#","voice_id":"{voice}""#));
        let (reply, done) = keys::answer(&line, &store, &mut check, false);
        assert_eq!(
            reply,
            json!({"refused": "own keys are off on this lamp", "code": "unavailable"})
        );
        assert!(done.is_none() && check.1.is_empty() && !store.0.exists());
    }
}

/// #8362 step 1b: a person's own model at an OpenAI-compatible endpoint (Grok
/// and the like), on the same `keys.*` path. `offers` names it with
/// `base_url: true` and `fields: ["model"]` (#8367's shape); its key, endpoint and model are kept as three private
/// files once the check passes; `keys.get` gives the endpoint's host and the
/// model, never the key; and one own model is kept at a time, so the model
/// in use is never a guess.
#[test]
fn an_openai_compatible_model_is_kept_with_its_endpoint_and_model() {
    let store = Store(folder("compatible"));
    let mut works = Told(Verdict::Works, vec![]);
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    let which = &reply["done"];
    let offers = which["offers"].as_array().expect("offers");
    let compatible = offers
        .iter()
        .find(|offer| offer["service"] == "openai_compatible")
        .expect("openai_compatible offered");
    assert_eq!(
        compatible,
        &json!({"service": "openai_compatible", "name": "OpenAI-compatible", "kind": "model", "models": [], "base_url": true, "fields": ["model"], "agent": true})
    );
    assert_eq!(which["openai_compatible"], "lamp");
    assert_eq!(which["model"]["openai_compatible"], Value::Null);
    assert_eq!(
        which["in_use"],
        json!({"model": null, "agent": "relay", "agent_why": "no_model_key", "voice": null})
    );

    // DeepSeek's own first, then the OpenAI-compatible one over it.
    keys::answer(&set("deepseek", ""), &store, &mut works, true);
    let line = json!({"set": "openai_compatible", "key": PLANTED, "base_url": "https://api.compatible.invalid/v1/", "model": "grok-4"}).to_string();
    let (reply, done) = keys::answer(&line, &store, &mut works, true);
    never_said(&reply, &done);
    assert_eq!(reply["done"]["service"], "openai_compatible");
    assert_eq!(reply["done"]["uses"], "own");
    assert_eq!(reply["done"]["code"], "works");
    let answer = reply["done"]["answer"].as_str().unwrap();
    assert!(
        answer.starts_with(
            "that key works: your conversations now go to api.compatible.invalid with your key"
        ),
        "{answer}"
    );
    assert!(done.unwrap().restart_voice);
    let asked = works.1.last().unwrap();
    assert_eq!(
        asked.base_url.as_deref(),
        Some("https://api.compatible.invalid/v1")
    );
    for file in [
        "openai_compatible.key",
        "openai_compatible.url",
        "openai_compatible.model",
    ] {
        let mode = fs::metadata(store.0.join(file))
            .unwrap_or_else(|error| panic!("{file}: {error}"))
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{file}");
    }
    assert_eq!(
        fs::read_to_string(store.0.join("openai_compatible.model"))
            .unwrap()
            .trim(),
        "grok-4"
    );
    // One own model at a time: DeepSeek's own key was taken away.
    assert!(!store.0.join("deepseek.key").exists());
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    let which = &reply["done"];
    never_said(&reply, &None);
    assert_eq!(which["openai_compatible"], "own");
    assert_eq!(which["deepseek"], "lamp");
    assert_eq!(which["openai_compatible_host"], "api.compatible.invalid");
    assert_eq!(which["model"]["openai_compatible"], "grok-4");
    assert_eq!(which["checked"]["openai_compatible"], "works");
    assert_eq!(
        which["in_use"],
        json!({"model": "openai_compatible", "agent": "own", "agent_why": null, "voice": null})
    );
    // Removed: the lamp's own model again, and nothing of it left.
    let (reply, done) = keys::answer(
        r#"{"remove":"openai_compatible"}"#,
        &store,
        &mut works,
        true,
    );
    assert_eq!(
        reply,
        json!({"done": {"service": "openai_compatible", "uses": "lamp"}})
    );
    assert!(done.unwrap().restart_voice);
    for file in [
        "openai_compatible.key",
        "openai_compatible.url",
        "openai_compatible.model",
    ] {
        assert!(!store.0.join(file).exists(), "{file}");
    }
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    assert_eq!(
        reply["done"]["in_use"],
        json!({"model": null, "agent": "relay", "agent_why": "no_model_key", "voice": null})
    );
}

/// An OpenAI-compatible key needs its https endpoint and a model, each
/// refused plainly before any check, with no part of the key, the endpoint or
/// the model said back.
#[test]
fn an_openai_compatible_key_needs_an_https_endpoint_and_a_model() {
    let store = Store(folder("compatible-bad"));
    for (line, words) in [
        (
            json!({"set": "openai_compatible", "key": PLANTED, "base_url": "http://api.compatible.invalid/v1", "model": "grok-4"}),
            "the endpoint must be an https address",
        ),
        (
            json!({"set": "openai_compatible", "key": PLANTED, "base_url": "not a url", "model": "grok-4"}),
            "the endpoint must be an https address",
        ),
        (
            json!({"set": "openai_compatible", "key": PLANTED, "model": "grok-4"}),
            "an OpenAI-compatible key needs its endpoint",
        ),
        (
            json!({"set": "openai_compatible", "key": PLANTED, "base_url": "https://api.compatible.invalid/v1"}),
            "an OpenAI-compatible key needs its model",
        ),
        (
            json!({"set": "openai_compatible", "key": PLANTED, "base_url": "https://api.compatible.invalid/v1", "model": "grok 4; drop"}),
            "a model name is letters, digits, '-', '.', '_', '/' and ':'",
        ),
    ] {
        let line = line.to_string();
        let mut check = Told(Verdict::Works, vec![]);
        let (reply, done) = keys::answer(&line, &store, &mut check, true);
        assert_eq!(
            reply,
            json!({"refused": words, "code": "bad_field"}),
            "{line}"
        );
        never_said(&reply, &done);
        for part in ["compatible.invalid", "grok", "drop"] {
            assert!(!reply.to_string().contains(part), "{line}: {part}");
        }
        assert!(check.1.is_empty(), "{line}");
        assert!(done.is_none(), "{line}");
    }
    assert!(!store.0.exists());
}

/// #8420: a person's own OpenRouter key and model, by name. `offers` gives
/// OpenRouter's fixed endpoint for the app to show (`base_url: false`, so
/// the key only ever goes to OpenRouter); an endpoint sent with it is
/// refused before any check. Its key and model are kept as private files,
/// `keys.get` names the model and `in_use.model`, and keeping it takes the
/// other own models away.
#[test]
fn an_openrouter_model_is_kept_with_its_model_at_openrouters_own_endpoint() {
    let store = Store(folder("openrouter"));
    let mut works = Told(Verdict::Works, vec![]);
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    let which = &reply["done"];
    let offer = which["offers"]
        .as_array()
        .expect("offers")
        .iter()
        .find(|offer| offer["service"] == "openrouter")
        .expect("openrouter offered")
        .clone();
    assert_eq!(
        offer,
        json!({"service": "openrouter", "name": "OpenRouter", "kind": "model", "models": [], "base_url": false, "fields": ["model"], "endpoint": "https://openrouter.ai/api/v1", "agent": true})
    );
    assert_eq!(which["openrouter"], "lamp");
    assert_eq!(which["model"]["openrouter"], Value::Null);

    // An endpoint of the person's, or no model: refused before any check,
    // nothing of either said back.
    for (line, words) in [
        (
            json!({"set": "openrouter", "key": PLANTED, "base_url": "https://elsewhere.invalid/v1", "model": "openai/gpt-4o-mini"}),
            "OpenRouter takes no endpoint",
        ),
        (
            json!({"set": "openrouter", "key": PLANTED}),
            "an OpenRouter key needs its model",
        ),
        (
            json!({"set": "openrouter", "key": PLANTED, "model": "gpt 4; drop"}),
            "a model name is letters, digits, '-', '.', '_', '/' and ':'",
        ),
    ] {
        let line = line.to_string();
        let mut check = Told(Verdict::Works, vec![]);
        let (reply, done) = keys::answer(&line, &store, &mut check, true);
        assert_eq!(
            reply,
            json!({"refused": words, "code": "bad_field"}),
            "{line}"
        );
        never_said(&reply, &done);
        assert!(!reply.to_string().contains("elsewhere"), "{line}");
        assert!(check.1.is_empty(), "{line}");
    }
    assert!(!store.0.exists());

    // DeepSeek's own and an OpenAI-compatible one first, then OpenRouter's.
    keys::answer(&set("deepseek", ""), &store, &mut works, true);
    let compatible = json!({"set": "openai_compatible", "key": PLANTED, "base_url": "https://api.compatible.invalid/v1", "model": "grok-4"}).to_string();
    keys::answer(&compatible, &store, &mut works, true);
    let line =
        json!({"set": "openrouter", "key": PLANTED, "model": "openai/gpt-4o-mini"}).to_string();
    let (reply, done) = keys::answer(&line, &store, &mut works, true);
    never_said(&reply, &done);
    assert_eq!(reply["done"]["service"], "openrouter");
    assert_eq!(reply["done"]["code"], "works");
    let answer = reply["done"]["answer"].as_str().unwrap();
    assert!(
        answer.starts_with(
            "that key works: your conversations now go to openrouter.ai with your key"
        ),
        "{answer}"
    );
    assert!(done.unwrap().restart_voice);
    // The check went to OpenRouter's own endpoint, with the model.
    let asked = works.1.last().unwrap();
    assert_eq!(
        asked.base_url.as_deref(),
        Some("https://openrouter.ai/api/v1")
    );
    assert_eq!(asked.model.as_deref(), Some("openai/gpt-4o-mini"));
    for file in ["openrouter.key", "openrouter.model", "openrouter.checked"] {
        let mode = fs::metadata(store.0.join(file))
            .unwrap_or_else(|error| panic!("{file}: {error}"))
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{file}");
    }
    // No endpoint file: OpenRouter's is fixed.
    assert!(!store.0.join("openrouter.url").exists());
    // One own model at a time: the other two are gone, with their files.
    for file in [
        "deepseek.key",
        "deepseek.url",
        "openai_compatible.key",
        "openai_compatible.url",
        "openai_compatible.model",
    ] {
        assert!(!store.0.join(file).exists(), "{file}");
    }
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    let which = &reply["done"];
    never_said(&reply, &None);
    assert_eq!(which["openrouter"], "own");
    assert_eq!(
        (&which["deepseek"], &which["openai_compatible"]),
        (&json!("lamp"), &json!("lamp"))
    );
    assert_eq!(which["model"]["openrouter"], "openai/gpt-4o-mini");
    assert_eq!(which["checked"]["openrouter"], "works");
    assert_eq!(
        which["in_use"],
        json!({"model": "openrouter", "agent": "own", "agent_why": null, "voice": null})
    );
    // An OpenAI-compatible one over it takes OpenRouter's away in turn.
    keys::answer(&compatible, &store, &mut works, true);
    for file in ["openrouter.key", "openrouter.model", "openrouter.checked"] {
        assert!(!store.0.join(file).exists(), "{file}");
    }
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    assert_eq!(
        reply["done"]["in_use"],
        json!({"model": "openai_compatible", "agent": "own", "agent_why": null, "voice": null})
    );
    // Removed: nothing of it left.
    keys::answer(&line, &store, &mut works, true);
    let (reply, done) = keys::answer(r#"{"remove":"openrouter"}"#, &store, &mut works, true);
    assert_eq!(
        reply,
        json!({"done": {"service": "openrouter", "uses": "lamp"}})
    );
    assert!(done.unwrap().restart_voice);
    for file in ["openrouter.key", "openrouter.model", "openrouter.checked"] {
        assert!(!store.0.join(file).exists(), "{file}");
    }
}

/// #8420: a person's own Gemini key and model, by name. `offers` gives
/// Gemini's fixed OpenAI-compatible endpoint for the app to show
/// (`base_url: false`); an endpoint sent with it is refused before any
/// check. Its key and model are kept as private files, `keys.get` names the
/// model and `in_use.model`, and keeping it takes the other own models
/// away, OpenRouter's among them.
#[test]
fn a_gemini_model_is_kept_with_its_model_at_geminis_own_endpoint() {
    let store = Store(folder("gemini"));
    let mut works = Told(Verdict::Works, vec![]);
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    let which = &reply["done"];
    let offer = which["offers"]
        .as_array()
        .expect("offers")
        .iter()
        .find(|offer| offer["service"] == "gemini")
        .expect("gemini offered")
        .clone();
    assert_eq!(
        offer,
        json!({"service": "gemini", "name": "Gemini", "kind": "model", "models": [], "base_url": false, "fields": ["model"], "endpoint": "https://generativelanguage.googleapis.com/v1beta/openai", "agent": true})
    );
    assert_eq!(which["gemini"], "lamp");
    assert_eq!(which["model"]["gemini"], Value::Null);

    // An endpoint of the person's, or no model: refused before any check,
    // nothing of either said back.
    for (line, words) in [
        (
            json!({"set": "gemini", "key": PLANTED, "base_url": "https://elsewhere.invalid/v1", "model": "gemini-2.5-flash"}),
            "Gemini takes no endpoint",
        ),
        (
            json!({"set": "gemini", "key": PLANTED}),
            "a Gemini key needs its model",
        ),
    ] {
        let line = line.to_string();
        let mut check = Told(Verdict::Works, vec![]);
        let (reply, done) = keys::answer(&line, &store, &mut check, true);
        assert_eq!(
            reply,
            json!({"refused": words, "code": "bad_field"}),
            "{line}"
        );
        never_said(&reply, &done);
        assert!(!reply.to_string().contains("elsewhere"), "{line}");
        assert!(check.1.is_empty(), "{line}");
    }
    assert!(!store.0.exists());

    // OpenRouter's first, then Gemini's.
    let openrouter =
        json!({"set": "openrouter", "key": PLANTED, "model": "openai/gpt-4o-mini"}).to_string();
    keys::answer(&openrouter, &store, &mut works, true);
    let line = json!({"set": "gemini", "key": PLANTED, "model": "gemini-2.5-flash"}).to_string();
    let (reply, done) = keys::answer(&line, &store, &mut works, true);
    never_said(&reply, &done);
    assert_eq!(reply["done"]["service"], "gemini");
    assert_eq!(reply["done"]["code"], "works");
    let answer = reply["done"]["answer"].as_str().unwrap();
    assert!(
        answer.starts_with(
            "that key works: your conversations now go to generativelanguage.googleapis.com with your key"
        ),
        "{answer}"
    );
    assert!(done.unwrap().restart_voice);
    let asked = works.1.last().unwrap();
    assert_eq!(
        asked.base_url.as_deref(),
        Some("https://generativelanguage.googleapis.com/v1beta/openai")
    );
    assert_eq!(asked.model.as_deref(), Some("gemini-2.5-flash"));
    for file in ["gemini.key", "gemini.model", "gemini.checked"] {
        let mode = fs::metadata(store.0.join(file))
            .unwrap_or_else(|error| panic!("{file}: {error}"))
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{file}");
    }
    assert!(!store.0.join("gemini.url").exists());
    for file in ["openrouter.key", "openrouter.model", "openrouter.checked"] {
        assert!(!store.0.join(file).exists(), "{file}");
    }
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    let which = &reply["done"];
    never_said(&reply, &None);
    assert_eq!(which["gemini"], "own");
    assert_eq!(which["openrouter"], "lamp");
    assert_eq!(which["model"]["gemini"], "gemini-2.5-flash");
    assert_eq!(which["checked"]["gemini"], "works");
    assert_eq!(
        which["in_use"],
        json!({"model": "gemini", "agent": "own", "agent_why": null, "voice": null})
    );
    // OpenRouter's over it takes Gemini's away in turn.
    keys::answer(&openrouter, &store, &mut works, true);
    for file in ["gemini.key", "gemini.model", "gemini.checked"] {
        assert!(!store.0.join(file).exists(), "{file}");
    }
    // Removed: nothing of it left.
    keys::answer(&line, &store, &mut works, true);
    let (reply, done) = keys::answer(r#"{"remove":"gemini"}"#, &store, &mut works, true);
    assert_eq!(
        reply,
        json!({"done": {"service": "gemini", "uses": "lamp"}})
    );
    assert!(done.unwrap().restart_voice);
    for file in ["gemini.key", "gemini.model", "gemini.checked"] {
        assert!(!store.0.join(file).exists(), "{file}");
    }
}

/// #8420: a person's own Anthropic key and model, by name. `offers` gives
/// Anthropic's fixed API for the app to show (`base_url: false`); an
/// endpoint sent with it is refused before any check. Its key and model are
/// kept as private files, `keys.get` names the model and `in_use.model`,
/// and keeping it takes the other own models away, Gemini's among them.
#[test]
fn an_anthropic_model_is_kept_with_its_model_at_anthropics_own_endpoint() {
    let store = Store(folder("anthropic"));
    let mut works = Told(Verdict::Works, vec![]);
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    let which = &reply["done"];
    let offer = which["offers"]
        .as_array()
        .expect("offers")
        .iter()
        .find(|offer| offer["service"] == "anthropic")
        .expect("anthropic offered")
        .clone();
    assert_eq!(
        offer,
        json!({"service": "anthropic", "name": "Anthropic", "kind": "model", "models": [], "base_url": false, "fields": ["model"], "endpoint": "https://api.anthropic.com/v1", "agent": true})
    );
    assert_eq!(which["anthropic"], "lamp");
    assert_eq!(which["model"]["anthropic"], Value::Null);

    // An endpoint of the person's, or no model: refused before any check,
    // nothing of either said back.
    for (line, words) in [
        (
            json!({"set": "anthropic", "key": PLANTED, "base_url": "https://elsewhere.invalid/v1", "model": "claude-sonnet-4-5"}),
            "Anthropic takes no endpoint",
        ),
        (
            json!({"set": "anthropic", "key": PLANTED}),
            "an Anthropic key needs its model",
        ),
    ] {
        let line = line.to_string();
        let mut check = Told(Verdict::Works, vec![]);
        let (reply, done) = keys::answer(&line, &store, &mut check, true);
        assert_eq!(
            reply,
            json!({"refused": words, "code": "bad_field"}),
            "{line}"
        );
        never_said(&reply, &done);
        assert!(!reply.to_string().contains("elsewhere"), "{line}");
        assert!(check.1.is_empty(), "{line}");
    }
    assert!(!store.0.exists());

    // Gemini's first, then Anthropic's.
    let gemini = json!({"set": "gemini", "key": PLANTED, "model": "gemini-2.5-flash"}).to_string();
    keys::answer(&gemini, &store, &mut works, true);
    let line =
        json!({"set": "anthropic", "key": PLANTED, "model": "claude-sonnet-4-5"}).to_string();
    let (reply, done) = keys::answer(&line, &store, &mut works, true);
    never_said(&reply, &done);
    assert_eq!(reply["done"]["service"], "anthropic");
    assert_eq!(reply["done"]["code"], "works");
    let answer = reply["done"]["answer"].as_str().unwrap();
    assert!(
        answer.starts_with(
            "that key works: your conversations now go to api.anthropic.com with your key"
        ),
        "{answer}"
    );
    assert!(done.unwrap().restart_voice);
    let asked = works.1.last().unwrap();
    assert_eq!(
        asked.base_url.as_deref(),
        Some("https://api.anthropic.com/v1")
    );
    assert_eq!(asked.model.as_deref(), Some("claude-sonnet-4-5"));
    for file in ["anthropic.key", "anthropic.model", "anthropic.checked"] {
        let mode = fs::metadata(store.0.join(file))
            .unwrap_or_else(|error| panic!("{file}: {error}"))
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{file}");
    }
    assert!(!store.0.join("anthropic.url").exists());
    for file in ["gemini.key", "gemini.model", "gemini.checked"] {
        assert!(!store.0.join(file).exists(), "{file}");
    }
    let (reply, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    let which = &reply["done"];
    never_said(&reply, &None);
    assert_eq!(which["anthropic"], "own");
    assert_eq!(which["gemini"], "lamp");
    assert_eq!(which["model"]["anthropic"], "claude-sonnet-4-5");
    assert_eq!(which["checked"]["anthropic"], "works");
    assert_eq!(
        which["in_use"],
        json!({"model": "anthropic", "agent": "own", "agent_why": null, "voice": null})
    );
    // Gemini's over it takes Anthropic's away in turn.
    keys::answer(&gemini, &store, &mut works, true);
    for file in ["anthropic.key", "anthropic.model", "anthropic.checked"] {
        assert!(!store.0.join(file).exists(), "{file}");
    }
    // Removed: nothing of it left.
    keys::answer(&line, &store, &mut works, true);
    let (reply, done) = keys::answer(r#"{"remove":"anthropic"}"#, &store, &mut works, true);
    assert_eq!(
        reply,
        json!({"done": {"service": "anthropic", "uses": "lamp"}})
    );
    assert!(done.unwrap().restart_voice);
    for file in ["anthropic.key", "anthropic.model", "anthropic.checked"] {
        assert!(!store.0.join(file).exists(), "{file}");
    }
}

/// #8735: what the agent uses, from the tool check at `keys.set`. A model
/// key whose chat made a tool call serves the agent; one whose chat made
/// none is kept for the voice, while the agent stays on the relay and says
/// why; a voice key alone, and no key, leave it on the relay too.
#[test]
fn the_agent_uses_an_own_model_key_only_once_it_made_a_tool_call() {
    let store = Store(folder("agent"));
    let which = |store: &Store| {
        let (reply, _) = keys::answer(
            r#"{"which":true}"#,
            store,
            &mut Told(Verdict::Works, vec![]),
            true,
        );
        never_said(&reply, &None);
        // Under the 4 096 bytes pai-cloud reads of a reply.
        assert!(
            reply.to_string().len() < 4_096,
            "{}",
            reply.to_string().len()
        );
        reply["done"].clone()
    };
    let offer = |which: &Value, service: &str| {
        which["offers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|offer| offer["service"] == service)
            .unwrap()["agent"]
            .clone()
    };
    let gemini = json!({"set": "gemini", "key": PLANTED, "model": "gemini-3.6-flash"}).to_string();

    // Tools work: the agent's own.
    let (reply, done) = keys::answer(&gemini, &store, &mut Told(Verdict::Works, vec![]), true);
    never_said(&reply, &done);
    assert_eq!(reply["done"]["code"], "works");
    let now = which(&store);
    assert_eq!(
        now["in_use"],
        json!({"model": "gemini", "agent": "own", "agent_why": null, "voice": null})
    );
    assert_eq!(offer(&now, "gemini"), true);

    // A chat with no tool call: kept, the voice on it, the agent on the relay.
    let (reply, done) = keys::answer(
        &gemini,
        &store,
        &mut Told(Verdict::WorksNoTools, vec![]),
        true,
    );
    never_said(&reply, &done);
    assert_eq!(reply["done"]["uses"], "own");
    assert_eq!(reply["done"]["code"], "works_no_tools");
    let answer = reply["done"]["answer"].as_str().unwrap();
    assert!(
        answer.starts_with("that key works for the lamp's voice: your conversations now go to"),
        "{answer}"
    );
    assert!(
        answer.ends_with("so the lamp's agent stays on the lamp's own model"),
        "{answer}"
    );
    let done = done.unwrap();
    assert!(done.restart_voice);
    assert!(
        done.said.contains("made no tool call, kept"),
        "{}",
        done.said
    );
    assert!(store.0.join("gemini.key").is_file());
    let now = which(&store);
    assert_eq!(now["gemini"], "own");
    assert_eq!(now["checked"]["gemini"], "works");
    assert_eq!(
        now["in_use"],
        json!({"model": "gemini", "agent": "relay", "agent_why": "no_tool_calls", "voice": null})
    );
    assert_eq!(offer(&now, "gemini"), false);
    assert_eq!(offer(&now, "openrouter"), true);

    // Removed: no model key, the relay.
    keys::answer(
        r#"{"remove":"gemini"}"#,
        &store,
        &mut Told(Verdict::Works, vec![]),
        true,
    );
    let now = which(&store);
    assert_eq!(
        now["in_use"],
        json!({"model": null, "agent": "relay", "agent_why": "no_model_key", "voice": null})
    );
    assert_eq!(offer(&now, "gemini"), true);

    // An ElevenLabs key alone: the voice, never the agent.
    let voice = json!({"set": "elevenlabs", "key": PLANTED, "voice_id": "Voice8735"}).to_string();
    let (reply, _) = keys::answer(&voice, &store, &mut Told(Verdict::Works, vec![]), true);
    assert_eq!(reply["done"]["code"], "works");
    let now = which(&store);
    assert_eq!(
        now["in_use"],
        json!({"model": null, "agent": "relay", "agent_why": "tts_only", "voice": "elevenlabs"})
    );
    assert_eq!(offer(&now, "elevenlabs"), false);
    assert_eq!(offer(&now, "deepgram"), false);

    // A model key kept before the tool check: the relay until set again.
    fs::write(store.0.join("deepseek.key"), PLANTED).unwrap();
    fs::write(store.0.join("deepseek.checked"), "works").unwrap();
    assert_eq!(
        which(&store)["in_use"],
        json!({"model": "deepseek", "agent": "relay", "agent_why": "unchecked", "voice": "elevenlabs"})
    );
    let _ = fs::remove_dir_all(store.0.parent().unwrap());
}

/// #8754: Phonon is offered only while the lamp speaks English, with its
/// voices and no key; choosing a voice keeps only its name (0600), removes
/// the person's ElevenLabs voice (one own voice at a time) and restarts the
/// voice; removing it brings the lamp's own voice back. A key, another
/// field, a voice not offered or a lamp in another language is refused, and
/// nothing is kept.
#[test]
fn phonon_is_chosen_without_a_key_while_the_lamp_speaks_english() {
    let store = Store(folder("phonon"));
    let mut works = Told(Verdict::Works, vec![]);
    let offered = |here: keys::PhononHere| {
        let mut works = Told(Verdict::Works, vec![]);
        let (reply, _) = keys::answer_speaking(r#"{"which":true}"#, &store, &mut works, true, here);
        reply["done"]["offers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|offer| offer["service"] == "phonon")
    };
    assert!(offered(keys::PhononHere::Offered));
    assert!(!offered(keys::PhononHere::NotEnglish));
    assert!(!offered(keys::PhononHere::NotInstalled));

    // An own ElevenLabs voice, then Phonon in its place.
    let line = set("elevenlabs", &format!(r#","voice_id":"{VOICE}""#));
    keys::answer_speaking(&line, &store, &mut works, true, keys::PhononHere::Offered);
    assert!(store.has(Service::ElevenLabs));
    let (reply, done) = keys::answer_speaking(
        r#"{"set":"phonon","voice_id":"toby"}"#,
        &store,
        &mut works,
        true,
        keys::PhononHere::Offered,
    );
    assert_eq!(
        reply,
        json!({"done": {"service": "phonon", "uses": "own", "code": "works", "voice_id": "Toby"}})
    );
    let done = done.unwrap();
    assert!(done.restart_voice && done.restart_phonon && !done.restart_cloud);
    let kept = store.0.join("phonon.voice");
    assert_eq!(fs::read_to_string(&kept).unwrap(), "Toby\n");
    assert_eq!(
        fs::metadata(&kept).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!store.has(Service::ElevenLabs));
    assert_eq!(store.phonon().map(|voice| voice.name), Some("Toby"));
    let (reply, _) = keys::answer_speaking(
        r#"{"which":true}"#,
        &store,
        &mut works,
        true,
        keys::PhononHere::Offered,
    );
    assert_eq!(reply["done"]["phonon"], "Toby");

    // An own ElevenLabs voice again takes Phonon's place.
    keys::answer_speaking(&line, &store, &mut works, true, keys::PhononHere::Offered);
    assert!(store.has(Service::ElevenLabs) && store.phonon().is_none());

    // Refused, and nothing kept.
    let (offered, not_english) = (keys::PhononHere::Offered, keys::PhononHere::NotEnglish);
    for (line, here, code) in [
        (
            r#"{"set":"phonon","voice_id":"Freya"}"#,
            not_english,
            "unavailable",
        ),
        (
            r#"{"set":"phonon","voice_id":"Kore"}"#,
            offered,
            "bad_field",
        ),
        (r#"{"set":"phonon"}"#, offered, "bad_field"),
        (
            r#"{"set":"phonon","voice_id":"Freya","key":"sk-x"}"#,
            offered,
            "bad_field",
        ),
    ] {
        let (reply, done) = keys::answer_speaking(line, &store, &mut works, true, here);
        assert_eq!(reply["code"], code, "{line}");
        assert!(done.is_none(), "{line}");
        assert!(store.phonon().is_none(), "{line}");
    }

    // Chosen, then removed: the lamp's own voice again.
    keys::answer_speaking(
        r#"{"set":"phonon","voice_id":"Freya"}"#,
        &store,
        &mut works,
        true,
        keys::PhononHere::Offered,
    );
    let (reply, done) = keys::answer_speaking(
        r#"{"remove":"phonon"}"#,
        &store,
        &mut works,
        true,
        keys::PhononHere::Offered,
    );
    assert_eq!(
        reply,
        json!({"done": {"service": "phonon", "uses": "lamp"}})
    );
    let done = done.unwrap();
    assert!(done.restart_voice && done.restart_phonon && !done.restart_cloud);
    assert!(store.phonon().is_none() && !kept.exists());
    // Phonon is never checked against a service.
    assert!(
        works
            .1
            .iter()
            .all(|given| given.service == Service::ElevenLabs)
    );
}

/// The Reviewer-lead's must-fix on #8754: one own voice at a time between
/// Gemini and Phonon too. With a Gemini voice kept, choosing Phonon
/// removes its key, voice name and check and restarts `pai-phonon` and the
/// voice; `in_use.voice` says `phonon` where it speaks (`tts_only` with no
/// model key), and nothing on a lamp where it doesn't.
#[test]
fn choosing_phonon_turns_off_a_kept_gemini_voice() {
    let store = Store(folder("phonon-over-gemini"));
    let mut works = Told(Verdict::Works, vec![]);
    let gemini = set("gemini_voice", r#","voice_id":"Kore""#);
    keys::answer_speaking(&gemini, &store, &mut works, true, keys::PhononHere::Offered);
    assert!(store.has(Service::GeminiVoice));
    let (reply, done) = keys::answer_speaking(
        r#"{"set":"phonon","voice_id":"Freya"}"#,
        &store,
        &mut works,
        true,
        keys::PhononHere::Offered,
    );
    assert_eq!(reply["done"]["code"], "works");
    let done = done.unwrap();
    assert!(done.restart_voice && done.restart_phonon && !done.restart_cloud);
    assert_eq!(store.phonon().map(|voice| voice.name), Some("Freya"));
    assert!(!store.has(Service::GeminiVoice));
    for file in [
        "gemini_voice.key",
        "gemini_voice.voice",
        "gemini_voice.checked",
    ] {
        assert!(!store.0.join(file).exists(), "{file}");
    }
    let which = |here| {
        let mut works = Told(Verdict::Works, vec![]);
        keys::answer_speaking(r#"{"which":true}"#, &store, &mut works, true, here).0["done"].clone()
    };
    let offered = which(keys::PhononHere::Offered);
    assert_eq!(offered["gemini_voice"], "lamp");
    assert_eq!(
        offered["voice_id"],
        json!({"elevenlabs": null, "gemini_voice": null, "gradium": null, "heygen": null})
    );
    assert_eq!(
        offered["in_use"],
        json!({"model": null, "agent": "relay", "agent_why": "tts_only", "voice": "phonon"})
    );
    // A lamp in another language speaks in its own voice, not Phonon.
    assert_eq!(
        which(keys::PhononHere::NotEnglish)["in_use"],
        json!({"model": null, "agent": "relay", "agent_why": "no_model_key", "voice": null})
    );
}

/// The Reviewer-lead's must-fix on #8754, the other way: with Phonon
/// chosen, a Gemini voice that works is kept in its place, Phonon's choice
/// removed and `pai-phonon` restarted so it stops, and `in_use.voice` says
/// `gemini_voice`. A Gemini key Google refuses keeps Phonon. Saving Gemini
/// again with Phonon already off restarts only the voice.
#[test]
fn saving_a_gemini_voice_turns_off_phonon() {
    let store = Store(folder("gemini-over-phonon"));
    let choose = r#"{"set":"phonon","voice_id":"Freya"}"#;
    let gemini = set("gemini_voice", r#","voice_id":"Kore""#);
    let mut works = Told(Verdict::Works, vec![]);
    keys::answer_speaking(choose, &store, &mut works, true, keys::PhononHere::Offered);
    assert!(store.phonon().is_some());

    // Refused: Phonon stays, nothing restarts for it.
    let mut refuses = Told(Verdict::Refused, vec![]);
    let (_, done) = keys::answer_speaking(
        &gemini,
        &store,
        &mut refuses,
        true,
        keys::PhononHere::Offered,
    );
    assert!(!done.unwrap().restart_phonon);
    assert_eq!(store.phonon().map(|voice| voice.name), Some("Freya"));
    assert!(!store.has(Service::GeminiVoice));

    let (reply, done) =
        keys::answer_speaking(&gemini, &store, &mut works, true, keys::PhononHere::Offered);
    never_said(&reply, &done);
    assert_eq!(reply["done"]["code"], "works");
    let done = done.unwrap();
    assert!(done.restart_voice && done.restart_phonon && !done.restart_cloud);
    assert!(
        done.said.contains("Phonon on the lamp was turned off"),
        "{}",
        done.said
    );
    assert!(store.has(Service::GeminiVoice));
    assert!(store.phonon().is_none());
    assert!(!store.0.join("phonon.voice").exists());
    let (reply, _) = keys::answer_speaking(
        r#"{"which":true}"#,
        &store,
        &mut works,
        true,
        keys::PhononHere::Offered,
    );
    assert_eq!(reply["done"]["phonon"], Value::Null);
    assert_eq!(reply["done"]["in_use"]["voice"], "gemini_voice");

    let (_, done) =
        keys::answer_speaking(&gemini, &store, &mut works, true, keys::PhononHere::Offered);
    let done = done.unwrap();
    assert!(done.restart_voice && !done.restart_phonon);
}

/// Phonon is offered and taken only where `pai-phonon.service` is
/// installed (the Reviewer-lead's HOLD on #8768): on a lamp without it,
/// `keys.get` has no Phonon offer and `which` is as before, and
/// `keys.set` is refused `not_on_this_lamp` with the person's ElevenLabs
/// key and voice untouched and nothing restarted.
#[test]
fn phonon_is_offered_and_kept_only_where_its_unit_is_installed() {
    use keys::PhononHere;
    let units = folder("phonon-units");
    let (etc, lib) = (units.join("etc"), units.join("lib"));
    fs::create_dir_all(&etc).unwrap();
    fs::create_dir_all(&lib).unwrap();
    let folders = [etc.as_path(), lib.as_path()];
    assert_eq!(
        PhononHere::on_this_lamp(&folders, true),
        PhononHere::NotInstalled
    );
    assert_eq!(
        PhononHere::on_this_lamp(&folders, false),
        PhononHere::NotInstalled
    );
    // A folder named as the unit is not the unit.
    fs::create_dir_all(lib.join(keys::PHONON_UNIT)).unwrap();
    assert_eq!(
        PhononHere::on_this_lamp(&folders, true),
        PhononHere::NotInstalled
    );
    // Installed in any of the folders, as docs/phonon.md has a tester do.
    fs::write(etc.join(keys::PHONON_UNIT), "[Unit]\n").unwrap();
    assert_eq!(
        PhononHere::on_this_lamp(&folders, true),
        PhononHere::Offered
    );
    assert_eq!(
        PhononHere::on_this_lamp(&folders, false),
        PhononHere::NotEnglish
    );
    assert_eq!(
        PhononHere::on_this_lamp(&[lib.as_path()], true),
        PhononHere::NotInstalled
    );

    // Not installed: an own ElevenLabs voice stays, Phonon is neither
    // offered nor kept.
    let store = Store(folder("phonon-not-installed"));
    let mut works = Told(Verdict::Works, vec![]);
    let line = set("elevenlabs", &format!(r#","voice_id":"{VOICE}""#));
    keys::answer_speaking(&line, &store, &mut works, true, PhononHere::Offered);
    assert!(store.has(Service::ElevenLabs));
    let before: Vec<_> = {
        let mut files: Vec<_> = fs::read_dir(&store.0)
            .unwrap()
            .flatten()
            .map(|entry| (entry.file_name(), fs::read(entry.path()).unwrap()))
            .collect();
        files.sort();
        files
    };
    let which = |here| {
        let mut works = Told(Verdict::Works, vec![]);
        keys::answer_speaking(r#"{"which":true}"#, &store, &mut works, true, here).0
    };
    let (installed, not) = (which(PhononHere::Offered), which(PhononHere::NotInstalled));
    assert!(
        !not["done"]["offers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|offer| offer["service"] == "phonon")
    );
    // `which` is otherwise as it was: only the offer differs.
    let mut without = installed.clone();
    without["done"]["offers"]
        .as_array_mut()
        .unwrap()
        .retain(|offer| offer["service"] != "phonon");
    assert_eq!(without, not);
    assert_eq!(not["done"]["phonon"], Value::Null);

    let (reply, done) = keys::answer_speaking(
        r#"{"set":"phonon","voice_id":"Freya"}"#,
        &store,
        &mut works,
        true,
        PhononHere::NotInstalled,
    );
    assert_eq!(reply["code"], keys::NOT_ON_THIS_LAMP);
    assert!(reply["refused"].is_string());
    assert!(done.is_none());
    assert!(store.has(Service::ElevenLabs) && store.phonon().is_none());
    let after: Vec<_> = {
        let mut files: Vec<_> = fs::read_dir(&store.0)
            .unwrap()
            .flatten()
            .map(|entry| (entry.file_name(), fs::read(entry.path()).unwrap()))
            .collect();
        files.sort();
        files
    };
    assert_eq!(before, after);

    // Installed: offered and kept, in the ElevenLabs voice's place.
    let (reply, done) = keys::answer_speaking(
        r#"{"set":"phonon","voice_id":"Freya"}"#,
        &store,
        &mut works,
        true,
        PhononHere::Offered,
    );
    assert_eq!(reply["done"]["code"], "works");
    assert!(done.unwrap().restart_voice);
    assert_eq!(store.phonon().map(|voice| voice.name), Some("Freya"));
    assert!(!store.has(Service::ElevenLabs));
}

/// Fifth's P3 3 on #8768's pull request: choosing Phonon wrote its choice
/// first and then removed the other voices, so a removal that failed left
/// both, and the voice took Phonon at its next start. The other voices go
/// first and Phonon's choice is written last: a failure leaves the old
/// voice, never both.
#[test]
fn a_phonon_choice_that_fails_to_remove_another_voice_leaves_the_old_one_alone() {
    let store = Store(folder("phonon-fails-to-remove"));
    let mut works = Told(Verdict::Works, vec![]);
    let gemini = set("gemini_voice", r#","voice_id":"Kore""#);
    keys::answer_speaking(&gemini, &store, &mut works, true, keys::PhononHere::Offered);
    assert!(store.has(Service::GeminiVoice));
    // An ElevenLabs key that can't be removed: a folder in the file's place.
    let stuck = store.0.join(Service::ElevenLabs.key_file());
    fs::create_dir_all(stuck.join("held")).unwrap();
    let freya = pai_msgs::phonon::voice("Freya").unwrap();
    assert!(store.keep_phonon(freya).is_err());
    assert!(store.phonon().is_none(), "Phonon not chosen beside it");
    assert!(!store.0.join("phonon.voice").exists());
    assert!(store.has(Service::GeminiVoice), "the old voice kept");
    fs::remove_dir_all(&stuck).unwrap();
    assert!(store.keep_phonon(freya).is_ok());
    assert_eq!(store.phonon().map(|voice| voice.name), Some("Freya"));
    assert!(!store.has(Service::GeminiVoice));
}

/// #10758: `agents.model.set` keeps a model key for the reasoning agents in
/// `/etc/pai/voice/agents/` (beside the keys' folder, never in it), apart from the fast brain's, whose keys stay as they
/// were; only pai-cloud restarts. `agents.model.get` says both brains'
/// models and `version: 1`; remove is back to shared, and restarts
/// pai-cloud only when a model was kept. No reply or journal line holds the
/// key.
#[test]
fn the_agents_own_model_is_kept_apart_and_never_said() {
    let store = Store(folder("agents"));
    let mut works = Told(Verdict::Works, vec![]);
    let line = r#"{"for":"agents","which":true}"#;
    let (mut reply, done) = keys::answer(line, &store, &mut works, true);
    // Each engine's row (#10758 part 2) is read in its own test.
    assert_eq!(
        reply["done"]
            .as_object_mut()
            .unwrap()
            .remove("engines")
            .map(|engines| engines.as_array().unwrap().len()),
        Some(6)
    );
    assert_eq!(
        reply,
        json!({"done": {"version": 1,
            "fast": {"uses": "relay", "service": null, "model": "deepseek-flash", "host": null},
            "agents": {"uses": "relay", "service": null, "model": "deepseek-flash", "host": null, "mode": "shared", "auth": "relay", "why": null}}})
    );
    assert!(done.is_none());
    let remove = r#"{"for":"agents","remove":true}"#;
    // A remove with nothing kept: shared already, nothing owed.
    let (reply, done) = keys::answer(remove, &store, &mut works, true);
    assert_eq!(reply, json!({"done": {"for": "agents", "mode": "shared"}}));
    assert!(done.is_none(), "{done:?}");
    let set = format!(
        r#"{{"for":"agents","set":"openrouter","key":"{PLANTED}","model":"openai/gpt-5"}}"#
    );
    let (reply, done) = keys::answer(&set, &store, &mut works, true);
    never_said(&reply, &done);
    let done = done.unwrap();
    assert!(done.restart_cloud && !done.restart_voice && !done.restart_phonon);
    let ack = &reply["done"];
    assert_eq!(
        (
            &ack["for"],
            &ack["uses"],
            &ack["auth"],
            &ack["service"],
            &ack["model"],
            &ack["host"],
            &ack["code"]
        ),
        (
            &json!("agents"),
            &json!("own"),
            &json!("api_key"),
            &json!("openrouter"),
            &json!("openai/gpt-5"),
            &json!("openrouter.ai"),
            &json!("works")
        )
    );
    let agents = store.agents().0;
    assert_eq!(
        Store(keys::FOLDER.into()).agents().0,
        std::path::Path::new(keys::AGENTS_FOLDER)
    );
    assert!(!agents.starts_with(&store.0));
    assert_eq!(
        fs::read_to_string(agents.join("openrouter.key")).unwrap(),
        PLANTED
    );
    assert_eq!(
        fs::metadata(agents.join("openrouter.key"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(&agents).unwrap().permissions().mode() & 0o777,
        0o700
    );
    // The fast brain's keys are untouched: `keys.get` says the lamp's own.
    assert!(!store.0.join("openrouter.key").exists());
    let (which, _) = keys::answer(r#"{"which":true}"#, &store, &mut works, true);
    assert_eq!(which["done"]["in_use"]["model"], Value::Null);
    let (reply, done) = keys::answer(line, &store, &mut works, true);
    never_said(&reply, &done);
    assert_eq!(
        reply["done"]["agents"],
        json!({"uses": "own", "service": "openrouter", "model": "openai/gpt-5", "host": "openrouter.ai", "mode": "own", "auth": "api_key", "why": null})
    );
    assert_eq!(reply["done"]["fast"]["uses"], "relay");
    // Only a model service, and only for: agents or an engine, are taken.
    for line in [
        format!(r#"{{"for":"agents","set":"deepgram","key":"{PLANTED}"}}"#),
        format!(r#"{{"for":"hermes","set":"openrouter","key":"{PLANTED}","model":"m"}}"#),
    ] {
        let (reply, done) = keys::answer(&line, &store, &mut works, true);
        never_said(&reply, &done);
        assert_eq!(reply["code"], "bad_field", "{reply}");
        assert!(done.is_none());
    }
    let (reply, done) = keys::answer(remove, &store, &mut works, true);
    assert_eq!(reply, json!({"done": {"for": "agents", "mode": "shared"}}));
    let done = done.unwrap();
    assert!(done.restart_cloud && !done.restart_voice && !done.restart_phonon);
    assert!(!agents.join("openrouter.key").exists());
    // Removed again: nothing was there, nothing owed.
    let (_, done) = keys::answer(remove, &store, &mut works, true);
    assert!(done.is_none(), "{done:?}");
}

/// #10758: a model that makes no tool call is refused for the agents
/// (`no_tool_calls`), where the fast brain keeps it (`works_no_tools`):
/// nothing is kept and nothing restarts.
#[test]
fn a_model_with_no_tool_calls_is_refused_for_the_agents() {
    let store = Store(folder("agents-no-tools"));
    let mut no_tools = Told(Verdict::WorksNoTools, vec![]);
    let agents = format!(
        r#"{{"for":"agents","set":"openrouter","key":"{PLANTED}","model":"openai/gpt-5"}}"#
    );
    let (reply, done) = keys::answer(&agents, &store, &mut no_tools, true);
    never_said(&reply, &done);
    assert_eq!(reply["code"], "no_tool_calls", "{reply}");
    assert!(done.is_none());
    assert!(!store.agents().0.join("openrouter.key").exists());
    // The fast brain's `keys.set` keeps the same model, as before.
    let (reply, _) = keys::answer(
        &set("openrouter", r#","model":"openai/gpt-5""#),
        &store,
        &mut no_tools,
        true,
    );
    assert_eq!(reply["done"]["code"], "works_no_tools");
}

/// An install record in `records` for `engine`, as lamp-update writes one.
fn record(records: &std::path::Path, engine: &str, install: &str) {
    fs::create_dir_all(records).unwrap();
    fs::write(
        records.join(format!("{engine}-install.json")),
        format!(r#"{{"install":"{install}","revision":1,"at_unix_ms":1}}"#),
    )
    .unwrap();
}

/// #10758 part 2: `for: "<engine>"` keeps that engine's own model in its
/// folder under the agents' (`/etc/pai/voice/agents/<engine>`, never in the
/// voice's), apart from the agents' and the fast brain's; only pai-cloud
/// restarts; remove is back to shared. No reply or journal line holds the
/// key.
#[test]
fn an_engines_own_model_is_kept_in_its_folder_and_never_said() {
    let store = Store(folder("engine"));
    let records = store.0.with_file_name("records");
    record(&records, "codex", "installed");
    let mut works = Told(Verdict::Works, vec![]);
    let set =
        format!(r#"{{"for":"codex","set":"openrouter","key":"{PLANTED}","model":"openai/gpt-5"}}"#);
    let (reply, done) = keys::answer_agents_line(&set, &store, &mut works, &records).unwrap();
    never_said(&reply, &done);
    let done = done.unwrap();
    assert!(done.restart_cloud && !done.restart_voice && !done.restart_phonon);
    assert!(
        done.said.starts_with("the codex agent's own"),
        "{}",
        done.said
    );
    assert_eq!(
        (
            &reply["done"]["for"],
            &reply["done"]["model"],
            &reply["done"]["code"]
        ),
        (&json!("codex"), &json!("openai/gpt-5"), &json!("works"))
    );
    let codex = store.level("codex").0;
    assert_eq!(
        Store(keys::FOLDER.into()).level("codex").0,
        std::path::Path::new(keys::AGENTS_FOLDER).join("codex")
    );
    assert!(!codex.starts_with(&store.0));
    assert_eq!(
        fs::read_to_string(codex.join("openrouter.key")).unwrap(),
        PLANTED
    );
    for (path, mode) in [
        (codex.join("openrouter.key"), 0o600),
        (codex.clone(), 0o700),
    ] {
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            mode
        );
    }
    // The agents' and the fast brain's folders are untouched.
    assert!(!store.agents().0.join("openrouter.key").exists());
    assert!(!store.0.join("openrouter.key").exists());
    let (reply, done) = keys::answer_agents_line(
        r#"{"for":"codex","remove":true}"#,
        &store,
        &mut works,
        &records,
    )
    .unwrap();
    assert_eq!(reply, json!({"done": {"for": "codex", "mode": "shared"}}));
    let done = done.unwrap();
    assert!(done.restart_cloud && !done.restart_voice && !done.restart_phonon);
    assert!(!codex.join("openrouter.key").exists());
    let (_, done) = keys::answer_agents_line(
        r#"{"for":"codex","remove":true}"#,
        &store,
        &mut works,
        &records,
    )
    .unwrap();
    assert!(done.is_none(), "{done:?}");
}

/// #10758 part 2: an engine whose install record does not say installed
/// (none, or `failed`) is refused `engine_not_installed` before any check:
/// nothing kept, nothing restarts, the key in no reply.
#[test]
fn an_engine_not_installed_is_refused_before_its_key_is_checked() {
    let store = Store(folder("engine-absent"));
    let records = store.0.with_file_name("records");
    record(&records, "claude", "failed");
    let mut works = Told(Verdict::Works, vec![]);
    for engine in ["claude", "grok"] {
        let set =
            format!(r#"{{"for":"{engine}","set":"anthropic","key":"{PLANTED}","model":"m"}}"#);
        let (reply, done) = keys::answer_agents_line(&set, &store, &mut works, &records).unwrap();
        never_said(&reply, &done);
        assert_eq!(reply["code"], "engine_not_installed", "{reply}");
        assert!(done.is_none());
        assert!(!store.level(engine).0.exists());
    }
    assert!(works.1.is_empty(), "no key was checked");
}

/// #10758 part 2: `agents.model.get` lists every engine, whether its
/// record says installed, and its own model when kept, else the agents'
/// route as `mode: shared`. Never a key.
#[test]
fn the_agents_models_list_each_engine_installed_and_its_model() {
    let store = Store(folder("engine-list"));
    let records = store.0.with_file_name("records");
    record(&records, "claude", "installed");
    let mut works = Told(Verdict::Works, vec![]);
    let set = format!(
        r#"{{"for":"claude","set":"anthropic","key":"{PLANTED}","model":"claude-sonnet"}}"#
    );
    keys::answer_agents_line(&set, &store, &mut works, &records).unwrap();
    let (reply, done) = keys::answer_agents_line(
        r#"{"for":"agents","which":true}"#,
        &store,
        &mut works,
        &records,
    )
    .unwrap();
    never_said(&reply, &done);
    assert!(done.is_none());
    let engines = reply["done"]["engines"].as_array().unwrap();
    let names: Vec<_> = engines.iter().map(|row| row["engine"].clone()).collect();
    assert_eq!(
        names,
        pai_msgs::own_model::ENGINES.map(|engine| json!(engine))
    );
    let claude = &engines[1];
    assert_eq!(
        (
            &claude["installed"],
            &claude["mode"],
            &claude["service"],
            &claude["model"]
        ),
        (
            &json!(true),
            &json!("own"),
            &json!("anthropic"),
            &json!("claude-sonnet")
        )
    );
    let codex = &engines[0];
    assert_eq!(
        (&codex["installed"], &codex["mode"], &codex["uses"]),
        (&json!(false), &json!("shared"), &json!("relay"))
    );
}
