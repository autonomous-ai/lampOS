//! Speech from a person's own Gradium or HeyGen voice: one request a
//! sentence or first clause, as the route asks any voice, `POST` to the
//! service's own speech address with the key in its header and the request
//! body `lamp_msgs::own_voice` gives (the keys helper's check asks the same
//! one). The answer is raw 16-bit mono PCM at 24 kHz, the rate the voice
//! plays, streamed as it is made and handed on in packets as it arrives.
//! Neither service takes streamed text in: one request per sentence
//! (Gradium's TTS POST page and HeyGen's text to speech page, read 18 Dec
//! 2026).
use super::{
    Error, Result, chunk, http_client, post_reading_the_key,
    tts::{Packets, without_tags},
};
use crate::second_config::PcmProvider;
use std::collections::VecDeque;

/// The header Gradium's key goes in.
const GRADIUM_KEY_HEADER: &str = "x-api-key";
/// The header HeyGen's key goes in.
const HEYGEN_KEY_HEADER: &str = "x-api-key";

/// The person's own Gradium or HeyGen voice.
pub struct PcmTts {
    client: reqwest::Client,
    provider: PcmProvider,
    url: String,
    key: String,
    voice: String,
}

impl PcmTts {
    /// `voice` is the service's voice ID. The key is sent to `base_url`
    /// alone, which on a lamp is the service's own API
    /// ([`PcmProvider::base_url`]); a test's local server stands in for it.
    pub fn persons(provider: PcmProvider, base_url: &str, key: &str, voice: &str) -> Result<Self> {
        if !lamp_msgs::own_voice::fits_voice_id(provider.id(), voice) {
            return Err(Error::Url);
        }
        Ok(Self {
            client: http_client()?,
            provider,
            url: match provider {
                PcmProvider::Gradium => lamp_msgs::own_voice::gradium_speech(base_url),
                PcmProvider::HeyGen => lamp_msgs::own_voice::heygen_speech(base_url),
            },
            key: key.to_owned(),
            voice: voice.to_owned(),
        })
    }

    /// The service's name, as the journal and the one notice say it.
    pub fn name(&self) -> &'static str {
        self.provider.name()
    }

    /// Whether `text` has anything to say: text in `[...]` is not spoken,
    /// as for the other voices.
    pub fn speaks(text: &str) -> bool {
        !without_tags(text).trim().is_empty()
    }

    /// The request body for `text`, or `None` when nothing would be said.
    pub(crate) fn body(&self, text: &str) -> Option<serde_json::Value> {
        let spoken = without_tags(text);
        let spoken = spoken.trim();
        (!spoken.is_empty()).then(|| match self.provider {
            PcmProvider::Gradium => lamp_msgs::own_voice::gradium_body(&self.voice, spoken),
            PcmProvider::HeyGen => lamp_msgs::own_voice::heygen_body(&self.voice, spoken),
        })
    }

    /// Start speaking `text`; its samples come from the stream as they
    /// arrive. Dropping the stream stops the download.
    pub async fn speak(&self, text: &str) -> Result<PcmSpeech> {
        let Some(body) = self.body(text) else {
            return Ok(PcmSpeech::default());
        };
        // Counted for the day, with LAMP_VOICE_DAY_TALLY=on (#7347).
        crate::day_tally::spoken(text);
        let header = match self.provider {
            PcmProvider::Gradium => GRADIUM_KEY_HEADER,
            PcmProvider::HeyGen => HEYGEN_KEY_HEADER,
        };
        let response =
            post_reading_the_key(&self.client, &self.url, (header, &self.key), &body, false)
                .await?;
        accepted_audio(self.provider, &response)?;
        Ok(PcmSpeech {
            response: Some(response),
            ..PcmSpeech::default()
        })
    }
}

/// Whether the answer's head says the audio is what the voice plays: a body
/// that says it is JSON or text is not audio, and HeyGen names its rate and
/// channels in `X-Audio-Sample-Rate` and `X-Audio-Channels`, either of which
/// other than 24 kHz mono is refused, never played at the wrong speed.
fn accepted_audio(provider: PcmProvider, response: &reqwest::Response) -> Result<()> {
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(|value| value.trim().to_ascii_lowercase())
    };
    let kind = header("content-type").unwrap_or_default();
    let wrong_rate = provider == PcmProvider::HeyGen
        && header("x-audio-sample-rate")
            .is_some_and(|rate| rate != lamp_msgs::own_voice::HEYGEN_SAMPLE_RATE.to_string());
    let wrong_channels =
        provider == PcmProvider::HeyGen && header("x-audio-channels").is_some_and(|n| n != "1");
    if kind.contains("json") || kind.starts_with("text/") || wrong_rate || wrong_channels {
        eprintln!(
            "lamp-voice second: {}'s speech came as {:?}, not 24 kHz 16-bit mono PCM",
            provider.name(),
            kind.chars().take(60).collect::<String>()
        );
        return Err(Error::Protocol("speech audio format"));
    }
    Ok(())
}

