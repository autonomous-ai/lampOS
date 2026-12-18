//! Where a person's own ElevenLabs key and voice ID go (#8367): ElevenLabs'
//! own API, or, on a test lamp only, the address `LAMP_OWN_ELEVENLABS_URL`
//! names (#8394's lamp row, the lead: the relay's address with its key and
//! voice), read only under its gate, the voice's switch for test addresses
//! (#8394's P2, the first builder). Read here for both its users, root's
//! keys helper (`lamp-setup keys`, the check) and the voice (the speech),
//! so they never disagree. Unset, or without the gate, both use
//! [`ELEVENLABS_API`] exactly as before. A person's own Gemini voice
//! (#8754) has no switch of this kind: its address, model and voices are
//! fixed here for the same two users. So are a person's own Gradium and
//! HeyGen voices: their addresses, the one request each takes and the
//! languages each speaks.

/// The test lamps' switch: an https address the person's own ElevenLabs key
/// and voice ID are sent to in place of ElevenLabs' own API, under [`GATE`].
/// It sends the person's key there: never set on a customer's lamp.
pub const ENVIRONMENT: &str = "LAMP_OWN_ELEVENLABS_URL";

/// The switch's gate (#8394's P2, the first builder: the switch alone could
/// send a person's key to any https host): the voice's switch for test
/// addresses, lamp-voice's `second_config::LOOPBACK_SERVICES_ENV`, `on`
/// exactly. No product unit sets it or [`ENVIRONMENT`] (lamp-voice's tests
/// read every unit for both), and without it the switch is ignored, so the
/// person's key and voice go to [`ELEVENLABS_API`] alone.
pub const GATE: &str = "LAMP_VOICE_LOOPBACK_SERVICES";

/// ElevenLabs' own API.
pub const ELEVENLABS_API: &str = "https://api.elevenlabs.io/v1";

/// The model the check at a switched address asks for its one word: the
/// voice's ElevenLabs default (`net::tts::ELEVENLABS_MODEL`).
pub const CHECK_MODEL: &str = "eleven_flash_v2_5";

/// The address the switch names, `var` giving each variable of the unit's
/// environment: an https URL, with [`GATE`] `on` exactly; `None` unset,
/// empty, anything else, or without the gate.
pub fn switched(var: impl Fn(&str) -> Option<String>) -> Option<String> {
    if var(GATE).as_deref() != Some("on") {
        return None;
    }
    var(ENVIRONMENT)
        .filter(|url| url.starts_with("https://") && url.len() > "https://".len())
        .map(|url| url.trim_end_matches('/').to_owned())
}

/// The switch from this process's environment ([`switched`]).
pub fn switched_from_environment() -> Option<String> {
    switched(|name| std::env::var(name).ok())
}

/// How a key and voice ID are checked at `switched` (`None`: ElevenLabs'
/// own API): ElevenLabs' `GET <api>/voices/<id>`; at a switched address,
/// which may be the relay (no `/voices` there: 404 on 23 Nov), one word
/// said as the voice says it, `POST <root>/text-to-speech/<id>/stream`, the
/// root as [`root`] gives it. `(post, url)`.
pub fn check(switched: Option<&str>, voice_id: &str) -> (bool, String) {
    match switched {
        None => (false, format!("{ELEVENLABS_API}/voices/{voice_id}")),
        Some(base) => (
            true,
            format!(
                "{}/text-to-speech/{voice_id}/stream?output_format=pcm_24000",
                root(base)
            ),
        ),
    }
}

/// ElevenLabs' API root at `base` as the voice speaks to it
/// (`net::tts::service_base`): as given on ElevenLabs' own hosts, else the
/// relay's `/elevenlabs`, under the `/v1` the company relay's `/ai` takes
/// (`net::openai_base`).
pub fn root(base: &str) -> String {
    let mut base = base.trim_end_matches('/').to_owned();
    if base.contains("campaign-api.autonomous.ai") && base.ends_with("/ai") {
        base.push_str("/v1");
    }
    let host = base
        .strip_prefix("https://")
        .and_then(|rest| rest.split(['/', ':']).next())
        .unwrap_or_default();
    if ELEVENLABS_HOSTS
        .iter()
        .any(|own| host.eq_ignore_ascii_case(own))
    {
        base
    } else {
        format!("{base}/elevenlabs")
    }
}

/// ElevenLabs' own hosts (`net::tts::ELEVENLABS_HOSTS`).
pub const ELEVENLABS_HOSTS: &[&str] = &[
    "api.elevenlabs.io",
    "api.us.elevenlabs.io",
    "api.eu.elevenlabs.io",
];

