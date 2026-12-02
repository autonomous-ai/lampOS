//! The second route's services over one hop (`LAMP_VOICE_ONE_HOP=on`, the
//! wire in [`net::one_hop`]): each voice line opens one socket to the relay,
//! which hears it; once the lamp answers the line, the same socket carries
//! the chat's rounds and the answer's speech. Everything else is the
//! route's own services, unchanged: a written turn, a line whose socket
//! failed to open, a round that does not follow the last, a fixed line or a
//! piece whose words are not the relay's go as before.
//!
//! Which line a turn is: a line's socket waits under its request once its
//! words are back, and [`Services::open_speech_ahead`], which the answer
//! calls before its chat, takes it for that request. Its rounds are the
//! chat calls made from the same task after that, each following the last
//! one's messages; anything else asks the chat as before. Nothing ever
//! waits for the socket that would not have waited for the services: a
//! socket that ends before a round's answer began asks that round as
//! before, and a piece whose audio from the relay is not there in time is
//! said as before.
use super::net::{
    self, ChatEvent, Message,
    one_hop::{Answered, FIRST_AUDIO_WITHIN, Hop, NotBegun, PieceAudio},
};
use super::second_try::ChatTold;
use super::services::{Listener, Net, Services, heard_in};
use super::worker::{RouteFlags, relay_routable};
use crate::second_config::{SecondConfig, TtsProvider};
use crate::turn_language::TurnLanguage;
use futures_util::{
    StreamExt,
    future::BoxFuture,
    stream::{self, BoxStream},
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

/// What a line's socket needs of the route's services
/// ([`Net::one_hop_parts`]).
pub(crate) struct Parts {
    /// The listening's base and key: the socket is under the one and signed
    /// with the other, as the listening socket is.
    pub base_url: String,
    pub key: String,
    /// The listening's configuration, for its query.
    pub config: Arc<SecondConfig>,
    /// The chat whose requests the relay is given.
    pub chat: Arc<net::Chat>,
    /// The voice's id and model.
    pub voice: (String, String),
}

/// How long a line's socket waits for its answer once its words are back:
/// a turn's checks take far less.
const PARKED_FOR: Duration = Duration::from_secs(15);
/// The most lines' sockets waiting at once.
const MOST_PARKED: usize = 2;
/// The most turns answered over their sockets at once.
const MOST_TURNS: usize = 3;
/// How long a line's socket may take to open before the line listens as
/// before: the listening's own socket is the fallback, and a line whose
/// listener is not open yet holds its sound meanwhile.
const OPEN_WITHIN: Duration = Duration::from_secs(3);
/// How long no line's socket is opened after the relay refused one.
const REFUSED_FOR: Duration = Duration::from_secs(600);

/// Whether the route can go over one hop, and why not: the switch, and the
/// chat, the voice and the listening all at the relay with its key, as its
/// near addresses may take them (`relay_routable`), the voice ElevenLabs.
pub(crate) fn chosen(config: &SecondConfig, route: RouteFlags) -> Result<(), &'static str> {
    chosen_when(net::one_hop::on(), config, route)
}

/// [`chosen`], with the switch as `on`.
fn chosen_when(on: bool, config: &SecondConfig, route: RouteFlags) -> Result<(), &'static str> {
    if !on {
        return Err("off");
    }
    let routable = relay_routable(config, route, None);
    if !routable.chat {
        return Err("the chat is not DeepSeek at the relay with its key");
    }
    if !routable.listening {
        return Err("the listening is not the relay's with its key");
    }
    if !routable.speech
        || route.voice_provider(config.tts_provider) != Some(TtsProvider::ElevenLabs)
    {
        return Err("the voice is not ElevenLabs at the relay with its key");
    }
    Ok(())
}