#[derive(Default)]
pub struct PcmSpeech {
    response: Option<reqwest::Response>,
    packets: Packets,
    ready: VecDeque<Vec<i16>>,
}

impl PcmSpeech {
    /// The next packet of at most [`super::PACKET_SAMPLES`]; `None` at the
    /// end. Played at its own level, as Gemini's own voice is.
    pub async fn next(&mut self) -> Result<Option<Vec<i16>>> {
        loop {
            if let Some(packet) = self.ready.pop_front() {
                return Ok(Some(packet));
            }
            let Some(response) = &mut self.response else {
                return Ok(None);
            };
            match chunk(response).await? {
                Some(bytes) => self.ready.extend(self.packets.push(&bytes)),
                None => {
                    self.response = None;
                    self.ready.extend(self.packets.finish());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn gradium(base: &str) -> PcmTts {
        PcmTts::persons(PcmProvider::Gradium, base, "gd-key", "NoJdNY6JTz-VJLwz").unwrap()
    }

    fn heygen(base: &str) -> PcmTts {
        PcmTts::persons(
            PcmProvider::HeyGen,
            base,
            "hg-key",
            "83548de556df48ba8c09c42a57c51d85",
        )
        .unwrap()
    }

    /// One request read whole (its head and as much body as `Content-Length`
    /// says), then `reply` written and the connection closed.
    async fn serve_once(reply: Vec<u8>) -> (String, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let n = socket.read(&mut buffer).await.unwrap();
                request.extend_from_slice(&buffer[..n]);
                let text = String::from_utf8_lossy(&request).into_owned();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let length = head
                        .to_ascii_lowercase()
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length: ")?.trim().parse().ok())
                        .unwrap_or(0usize);
                    if body.len() >= length {
                        break;
                    }
                }
            }
            socket.write_all(&reply).await.unwrap();
            String::from_utf8(request).unwrap()
        });
        (format!("http://{address}"), server)
    }