/// Google's native Gemini API, where a person's own Gemini voice (#8754) is
/// checked by root's keys helper and spoken by the voice: fixed, so their
/// key goes to Google alone, never a relay.
pub const GEMINI_API: &str = "https://generativelanguage.googleapis.com/v1beta";

/// The Gemini speech model the voice speaks in (`lamp-voice`'s
/// `second_config::GEMINI_SPEECH_MODEL`) and the keys helper's check asks
/// for its one word, so the two never disagree (#8754).
pub const GEMINI_SPEECH_MODEL: &str = "gemini-3.8-flash-lite-tts";

/// Gemini's prebuilt speech voices, as Google's speech-generation guide
/// lists them ("Voice options", read 26 Nov 2026: 30 voices): what the app
/// offers for a person's own Gemini voice (#8754).
pub const GEMINI_VOICES: [&str; 30] = [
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
    "Sulafat",
];

/// Gradium's API, where a person's own Gradium voice is checked by root's
/// keys helper and spoken by the voice: fixed, so their key goes to
/// Gradium alone, never a relay.
pub const GRADIUM_API: &str = "https://api.gradium.ai/api";

/// The audio Gradium is asked for: raw 16-bit mono PCM at the voice's own
/// 24 kHz, so nothing is resampled (Gradium's limits page, read 18 Dec
/// 2026).
pub const GRADIUM_FORMAT: &str = "pcm_24000";

/// The languages Gradium speaks, as its languages guide lists them (read
/// 18 Dec 2026: 15), by the lamp's own codes. No Vietnamese, Chinese or
/// Danish: a lamp that speaks one of those keeps its own voice.
pub const GRADIUM_LANGUAGES: [&str; 15] = [
    "en", "fr", "de", "es", "pt", "ar", "nl", "fi", "hi", "it", "ja", "ko", "no", "pl", "sv",
];

/// Gradium's speech address under `base` ([`GRADIUM_API`] on a lamp):
/// `POST`, the key in `x-api-key`, and the audio alone in the answer.
pub fn gradium_speech(base: &str) -> String {
    format!("{}/speech/tts", base.trim_end_matches('/'))
}

/// The one request body Gradium takes for `text` in `voice`, as the keys
/// helper's check and the voice both ask it: raw PCM, and only the audio.
pub fn gradium_body(voice: &str, text: &str) -> serde_json::Value {
    serde_json::json!({
        "text": text,
        "voice_id": voice,
        "output_format": GRADIUM_FORMAT,
        "only_audio": true,
    })
}

/// HeyGen's API, where a person's own HeyGen voice is checked and spoken:
/// fixed, as Gradium's is.
pub const HEYGEN_API: &str = "https://api.heygen.com";

/// The HeyGen speech model asked for: its paid default. Never its free
/// trial model, whose three generations are used up at once.
pub const HEYGEN_MODEL: &str = "heygen-voice-1";

/// The sample rate HeyGen is asked to send: the voice's own 24 kHz.
pub const HEYGEN_SAMPLE_RATE: u32 = 24_000;

/// The sentence shown under HeyGen's key field in the app.
pub const HEYGEN_NOTE: &str =
    "The key needs the voices:write permission and HeyGen API credit, bought separately.";

/// The languages HeyGen speaks, as its text to speech page lists them
/// (read 18 Dec 2026: 39), by the lamp's own codes.
pub const HEYGEN_LANGUAGES: [&str; 39] = [
    "ar", "be", "bg", "ca", "cs", "da", "de", "el", "en", "es", "fa", "fi", "fr", "he", "hi", "hr",
    "hu", "id", "it", "ja", "ko", "mk", "ms", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sr", "sv",
    "ta", "th", "tl", "tr", "uk", "vi", "zh",
];

/// HeyGen's streamed speech address under `base` ([`HEYGEN_API`] on a
/// lamp): `POST`, the key in `X-Api-Key`, raw audio in the answer.
pub fn heygen_speech(base: &str) -> String {
    format!("{}/v3/models/audio/tts/stream", base.trim_end_matches('/'))
}

/// The one request body HeyGen takes for `text` in `voice`, as the keys
/// helper's check and the voice both ask it: raw 16-bit PCM at
/// [`HEYGEN_SAMPLE_RATE`]. No language is sent: HeyGen reads it from the
/// text, so a sentence in another language than the lamp's is still said
/// in its own.
pub fn heygen_body(voice: &str, text: &str) -> serde_json::Value {
    serde_json::json!({
        "model": HEYGEN_MODEL,
        "voice_id": voice,
        "text": text,
        "output_format": {"encoding": "pcm", "sample_rate_hertz": HEYGEN_SAMPLE_RATE},
    })
}