/// The route's services, over one hop when `chosen` and its parts allow.
pub(crate) fn over(net: Net, chosen: Result<(), &'static str>) -> Arc<dyn Services> {
    match chosen {
        Ok(()) => {}
        Err("off") => return Arc::new(net),
        Err(why) => {
            eprintln!(
                "lamp-voice second: one hop is on, but {why}: every line goes as before (LAMP_VOICE_ONE_HOP)"
            );
            return Arc::new(net);
        }
    }
    let Some(parts) = net.one_hop_parts() else {
        eprintln!(
            "lamp-voice second: one hop is on, but a part the relay can't stand in for speaks or chats (the person's own key or voice, Gemini's voice, Phonon or Deepgram's own key): every line goes as before (LAMP_VOICE_ONE_HOP)"
        );
        return Arc::new(net);
    };
    let first_words = super::first_words_for(
        std::env::var(super::FIRST_WORDS_ENVIRONMENT)
            .ok()
            .as_deref(),
        false,
    )
    .unwrap_or(0);
    match OneHop::new(Arc::new(net), parts, first_words) {
        Ok(one) => {
            eprintln!(
                "lamp-voice second: each line has one socket to the relay, which hears it, asks the chat and makes the speech; anything else goes as before (LAMP_VOICE_ONE_HOP)"
            );
            Arc::new(one)
        }
        Err((net, error)) => {
            eprintln!(
                "lamp-voice second: one hop is on, but its socket's address can't be made ({error}): every line goes as before (LAMP_VOICE_ONE_HOP)"
            );
            net
        }
    }
}

/// Lines' sockets waiting for their answer, by request.
#[derive(Default)]
struct Parking(Mutex<Vec<(u64, Arc<Hop>, Instant)>>);

impl Parking {
    /// `request`'s line has its words: its socket waits for the answer, at
    /// most [`PARKED_FOR`], with at most [`MOST_PARKED`] others.
    fn park(self: &Arc<Self>, request: u64, hop: Arc<Hop>) {
        let Ok(mut parked) = self.0.lock() else {
            return;
        };
        parked.retain(|(_, hop, at)| at.elapsed() < PARKED_FOR && hop.alive());
        while parked.len() >= MOST_PARKED {
            parked.remove(0);
        }
        parked.push((request, hop, Instant::now()));
        drop(parked);
        let parking = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(PARKED_FOR).await;
            if let Some(parking) = parking.upgrade()
                && let Ok(mut parked) = parking.0.lock()
            {
                parked.retain(|(_, hop, at)| at.elapsed() < PARKED_FOR && hop.alive());
            }
        });
    }

    /// `request`'s line's socket, if it still waits.
    fn take(&self, request: u64) -> Option<Arc<Hop>> {
        let mut parked = self.0.lock().ok()?;
        let at = parked.iter().position(|(parked, ..)| *parked == request)?;
        let (_, hop, when) = parked.remove(at);
        (when.elapsed() < PARKED_FOR && hop.alive()).then_some(hop)
    }
}

/// A turn answered over its line's socket.
struct TurnHop {
    request: u64,
    /// The task that took it, the answer's: its chat calls are the turn's.
    task: Option<tokio::task::Id>,
    hop: Arc<Hop>,
    /// The last round's messages, once one went on the socket.
    asked: Option<Vec<Message>>,
    rounds: u32,
    tally: Arc<Tally>,
}

/// How a turn's pieces were said, for its journal line.
#[derive(Default)]
struct Tally {
    relays: AtomicU32,
    before: AtomicU32,
}

/// The route's services over one hop.
pub(crate) struct OneHop<S: Services> {
    inner: Arc<S>,
    url: reqwest::Url,
    key: String,
    config: Arc<SecondConfig>,
    chat: Arc<net::Chat>,
    voice: (String, String),
    first_words: usize,
    parked: Arc<Parking>,
    /// The turns answered over their lines' sockets, oldest first: more than
    /// one only while answers overlap (a reminder's beside a reply).
    turns: Mutex<Vec<TurnHop>>,
    /// Until when no line's socket is opened: the relay refused one (an
    /// older relay without it answers 404).
    refused: Arc<Mutex<Option<Instant>>>,
}