    fn pcm_reply(extra_headers: &str, samples: &[i16]) -> Vec<u8> {
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut reply = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: audio/pcm\r\n{extra_headers}content-length: {}\r\nconnection: close\r\n\r\n",
            bytes.len()
        )
        .into_bytes();
        reply.extend(bytes);
        reply
    }

    async fn all(mut speech: PcmSpeech) -> Result<Vec<Vec<i16>>> {
        let mut packets = Vec::new();
        while let Some(packet) = speech.next().await? {
            packets.push(packet);
        }
        Ok(packets)
    }

    #[test]
    fn a_voice_id_that_is_not_the_services_shape_is_refused() {
        assert!(PcmTts::persons(PcmProvider::Gradium, "https://x.invalid", "k", "../x").is_err());
        assert!(PcmTts::persons(PcmProvider::HeyGen, "https://x.invalid", "k", "a-b").is_err());
        assert!(PcmTts::persons(PcmProvider::Gradium, "https://x.invalid", "k", "a-b_c").is_ok());
        assert!(!PcmTts::speaks("[sigh]"));
        assert!(PcmTts::speaks("Hi."));
        assert_eq!(gradium("https://x.invalid").body(" [sigh] "), None);
    }

    /// Gradium: a sentence is one `POST /speech/tts`, the key in `x-api-key`,
    /// the voice, raw 24 kHz audio and only the audio asked for; tags are not
    /// spoken. The samples come out whole, in packets, the rest last.
    #[tokio::test]
    async fn gradium_speech_is_asked_as_documented_and_read_in_packets() {
        let samples: Vec<i16> = (0..1_500).map(|i| i as i16).collect();
        let (base, server) = serve_once(pcm_reply("", &samples)).await;
        let tts = gradium(&format!("{base}/api"));
        let packets = all(tts.speak("Hello [laughs] there.").await.unwrap())
            .await
            .unwrap();
        assert_eq!(
            packets.iter().map(Vec::len).collect::<Vec<_>>(),
            [960, 540],
            "whole packets of 40 ms, the rest last"
        );
        assert_eq!(packets.concat(), samples);
        let request = server.await.unwrap();
        let lower = request.to_lowercase();
        assert!(
            lower.starts_with("post /api/speech/tts http/1.1"),
            "{request}"
        );
        assert!(lower.contains("x-api-key: gd-key"), "{request}");
        assert!(!lower.contains("authorization"), "{request}");
        let body: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "text": "Hello  there.",
                "voice_id": "NoJdNY6JTz-VJLwz",
                "output_format": "pcm_24000",
                "only_audio": true,
            })
        );
    }

    /// HeyGen: one `POST /v3/models/audio/tts/stream`, the key in
    /// `X-Api-Key`, the voice, the paid model and raw PCM at 24 kHz as an
    /// `output_format` object; no language is sent. An odd byte between
    /// chunks is kept for the next.
    #[tokio::test]
    async fn heygen_speech_is_asked_as_documented_and_read_in_packets() {
        let samples: Vec<i16> = (0..1_100).map(|i| (i as i16).wrapping_mul(3)).collect();
        let (base, server) = serve_once(pcm_reply(
            "x-audio-sample-rate: 24000\r\nx-audio-channels: 1\r\n",
            &samples,
        ))
        .await;
        let packets = all(heygen(&base).speak("Hello there.").await.unwrap())
            .await
            .unwrap();
        assert_eq!(packets.concat(), samples);
        let request = server.await.unwrap();
        let lower = request.to_lowercase();
        assert!(
            lower.starts_with("post /v3/models/audio/tts/stream http/1.1"),
            "{request}"
        );
        assert!(lower.contains("x-api-key: hg-key"), "{request}");
        assert!(!lower.contains("authorization"), "{request}");
        let body: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "model": "heygen-voice-1",
                "voice_id": "83548de556df48ba8c09c42a57c51d85",
                "text": "Hello there.",
                "output_format": {"encoding": "pcm", "sample_rate_hertz": 24_000},
            })
        );
    }

    /// Audio HeyGen says is at another rate, or not mono, is refused before
    /// a sample is played, so it is never heard at the wrong speed; so is a
    /// JSON answer to an audio request. A 200 with no rate named is taken as
    /// the 24 kHz asked for.
    #[tokio::test]
    async fn audio_at_another_rate_or_a_json_answer_is_refused() {
        for (headers, kind) in [
            ("x-audio-sample-rate: 44100\r\n", "audio/pcm"),
            ("x-audio-channels: 2\r\n", "audio/pcm"),
            ("", "application/json"),
            ("", "text/event-stream"),
        ] {
            let mut reply = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: {kind}\r\n{headers}content-length: 4\r\nconnection: close\r\n\r\n"
            )
            .into_bytes();
            reply.extend([1, 0, 2, 0]);
            let (base, server) = serve_once(reply).await;
            assert_eq!(
                heygen(&base).speak("Hi.").await.err(),
                Some(Error::Protocol("speech audio format")),
                "{headers}{kind}"
            );
            server.await.unwrap();
        }
        let (base, server) = serve_once(pcm_reply("", &[7; 10])).await;
        let packets = all(heygen(&base).speak("Hi.").await.unwrap())
            .await
            .unwrap();
        assert_eq!(packets.concat(), [7; 10]);
        server.await.unwrap();
    }

    /// 401 and 403 reach the caller as statuses it reads as the key refused;
    /// 400, 402 and 429 are plain statuses, a failure it asks again and then
    /// gives way on.
    #[tokio::test]
    async fn a_refusal_or_a_limit_is_its_plain_status() {
        for status in [400u16, 401, 402, 403, 429] {
            let reply = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{{}}"
            );
            let (base, server) = serve_once(reply.into_bytes()).await;
            assert_eq!(
                gradium(&base).speak("Hi.").await.err(),
                Some(Error::Status(status)),
                "{status}"
            );
            server.await.unwrap();
        }
    }

    /// Nothing is asked of a service for a sentence that is only tags.
    #[tokio::test]
    async fn a_sentence_of_tags_alone_asks_nothing() {
        let tts = heygen("http://127.0.0.1:9");
        assert!(
            all(tts.speak("[sigh]").await.unwrap())
                .await
                .unwrap()
                .is_empty()
        );
    }
}