/// The `keys.set` service ids of the own voices that speak over plain HTTP
/// and send raw audio, and the languages each speaks.
pub const GRADIUM_SERVICE: &str = "gradium";
/// See [`GRADIUM_SERVICE`].
pub const HEYGEN_SERVICE: &str = "heygen";

/// The languages `service` (a [`GRADIUM_SERVICE`] or [`HEYGEN_SERVICE`]
/// id) speaks; `None` for any other service.
pub fn languages(service: &str) -> Option<&'static [&'static str]> {
    match service {
        GRADIUM_SERVICE => Some(&GRADIUM_LANGUAGES),
        HEYGEN_SERVICE => Some(&HEYGEN_LANGUAGES),
        _ => None,
    }
}

/// Whether `service` speaks the lamp's `language` (`None` is English, as
/// everywhere in the lamp). A service not named speaks every language.
pub fn speaks(service: &str, language: Option<&str>) -> bool {
    languages(service).is_none_or(|spoken| spoken.contains(&language.unwrap_or("en")))
}

/// Whether `id` is a voice ID `service` takes, as it goes in a request's
/// body: 1 to 64 ASCII letters and digits, and for Gradium also `-` and `_`,
/// which its library's IDs hold.
pub fn fits_voice_id(service: &str, id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| {
            b.is_ascii_alphanumeric() || (service == GRADIUM_SERVICE && matches!(b, b'-' | b'_'))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The environment of a unit that sets `set` alone.
    fn unit(set: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
        let set: Vec<(String, String)> = set
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        move |name| {
            set.iter()
                .find(|(set, _)| set == name)
                .map(|(_, value)| value.clone())
        }
    }

    #[test]
    fn the_switch_names_an_https_address_or_nothing() {
        let gated = |url: &str| switched(unit(&[(GATE, "on"), (ENVIRONMENT, url)]));
        assert_eq!(switched(unit(&[(GATE, "on")])), None);
        assert_eq!(gated(""), None);
        assert_eq!(gated("http://relay.example.invalid/api/v1/ai"), None);
        assert_eq!(gated("relay.example.invalid"), None);
        assert_eq!(
            gated("https://relay.example.invalid/api/v1/ai/").as_deref(),
            Some("https://relay.example.invalid/api/v1/ai")
        );
    }

    /// #8394's P2 (the first builder): without its gate `on` exactly, the
    /// switch is ignored whatever it names, and the person's key and voice
    /// are checked at ElevenLabs' own API, where the speech goes too.
    #[test]
    fn without_its_gate_the_switch_is_ignored() {
        let at = "https://relay.example.invalid/api/v1/ai";
        for gate in [
            None,
            Some(""),
            Some("ON"),
            Some("On"),
            Some("1"),
            Some("true"),
            Some(" on"),
            Some("on "),
        ] {
            let mut set = vec![(ENVIRONMENT, at)];
            set.extend(gate.map(|gate| (GATE, gate)));
            let named = switched(unit(&set));
            assert_eq!(named, None, "{gate:?}");
            assert_eq!(
                check(named.as_deref(), "Voice8394"),
                (
                    false,
                    "https://api.elevenlabs.io/v1/voices/Voice8394".to_owned()
                ),
                "{gate:?}"
            );
        }
    }

    #[test]
    fn unswitched_the_check_asks_elevenlabs_for_the_voice_as_before() {
        assert_eq!(
            check(None, "Voice8367"),
            (
                false,
                "https://api.elevenlabs.io/v1/voices/Voice8367".to_owned()
            )
        );
    }

    #[test]
    fn switched_the_check_asks_the_given_address_for_one_word_in_that_voice() {
        assert_eq!(
            check(Some("https://campaign-api.autonomous.ai/api/v1/ai"), "Voice8367"),
            (
                true,
                "https://campaign-api.autonomous.ai/api/v1/ai/v1/elevenlabs/text-to-speech/Voice8367/stream?output_format=pcm_24000"
                    .to_owned()
            )
        );
        assert_eq!(
            check(Some("https://relay.example.invalid/tts"), "Voice8367").1,
            "https://relay.example.invalid/tts/elevenlabs/text-to-speech/Voice8367/stream?output_format=pcm_24000"
        );
        assert_eq!(
            check(Some("https://api.eu.elevenlabs.io/v1"), "Voice8367").1,
            "https://api.eu.elevenlabs.io/v1/text-to-speech/Voice8367/stream?output_format=pcm_24000"
        );
    }

    /// #8754: every Gemini voice offered is a name the voice and the check
    /// take as a path-free word, and none is offered twice.
    #[test]
    fn the_gemini_voices_are_thirty_plain_names_once_each() {
        let mut seen = std::collections::BTreeSet::new();
        for voice in GEMINI_VOICES {
            assert!(!voice.is_empty() && voice.bytes().all(|b| b.is_ascii_alphanumeric()));
            assert!(seen.insert(voice), "{voice} twice");
        }
        assert_eq!(seen.len(), 30);
        assert!(GEMINI_API.starts_with("https://") && !GEMINI_API.ends_with('/'));
    }

    /// The Gradium and HeyGen requests are the ones their pages show, and
    /// each service's language list is its page's, counted.
    #[test]
    fn the_gradium_and_heygen_requests_are_the_documented_ones() {
        assert_eq!(
            gradium_speech("https://api.gradium.ai/api/"),
            "https://api.gradium.ai/api/speech/tts"
        );
        assert_eq!(
            gradium_body("Voice-8", "Hi."),
            serde_json::json!({
                "text": "Hi.",
                "voice_id": "Voice-8",
                "output_format": "pcm_24000",
                "only_audio": true,
            })
        );
        assert_eq!(
            heygen_speech(HEYGEN_API),
            "https://api.heygen.com/v3/models/audio/tts/stream"
        );
        let body = heygen_body("0123abcd", "Hi.");
        assert_eq!(body["model"], "heygen-voice-1");
        assert_eq!(body["voice_id"], "0123abcd");
        assert_eq!(
            body["output_format"],
            serde_json::json!({"encoding": "pcm", "sample_rate_hertz": 24_000})
        );
        assert!(body.get("language").is_none());
        assert!(GRADIUM_API.starts_with("https://") && !GRADIUM_API.ends_with('/'));
        assert!(HEYGEN_API.starts_with("https://") && !HEYGEN_API.ends_with('/'));
    }

    /// Gradium has no Vietnamese, Chinese or Danish, HeyGen has all three;
    /// each list holds each language once, in the lamp's own lowercase codes.
    #[test]
    fn gradium_lacks_the_languages_heygen_has() {
        for (service, count) in [(GRADIUM_SERVICE, 15), (HEYGEN_SERVICE, 39)] {
            let spoken = languages(service).unwrap();
            let mut seen = std::collections::BTreeSet::new();
            for code in spoken {
                assert!(code.len() == 2 && code.bytes().all(|b| b.is_ascii_lowercase()));
                assert!(seen.insert(*code), "{service}: {code} twice");
            }
            assert_eq!(seen.len(), count, "{service}");
            assert!(spoken.contains(&"en") && spoken.contains(&"fr"));
        }
        for lacking in ["vi", "zh", "da"] {
            assert!(!speaks(GRADIUM_SERVICE, Some(lacking)), "{lacking}");
            assert!(speaks(HEYGEN_SERVICE, Some(lacking)), "{lacking}");
        }
        // English is `None`, and the services this file doesn't name speak all.
        assert!(speaks(GRADIUM_SERVICE, None) && speaks(HEYGEN_SERVICE, None));
        assert!(speaks("elevenlabs", Some("vi")));
        assert_eq!(languages("gemini_voice"), None);
    }

    /// Gradium's library holds IDs with `-` and `_`; HeyGen's and the others'
    /// are letters and digits, and none is empty or past 64.
    #[test]
    fn a_voice_id_fits_its_services_shape() {
        assert!(fits_voice_id(GRADIUM_SERVICE, "NoJdNY6JTz-VJLwz"));
        assert!(fits_voice_id(GRADIUM_SERVICE, "-_aUUFZaJ0CT1gks"));
        assert!(!fits_voice_id(HEYGEN_SERVICE, "NoJdNY6JTz-VJLwz"));
        assert!(fits_voice_id(
            HEYGEN_SERVICE,
            "83548de556df48ba8c09c42a57c51d85"
        ));
        for bad in ["", "../x", "a b", "a/b", "voice\u{e9}"] {
            assert!(!fits_voice_id(GRADIUM_SERVICE, bad), "{bad:?}");
        }
        assert!(!fits_voice_id(GRADIUM_SERVICE, &"x".repeat(65)));
        assert!(fits_voice_id(GRADIUM_SERVICE, &"x".repeat(64)));
    }
}