impl<S: Services> OneHop<S> {
    /// Over `inner`, with what its lines need (`parts`) and the words the
    /// answer's first piece waits for (`first_words`, 0: a clause or a
    /// sentence); `inner` back when the socket's address can't be made.
    #[allow(clippy::result_large_err)]
    pub(crate) fn new(
        inner: Arc<S>,
        parts: Parts,
        first_words: usize,
    ) -> std::result::Result<Self, (Arc<S>, net::Error)> {
        let url = match net::one_hop::url(&parts.base_url) {
            Ok(url) => url,
            Err(error) => return Err((inner, error)),
        };
        Ok(Self {
            inner,
            url,
            key: parts.key,
            config: parts.config,
            chat: parts.chat,
            voice: parts.voice,
            first_words,
            parked: Arc::default(),
            turns: Mutex::default(),
            refused: Arc::default(),
        })
    }

    /// The chat as before: as `told` says, saying how far it gets to `watch`.
    fn before(
        inner: &Arc<S>,
        messages: Vec<Message>,
        told: ChatTold,
        watch: Option<net::Watch>,
    ) -> BoxStream<'static, net::Result<ChatEvent>> {
        match (told, watch) {
            (told, Some(watch)) => inner.chat_watched(messages, told, watch),
            (ChatTold::Every, None) => inner.chat(messages),
            (ChatTold::Only(only), None) => inner.chat_only(messages, only),
            (ChatTold::Without(without), None) => inner.chat_without(messages, without),
        }
    }

    /// A chat call: the turn's next round on its socket when it is one,
    /// else as before.
    fn chat_on(
        &self,
        messages: Vec<Message>,
        told: ChatTold,
        watch: Option<net::Watch>,
    ) -> BoxStream<'static, net::Result<ChatEvent>> {
        let (only, without): (Option<&[&str]>, &[&str]) = match told {
            ChatTold::Every => (None, &[]),
            ChatTold::Only(only) => (Some(only), &[]),
            ChatTold::Without(without) => (None, without),
        };
        let Some((round, hop, numbered, body)) = self.round(&messages, only, without) else {
            return Self::before(&self.inner, messages, told, watch);
        };
        let inner = self.inner.clone();
        let model = self.chat.model().to_owned();
        stream::once(async move {
            match net::one_hop::answer(round, hop, numbered, &body, &model, watch.as_ref()).await {
                Answered::Events(events) => events,
                Answered::Refused(error) => stream::once(async move { Err(error) }).boxed(),
                Answered::Ended => {
                    eprintln!(
                        "lamp-voice second: request {} one hop chat round {}: the socket ended before its answer began; it is asked as before",
                        numbered.0, numbered.1
                    );
                    Self::before(&inner, messages, told, watch)
                }
            }
        })
        .flatten()
        .boxed()
    }

    /// `messages` asked on the turn's socket, when they are its next round:
    /// the round, its socket, its request and number, and its body.
    #[allow(clippy::type_complexity)]
    fn round(
        &self,
        messages: &[Message],
        only: Option<&[&str]>,
        without: &[&str],
    ) -> Option<(net::one_hop::Round, Arc<Hop>, (u64, u32), serde_json::Value)> {
        let mut turns = self.turns.lock().ok()?;
        // The turn its answer's task took; none for any other task.
        let task = tokio::task::try_id();
        let turn = turns.iter_mut().find(|turn| turn.task == task)?;
        if !turn.hop.alive() {
            return None;
        }
        let body = self.chat.body_for(messages, only, without);
        let round = match &turn.asked {
            None => turn
                .hop
                .go(turn.request, &body, Some(&self.voice), self.first_words),
            // A round after calls carries the last one's messages first; any
            // other chat of the task (a judgement, a summary) goes as before.
            Some(asked) if messages.starts_with(asked) => turn.hop.tool_result(&body),
            Some(_) => return None,
        };
        match round {
            Ok(round) => {
                turn.asked = Some(messages.to_vec());
                turn.rounds += 1;
                Some((round, turn.hop.clone(), (turn.request, turn.rounds), body))
            }
            Err(error) => {
                eprintln!(
                    "lamp-voice second: request {} one hop: a round could not be asked on the socket ({error}); it is asked as before",
                    turn.request
                );
                None
            }
        }
    }
}

/// The most of a line's sound held for hearing it again (60 s at 16 kHz).
const HELD_SAMPLES: usize = 60 * 16_000;
/// The blocks a line's held sound is heard again in: 300 ms each, so a long
/// line fits the listening's queue.
const HELD_BLOCK: usize = 4_800;

/// A line heard on its socket ([`Hop::line`]): the route's own stream, its
/// socket waiting for the answer once the words are back. Its sound is held
/// too: should the socket end during the line, the route's own listening
/// hears it again at the line's end, so the line is never lost to the
/// socket.
struct Line<S: Services> {
    stt: net::SttStream,
    hop: Arc<Hop>,
    parked: Arc<Parking>,
    held: Mutex<Vec<i16>>,
    inner: Arc<S>,
    language: Option<TurnLanguage>,
}

impl<S: Services> Listener for Line<S> {
    fn send(&self, samples: &[i16]) -> net::Result<()> {
        if let Ok(mut held) = self.held.lock()
            && held.len() + samples.len() <= HELD_SAMPLES
        {
            held.extend_from_slice(samples);
        }
        match self.stt.send(samples) {
            // The socket ended: the line is heard again at its end.
            Err(_) if !self.hop.alive() => Ok(()),
            sent => sent,
        }
    }

    fn finish(self: Box<Self>, request: u64) -> BoxFuture<'static, net::Result<String>> {
        let Line {
            stt,
            hop,
            parked,
            held,
            inner,
            language,
        } = *self;
        Box::pin(async move {
            let words = stt.finish(request).await;
            if hop.alive() {
                let words = words?;
                parked.park(request, hop);
                return Ok(words);
            }
            eprintln!(
                "lamp-voice second: request {request} one hop: the socket ended during the line ({}); its sound is heard again as before",
                hop.ended().unwrap_or("ended")
            );
            let again = inner.listen_in(language).await?;
            let held = held.into_inner().unwrap_or_default();
            for block in held.chunks(HELD_BLOCK) {
                again.send(block)?;
            }
            again.finish(request).await
        })
    }

    fn early(&mut self) -> Option<mpsc::UnboundedReceiver<net::Early>> {
        self.stt.take_early()
    }

    fn said(&mut self) -> Option<mpsc::UnboundedReceiver<String>> {
        self.stt.take_words()
    }

    fn open(&self) -> bool {
        self.stt.still_open() && self.hop.alive()
    }

    fn flush(&self) -> net::Result<()> {
        self.stt.paused()
    }
}

/// A line's socket and its stream, opened as the route's own listening
/// would be asked for `config`.
async fn line_on(
    url: &reqwest::Url,
    key: &str,
    config: &SecondConfig,
    fillers: bool,
) -> net::Result<(Arc<Hop>, net::SttStream)> {
    let (query, on_flux) = net::listening(config, fillers)?;
    let hop = Hop::open(url, key, &query).await?;
    let stt = hop.line(on_flux).await?;
    Ok((Arc::new(hop), stt))
}

/// A piece said in the relay's speech: its first audio within
/// [`FIRST_AUDIO_WITHIN`], else said as before.
async fn relay_piece<S: Services>(
    mut audio: PieceAudio,
    inner: Arc<S>,
    text: String,
    turn: net::Turn,
    tally: Arc<Tally>,
) -> BoxStream<'static, net::Result<Vec<i16>>> {
    let asked = Instant::now();
    let why = match tokio::time::timeout(FIRST_AUDIO_WITHIN, audio.next()).await {
        Ok(Ok(Some(first))) => {
            let piece = tally.relays.fetch_add(1, Ordering::Relaxed) + 1;
            eprintln!(
                "lamp-voice second: request {} one hop piece {piece}: the relay's speech, its first audio {} ms after it was asked, {} ms after the words",
                turn.request,
                asked.elapsed().as_millis(),
                turn.heard_at.elapsed().as_millis()
            );
            // Counted for the day as a piece over HTTP is (#7347).
            crate::day_tally::spoken(&text);
            let rest = stream::once(async move { Ok::<_, net::Error>(first) })
                .chain(audio.into_stream())
                .boxed();
            return packets(net::TtsStream::carried(rest));
        }
        Err(_) => "no audio in time",
        Ok(Err(NotBegun::Refused(_))) => "the relay could not make it",
        Ok(Err(NotBegun::Ended)) => "the socket ended",
        Ok(Err(NotBegun::Empty) | Ok(None)) => "no audio",
    };
    tally.before.fetch_add(1, Ordering::Relaxed);
    eprintln!(
        "lamp-voice second: request {} one hop piece: said as before ({why})",
        turn.request
    );
    inner.speak_for(text, turn)
}

/// A voice's stream as packets.
fn packets(speech: net::TtsStream) -> BoxStream<'static, net::Result<Vec<i16>>> {
    stream::try_unfold(speech, |mut speech| async move {
        Ok(speech.next().await?.map(|packet| (packet, speech)))
    })
    .boxed()
}

impl<S: Services> Services for OneHop<S> {
    fn listen(&self) -> BoxFuture<'static, net::Result<Box<dyn Listener>>> {
        self.listen_in(None)
    }

    fn listen_in(
        &self,
        language: Option<TurnLanguage>,
    ) -> BoxFuture<'static, net::Result<Box<dyn Listener>>> {
        let config = heard_in(&self.config, language);
        // A line ending on "um" waits only if the service keeps it, as the
        // route's own listening asks (`LAMP_SECOND_UNFINISHED_WAIT`).
        let fillers = crate::unfinished_words::on();
        let (url, key) = (self.url.clone(), self.key.clone());
        let (inner, parked) = (self.inner.clone(), self.parked.clone());
        let refused = self.refused.clone();
        Box::pin(async move {
            // A relay that refused the socket is not asked again for a
            // while: each line would pay the refusal before it listens.
            if refused
                .lock()
                .is_ok_and(|until| until.is_some_and(|until| Instant::now() < until))
            {
                return inner.listen_in(language).await;
            }
            let opened = tokio::time::timeout(OPEN_WITHIN, line_on(&url, &key, &config, fillers))
                .await
                .unwrap_or(Err(net::Error::Timeout("one-hop connect")));
            match opened {
                Ok((hop, stt)) => Ok(Box::new(Line {
                    stt,
                    hop,
                    parked,
                    held: Mutex::default(),
                    inner,
                    language,
                }) as Box<dyn Listener>),
                Err(error) => {
                    if let net::Error::Status(status @ 400..=499) = error
                        && let Ok(mut until) = refused.lock()
                    {
                        *until = Some(Instant::now() + REFUSED_FOR);
                        eprintln!(
                            "lamp-voice second: one hop: the relay refused its socket (HTTP {status}); lines listen as before for {} min",
                            REFUSED_FOR.as_secs() / 60
                        );
                    } else {
                        eprintln!(
                            "lamp-voice second: one hop: the relay's socket did not open ({error}); this line listens as before"
                        );
                    }
                    inner.listen_in(language).await
                }
            }
        })
    }

    fn chat(&self, messages: Vec<Message>) -> BoxStream<'static, net::Result<ChatEvent>> {
        self.chat_on(messages, ChatTold::Every, None)
    }

    fn chat_only(
        &self,
        messages: Vec<Message>,
        only: &'static [&'static str],
    ) -> BoxStream<'static, net::Result<ChatEvent>> {
        self.chat_on(messages, ChatTold::Only(only), None)
    }

    fn chat_without(
        &self,
        messages: Vec<Message>,
        without: &'static [&'static str],
    ) -> BoxStream<'static, net::Result<ChatEvent>> {
        self.chat_on(messages, ChatTold::Without(without), None)
    }

    fn chat_watched(
        &self,
        messages: Vec<Message>,
        told: ChatTold,
        watch: net::Watch,
    ) -> BoxStream<'static, net::Result<ChatEvent>> {
        self.chat_on(messages, told, Some(watch))
    }

    fn chat_second_try(
        &self,
        messages: Vec<Message>,
        told: ChatTold,
        watch: net::Watch,
    ) -> Option<BoxStream<'static, net::Result<ChatEvent>>> {
        // On a connection of its own, as before: never the socket that may
        // have held the first try.
        self.inner.chat_second_try(messages, told, watch)
    }

    fn declares(&self, messages: &[Message], without: &[&str], name: &str) -> Option<bool> {
        self.inner.declares(messages, without, name)
    }

    fn forced(&self, messages: &[Message], without: &[&str]) -> Option<Option<&'static str>> {
        self.inner.forced(messages, without)
    }

    fn measured(&self, messages: &[Message], told: ChatTold) -> Option<(usize, usize)> {
        self.inner.measured(messages, told)
    }

    fn speak(&self, text: String) -> BoxStream<'static, net::Result<Vec<i16>>> {
        self.inner.speak(text)
    }

    fn speak_for(
        &self,
        text: String,
        turn: net::Turn,
    ) -> BoxStream<'static, net::Result<Vec<i16>>> {
        let found = self.turns.lock().ok().and_then(|turns| {
            let held = turns.iter().find(|held| held.request == turn.request)?;
            Some((held.hop.piece(&text), held.tally.clone()))
        });
        match found {
            Some((Some(audio), tally)) => {
                let inner = self.inner.clone();
                stream::once(relay_piece(audio, inner, text, turn, tally))
                    .flatten()
                    .boxed()
            }
            // Not the relay's words (a fixed line, a cue, words the lamp
            // reshaped): said as before.
            Some((None, tally)) => {
                tally.before.fetch_add(1, Ordering::Relaxed);
                self.inner.speak_for(text, turn)
            }
            None => self.inner.speak_for(text, turn),
        }
    }

    fn spoken(&self, request: u64) {
        let ended = self.turns.lock().ok().and_then(|mut turns| {
            let at = turns.iter().position(|held| held.request == request)?;
            Some(turns.remove(at))
        });
        if let Some(ended) = ended {
            ended.hop.cancel();
            eprintln!(
                "lamp-voice second: request {request} one hop: {} chat round(s) on the socket; {} piece(s) in the relay's speech, {} as before",
                ended.rounds,
                ended.tally.relays.load(Ordering::Relaxed),
                ended.tally.before.load(Ordering::Relaxed)
            );
        }
        self.inner.spoken(request);
    }

    fn sees(&self) -> bool {
        self.inner.sees()
    }

    fn warm(&self) -> BoxFuture<'static, ()> {
        // The route's own connections stay warm: anything the socket
        // can't carry goes on them.
        self.inner.warm()
    }

    fn open_speech_ahead(&self, request: u64) {
        let claimed = self.parked.take(request);
        let answered = claimed.is_some();
        if let Some(hop) = claimed
            && let Ok(mut turns) = self.turns.lock()
        {
            // A turn's own socket ends with it (`spoken`); one whose socket
            // ended, or past the few that overlap, is let go now.
            turns.retain(|held| held.request != request && held.hop.alive());
            while turns.len() >= MOST_TURNS {
                let oldest = turns.remove(0);
                oldest.hop.cancel();
            }
            turns.push(TurnHop {
                request,
                task: tokio::task::try_id(),
                hop,
                asked: None,
                rounds: 0,
                tally: Arc::default(),
            });
        }
        if answered {
            eprintln!(
                "lamp-voice second: request {request} one hop: the line's socket answers it, its chat and speech at the relay"
            );
        } else {
            eprintln!(
                "lamp-voice second: request {request} one hop: no line's socket for it; it is answered as before"
            );
            self.inner.open_speech_ahead(request);
        }
    }

    fn turn_begins(&self) {
        self.inner.turn_begins();
    }

    fn link_back(&self) {
        self.inner.link_back();
    }
}

#[cfg(test)]
mod tests;
