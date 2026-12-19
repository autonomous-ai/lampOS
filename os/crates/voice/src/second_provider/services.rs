//! The seam between the engine and the network: the three services as the
//! engine uses them, with [`Net`] wrapping the real clients.
use super::ChatTold;
use super::net::{
    self, Chat, ChatEvent, GeminiTts, Message, PcmTts, SttStream, Tts,
    routes::{self, Routes},
};
use crate::second_config::{OwnChat, SecondConfig, Stt};
use futures_util::{
    StreamExt, TryStreamExt,
    future::BoxFuture,
    stream::{self, BoxStream},
};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

/// Speech-to-text, a chat model and text-to-speech.
pub trait Services: Send + Sync + 'static {
    /// Whether this worker uses the dedicated local mind for this conversation.
    fn agent_route(&self) -> bool {
        false
    }

    /// A single admitted turn. Never retry a potentially side-effecting request.
    fn agent_chat(&self, _words: String) -> BoxStream<'static, net::Result<ChatEvent>> {
        handed_on(Err(net::Error::Protocol("no agent route")))
    }

    /// Open speech-to-text for one utterance.
    fn listen(&self) -> BoxFuture<'static, net::Result<Box<dyn Listener>>>;
    /// The answer to `messages`, as it is written; a failure to connect is
    /// the stream's first item.
    fn chat(&self, messages: Vec<Message>) -> BoxStream<'static, net::Result<ChatEvent>>;
    /// [`Self::chat`], told only the lamp's functions named in `only`, for
    /// a held line's calls done though its answer is held
    /// ([`crate::attention::DONE_THOUGH_HELD`]); never narrowed further.
    /// None, from services that cannot.
    fn chat_only(
        &self,
        messages: Vec<Message>,
        only: &'static [&'static str],
    ) -> BoxStream<'static, net::Result<ChatEvent>> {
        let _ = (messages, only);
        stream::iter([Err(net::Error::Protocol(
            "no chat told only some functions",
        ))])
        .boxed()
    }
    /// [`Self::chat`], never declaring the functions named in `without`: a
    /// line held only by a known face's gap is answered from the
    /// conversation as it stood, without memory's reads (#2265's follow-up).
    /// Services that can't leave them out chat as [`Self::chat`]: they
    /// declare no functions at all (only [`Net`] does, and it leaves them
    /// out). A `stay_quiet` called on a turn that is no moment ends nothing
    /// whoever offered it (`second_provider::moment::quiet_call`, #10683).
    fn chat_without(
        &self,
        messages: Vec<Message>,
        without: &'static [&'static str],
    ) -> BoxStream<'static, net::Result<ChatEvent>> {
        let _ = without;
        self.chat(messages)
    }
    /// Whether a chat on `messages`, told without the functions named in
    /// `without`, declares the function `name` ([`Self::chat_without`]), for
    /// a turn's journal line (`PAI_MEMORY_REPLACES`, #2510). None, from
    /// services that cannot say.
    fn declares(&self, messages: &[Message], without: &[&str], name: &str) -> Option<bool> {
        let _ = (messages, without, name);
        None
    }
    /// The function a chat on `messages`, told without `without`, must call
    /// ([`net::Chat::forced`]), for round 1's journal line (#8022): inside,
    /// none when nothing is forced. None, from services that cannot say.
    fn forced(&self, messages: &[Message], without: &[&str]) -> Option<Option<&'static str>> {
        let _ = (messages, without);
        None
    }
    /// A chat request's bytes and tool count on `messages`, told as `told`
    /// says, as it would be sent now, for a debug journal block
    /// (`PAI_CUT_IN_PROMPT_LOG`, #6218). None, from services that cannot say.
    fn measured(&self, messages: &[Message], told: ChatTold) -> Option<(usize, usize)> {
        let _ = (messages, told);
        None
    }
    /// `text` spoken, as 24 kHz mono packets; dropping it stops the download.
    fn speak(&self, text: String) -> BoxStream<'static, net::Result<Vec<i16>>>;
    /// As [`Services::speak`], a piece of `turn`'s answer, which the voice
    /// may journal ([`net::Tts::speak_for`]).
    fn speak_for(
        &self,
        text: String,
        turn: net::Turn,
    ) -> BoxStream<'static, net::Result<Vec<i16>>> {
        let _ = turn;
        self.speak(text)
    }
    /// `request`'s turn is over: the voice's line on its pieces, if it
    /// keeps one ([`net::Tts::told`]).
    fn spoken(&self, request: u64) {
        let _ = request;
    }
    /// Whether the chat model takes a look's picture; one that does not is
    /// told it saw nothing ([`crate::speak_up::NO_LOOK_NOTE`]).
    fn sees(&self) -> bool {
        true
    }
    /// Make ready to speak as a line begins: nothing, unless a voice keeps
    /// a connection to open ahead ([`GeminiTts::warm`], [`Tts::warm`]).
    fn warm(&self) -> BoxFuture<'static, ()> {
        Box::pin(async {})
    }
    /// `request`'s answer begins: nothing, unless its voice opens a speech
    /// socket for it ahead of its first piece ([`Tts::open_ahead`],
    /// the speech socket).
    fn open_speech_ahead(&self, request: u64) {
        let _ = request;
    }
    /// A turn begins: what its chat and speech use is settled now, and kept
    /// to its end (the relay's near addresses, #2882); nothing for services that
    /// route nothing.
    fn turn_begins(&self) {}
    /// A service host answers again after the link was down: nothing,
    /// unless the relay's routes are asked again then ([`routes::Kept::ask_again`]).
    fn link_back(&self) {}
}

/// One open utterance.
pub trait Listener: Send {
    /// Queue 16 kHz mono samples; nothing waits.
    fn send(&self, samples: &[i16]) -> net::Result<()>;
    /// The final words; empty when nothing was heard.
    /// `request` names the turn in the journal.
    fn finish(self: Box<Self>, request: u64) -> BoxFuture<'static, net::Result<String>>;
    /// The final words of a read that is no request's line (a wake
    /// segment's second read, `PAI_NAME_WORDS`, #9697): no journal line
    /// of a request's end, and tallied as no request's.
    fn finish_aside(self: Box<Self>) -> BoxFuture<'static, net::Result<String>> {
        self.finish(0)
    }
    /// The words it has before they are final, for one taker; none from a
    /// listener that never has any.
    fn early(&mut self) -> Option<mpsc::UnboundedReceiver<net::Early>> {
        None
    }
    /// Each result's words as they come, interim and final, for one taker
    /// (`PAI_SECOND_UNFINISHED_WAIT`); none from a listener that never has
    /// any.
    fn said(&mut self) -> Option<mpsc::UnboundedReceiver<String>> {
        None
    }
    /// Beside each of [`Self::said`]'s results, sent just before it, whether
    /// it was final and where in the audio it ends, for one taker (#10046);
    /// none from a listener that does not tell.
    fn said_finals(&mut self) -> Option<mpsc::UnboundedReceiver<(bool, f64)>> {
        None
    }
    /// Whether it can still take a line: one kept ready whose socket has
    /// closed since cannot ([`crate::second_provider::Engine::keeping_a_listener_ready`]).
    fn open(&self) -> bool {
        true
    }
    /// Ask for the words so far and keep the line open, at a pause
    /// (`PAI_SECOND_EARLY_FINALIZE`); nothing for a listener that can't.
    fn flush(&self) -> net::Result<()> {
        Ok(())
    }
}

impl Listener for SttStream {
    fn open(&self) -> bool {
        SttStream::still_open(self)
    }
    fn send(&self, samples: &[i16]) -> net::Result<()> {
        SttStream::send(self, samples)
    }
    fn early(&mut self) -> Option<mpsc::UnboundedReceiver<net::Early>> {
        self.take_early()
    }
    fn said(&mut self) -> Option<mpsc::UnboundedReceiver<String>> {
        self.take_words()
    }
    fn said_finals(&mut self) -> Option<mpsc::UnboundedReceiver<(bool, f64)>> {
        self.take_finals()
    }
    fn flush(&self) -> net::Result<()> {
        SttStream::paused(self)
    }
    fn finish(self: Box<Self>, request: u64) -> BoxFuture<'static, net::Result<String>> {
        Box::pin(SttStream::finish(*self, request))
    }
    fn finish_aside(self: Box<Self>) -> BoxFuture<'static, net::Result<String>> {
        Box::pin(SttStream::finished(*self))
    }
}

/// The real services, from the route's configuration.
pub struct Net {
    config: Arc<SecondConfig>,
    chat: Arc<Chat>,
    agent: Option<net::AgentChat>,
    tts: Arc<Tts>,
    /// `PAI_SECOND_SPEECH=gemini`: Gemini's voice first, the configured
    /// one when it fails.
    gemini_tts: Option<Arc<GeminiTts>>,
    /// The person's own Gemini voice (`PAI_OWN_KEYS`, #8754): first for
    /// every piece, at Google's own API with their key, never the relay's;
    /// the lamp's one voice ([`Self::gemini_tts`] or the configured one)
    /// says what it can't, from its refusal or second failure on.
    own_gemini: Option<(Arc<GeminiTts>, Arc<net::OwnVoiceLost>)>,
    /// The person's own Gradium or HeyGen voice (`PAI_OWN_KEYS`): first for
    /// every piece, at the service's own API with their key, never the
    /// relay's; the lamp's one voice says what it can't, from its refusal or
    /// second failure on, as [`Self::own_gemini`]'s does.
    own_pcm: Option<(Arc<PcmTts>, Arc<net::OwnVoiceLost>)>,
    /// Phonon, the voice on the lamp (`own_phonon.voice`, #8754): first for
    /// every piece, at `pai-phonon`'s socket; the lamp's one voice says a
    /// piece it can't (not ready, stopped, failed).
    phonon: Option<Arc<net::PhononTts>>,
    declare: net::Declare,
    /// The chat's connection is opened as a line begins ([`Chat::warm`]):
    /// always on a lamp.
    warm_chat: bool,
    /// The configured voice's connection is opened as a line begins
    /// ([`Tts::warm`]): always on a lamp.
    warm_speech: bool,
    /// the speech socket: a speech socket is opened as each
    /// answer begins, for its first piece ([`Tts::open_ahead`]).
    speech_socket: bool,
    /// With the person's own DeepSeek key (`PAI_OWN_KEYS`, #2094): the
    /// relay's chat a request goes to when their endpoint refuses it (401,
    /// 403) before any answer, and what is told of each refusal.
    refused_to: Option<RefusedTo>,
    /// What [`Self::forcing`] gave the chat, for a near chat made later (#2882).
    force: Option<net::Force>,
    /// The relay's near addresses, for the services [`Routable`] lets them
    /// take (#2882): always on a lamp.
    near: Option<Arc<Near>>,
    /// The Gemini the route calls, for a near one made later (#2882): its
    /// key, and its chat's model or its voice's model and voice, as
    /// [`Self::chatting_with_gemini`] and [`Self::speaking_with_gemini`]
    /// were given them.
    gemini: GeminiParts,
}

/// [`Net::gemini`].
#[derive(Default)]
struct GeminiParts {
    key: Option<String>,
    chat_model: Option<String>,
    speech: Option<(String, String)>,
}

/// Which services the relay's near addresses may take (#2882): the voice
/// unit's own address for one, or a configuration that does not go through
/// the relay for it, wins.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Routable {
    pub chat: bool,
    pub speech: bool,
    pub listening: bool,
    /// The second route's own Gemini, its chat and its voice, never Live's.
    pub gemini: bool,
}

/// The relay's routes as the services use them: those last read, the
/// turn's (chat and speech keep theirs from [`Services::turn_begins`] to the
/// turn's end), and a client for each near address, made when first used
/// and kept while the address stays.
struct Near {
    routable: Routable,
    kept: Arc<routes::Kept>,
    /// Where the relay is asked ([`routes::url`]).
    url: String,
    /// The routes [`Services::turn_begins`] settled last, and how many
    /// times it has: a client taken for a turn carries that count, so a
    /// failure of an earlier turn's (a cue or down line still rendering
    /// after the next turn began) never clears a later one's (reviewer-two's
    /// P2 on #2919).
    turn: Mutex<(u64, Routes)>,
    chat: Mutex<Option<(String, Arc<Chat>)>>,
    tts: Mutex<Option<(String, Arc<Tts>)>>,
    hearing: Mutex<Option<(String, Arc<SecondConfig>)>>,
    gemini_chat: Mutex<Option<(String, Arc<Chat>)>>,
    gemini_tts: Mutex<Option<(String, Arc<GeminiTts>)>>,
}

/// A service the relay may route.
#[derive(Clone, Copy)]
enum Service {
    Chat,
    Speech,
    Gemini,
}

/// A near address taken for the turn [`Near::turn`] settled.
struct Taken {
    near: Arc<Near>,
    generation: u64,
    url: String,
}

impl Taken {
    /// `service` failed at its near address (`why`, [`routes::fallback_why`]):
    /// its own for the rest of the turn it was taken for, if that turn is
    /// still the latest; a later turn's routes stay as they are. The
    /// address is held until the routes are next read, so later turns don't
    /// try it again (El's P2 on #2919).
    fn fell(&self, service: Service, why: &str) {
        if let Ok(mut turn) = self.near.turn.lock()
            && turn.0 == self.generation
        {
            match service {
                Service::Chat => turn.1.chat = None,
                Service::Speech => turn.1.speech = None,
                Service::Gemini => turn.1.gemini = None,
            }
        }
        let name = service.name();
        self.near.kept.hold(name, &self.url);
        routes::fell_back(name, why);
    }
}

impl Service {
    /// The service's name in the routes and the journal.
    fn name(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Speech => "speech",
            Self::Gemini => "gemini",
        }
    }
}

impl Near {
    /// The turn's address for `service`, if near, taken for that turn.
    fn turn(self: &Arc<Self>, service: Service) -> Option<(String, Taken)> {
        let turn = self.turn.lock().ok()?;
        let url = match service {
            Service::Chat => turn.1.chat.clone(),
            Service::Speech => turn.1.speech.clone(),
            Service::Gemini => turn.1.gemini.clone(),
        }?;
        Some((
            url.clone(),
            Taken {
                near: self.clone(),
                generation: turn.0,
                url,
            },
        ))
    }

    /// The client kept in `slot` for `url`, or one made by `make` and kept;
    /// `None` when it can't be made.
    fn client<T>(
        slot: &Mutex<Option<(String, Arc<T>)>>,
        url: &str,
        make: impl FnOnce() -> Option<T>,
    ) -> Option<Arc<T>> {
        let mut slot = slot.lock().ok()?;
        if let Some((at, client)) = slot.as_ref()
            && at == url
        {
            return Some(client.clone());
        }
        let client = Arc::new(make()?);
        *slot = Some((url.to_owned(), client.clone()));
        Some(client)
    }
}

/// Where a request the person's own key was refused for goes instead.
#[derive(Clone)]
pub struct RefusedTo {
    pub relay: Arc<Chat>,
    /// Told each refusal's status: the journal's line, the health warning.
    pub told: Arc<dyn Fn(u16) + Send + Sync>,
    /// Told when the person's own model answers again, to its first word, so
    /// the health warning from an earlier failure clears ([`Net::telling_the_own_answered`],
    /// Fifth's P2 on #8543: it stayed until the voice restarted).
    pub answered: Option<Arc<dyn Fn() + Send + Sync>>,
}

/// No list of functions, for a request asked with all of them.
const NONE: &[&str] = &[];

/// The person's own model's answer, read to its first word: a text, or a
/// call begun or made. Its events so far are kept to hand on first. An error
/// first, or an end with no word, is no answer, and gives way (Fifth's P2 on
/// #8543): a 200 whose stream then says the model is overloaded or out of
/// credit, or an empty answer.
async fn to_first_word(
    mut answer: net::ChatStream,
) -> net::Result<(Vec<ChatEvent>, net::ChatStream)> {
    let mut before = Vec::new();
    loop {
        match answer.next().await? {
            Some(
                event @ (ChatEvent::Text(_)
                | ChatEvent::Calling(_)
                | ChatEvent::Argued(..)
                | ChatEvent::ToolCalls(_)),
            ) => {
                before.push(event);
                return Ok((before, answer));
            }
            Some(ChatEvent::Done) | None => {
                return Err(net::Error::Protocol("chat answer with no word"));
            }
            Some(event) => before.push(event),
        }
    }
}

/// How long the person's own model has for its answer's head before the turn
/// gives way to the lamp's own at the relay (the Reviewer-lead's must-fix on
/// #8543, before `PAI_OWN_KEYS` goes on). An endpoint that takes the
/// connection and never answers would otherwise hold the turn until the
/// client's read timeout (`net::STALL`, 30 s with no byte, inside the
/// request's 40 s bound). The same 4 s the person's own voice has for its
/// first sound (`START_WITHIN`). A product turn with the wait sound waits
/// 8.5 s from the words (`CUE_AFTER` + `BEGIN_WITHIN_AFTER_CUE`),
/// so the relay has 4.5 s for a first answer that comes
/// at about 2 s. With no cue clip the wait is 3 s and a hung endpoint still
/// ends the turn unanswered (Fifth's #8543 P2; #8476's row times it). Shorter would hand
/// healthy but slow own models to the relay. A head that comes in time keeps
/// the answer with the person's model; only its first word's wait is left
/// to the stream's own bound.
pub const OWN_HEAD_WITHIN: std::time::Duration = std::time::Duration::from_secs(4);

/// The person's own model asked, given way to the lamp's own at the relay
/// on any failure before its first word ([`gives_way`]), and when its
/// answer's head doesn't come within [`OWN_HEAD_WITHIN`]. A status the
/// person's endpoint answered with is told at once. No answer at all may be
/// the lamp's own link, so it's told only once the relay has answered: a lamp
/// off its Wi-Fi never blames the person's model (Fifth's P2 on #8543).
async fn own_or_relay(
    chat: &Chat,
    refused: &RefusedTo,
    messages: &[Message],
    only: Option<&'static [&'static str]>,
    without: &'static [&'static str],
) -> net::Result<(Vec<ChatEvent>, net::ChatStream)> {
    let head = tokio::time::timeout(OWN_HEAD_WITHIN, chat.send_without(messages, only, without));
    let own = match head.await {
        Ok(Ok(answer)) => to_first_word(answer).await,
        Ok(Err(error)) => Err(error),
        Err(_) => Err(net::Error::Timeout("the person's own model's answer head")),
    };
    let error = match own {
        Ok(read) => {
            if let Some(answered) = &refused.answered {
                answered();
            }
            return Ok(read);
        }
        Err(error) => error,
    };
    let status = gives_way(&error);
    if status != NO_HTTP_ANSWER {
        (refused.told)(status);
    }
    let relay = refused.relay.send_without(messages, only, without).await?;
    if status == NO_HTTP_ANSWER {
        (refused.told)(status);
    }
    Ok((Vec::new(), relay))
}

/// An answer's events: those read before it was handed on, then the rest.
fn handed_on(
    answer: net::Result<(Vec<ChatEvent>, net::ChatStream)>,
) -> BoxStream<'static, net::Result<ChatEvent>> {
    match answer {
        Ok((before, answer)) => stream::iter(before.into_iter().map(Ok))
            .chain(stream::try_unfold(answer, |mut answer| async move {
                Ok(answer.next().await?.map(|event| (event, answer)))
            }))
            .boxed(),
        Err(error) => stream::once(async move { Err(error) }).boxed(),
    }
}

/// What [`gives_way`] tells for a failure with no HTTP status (the link, a
/// timeout, an unusable address or answer): never 0, which `voice-keys`
/// reads as never refused.
pub const NO_HTTP_ANSWER: u16 = 1;

/// The status told when the person's own model failed a request before its
/// first event, which then goes to the lamp's own model at the relay. Any
/// failure gives way, never a silent turn (the first builder's gate on
/// #8393 for `PAI_OWN_KEYS`' switch-on, as #8527 does for the person's
/// voice):
/// - the key refused (401, 403, #2094; Gemini's 400 for the key, #8420);
/// - the endpoint down or spent (a 5xx, 429, 402 for no credit, #8362);
/// - a model gone, or a request it can't take (404, any other 400, such as a
///   picture to a text-only model or an effort it refuses);
/// - no answer at all ([`NO_HTTP_ANSWER`]).
pub fn gives_way(error: &net::Error) -> u16 {
    match error {
        net::Error::Status(status) => *status,
        net::Error::UsageLimit(_) => 429,
        net::Error::KeyInvalid => 400,
        net::Error::Url
        | net::Error::Transport(_)
        | net::Error::Timeout(_)
        | net::Error::Protocol(_) => NO_HTTP_ANSWER,
    }
}

/// Gemini's API as the route calls it: where, with which key and model.
pub struct GeminiCall<'a> {
    pub base_url: &'a str,
    pub key: &'a str,
    pub model: &'a str,
}

impl Net {
    pub(crate) fn with_agent(config: SecondConfig) -> net::Result<Self> {
        if config.hosted.own_chat.is_some() || config.hosted.own_deepseek.is_some() {
            return Err(net::Error::Protocol(
                "agent conflicts with own chat credentials",
            ));
        }
        let url = config
            .agent_url
            .as_ref()
            .ok_or(net::Error::Protocol("agent requires PAI_SECOND_AGENT_URL"))?;
        let agent = net::AgentChat::new(url)?;
        let mut net = Self::new(config, Arc::new(Vec::new))?;
        net.agent = Some(agent);
        Ok(net)
    }

    /// `declare` gives the lamp's tools as they stand, at each chat request.
    pub fn new(config: SecondConfig, declare: net::Declare) -> net::Result<Self> {
        Ok(Self {
            agent: None,
            // The configured chat is the relay's (`llm_*`, its key).
            chat: Arc::new(
                Chat::new(&config, declare.clone())?
                    .on_the_relay(crate::second_config::on_company_relay(&config.llm_base_url)),
            ),
            tts: Arc::new(Tts::new(&config)?),
            gemini_tts: None,
            own_gemini: None,
            own_pcm: None,
            phonon: None,
            declare,
            warm_chat: false,
            warm_speech: false,
            speech_socket: false,
            refused_to: None,
            force: None,

            near: None,
            gemini: GeminiParts::default(),
            config: Arc::new(config),
        })
    }

    /// The chat's connection is opened ahead as a line begins, when it has
    /// been idle ([`Chat::warm`], #1712: the
    /// chat's first event came in 0.9 to 1.9 s on lamp-4ace, 0.7 s from the
    /// probe).
    pub fn warming_the_chat(mut self, on: bool) -> Self {
        self.warm_chat = on && self.agent.is_none();
        self
    }

    /// The configured voice's connection is opened ahead as a line begins,
    /// when it has been idle ([`Tts::warm`],
    /// #1712: `eleven_v4_turbo`'s first sound came about 690 ms after its
    /// first piece went on lamp-4ace at 19:41; Flash 306 ms from the probe).
    /// Gemini's voice is warmed whenever it is the lamp's.
    pub fn warming_the_speech(mut self, on: bool) -> Self {
        self.warm_speech = on;
        self
    }

    /// A speech socket is opened as each answer begins, while its chat
    /// thinks, and the first of its pieces that finds it open speaks on it
    /// ([`Tts::open_ahead`], the speech socket, #2135's row).
    /// Only the configured voice, and only ElevenLabs.
    pub fn speaking_on_a_socket(mut self, on: bool) -> Self {
        self.speech_socket = on;
        self
    }

    /// With `on` (`PAI_STOP_WORDS_KEYTERM=on`), listening asks with the stop
    /// words as key terms after the lamp's name, as the stop stream does
    /// ([`crate::stop_words::with_key_terms`]), at its near address too. On
    /// lamp-52e6 on 5 Nov (#5076) a played "Stop, Lamp." over a story came
    /// back from this stream as "Start plan.", "Sam Lamp." and "Talent
    /// plan.": the lamp's name, a key term, was heard, and "Stop" never.
    /// With `PAI_SECOND_LINE_KEY_TERMS=plain` the lines don't
    /// ([`crate::stop_words::lines_plain`]); the stop stream still does.
    pub fn asking_for_the_stop_words(mut self, on: bool) -> Self {
        if on {
            self.config = Arc::new(crate::stop_words::with_key_terms(
                (*self.config).clone(),
                true,
            ));
        }
        self
    }

    /// The chat's requests must call the function `force` names for their
    /// messages ([`net::Chat::forcing`]). Called after the chat is chosen.
    pub fn forcing(mut self, force: net::Force) -> Self {
        if self.agent.is_some() {
            return self;
        }
        self.chat.forcing(force.clone());
        self.force.get_or_insert(force);
        self
    }

    /// The chat as the route chose it, for the hand-over probe
    /// (`probe::handover`), which asks it as a spoken turn would.
    pub(crate) fn chat_client(&self) -> Option<Arc<Chat>> {
        self.agent.is_none().then(|| self.chat.clone())
    }

    /// The relay's near addresses go over the services' own for those
    /// `routable` names (#2882), once
    /// [`Self::routes_task`] has read them: chat and speech from a turn's
    /// beginning to its end, listening at each utterance. A near service
    /// that fails on the link, with a 5xx or a 401 goes to its own address
    /// for the rest of the turn.
    pub fn routing_through_the_relay(mut self, routable: Routable) -> Self {
        self.near = Some(Arc::new(Near {
            routable,
            kept: Arc::default(),
            url: routes::url(&self.config.llm_base_url),
            turn: Mutex::default(),
            chat: Mutex::default(),
            tts: Mutex::default(),
            hearing: Mutex::default(),
            gemini_chat: Mutex::default(),
            gemini_tts: Mutex::default(),
        }));
        self
    }

    /// The task that sends forgets to the account's history, with the
    /// route's key at the lamp's cloud API (`PAI_HISTORY_FORGET`, #7771,
    /// [`net::history::task`]); `None` with the switch off, or a route
    /// whose base is not the lamp's own cloud API ([`net::history::url`]).
    pub fn history_forget_task(&self) -> Option<BoxFuture<'static, ()>> {
        if !crate::history_forget::on() {
            return None;
        }
        let Some(url) = net::history::url(&self.config.llm_base_url) else {
            eprintln!(
                "pai-voice second: the route is not the lamp's own cloud API; forgets wait on the lamp (PAI_HISTORY_FORGET)"
            );
            return None;
        };
        let (queue, bell) = crate::history_forget::queue();
        Some(Box::pin(net::history::task_while(
            url,
            self.config.llm_key.expose().to_owned(),
            queue,
            bell.clone(),
            net::history::Pace::PRODUCT,
            Arc::new(crate::history_privacy::open),
        )))
    }

    /// The task that asks the relay for its routes, for the worker's
    /// runtime ([`routes::task`]); `None` without [`Self::routing_through_the_relay`].
    pub fn routes_task(&self) -> Option<BoxFuture<'static, ()>> {
        let near = self.near.as_ref()?;
        Some(Box::pin(routes::task(
            near.url.clone(),
            format!("Bearer {}", self.config.llm_key.expose()),
            near.kept.clone(),
        )))
    }

    /// The turn's near chat, if its chat is near: DeepSeek's at that
    /// address with the relay's key, or the route's Gemini at the relay's
    /// near Gemini, forced as the chat is; and which it is.
    fn near_chat(&self) -> Option<(Arc<Chat>, Taken, Service)> {
        let near = self.near.as_ref()?;
        if let (Some(model), Some(key)) = (&self.gemini.chat_model, &self.gemini.key) {
            let (url, taken) = near.turn(Service::Gemini)?;
            let chat = Near::client(&near.gemini_chat, &url, || {
                let chat = Chat::gemini(&url, model, key, self.declare.clone()).ok()?;
                if let Some(force) = &self.force {
                    chat.forcing(force.clone());
                }
                Some(chat)
            })?;
            return Some((chat, taken, Service::Gemini));
        }
        let (url, taken) = near.turn(Service::Chat)?;
        let chat = Near::client(&near.chat, &url, || {
            let chat = Chat::deepseek_at(
                &url,
                &self.config.hosted.deepseek_model,
                self.config.llm_key.expose(),
                self.declare.clone(),
                false,
            )
            .ok()?
            .replying()
            .on_the_relay(true);
            if let Some(force) = &self.force {
                chat.forcing(force.clone());
            }
            Some(chat)
        })?;
        Some((chat, taken, Service::Chat))
    }

    /// The turn's near Gemini voice, if the route speaks in Gemini's and
    /// its Gemini is near.
    fn near_gemini_tts(&self) -> Option<(Arc<GeminiTts>, Taken)> {
        let near = self.near.as_ref()?;
        let (model, voice) = self.gemini.speech.as_ref()?;
        let key = self.gemini.key.as_ref()?;
        let (url, taken) = near.turn(Service::Gemini)?;
        let tts = Near::client(&near.gemini_tts, &url, || {
            GeminiTts::new(&url, model, key, voice).ok()
        })?;
        Some((tts, taken))
    }

    /// The turn's near voice, if its speech is near: the configured voice
    /// at that address.
    fn near_tts(&self) -> Option<(Arc<Tts>, Taken)> {
        let near = self.near.as_ref()?;
        let (url, taken) = near.turn(Service::Speech)?;
        let tts = Near::client(&near.tts, &url, || {
            let mut config = (*self.config).clone();
            config.tts_base_url = url.clone();
            Tts::new(&config).ok()
        })?;
        Some((tts, taken))
    }

    /// The configuration listening opens with, and where, if its address
    /// is near now and has not failed since the routes were read.
    fn near_hearing(&self) -> Option<(Arc<SecondConfig>, String, Arc<Near>)> {
        let near = self.near.as_ref()?;
        if !near.routable.listening {
            return None;
        }
        let url = near.kept.latest().listening?;
        if near.kept.held("listening", &url) {
            return None;
        }
        let config = Near::client(&near.hearing, &url, || {
            let mut config = (*self.config).clone();
            match &mut config.stt {
                Stt::Autonomous { base_url, .. } => *base_url = url.clone(),
                Stt::Deepgram { .. } => return None,
            }
            Some(config)
        })?;
        Some((config, url, near.clone()))
    }

    /// A request the person's own key is refused for goes to the relay's
    /// DeepSeek chat at `relay` with the relay's key, never a failed answer
    /// (the first builder on #2094); `told` hears each refusal's status.
    pub fn falling_back_to_the_relay(
        mut self,
        relay: &str,
        told: Arc<dyn Fn(u16) + Send + Sync>,
    ) -> net::Result<Self> {
        // The lamp's own model, with the person's OpenAI-compatible one
        // (#8362).
        let model = match &self.config.hosted.lamps_own {
            Some(hosted) => hosted.deepseek_model.clone(),
            None => self.config.hosted.deepseek_model.clone(),
        };
        self.refused_to = Some(RefusedTo {
            relay: Arc::new(
                Chat::deepseek_at(
                    relay,
                    &model,
                    self.config.llm_key.expose(),
                    self.declare.clone(),
                    false,
                )?
                .replying()
                .on_the_relay(true),
            ),
            told,
            answered: None,
        });
        Ok(self)
    }

    /// `answered` is told each time the person's own model answers a request
    /// to its first word, after [`Self::falling_back_to_the_relay`]: the
    /// worker clears `voice-keys`' warning then. Nothing without a fallback.
    pub fn telling_the_own_answered(mut self, answered: Arc<dyn Fn() + Send + Sync>) -> Self {
        if let Some(refused) = &mut self.refused_to {
            refused.answered = Some(answered);
        }
        self
    }

    /// The text model is Gemini, called directly (`PAI_SECOND_CHAT=gemini`),
    /// in place of the configured chat.
    pub fn chatting_with_gemini(mut self, gemini: &GeminiCall<'_>) -> net::Result<Self> {
        self.chat = Arc::new(Chat::gemini(
            gemini.base_url,
            gemini.model,
            gemini.key,
            self.declare.clone(),
        )?);
        self.gemini.key = Some(gemini.key.to_owned());
        self.gemini.chat_model = Some(gemini.model.to_owned());
        Ok(self)
    }

    /// The text model is OpenRouter's (`PAI_SECOND_CHAT=openrouter`), its
    /// web plugin on with `search` (`PAI_SECOND_SEARCH=openrouter`).
    pub fn chatting_with_openrouter(mut self, key: &str, search: bool) -> net::Result<Self> {
        self.chat = Arc::new(Chat::openrouter(
            &self.config.hosted.openrouter_model,
            &self.config.hosted.openrouter_effort,
            key,
            self.declare.clone(),
            search,
        )?);
        Ok(self)
    }

    /// The text model is DeepSeek's own (`PAI_SECOND_CHAT=deepseek`),
    /// thinking off.
    pub fn chatting_with_deepseek(mut self, key: &str) -> net::Result<Self> {
        let base = self
            .config
            .hosted
            .deepseek_base_url
            .clone()
            .unwrap_or_else(|| crate::second_config::DEEPSEEK_BASE_URL.to_owned());
        // The person's own model is asked with none of DeepSeek's own
        // fields: an OpenAI-compatible one plainly (#8362), OpenRouter's as
        // OpenRouter's chat, never searching, as the search stays the
        // lamp's own, Gemini's as Gemini's, its 400 for the key read as a
        // refusal, Anthropic's with its `max_tokens` (#8420).
        let hosted = &self.config.hosted;
        self.chat = Arc::new(match hosted.own_chat {
            Some(OwnChat::OpenAiCompatible) => Chat::own_compatible(
                &base,
                &hosted.deepseek_model,
                key,
                self.declare.clone(),
                hosted.relay_deepseek_base_url.as_deref(),
            )?,
            Some(OwnChat::OpenRouter) => Chat::openrouter_at(
                &base,
                &hosted.deepseek_model,
                &hosted.openrouter_effort,
                key,
                self.declare.clone(),
                false,
            )?,
            Some(OwnChat::Gemini) => {
                Chat::gemini_own(&base, &hosted.deepseek_model, key, self.declare.clone())?
            }
            Some(OwnChat::Anthropic) => {
                Chat::anthropic(&base, &hosted.deepseek_model, key, self.declare.clone())?
            }
            // DeepSeek through the relay (its key, the product's) compressed;
            // a person's own DeepSeek key never.
            None => Chat::deepseek_at(
                &base,
                &hosted.deepseek_model,
                key,
                self.declare.clone(),
                false,
            )?
            .replying()
            .on_the_relay(
                key == self.config.llm_key.expose()
                    && crate::second_config::on_company_relay(&base),
            ),
        });
        Ok(self)
    }

    /// A chat told every function, or only those named.
    fn chat_told(
        &self,
        messages: Vec<Message>,
        only: Option<&'static [&'static str]>,
    ) -> BoxStream<'static, net::Result<ChatEvent>> {
        if self.agent.is_some() {
            return handed_on(Err(net::Error::Protocol("legacy chat on agent route")));
        }
        let chat = self.chat.clone();
        let refused_to = self.refused_to.clone();
        let near = self.near_chat();
        stream::once(async move {
            // Near, unless it fails on the link: then the same request goes
            // to the chat's own address (#2882).
            if let Some((near_chat, taken, service)) = near {
                let answer = near_chat.send_without(&messages, only, NONE).await;
                match answer.as_ref().err().and_then(routes::fallback_why) {
                    Some(why) => {
                        taken.fell(service, &why);
                    }
                    None => return handed_on(answer.map(|answer| (Vec::new(), answer))),
                }
            }
            handed_on(match &refused_to {
                Some(refused) => own_or_relay(&chat, refused, &messages, only, NONE).await,
                None => chat
                    .send_without(&messages, only, NONE)
                    .await
                    .map(|answer| (Vec::new(), answer)),
            })
        })
        .flatten()
        .boxed()
    }

    /// The person's own Gemini voice, as the configuration has it
    /// (`hosted.own_gemini_voice`, #8754), over the lamp's one voice, which
    /// stays for the fallback: their key at Google's own API
    /// ([`crate::second_config::GEMINI_BASE_URL`]) in the speech model the
    /// keys helper checked ([`crate::second_config::GEMINI_SPEECH_MODEL`]),
    /// never the relay's address, a near one or the unit's model switch.
    /// Whether it was there.
    pub fn speaking_in_the_persons_gemini_voice(mut self) -> net::Result<(Self, bool)> {
        let Some(own) = self.config.hosted.own_gemini_voice.clone() else {
            return Ok((self, false));
        };
        self.own_gemini = Some((
            Arc::new(GeminiTts::persons(
                crate::second_config::GEMINI_BASE_URL,
                crate::second_config::GEMINI_SPEECH_MODEL,
                own.key.expose().trim(),
                &own.voice,
            )?),
            net::own_voice_lost(),
        ));
        Ok((self, true))
    }

    /// [`Self::speaking_in_the_persons_gemini_voice`] at `base_url`, with
    /// `lost` in place of the process's one: tests only.
    #[cfg(test)]
    fn speaking_in_the_persons_gemini_voice_at(
        mut self,
        base_url: &str,
        lost: Arc<net::OwnVoiceLost>,
    ) -> Self {
        let own = self.config.hosted.own_gemini_voice.clone().unwrap();
        self.own_gemini = Some((
            Arc::new(
                GeminiTts::persons(
                    base_url,
                    crate::second_config::GEMINI_SPEECH_MODEL,
                    own.key.expose(),
                    &own.voice,
                )
                .unwrap(),
            ),
            lost,
        ));
        self
    }

    /// Whether the person's own Gemini voice was taken: tests only.
    #[cfg(test)]
    pub(crate) fn has_the_persons_gemini_voice(&self) -> bool {
        self.own_gemini.is_some()
    }

    /// The person's own Gradium or HeyGen voice, as the configuration has it
    /// (`hosted.own_pcm_voice`), over the lamp's one voice, which stays for
    /// the fallback: their key at the service's own API
    /// ([`crate::second_config::PcmProvider::base_url`]), never the relay's
    /// address, a near one or the unit's model switch. Whether it was there.
    pub fn speaking_in_the_persons_pcm_voice(mut self) -> net::Result<(Self, bool)> {
        let Some(own) = self.config.hosted.own_pcm_voice.clone() else {
            return Ok((self, false));
        };
        self.own_pcm = Some((
            Arc::new(PcmTts::persons(
                own.provider,
                own.provider.base_url(),
                own.key.expose().trim(),
                &own.voice,
            )?),
            net::own_voice_lost(),
        ));
        Ok((self, true))
    }

    /// [`Self::speaking_in_the_persons_pcm_voice`] at `base_url`, with `lost`
    /// in place of the process's one: tests only.
    #[cfg(test)]
    fn speaking_in_the_persons_pcm_voice_at(
        mut self,
        base_url: &str,
        lost: Arc<net::OwnVoiceLost>,
    ) -> Self {
        let own = self.config.hosted.own_pcm_voice.clone().unwrap();
        self.own_pcm = Some((
            Arc::new(
                PcmTts::persons(own.provider, base_url, own.key.expose(), &own.voice).unwrap(),
            ),
            lost,
        ));
        self
    }

    /// Whether the person's own Gradium or HeyGen voice was taken: tests only.
    #[cfg(test)]
    pub(crate) fn has_the_persons_pcm_voice(&self) -> bool {
        self.own_pcm.is_some()
    }

    /// Whether a piece asked now goes to the person's own Gradium or HeyGen
    /// voice.
    fn speaks_the_persons_pcm(&self) -> bool {
        self.own_pcm
            .as_ref()
            .is_some_and(|(_, lost)| !lost.is_lost())
    }

    /// Whether a piece asked now goes to the person's own Gemini voice.
    fn speaks_the_persons_gemini(&self) -> bool {
        self.own_gemini
            .as_ref()
            .is_some_and(|(_, lost)| !lost.is_lost())
    }

    /// Speech is Phonon's, on the lamp, in `voice` (#8754), over the lamp's
    /// one voice, which says what Phonon can't.
    /// `pai-phonon` is asked at `socket` ([`pai_msgs::phonon::SOCKET`] on
    /// a lamp).
    pub fn speaking_on_the_lamp(
        mut self,
        socket: &std::path::Path,
        voice: pai_msgs::phonon::Voice,
    ) -> Self {
        self.phonon = Some(Arc::new(net::PhononTts::new(socket, voice)));
        self
    }

    /// [`Self::speaking_on_the_lamp`] at `socket`: tests only.
    #[cfg(test)]
    fn speaking_on_the_lamp_at(self, socket: &std::path::Path) -> Self {
        self.speaking_on_the_lamp(socket, pai_msgs::phonon::VOICES[0])
    }

    /// Speech is Gemini's, in `voice` (`PAI_SECOND_SPEECH=gemini`); a
    /// sentence it cannot say goes to the configured voice.
    pub fn speaking_with_gemini(
        mut self,
        gemini: &GeminiCall<'_>,
        voice: &str,
    ) -> net::Result<Self> {
        self.gemini_tts = Some(Arc::new(GeminiTts::new(
            gemini.base_url,
            gemini.model,
            gemini.key,
            voice,
        )?));
        self.gemini.key = Some(gemini.key.to_owned());
        self.gemini.speech = Some((gemini.model.to_owned(), voice.to_owned()));
        Ok(self)
    }
}

/// Gemini's speech of `text` from its first packet on, or why there is
/// none: it failed before any sound, or ended with none.
async fn gemini_first(
    tts: &GeminiTts,
    text: &str,
) -> net::Result<BoxStream<'static, net::Result<Vec<i16>>>> {
    let mut speech = tts.speak(text).await?;
    let first = speech
        .next()
        .await?
        .ok_or(net::Error::Protocol("speech with no sound"))?;
    let rest = stream::try_unfold(speech, |mut speech| async move {
        Ok(speech.next().await?.map(|packet| (packet, speech)))
    });
    Ok(stream::iter([Ok(first)]).chain(rest).boxed())
}

/// The speech of `text` from the person's own Gradium or HeyGen voice's
/// first packet on, or why there is none: it failed before any sound, or
/// ended with none.
async fn pcm_first(
    tts: &PcmTts,
    text: &str,
) -> net::Result<BoxStream<'static, net::Result<Vec<i16>>>> {
    let mut speech = tts.speak(text).await?;
    let first = speech
        .next()
        .await?
        .ok_or(net::Error::Protocol("speech with no sound"))?;
    let rest = stream::try_unfold(speech, |mut speech| async move {
        Ok(speech.next().await?.map(|packet| (packet, speech)))
    });
    Ok(stream::iter([Ok(first)]).chain(rest).boxed())
}

/// The lamp's one voice ([`Net`]): Gemini's or the configured one; or the
/// person's own Gemini voice over it (#8754).
#[derive(Clone)]
enum Voice {
    Gemini(Arc<GeminiTts>),
    Configured(Arc<Tts>, &'static str),
    /// The person's own Gemini voice, the lamp's own voice for what it
    /// can't say, and the process's one refusal ([`net::OwnVoiceLost`]).
    OwnGemini(Arc<GeminiTts>, Box<Voice>, Arc<net::OwnVoiceLost>),
    /// The person's own Gradium or HeyGen voice, the lamp's own voice for
    /// what it can't say, and the process's one refusal
    /// ([`net::OwnVoiceLost`]).
    OwnPcm(Arc<PcmTts>, Box<Voice>, Arc<net::OwnVoiceLost>),
    /// Phonon on the lamp (#8754), and the lamp's one voice for a piece it
    /// can't say.
    Phonon(Arc<net::PhononTts>, Box<Voice>),
}

/// The person's own Gemini voice's name in its journal lines (#8754).
const OWN_GEMINI: &str = "Gemini";
/// Whether a piece Phonon could not say was journalled: once a process.
static PHONON_PASSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl Voice {
    fn name(&self) -> &'static str {
        match self {
            Self::Gemini(_) => "Gemini",
            Self::Configured(_, name) => name,
            Self::OwnGemini(_, lamps, lost) if lost.is_lost() => lamps.name(),
            Self::OwnGemini(..) => "the person's Gemini voice",
            Self::OwnPcm(_, lamps, lost) if lost.is_lost() => lamps.name(),
            Self::OwnPcm(own, ..) => match own.name() {
                "Gradium" => "the person's Gradium voice",
                _ => "the person's HeyGen voice",
            },
            Self::Phonon(..) => "Phonon",
        }
    }

    /// The speech of `text` from its first packet on, or why there is none.
    /// Bound by the caller to [`START_WITHIN`], but for Phonon, which bounds
    /// each of its own steps ([`Voice::times_itself`]).
    async fn first(
        &self,
        text: &str,
        turn: Option<net::Turn>,
    ) -> net::Result<BoxStream<'static, net::Result<Vec<i16>>>> {
        match self {
            Self::Gemini(gemini) => gemini_first(gemini, text).await,
            // #8754: a piece Google refuses for the person's key (401, 403,
            // or a 400 its body says is the key) is said in the lamp's own
            // voice after the one notice, and every piece after; a piece it
            // fails to start for another reason goes back to the services,
            // which ask once more and then give way, as for ElevenLabs.
            Self::OwnGemini(own, lamps, lost) => {
                if !lost.is_lost() {
                    match gemini_first(own, text).await {
                        Err(net::Error::Status(status @ (401 | 403))) => {
                            lost.refused_by(status, OWN_GEMINI);
                        }
                        Err(net::Error::KeyInvalid) => lost.refused_by(400, OWN_GEMINI),
                        spoken => return spoken,
                    }
                }
                // The notice goes with an answer's piece only, as for
                // ElevenLabs: never a line rendered ahead with no turn.
                let text = match turn {
                    Some(_) => lost.told_by(text, OWN_GEMINI),
                    None => text.to_owned(),
                };
                Box::pin(lamps.first(&text, turn)).await
            }
            // The same for the person's own Gradium or HeyGen voice: a piece
            // the service refuses for their key (401, 403) is said in the
            // lamp's own voice after the one notice, and every piece after;
            // any other failure, a limit (429) or an empty credit (402)
            // included, goes back to the services, which ask once more and
            // then give way.
            Self::OwnPcm(own, lamps, lost) => {
                if !lost.is_lost() {
                    match pcm_first(own, text).await {
                        Err(net::Error::Status(status @ (401 | 403))) => {
                            lost.refused_by(status, own.name());
                        }
                        spoken => return spoken,
                    }
                }
                let text = match turn {
                    Some(_) => lost.told_by(text, own.name()),
                    None => text.to_owned(),
                };
                Box::pin(lamps.first(&text, turn)).await
            }
            // #8754: Phonon says it if it can start; else the lamp's one
            // voice does, with no notice (the model may still be fetching).
            // Phonon makes one sentence at a time: a piece waits for its
            // turn, as long as the sentences ahead of it take at Phonon's
            // pace, within bounds (net::phonon_tts::turn_within; the
            // Reviewer-lead's P3 1 on #8754's and on #8768's pull requests),
            // and its first sound is due within
            // net::PHONON_FIRST_WITHIN of it. A failure at either step,
            // `pai-phonon` busy with another asker included (the speech
            // cache's line, P2), leaves the lamp's one voice its whole
            // START_WITHIN for the piece.
            Self::Phonon(phonon, lamps) => {
                // Phonon's model speaks English only: a piece with a letter
                // of another script is the lamp's one voice's, as a say line
                // is (Fifth's P3 2 on #8768's pull request), with no notice
                // and no wait for Phonon's turn.
                if crate::not_speech::in_another_script(text) {
                    return tokio::time::timeout(START_WITHIN, Box::pin(lamps.first(text, turn)))
                        .await
                        .unwrap_or(Err(net::Error::Timeout("speech's first sound")));
                }
                let queued = phonon.queue(text);
                let within = queued.within();
                let said = match tokio::time::timeout(within, phonon.turn_for(queued)).await {
                    Ok(held) => {
                        tokio::time::timeout(PHONON_START_WITHIN, phonon.speak_in_turn(text, held))
                            .await
                            .unwrap_or(Err(net::Error::Timeout("the lamp's voice's answer")))
                    }
                    Err(_) => Err(net::Error::Timeout("the lamp's voice's turn")),
                };
                match said {
                    Ok(speech) => Ok(speech),
                    Err(why) => {
                        if !PHONON_PASSED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                            eprintln!(
                                "pai-voice second: Phonon could not say a sentence ({why}); the lamp's one voice said it (first time only)"
                            );
                        }
                        tokio::time::timeout(START_WITHIN, Box::pin(lamps.first(text, turn)))
                            .await
                            .unwrap_or(Err(net::Error::Timeout("speech's first sound")))
                    }
                }
            }
            Self::Configured(tts, _) => {
                let mut speech = match turn {
                    Some(turn) => tts.speak_for(text, turn).await?,
                    None => tts.speak(text).await?,
                };
                let first = speech.next().await?;
                let rest = stream::try_unfold(speech, |mut speech| async move {
                    Ok(speech.next().await?.map(|packet| (packet, speech)))
                });
                Ok(stream::iter(first.map(Ok)).chain(rest).boxed())
            }
        }
    }

    /// Whether [`Voice::first`] bounds each of its own steps, so the caller
    /// adds no [`START_WITHIN`] of its own: Phonon, whose wait for its turn
    /// and first sound come before the lamp's one voice's window.
    fn times_itself(&self) -> bool {
        matches!(self, Self::Phonon(..))
    }

    /// [`Voice::first`] asked again after a piece failed to start (#4338):
    /// the configured voice over a connection of its own
    /// ([`net::Tts::speak_fresh`]); Gemini as before. For Phonon, the
    /// lamp's one voice alone: Phonon and the lamp's voice behind it both
    /// failed the piece once.
    async fn first_fresh(
        &self,
        text: &str,
        turn: Option<net::Turn>,
    ) -> net::Result<BoxStream<'static, net::Result<Vec<i16>>>> {
        if let Self::Phonon(_, lamps) = self {
            return Box::pin(lamps.first_fresh(text, turn)).await;
        }
        match (self, turn) {
            (Self::Configured(tts, _), Some(turn)) => {
                let mut speech = tts.speak_fresh(text, turn).await?;
                let first = speech.next().await?;
                let rest = stream::try_unfold(speech, |mut speech| async move {
                    Ok(speech.next().await?.map(|packet| (packet, speech)))
                });
                Ok(stream::iter(first.map(Ok)).chain(rest).boxed())
            }
            // The lamp's own voice, once the person's Gemini voice was
            // refused or gave way (#8754), as that voice is asked again.
            (Self::OwnGemini(_, lamps, lost), _) if lost.is_lost() => {
                let text = match turn {
                    Some(_) => lost.told_by(text, OWN_GEMINI),
                    None => text.to_owned(),
                };
                Box::pin(lamps.first_fresh(&text, turn)).await
            }
            (Self::OwnPcm(own, lamps, lost), _) if lost.is_lost() => {
                let text = match turn {
                    Some(_) => lost.told_by(text, own.name()),
                    None => text.to_owned(),
                };
                Box::pin(lamps.first_fresh(&text, turn)).await
            }
            _ => self.first(text, turn).await,
        }
    }

    /// Whether [`Voice::first_fresh`] asks on a connection of its own: the
    /// configured voice for a turn's piece. Gemini, and speech with no turn,
    /// are asked as the first time (El's P3 on #4345).
    fn asks_fresh(&self, turn: Option<net::Turn>) -> bool {
        match self {
            Self::OwnGemini(_, lamps, lost) => lost.is_lost() && lamps.asks_fresh(turn),
            Self::OwnPcm(_, lamps, lost) => lost.is_lost() && lamps.asks_fresh(turn),
            Self::Phonon(_, lamps) => lamps.asks_fresh(turn),
            _ => matches!((self, turn), (Self::Configured(..), Some(_))),
        }
    }

    /// Whether a piece asked now goes to the person's own ElevenLabs voice
    /// (#8367), which gives way to the lamp's own once it fails a piece
    /// twice ([`in_one_voice_near`], #8394's P2).
    fn speaks_the_persons(&self) -> bool {
        match self {
            Self::Configured(tts, _) => tts.speaks_the_persons(),
            Self::OwnGemini(_, _, lost) | Self::OwnPcm(_, _, lost) => !lost.is_lost(),
            Self::Gemini(_) | Self::Phonon(..) => false,
        }
    }

    /// The person's own voice gives way to the lamp's own, `why` its second
    /// failure ([`net::Tts::give_way`]); nothing for any other voice.
    fn give_way(&self, why: &net::Error) {
        match self {
            Self::Configured(tts, _) => tts.give_way(why),
            Self::OwnGemini(_, _, lost) => lost.failed_by(why, OWN_GEMINI),
            Self::OwnPcm(own, _, lost) => lost.failed_by(why, own.name()),
            Self::Gemini(_) | Self::Phonon(..) => {}
        }
    }
}

/// What a piece of an answer's speech fails with when it could not be
/// started twice ([`in_one_voice_near`], #4338): not said, so the answer's
/// player says it with the next piece rather than drop it.
pub(crate) const UNSAID: &str = "a sentence's speech";

/// Whether `error` is [`UNSAID`]: a piece not started, never begun.
pub(crate) fn unsaid(error: &net::Error) -> bool {
    matches!(error, net::Error::Timeout(what) if *what == UNSAID)
}

/// How long a voice has to give a sentence's first sound, each time asked
/// (#1844's C): a host that never answers costs 4 s, not the connection's
/// 10 s plus its response's.
const START_WITHIN: std::time::Duration = std::time::Duration::from_secs(4);

/// How long Phonon has for a piece's first sound once its turn comes: its
/// own first-sound bound ([`net::PHONON_FIRST_WITHIN`]) and the connection,
/// clearly shorter than [`START_WITHIN`] (the Reviewer-lead's P2 on #8754's
/// pull request), and kept apart from the lamp's one voice's window.
const PHONON_START_WITHIN: std::time::Duration = std::time::Duration::from_secs(2);

/// `text` in the lamp's one voice, never another's (#1712, the owner: "one
/// voice per lamp"). A sentence the voice fails to start within
/// [`START_WITHIN`] is asked once more, on a connection of its own
/// ([`Voice::first_fresh`], #4338); failing again, it fails with [`UNSAID`],
/// which the answer's player says with the next piece, so the turn goes on
/// and no sentence is silently dropped (#1844's C: before, the second
/// failure failed the whole turn; #4338: before, the sentence was dropped).
/// A sentence begun and then lost fails as any does. The person's own
/// ElevenLabs voice failing a sentence twice gives way to the lamp's own,
/// which is asked for it once, after the one notice, and says every one
/// after (#8394's P2: before, it was left unsaid, and every reply after it
/// silent until the voice restarted).
#[cfg(test)]
fn in_one_voice(
    voice: Voice,
    text: String,
    turn: Option<net::Turn>,
) -> BoxStream<'static, net::Result<Vec<i16>>> {
    in_one_voice_near(voice, None, text, turn)
}

/// [`in_one_voice`], with `voice` at a near address and `own` the same
/// voice at its own (#2882): a sentence the near one fails to start on the
/// link, with a 5xx or a 401 is said in `own`, which the rest of the turn
/// speaks in; it is asked as any sentence is.
fn in_one_voice_near(
    voice: Voice,
    own: Option<(Voice, Taken, Service)>,
    text: String,
    turn: Option<net::Turn>,
) -> BoxStream<'static, net::Result<Vec<i16>>> {
    stream::once(async move {
        if !GeminiTts::speaks(&text) {
            return Ok(stream::empty().boxed());
        }
        let first = |voice: &Voice| {
            let text = text.clone();
            let voice = voice.clone();
            async move {
                // #8754: Phonon makes one sentence at a time; a piece's
                // window starts once its turn comes, not while it waits.
                if voice.times_itself() {
                    return voice.first(&text, turn).await;
                }
                tokio::time::timeout(START_WITHIN, voice.first(&text, turn))
                    .await
                    .unwrap_or(Err(net::Error::Timeout("speech's first sound")))
            }
        };
        let fresh = |voice: &Voice| {
            let text = text.clone();
            let voice = voice.clone();
            async move {
                tokio::time::timeout(START_WITHIN, voice.first_fresh(&text, turn))
                    .await
                    .unwrap_or(Err(net::Error::Timeout("speech's first sound")))
            }
        };
        let mut voice = voice;
        let mut tried = first(&voice).await;
        let why = tried.as_ref().err().and_then(routes::fallback_why);
        if let (Some(why), Some((own, taken, service))) = (why, own) {
            taken.fell(service, &why);
            voice = own;
            tried = first(&voice).await;
        }
        match tried {
            Ok(speech) => Ok(speech),
            Err(error) => {
                let how = if voice.asks_fresh(turn) {
                    ", on a connection of its own"
                } else {
                    ""
                };
                eprintln!(
                    "pai-voice second: {} failed to start a sentence ({error}); asked once more{how}",
                    voice.name()
                );
                // Whether the second asking goes to the person's own voice,
                // read before it: after a refusal it goes to the lamp's,
                // which is asked as any voice is.
                let persons = voice.speaks_the_persons();
                match fresh(&voice).await {
                    Ok(speech) => Ok(speech),
                    // #8394's P2: the person's own voice failed it twice, for
                    // any reason (a 400 or 422, a 429, a 5xx, a first sound
                    // later than START_WITHIN): the lamp's own voice says it,
                    // after the one notice, and every sentence after.
                    Err(again) if persons => {
                        eprintln!(
                            "pai-voice second: {} failed again ({again}); the lamp's own voice is asked for it (PAI_OWN_KEYS)",
                            voice.name()
                        );
                        voice.give_way(&again);
                        match first(&voice).await {
                            Ok(speech) => Ok(speech),
                            Err(lamps) => {
                                eprintln!(
                                    "pai-voice second: the lamp's own voice failed it too ({lamps}); the sentence could not be started"
                                );
                                Err(net::Error::Timeout(UNSAID))
                            }
                        }
                    }
                    Err(again) => {
                        eprintln!(
                            "pai-voice second: {} failed again ({again}); the sentence could not be started",
                            voice.name()
                        );
                        Err(net::Error::Timeout(UNSAID))
                    }
                }
            }
        }
    })
    .try_flatten()
    .boxed()
}

impl Net {
    /// A chat that omits the named functions.
    fn chat_omitting(
        &self,
        messages: Vec<Message>,
        without: &'static [&'static str],
    ) -> BoxStream<'static, net::Result<ChatEvent>> {
        if self.agent.is_some() {
            return handed_on(Err(net::Error::Protocol("legacy chat on agent route")));
        }
        let chat = self.chat.clone();
        let refused_to = self.refused_to.clone();
        let near = self.near_chat();
        stream::once(async move {
            if let Some((near_chat, taken, service)) = near {
                let answer = near_chat.send_without(&messages, None, without).await;
                match answer.as_ref().err().and_then(routes::fallback_why) {
                    Some(why) => {
                        taken.fell(service, &why);
                    }
                    None => return handed_on(answer.map(|answer| (Vec::new(), answer))),
                }
            }
            // A held line's request gives way as any other does: before
            // this, it failed even on a 401 (the first builder's read of
            // #8393).
            handed_on(match &refused_to {
                Some(refused) => own_or_relay(&chat, refused, &messages, None, without).await,
                None => chat
                    .send_without(&messages, None, without)
                    .await
                    .map(|answer| (Vec::new(), answer)),
            })
        })
        .flatten()
        .boxed()
    }

    /// The lamp's one voice: Gemini's, or the configured one; with the
    /// person's own Gemini voice (#8754), theirs over it.
    fn voice(&self) -> Voice {
        let lamps = match &self.gemini_tts {
            Some(gemini) => Voice::Gemini(gemini.clone()),
            None => Voice::Configured(self.tts.clone(), self.config.tts_provider.name()),
        };
        if let Some(phonon) = &self.phonon {
            return Voice::Phonon(phonon.clone(), Box::new(lamps));
        }
        match (&self.own_gemini, &self.own_pcm) {
            (Some((own, lost)), _) => Voice::OwnGemini(own.clone(), Box::new(lamps), lost.clone()),
            (None, Some((own, lost))) => Voice::OwnPcm(own.clone(), Box::new(lamps), lost.clone()),
            (None, None) => lamps,
        }
    }

    /// The turn's voice, and the same at its own address when that one is
    /// near (#2882). The person's own Gemini voice is never near: their key
    /// goes to Google alone (#8754).
    /// Whether Phonon is chosen but not up ([`net::PhononTts::down`]): the
    /// lamp's one voice says every piece then, and is warmed ahead.
    fn phonon_down(&self) -> bool {
        self.phonon.as_ref().is_some_and(|phonon| phonon.down())
    }

    fn turn_voice(&self) -> (Voice, Option<(Voice, Taken, Service)>) {
        // Phonon is on the lamp, and the person's own Gemini voice goes to
        // Google alone: neither is near, nor at another address.
        if self.own_gemini.is_some() || self.own_pcm.is_some() || self.phonon.is_some() {
            return (self.voice(), None);
        }
        if let Some((gemini, taken)) = self.near_gemini_tts() {
            return (
                Voice::Gemini(gemini),
                Some((self.voice(), taken, Service::Gemini)),
            );
        }
        match self.near_tts() {
            Some((tts, taken)) if self.gemini_tts.is_none() => (
                Voice::Configured(tts, self.config.tts_provider.name()),
                Some((self.voice(), taken, Service::Speech)),
            ),
            _ => (self.voice(), None),
        }
    }

    /// The configured voice the turn speaks in: near, or its own.
    fn turn_tts(&self) -> Arc<Tts> {
        self.near_tts()
            .map_or_else(|| self.tts.clone(), |(tts, _)| tts)
    }
}

impl Services for Net {
    fn agent_route(&self) -> bool {
        self.agent.is_some()
    }

    fn agent_chat(&self, words: String) -> BoxStream<'static, net::Result<ChatEvent>> {
        let Some(agent) = self.agent.clone() else {
            return handed_on(Err(net::Error::Protocol("no agent route")));
        };
        stream::once(async move { agent.send(words).await })
            .map_ok(|answer| {
                stream::try_unfold(answer, |mut answer| async move {
                    let event = answer.next().await?;
                    if answer.stopped_at_length() {
                        return Err(net::Error::Protocol("incomplete agent reply"));
                    }
                    Ok(event.map(|event| (event, answer)))
                })
            })
            .try_flatten()
            .boxed()
    }

    fn listen(&self) -> BoxFuture<'static, net::Result<Box<dyn Listener>>> {
        let config = self.config.clone();
        let near = self.near_hearing();
        // A line ending on "um" waits only if the service keeps it
        // (`PAI_SECOND_UNFINISHED_WAIT`, #3126).
        let fillers = crate::unfinished_words::on();
        Box::pin(async move {
            // Near, unless it fails on the link: then once at its own
            // address (#2882).
            if let Some((hearing, url, near)) = near {
                match SttStream::connect_hearing_fillers(&hearing, fillers).await {
                    Ok(stream) => return Ok(Box::new(stream) as Box<dyn Listener>),
                    Err(error) => match routes::fallback_why(&error) {
                        // Its own until the routes are next read (El's P2).
                        Some(why) => {
                            near.kept.hold("listening", &url);
                            routes::fell_back("listening", &why);
                        }
                        None => return Err(error),
                    },
                }
            }
            let stream = SttStream::connect_hearing_fillers(&config, fillers).await?;
            Ok(Box::new(stream) as Box<dyn Listener>)
        })
    }

    fn chat(&self, messages: Vec<Message>) -> BoxStream<'static, net::Result<ChatEvent>> {
        self.chat_told(messages, None)
    }

    fn chat_only(
        &self,
        messages: Vec<Message>,
        only: &'static [&'static str],
    ) -> BoxStream<'static, net::Result<ChatEvent>> {
        self.chat_told(messages, Some(only))
    }

    fn chat_without(
        &self,
        messages: Vec<Message>,
        without: &'static [&'static str],
    ) -> BoxStream<'static, net::Result<ChatEvent>> {
        self.chat_omitting(messages, without)
    }

    fn declares(&self, messages: &[Message], without: &[&str], name: &str) -> Option<bool> {
        Some(self.agent.is_none() && self.chat.declares(messages, without, name))
    }

    fn forced(&self, messages: &[Message], without: &[&str]) -> Option<Option<&'static str>> {
        if self.agent.is_some() {
            return Some(None);
        }
        Some(self.chat.forced(messages, without))
    }

    fn measured(&self, messages: &[Message], told: ChatTold) -> Option<(usize, usize)> {
        if self.agent.is_some() {
            return None;
        }
        Some(match told {
            ChatTold::Every => self.chat.measured(messages, None, &[]),
            ChatTold::Only(only) => self.chat.measured(messages, Some(only), &[]),
            ChatTold::Without(without) => self.chat.measured(messages, None, without),
        })
    }

    fn speak(&self, text: String) -> BoxStream<'static, net::Result<Vec<i16>>> {
        let (voice, own) = self.turn_voice();
        in_one_voice_near(voice, own, text, None)
    }

    fn speak_for(
        &self,
        text: String,
        turn: net::Turn,
    ) -> BoxStream<'static, net::Result<Vec<i16>>> {
        let (voice, own) = self.turn_voice();
        in_one_voice_near(voice, own, text, Some(turn))
    }

    fn spoken(&self, request: u64) {
        // The near voice's pieces too, kept while its address stays (#2882).
        let near = self
            .near
            .as_ref()
            .and_then(|near| near.tts.lock().ok()?.as_ref().map(|(_, tts)| tts.clone()));
        for tts in std::iter::once(self.tts.clone()).chain(near) {
            if let Some(told) = tts.told(request) {
                eprintln!("pai-voice second: {told}");
            }
        }
    }

    fn sees(&self) -> bool {
        self.agent.is_none() && self.chat.sees()
    }

    fn open_speech_ahead(&self, request: u64) {
        // The configured voice only when it is the lamp's one voice, and
        // not while the person's Gemini voice or Phonon speaks (#8754); with
        // Phonon chosen but not up, the lamp's voice says every piece, so
        // its socket is opened ahead (the Reviewer-lead's P3 2 on #8768's
        // pull request).
        if !self.speech_socket
            || self.gemini_tts.is_some()
            || self.speaks_the_persons_gemini()
            || self.speaks_the_persons_pcm()
            || (self.phonon.is_some() && !self.phonon_down())
        {
            return;
        }
        let tts = self.turn_tts();
        tokio::spawn(async move { tts.open_ahead(request).await });
    }

    fn turn_begins(&self) {
        let Some(near) = &self.near else {
            return;
        };
        let latest = near.kept.latest();
        if let Ok(mut turn) = near.turn.lock() {
            *turn = (
                turn.0.wrapping_add(1),
                // Not one that failed since the routes were read (El's P2).
                Routes {
                    chat: latest
                        .chat
                        .filter(|url| near.routable.chat && !near.kept.held("chat", url)),
                    speech: latest
                        .speech
                        .filter(|url| near.routable.speech && !near.kept.held("speech", url)),
                    listening: None,
                    gemini: latest
                        .gemini
                        .filter(|url| near.routable.gemini && !near.kept.held("gemini", url)),
                },
            );
        }
    }

    fn link_back(&self) {
        if let Some(near) = &self.near {
            near.kept.ask_again();
        }
    }

    fn warm(&self) -> BoxFuture<'static, ()> {
        // The turn's chat and voice, near or their own (#2882); the
        // person's own Gemini voice while it speaks (#8754), at Google.
        let gemini = match &self.own_gemini {
            Some((own, _)) if self.speaks_the_persons_gemini() => Some(own.clone()),
            _ => self
                .near_gemini_tts()
                .map(|(tts, _)| tts)
                .or_else(|| self.gemini_tts.clone()),
        };
        let chat = self.warm_chat.then(|| {
            self.near_chat()
                .map_or_else(|| self.chat.clone(), |(chat, _, _)| chat)
        });
        // The configured voice only when it is the lamp's one voice, and
        // not while Phonon speaks (#8754, the test lamp on #8768: it was
        // opened ahead at every line, though Phonon said every piece). With
        // Phonon chosen but not up (stopped, crashed, fetching its model),
        // the lamp's voice says every piece, so it is warmed ahead (the
        // Reviewer-lead's P3 2 on #8768's pull request).
        let phonon_speaks = self.phonon.is_some() && !self.phonon_down();
        let configured = (self.warm_speech
            && gemini.is_none()
            && !phonon_speaks
            && !self.speaks_the_persons_pcm())
        .then(|| self.turn_tts());
        let provider = self.config.tts_provider.name();
        Box::pin(async move {
            let speech = async {
                if let Some(gemini) = gemini
                    && let Some((status, took)) = gemini.warm().await
                {
                    eprintln!(
                        "pai-voice second: Gemini's speech connection opened ahead in {} ms (HTTP {status})",
                        took.as_millis()
                    );
                }
            };
            let chatting = async {
                if let Some(chat) = chat
                    && let Some((status, took)) = chat.warm().await
                {
                    eprintln!(
                        "pai-voice second: the chat's connection opened ahead in {} ms (HTTP {status})",
                        took.as_millis()
                    );
                }
            };
            let configured_speech = async {
                if let Some(tts) = configured
                    && let Some((status, took)) = tts.warm().await
                {
                    eprintln!(
                        "pai-voice second: {provider}: the speech connection opened ahead in {} ms (HTTP {status})",
                        took.as_millis()
                    );
                }
            };
            tokio::join!(speech, chatting, configured_speech);
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::second_config::TtsProvider;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// What a stand-in reads of one connection: the request's head, or
    /// `None` if it closed first, as a bare connect from another test does.
    async fn head_of(socket: &mut tokio::net::TcpStream) -> Option<Vec<u8>> {
        let mut request = Vec::new();
        let mut buffer = [0; 4096];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = socket.read(&mut buffer).await.ok()?;
            if n == 0 {
                return None;
            }
            request.extend_from_slice(&buffer[..n]);
        }
        Some(request)
    }

    const NOT_HERE: &str =
        "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";

    /// The next connection whose request carries `key`, the test's own, within
    /// 500 ms. Any other is answered 404 and not counted: another test's
    /// client, on a port the host has given again, made one of these count 3
    /// for 2 in a full `--lib` run (#1569 row 50). A connection that sends no
    /// whole request head within 200 ms is passed over too, so one left open
    /// and silent can't hold the stand-in (the reviewer on #2316).
    async fn next_ours(
        listener: &tokio::net::TcpListener,
        key: &str,
    ) -> Option<tokio::net::TcpStream> {
        let until = tokio::time::Instant::now() + std::time::Duration::from_millis(500);
        loop {
            let (mut socket, _) = tokio::time::timeout_at(until, listener.accept())
                .await
                .ok()?
                .ok()?;
            let read_until =
                until.min(tokio::time::Instant::now() + std::time::Duration::from_millis(200));
            match tokio::time::timeout_at(read_until, head_of(&mut socket)).await {
                Ok(Some(head)) if head.windows(key.len()).any(|w| w == key.as_bytes()) => {
                    return Some(socket);
                }
                Ok(Some(_)) => {
                    let _ = socket.write_all(NOT_HERE.as_bytes()).await;
                }
                Ok(None) | Err(_) => {}
            }
        }
    }

    /// A local plain HTTP server answering one request carrying `key` with
    /// `head` and `body`; whether one came is read from the handle.
    async fn server(
        head: &'static str,
        body: Vec<u8>,
        key: &'static str,
    ) -> (String, tokio::task::JoinHandle<usize>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let Some(mut socket) = next_ours(&listener, key).await else {
                return 0;
            };
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            socket.write_all(head.as_bytes()).await.unwrap();
            socket.write_all(&body).await.unwrap();
            1
        });
        (format!("http://{address}"), task)
    }

    const PCM: &str =
        "HTTP/1.1 200 OK\r\ncontent-type: application/octet-stream\r\nconnection: close\r\n\r\n";

    async fn said(speech: BoxStream<'static, net::Result<Vec<i16>>>) -> Vec<i16> {
        speech
            .map(|packet| packet.unwrap())
            .collect::<Vec<_>>()
            .await
            .concat()
    }

    fn bytes(samples: &[i16]) -> Vec<u8> {
        samples.iter().flat_map(|s| s.to_le_bytes()).collect()
    }

    /// A local plain HTTP server answering each request carrying `key`, on
    /// its own connection, with the next of `answers`; how many came is read
    /// from the handle.
    async fn servers(
        answers: Vec<(&'static str, Vec<u8>)>,
        key: &'static str,
    ) -> (String, tokio::task::JoinHandle<usize>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let mut came = 0;
            for (head, body) in answers {
                let Some(mut socket) = next_ours(&listener, key).await else {
                    break;
                };
                came += 1;
                socket.write_all(head.as_bytes()).await.unwrap();
                socket.write_all(&body).await.unwrap();
            }
            came
        });
        (format!("http://{address}"), task)
    }

    /// #1569 row 50: a request without the test's own key, such as another
    /// test's client finding this port, is answered 404 and not counted,
    /// nor is a bare connect; the test's own is answered and counted.
    #[tokio::test]
    async fn a_stand_in_counts_only_its_own_tests_requests() {
        let (url, came) = servers(vec![(PCM, bytes(&[1]))], "ours-key").await;
        let address = url.trim_start_matches("http://").to_owned();
        let ask = |key: &'static str| {
            let address = address.clone();
            async move {
                let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
                socket
                    .write_all(
                        format!("POST / HTTP/1.1\r\nx-goog-api-key: {key}\r\n\r\n").as_bytes(),
                    )
                    .await
                    .unwrap();
                let mut answer = Vec::new();
                socket.read_to_end(&mut answer).await.unwrap();
                String::from_utf8_lossy(&answer).into_owned()
            }
        };
        drop(tokio::net::TcpStream::connect(&address).await.unwrap());
        // One left open and silent is passed over, not waited on (the
        // reviewer on #2316); the whole check is bounded, so a stand-in that
        // waited on it fails here rather than hanging.
        let _silent = tokio::net::TcpStream::connect(&address).await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            assert!(ask("theirs-key").await.starts_with("HTTP/1.1 404"));
            assert!(ask("ours-key").await.starts_with("HTTP/1.1 200"));
        })
        .await
        .expect("the stand-in waited on a silent connection");
        assert_eq!(came.await.unwrap(), 1);
    }

    const REFUSED: &str =
        "HTTP/1.1 429 Too Many Requests\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";

    fn gemini_event(samples: &[i16]) -> Vec<u8> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let event = serde_json::json!({"candidates": [{"content": {"parts": [
            {"inlineData": {"mimeType": "audio/l16; rate=24000; channels=1",
                "data": STANDARD.encode(bytes(samples))}}
        ]}}]});
        format!("data: {event}\n\n").into_bytes()
    }

    pub(crate) const SSE: &str =
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";

    /// #1712, one voice per lamp: a sentence Gemini refuses is asked of
    /// Gemini once more, and said when it answers; refused again, it fails
    /// with [`UNSAID`], for the player to say with the next piece (#4338).
    /// No other voice is ever asked.
    #[tokio::test]
    async fn a_sentence_the_voice_cannot_start_is_asked_once_more_never_of_another() {
        let (gemini_url, gemini_asked) = servers(
            vec![(REFUSED, Vec::new()), (SSE, gemini_event(&[7, 9]))],
            "g-once-more",
        )
        .await;
        let gemini = Arc::new(GeminiTts::new(&gemini_url, "tts", "g-once-more", "Kore").unwrap());
        let samples = said(in_one_voice(
            Voice::Gemini(gemini),
            "Hello there.".into(),
            None,
        ))
        .await;
        assert_eq!(samples, [7, 9], "Gemini's own level, on its second asking");
        assert_eq!(gemini_asked.await.unwrap(), 2);

        let (gemini_url, gemini_asked) = servers(
            vec![
                (REFUSED, Vec::new()),
                (REFUSED, Vec::new()),
                (SSE, gemini_event(&[1])),
            ],
            "g-once-more",
        )
        .await;
        let gemini = Arc::new(GeminiTts::new(&gemini_url, "tts", "g-once-more", "Kore").unwrap());
        let results: Vec<_> = in_one_voice(Voice::Gemini(gemini), "Hello there.".into(), None)
            .collect()
            .await;
        assert!(
            matches!(results.as_slice(), [Err(error)] if unsaid(error)),
            "not said, and said so: {results:?}"
        );
        assert_eq!(gemini_asked.await.unwrap(), 2, "asked twice, no more");
    }

    /// The same for the configured voice: once more, then [`UNSAID`].
    #[tokio::test]
    async fn the_configured_voice_is_asked_once_more_then_not() {
        let (openai, asked) = servers(
            vec![(REFUSED, Vec::new()), (PCM, bytes(&[100, -100]))],
            "k-once-more",
        )
        .await;
        let tts = Arc::new(Tts::with(TtsProvider::OpenAi, &openai, "k-once-more", None).unwrap());
        let samples = said(in_one_voice(
            Voice::Configured(tts, "OpenAI"),
            "Hello there.".into(),
            None,
        ))
        .await;
        // The configured voice's level, +6 dB.
        assert_eq!(samples, [200, -200]);
        assert_eq!(asked.await.unwrap(), 2);
        let (openai, asked) = servers(
            vec![(REFUSED, Vec::new()), (REFUSED, Vec::new())],
            "k-once-more",
        )
        .await;
        let tts = Arc::new(Tts::with(TtsProvider::OpenAi, &openai, "k-once-more", None).unwrap());
        let results: Vec<_> = in_one_voice(
            Voice::Configured(tts, "OpenAI"),
            "Hello there.".into(),
            None,
        )
        .collect()
        .await;
        assert!(
            matches!(results.as_slice(), [Err(error)] if unsaid(error)),
            "not said, and said so: {results:?}"
        );
        assert_eq!(asked.await.unwrap(), 2);
    }

    /// #4338 (lamp-3e83, 29 Oct): a piece of a turn's answer the configured
    /// voice fails to start is asked again on a connection of its own
    /// ([`net::Tts::speak_fresh`]), and said when it answers.
    #[tokio::test]
    async fn a_turns_piece_not_started_is_asked_again_on_its_own_connection() {
        let (openai, asked) = servers(
            vec![(REFUSED, Vec::new()), (PCM, bytes(&[100, -100]))],
            "k-fresh",
        )
        .await;
        let tts = Arc::new(Tts::with(TtsProvider::OpenAi, &openai, "k-fresh", None).unwrap());
        let turn = net::Turn {
            request: 4338,
            heard_at: std::time::Instant::now(),
        };
        let samples = said(in_one_voice(
            Voice::Configured(tts, "OpenAI"),
            "Hello there.".into(),
            Some(turn),
        ))
        .await;
        assert_eq!(samples, [200, -200], "said on its second asking");
        assert_eq!(asked.await.unwrap(), 2);
    }

    /// The journal says "on a connection of its own" only when the second
    /// asking takes one: the configured voice for a turn's piece, never
    /// Gemini or speech with no turn (El's P3 on #4345).
    #[test]
    fn only_a_turns_piece_in_the_configured_voice_is_asked_on_its_own_connection() {
        let turn = Some(net::Turn {
            request: 4345,
            heard_at: std::time::Instant::now(),
        });
        let tts =
            Arc::new(Tts::with(TtsProvider::OpenAi, "http://127.0.0.1:9", "k", None).unwrap());
        let gemini = Arc::new(GeminiTts::new("http://127.0.0.1:9", "tts", "k", "Kore").unwrap());
        assert!(Voice::Configured(tts.clone(), "OpenAI").asks_fresh(turn));
        assert!(!Voice::Configured(tts, "OpenAI").asks_fresh(None));
        assert!(!Voice::Gemini(gemini.clone()).asks_fresh(turn));
        assert!(!Voice::Gemini(gemini).asks_fresh(None));
    }

    /// #1844's C: a voice whose host takes the connection and never answers
    /// is given 4 s a try, twice, and the sentence fails with [`UNSAID`],
    /// which the player says with the next piece, so the turn goes on.
    #[tokio::test(start_paused = true)]
    async fn a_voice_that_never_answers_is_given_four_seconds_twice() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let held = tokio::spawn(async move {
            let mut kept = Vec::new();
            while let Ok((socket, _)) = listener.accept().await {
                kept.push(socket);
            }
        });
        let tts = Arc::new(
            Tts::with(
                TtsProvider::ElevenLabs,
                &format!("http://{address}"),
                "k",
                Some("v"),
            )
            .unwrap(),
        );
        let began = tokio::time::Instant::now();
        let results: Vec<_> = in_one_voice(
            Voice::Configured(tts, "ElevenLabs"),
            "Hello there.".into(),
            None,
        )
        .collect()
        .await;
        assert!(
            matches!(results.as_slice(), [Err(error)] if unsaid(error)),
            "{results:?}"
        );
        let took = began.elapsed();
        assert!(
            took >= 2 * START_WITHIN && took < 2 * START_WITHIN + std::time::Duration::from_secs(1),
            "{took:?}"
        );
        held.abort();
    }

    /// The person's own ElevenLabs key, and the lamp's own voice's.
    const PERSONS_KEY: &str = "sk-planted-8394-own";
    const PERSONS_VOICE: &str = "PersonVoice8394";
    const LAMPS_KEY: &str = "k-lamps-8394";

    /// A local plain HTTP server answering every request carrying `key`,
    /// each on its own connection, `after` it came, with `head` and `body`;
    /// each such request's body as it came. Any other is answered 404 and
    /// not kept, as [`next_ours`] does.
    async fn recording(
        head: String,
        body: Vec<u8>,
        key: &'static str,
        after: std::time::Duration,
    ) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let kept = bodies.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let (kept, head, body) = (kept.clone(), head.clone(), body.clone());
                tokio::spawn(async move {
                    let mut read = Vec::new();
                    let mut buffer = [0; 4096];
                    let end = loop {
                        if let Some(end) = read.windows(4).position(|w| w == b"\r\n\r\n") {
                            break end + 4;
                        }
                        match socket.read(&mut buffer).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => read.extend_from_slice(&buffer[..n]),
                        }
                    };
                    let request = String::from_utf8_lossy(&read[..end]).to_lowercase();
                    if !request.contains(key) {
                        let _ = socket.write_all(NOT_HERE.as_bytes()).await;
                        return;
                    }
                    let length: usize = request
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .map_or(0, |n| n.trim().parse().unwrap());
                    while read.len() < end + length {
                        match socket.read(&mut buffer).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => read.extend_from_slice(&buffer[..n]),
                        }
                    }
                    kept.lock()
                        .unwrap()
                        .push(String::from_utf8_lossy(&read[end..end + length]).into_owned());
                    tokio::time::sleep(after).await;
                    let _ = socket.write_all(head.as_bytes()).await;
                    let _ = socket.write_all(&body).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        (format!("http://{address}"), bodies)
    }

    /// An answer's head with `status` and a body of `length` bytes.
    fn answer_head(status: u16, length: usize) -> String {
        format!("HTTP/1.1 {status} X\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n")
    }

    /// The person's own ElevenLabs voice at `own`, with the lamp's own at
    /// `lamps` to fall back to (#8367), on a refusal state of its own.
    fn persons_voice(own: &str, lamps: &str, lost: &Arc<net::OwnVoiceLost>) -> Voice {
        let lamps = Tts::with(TtsProvider::ElevenLabs, lamps, LAMPS_KEY, None).unwrap();
        let own = Tts::with(
            TtsProvider::ElevenLabs,
            own,
            PERSONS_KEY,
            Some(PERSONS_VOICE),
        )
        .unwrap()
        .with_lamps_voice(lamps)
        .with_lost(lost.clone());
        Voice::Configured(Arc::new(own), "ElevenLabs")
    }

    /// The speech's samples, or the error it ended with.
    async fn spoken(speech: BoxStream<'static, net::Result<Vec<i16>>>) -> net::Result<Vec<i16>> {
        let packets: Vec<_> = speech.collect().await;
        packets
            .into_iter()
            .collect::<net::Result<Vec<_>>>()
            .map(|packets| packets.concat())
    }

    /// The texts the voice at a [`recording`] server was asked to say.
    fn texts(asked: &Mutex<Vec<String>>) -> Vec<String> {
        asked
            .lock()
            .unwrap()
            .iter()
            .map(|body| {
                let body: serde_json::Value = serde_json::from_str(body).unwrap();
                body["text"].as_str().unwrap().to_owned()
            })
            .collect()
    }

    fn turn_of(request: u64) -> Option<net::Turn> {
        Some(net::Turn {
            request,
            heard_at: std::time::Instant::now(),
        })
    }

    /// #8394's P2 (the first builder, 24 Nov 15:04): the person's own voice
    /// failing a sentence for another reason than a refusal (a 422, a voice
    /// the model or plan won't speak, which the keys helper's check can't
    /// catch; a 429; a 5xx) is asked once more, as any sentence is, and then
    /// it is said in the lamp's own voice after the one notice; before, it
    /// was left unsaid, and every reply after it silent until the voice
    /// restarted. Every sentence after is the lamp's, the person's voice not
    /// asked again. A refusal (401) is as before: the lamp's voice at once,
    /// with no second asking of theirs.
    #[tokio::test]
    async fn the_persons_voice_failing_twice_gives_way_to_the_lamps_own() {
        for status in [422, 429, 503, 401] {
            let refusal = br#"{"detail":{"status":"refused_8394"}}"#.to_vec();
            let (own_url, own_asked) = recording(
                answer_head(status, refusal.len()),
                refusal,
                PERSONS_KEY,
                std::time::Duration::ZERO,
            )
            .await;
            let (lamps_url, lamps_asked) = recording(
                answer_head(200, 4),
                bytes(&[5, 6]),
                LAMPS_KEY,
                std::time::Duration::ZERO,
            )
            .await;
            let lost = Arc::new(net::OwnVoiceLost::default());
            let voice = persons_voice(&own_url, &lamps_url, &lost);
            assert_eq!(
                spoken(in_one_voice(
                    voice.clone(),
                    "Hello there.".into(),
                    turn_of(8394)
                ))
                .await,
                Ok(vec![10, 12]),
                "HTTP {status}: said, in the lamp's own voice"
            );
            assert_eq!(
                spoken(in_one_voice(voice, "And again.".into(), turn_of(8394))).await,
                Ok(vec![10, 12]),
                "HTTP {status}: the next sentence too"
            );
            assert_eq!(
                own_asked.lock().unwrap().len(),
                if status == 401 { 1 } else { 2 },
                "HTTP {status}: the person's voice asked once more at most, then never again"
            );
            assert_eq!(
                texts(&lamps_asked),
                [
                    format!("{} Hello there.", net::OWN_VOICE_LOST_LINE),
                    "And again.".to_owned()
                ],
                "HTTP {status}: the notice said once, with the first sentence"
            );
            let journal = lost.said();
            assert_eq!(journal.len(), 2, "HTTP {status}: {journal:?}");
            assert!(
                journal[0].contains(&format!("HTTP {status})"))
                    && journal[0].contains("the lamp's own voice from now on"),
                "{journal:?}"
            );
            assert!(
                journal[1].contains("told once, in the lamp's own voice"),
                "{journal:?}"
            );
            for line in &journal {
                assert!(
                    !line.contains(PERSONS_KEY) && !line.contains(PERSONS_VOICE),
                    "{line}"
                );
            }
        }
    }

    /// #8394's P2: the person's own voice whose first sound comes later than
    /// [`START_WITHIN`] each time it is asked is given its two tries, as any
    /// voice is, and then the lamp's own voice says the sentence after the
    /// notice; before, it was left unsaid.
    #[tokio::test(start_paused = true)]
    async fn the_persons_voice_too_slow_twice_gives_way_to_the_lamps_own() {
        // A 1 ms tick: the paused clock then steps by 1 ms while an answer
        // is read off a local socket, rather than jumping to the next
        // deadline, the 4 s the lamp's own voice is given.
        let tick = tokio::spawn(async {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            }
        });
        let (own_url, own_asked) = recording(
            answer_head(200, 4),
            bytes(&[1, 2]),
            PERSONS_KEY,
            START_WITHIN + std::time::Duration::from_secs(1),
        )
        .await;
        let (lamps_url, lamps_asked) = recording(
            answer_head(200, 4),
            bytes(&[5, 6]),
            LAMPS_KEY,
            std::time::Duration::ZERO,
        )
        .await;
        let lost = Arc::new(net::OwnVoiceLost::default());
        let began = tokio::time::Instant::now();
        let said = spoken(in_one_voice(
            persons_voice(&own_url, &lamps_url, &lost),
            "Hello there.".into(),
            turn_of(8394),
        ))
        .await;
        let took = began.elapsed();
        tick.abort();
        assert_eq!(said, Ok(vec![10, 12]), "said, in the lamp's own voice");
        assert!(
            took >= 2 * START_WITHIN && took < 2 * START_WITHIN + std::time::Duration::from_secs(1),
            "{took:?}"
        );
        assert_eq!(
            own_asked.lock().unwrap().len(),
            2,
            "asked once more, no more"
        );
        assert_eq!(
            texts(&lamps_asked),
            [format!("{} Hello there.", net::OWN_VOICE_LOST_LINE)]
        );
        let journal = lost.said();
        assert_eq!(journal.len(), 2, "{journal:?}");
        assert!(
            journal[0].contains("speech's first sound timed out"),
            "{journal:?}"
        );
    }

    /// The lamp's own voice failing a sentence, once the person's gave way,
    /// is asked as any voice is, and never more: after a refusal (401) and
    /// the lamp's voice failing twice, or after the person's voice failing
    /// twice (503) and the lamp's once, the sentence is left for the next
    /// piece ([`UNSAID`]), as before.
    #[tokio::test]
    async fn the_lamps_own_voice_failing_too_is_asked_no_more() {
        for (status, own_tries, lamps_tries) in [(401, 1, 2), (503, 2, 1)] {
            let (own_url, own_asked) = recording(
                answer_head(status, 0),
                Vec::new(),
                PERSONS_KEY,
                std::time::Duration::ZERO,
            )
            .await;
            let (lamps_url, lamps_asked) = recording(
                answer_head(503, 0),
                Vec::new(),
                LAMPS_KEY,
                std::time::Duration::ZERO,
            )
            .await;
            let lost = Arc::new(net::OwnVoiceLost::default());
            let said = spoken(in_one_voice(
                persons_voice(&own_url, &lamps_url, &lost),
                "Hello there.".into(),
                turn_of(8394),
            ))
            .await;
            assert!(
                matches!(&said, Err(error) if unsaid(error)),
                "HTTP {status}: {said:?}"
            );
            assert_eq!(own_asked.lock().unwrap().len(), own_tries, "HTTP {status}");
            assert_eq!(
                lamps_asked.lock().unwrap().len(),
                lamps_tries,
                "HTTP {status}"
            );
        }
    }

    /// The person's own Gemini voice at `own` (#8754), with the lamp's own
    /// ElevenLabs voice at `lamps` to fall back to, on a refusal state of
    /// its own.
    fn persons_gemini_voice(own: &str, lamps: &str, lost: &Arc<net::OwnVoiceLost>) -> Voice {
        let lamps = Tts::with(TtsProvider::ElevenLabs, lamps, LAMPS_KEY, None).unwrap();
        let own = GeminiTts::persons(own, "m-tts", PERSONS_GEMINI_KEY, "Puck").unwrap();
        Voice::OwnGemini(
            Arc::new(own),
            Box::new(Voice::Configured(Arc::new(lamps), "ElevenLabs")),
            lost.clone(),
        )
    }

    const PERSONS_GEMINI_KEY: &str = "aiza-planted-8754-own";

    /// #8754: the person's own Gemini voice says each sentence while Google
    /// takes it, the lamp's voice never asked. A refusal of their key (401,
    /// 403, or a 400 whose body says the key) gives way at once, with no
    /// second asking; any other failure (a plain 400, a 429, a 5xx) is asked
    /// once more and then gives way, as ElevenLabs' does. Either way the
    /// sentence and every one after are said in the lamp's own voice, after
    /// the one notice that names Gemini; the journal names neither the key
    /// nor the voice.
    #[tokio::test]
    async fn the_persons_gemini_voice_failing_twice_or_refused_gives_way_to_the_lamps_own() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let event = serde_json::json!({"candidates": [{"content": {"parts": [
            {"inlineData": {"mimeType": "audio/L16;codec=pcm;rate=24000", "data": STANDARD.encode(bytes(&[3, 4]))}}
        ]}}]});
        let sse = format!("data: {event}\r\n\r\n").into_bytes();
        let (own_url, own_asked) = recording(
            answer_head(200, sse.len()),
            sse,
            PERSONS_GEMINI_KEY,
            std::time::Duration::ZERO,
        )
        .await;
        let (lamps_url, lamps_asked) = recording(
            answer_head(200, 4),
            bytes(&[5, 6]),
            LAMPS_KEY,
            std::time::Duration::ZERO,
        )
        .await;
        let lost = Arc::new(net::OwnVoiceLost::default());
        let voice = persons_gemini_voice(&own_url, &lamps_url, &lost);
        assert!(voice.speaks_the_persons());
        assert_eq!(
            spoken(in_one_voice(voice, "Hello there.".into(), turn_of(8754))).await,
            Ok(vec![3, 4]),
            "the person's Gemini voice, as it is"
        );
        assert_eq!(own_asked.lock().unwrap().len(), 1);
        assert!(lamps_asked.lock().unwrap().is_empty());
        assert!(lost.said().is_empty());

        let bad_key = br#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT","details":[{"reason":"API_KEY_INVALID"}]}}"#.to_vec();
        let plain =
            br#"{"error":{"code":400,"message":"no","status":"INVALID_ARGUMENT"}}"#.to_vec();
        for (status, body, own_tries, refused) in [
            (401, Vec::new(), 1, true),
            (403, Vec::new(), 1, true),
            (400, bad_key, 1, true),
            (400, plain, 2, false),
            (429, Vec::new(), 2, false),
            (503, Vec::new(), 2, false),
        ] {
            let (own_url, own_asked) = recording(
                answer_head(status, body.len()),
                body,
                PERSONS_GEMINI_KEY,
                std::time::Duration::ZERO,
            )
            .await;
            let (lamps_url, lamps_asked) = recording(
                answer_head(200, 4),
                bytes(&[5, 6]),
                LAMPS_KEY,
                std::time::Duration::ZERO,
            )
            .await;
            let lost = Arc::new(net::OwnVoiceLost::default());
            let voice = persons_gemini_voice(&own_url, &lamps_url, &lost);
            assert_eq!(
                spoken(in_one_voice(
                    voice.clone(),
                    "Hello there.".into(),
                    turn_of(8754)
                ))
                .await,
                Ok(vec![10, 12]),
                "HTTP {status}: said, in the lamp's own voice"
            );
            assert!(!voice.speaks_the_persons(), "HTTP {status}");
            assert_eq!(
                spoken(in_one_voice(voice, "And again.".into(), turn_of(8754))).await,
                Ok(vec![10, 12]),
                "HTTP {status}: the next sentence too"
            );
            assert_eq!(own_asked.lock().unwrap().len(), own_tries, "HTTP {status}");
            assert_eq!(
                texts(&lamps_asked),
                [
                    format!("{} Hello there.", net::own_voice_lost_line("Gemini")),
                    "And again.".to_owned()
                ],
                "HTTP {status}: the notice said once, with the first sentence"
            );
            let journal = lost.said();
            assert_eq!(journal.len(), 2, "HTTP {status}: {journal:?}");
            if refused {
                assert!(
                    journal[0].starts_with(
                        "pai-voice second: Gemini refused the person's own key or voice"
                    ),
                    "{journal:?}"
                );
            } else {
                assert!(
                    journal[0].starts_with(
                        "pai-voice second: the person's own Gemini voice failed a sentence twice"
                    ),
                    "{journal:?}"
                );
            }
            for line in &journal {
                assert!(!line.contains("ElevenLabs"), "{line}");
                assert!(
                    !line.contains(PERSONS_GEMINI_KEY) && !line.contains("Puck"),
                    "{line}"
                );
            }
        }
        assert_eq!(
            net::own_voice_lost_line("Gemini"),
            "Your Gemini voice isn't working right now, so I'm back to my own voice."
        );
        assert_eq!(
            net::own_voice_lost_line("ElevenLabs"),
            net::OWN_VOICE_LOST_LINE
        );
    }

    /// The person's own Gradium or HeyGen voice at `own`, with the lamp's own
    /// ElevenLabs voice at `lamps` to fall back to, on a refusal state of its
    /// own.
    fn persons_pcm_voice(
        provider: crate::second_config::PcmProvider,
        own: &str,
        lamps: &str,
        lost: &Arc<net::OwnVoiceLost>,
    ) -> Voice {
        let lamps = Tts::with(TtsProvider::ElevenLabs, lamps, LAMPS_KEY, None).unwrap();
        let own = PcmTts::persons(provider, own, PERSONS_PCM_KEY, "NoJdNY6JTz").unwrap();
        Voice::OwnPcm(
            Arc::new(own),
            Box::new(Voice::Configured(Arc::new(lamps), "ElevenLabs")),
            lost.clone(),
        )
    }

    const PERSONS_PCM_KEY: &str = "planted-pcm-key-own";

    /// The person's own Gradium or HeyGen voice says each sentence while the
    /// service takes it, the lamp's voice never asked. A refusal of their key
    /// (401, 403) gives way at once, with no second asking; any other
    /// failure (a plain 400, an empty credit 402, a limit 429, a 5xx) is
    /// asked once more and then gives way, as ElevenLabs' does. Either way
    /// the sentence and every one after are said in the lamp's own voice,
    /// after the one notice that names the service; the journal names
    /// neither the key nor the voice.
    #[tokio::test]
    async fn the_persons_gradium_or_heygen_voice_failing_twice_or_refused_gives_way_to_the_lamps_own()
     {
        use crate::second_config::PcmProvider;
        for provider in [PcmProvider::Gradium, PcmProvider::HeyGen] {
            let name = provider.name();
            let (own_url, own_asked) = recording(
                answer_head(200, 4),
                bytes(&[3, 4]),
                PERSONS_PCM_KEY,
                std::time::Duration::ZERO,
            )
            .await;
            let (lamps_url, lamps_asked) = recording(
                answer_head(200, 4),
                bytes(&[5, 6]),
                LAMPS_KEY,
                std::time::Duration::ZERO,
            )
            .await;
            let lost = Arc::new(net::OwnVoiceLost::default());
            let voice = persons_pcm_voice(provider, &own_url, &lamps_url, &lost);
            assert!(voice.speaks_the_persons());
            assert_eq!(voice.name(), format!("the person's {name} voice"));
            assert_eq!(
                spoken(in_one_voice(voice, "Hello there.".into(), turn_of(8754))).await,
                Ok(vec![3, 4]),
                "{name}: the person's voice, as it is"
            );
            assert_eq!(own_asked.lock().unwrap().len(), 1);
            assert!(lamps_asked.lock().unwrap().is_empty());
            assert!(lost.said().is_empty());

            for (status, own_tries, refused) in [
                (401, 1, true),
                (403, 1, true),
                (400, 2, false),
                (402, 2, false),
                (429, 2, false),
                (503, 2, false),
            ] {
                let (own_url, own_asked) = recording(
                    answer_head(status, 0),
                    Vec::new(),
                    PERSONS_PCM_KEY,
                    std::time::Duration::ZERO,
                )
                .await;
                let (lamps_url, lamps_asked) = recording(
                    answer_head(200, 4),
                    bytes(&[5, 6]),
                    LAMPS_KEY,
                    std::time::Duration::ZERO,
                )
                .await;
                let lost = Arc::new(net::OwnVoiceLost::default());
                let voice = persons_pcm_voice(provider, &own_url, &lamps_url, &lost);
                assert_eq!(
                    spoken(in_one_voice(
                        voice.clone(),
                        "Hello there.".into(),
                        turn_of(8754)
                    ))
                    .await,
                    Ok(vec![10, 12]),
                    "{name} HTTP {status}: said, in the lamp's own voice"
                );
                assert!(!voice.speaks_the_persons(), "{name} HTTP {status}");
                assert_eq!(
                    spoken(in_one_voice(voice, "And again.".into(), turn_of(8754))).await,
                    Ok(vec![10, 12]),
                    "{name} HTTP {status}: the next sentence too"
                );
                assert_eq!(
                    own_asked.lock().unwrap().len(),
                    own_tries,
                    "{name} HTTP {status}"
                );
                assert_eq!(
                    texts(&lamps_asked),
                    [
                        format!("{} Hello there.", net::own_voice_lost_line(name)),
                        "And again.".to_owned()
                    ],
                    "{name} HTTP {status}: the notice said once, with the first sentence"
                );
                let journal = lost.said();
                assert_eq!(journal.len(), 2, "{name} HTTP {status}: {journal:?}");
                if refused {
                    assert!(
                        journal[0].starts_with(&format!(
                            "pai-voice second: {name} refused the person's own key or voice"
                        )),
                        "{journal:?}"
                    );
                } else {
                    assert!(
                        journal[0].starts_with(&format!(
                            "pai-voice second: the person's own {name} voice failed a sentence twice"
                        )),
                        "{journal:?}"
                    );
                }
                for line in &journal {
                    assert!(!line.contains("ElevenLabs"), "{line}");
                    assert!(
                        !line.contains(PERSONS_PCM_KEY) && !line.contains("NoJdNY6JTz"),
                        "{line}"
                    );
                }
            }
        }
        assert_eq!(
            net::own_voice_lost_line("HeyGen"),
            "Your HeyGen voice isn't working right now, so I'm back to my own voice."
        );
    }

    /// With the person's own Gradium or HeyGen voice, the turn's voice is
    /// theirs at its own address, never a near one: their key goes to the
    /// service alone, and the lamp's one voice is kept behind it for the
    /// fallback.
    #[test]
    fn the_persons_pcm_voice_is_never_near_and_keeps_the_lamps_voice_behind_it() {
        use crate::second_config::{OwnPcmVoice, PcmProvider};
        let mut config = config_at(
            "own-pcm-voice",
            "k-relay",
            "http://127.0.0.1:9",
            "http://127.0.0.1:9",
        );
        config.hosted.own_pcm_voice = Some(OwnPcmVoice {
            provider: PcmProvider::Gradium,
            key: crate::second_config::Key::for_test("gd-planted"),
            voice: "NoJdNY6JTz-VJLwz".into(),
        });
        let lost = Arc::new(net::OwnVoiceLost::default());
        let net = Net::new(config, Arc::new(Vec::new))
            .unwrap()
            .speaking_in_the_persons_pcm_voice_at("http://127.0.0.1:9", lost.clone());
        let (voice, near) = net.turn_voice();
        assert!(near.is_none());
        assert!(
            matches!(&voice, Voice::OwnPcm(_, lamps, _) if matches!(**lamps, Voice::Configured(..)))
        );
        assert!(voice.speaks_the_persons());
        assert!(net.speaks_the_persons_pcm());
        lost.refused_by(401, "Gradium");
        assert!(!net.speaks_the_persons_pcm());
        // Without one in the configuration, none is taken.
        let none = Net::new(
            config_at(
                "no-pcm-voice",
                "k-relay",
                "http://127.0.0.1:9",
                "http://127.0.0.1:9",
            ),
            Arc::new(Vec::new),
        )
        .unwrap();
        assert!(!none.speaking_in_the_persons_pcm_voice().unwrap().1);
    }

    /// #8754: with the person's own Gemini voice, the turn's voice is theirs
    /// at its own address, never a near one: their key goes to Google alone,
    /// and the lamp's one voice is kept behind it for the fallback.
    #[test]
    fn the_persons_gemini_voice_is_never_near_and_keeps_the_lamps_voice_behind_it() {
        let mut config = config_at(
            "own-gemini-voice",
            "k-relay",
            "http://127.0.0.1:9",
            "http://127.0.0.1:9",
        );
        config.hosted.own_gemini_voice = Some(crate::second_config::OwnGeminiVoice {
            key: crate::second_config::Key::for_test("AIza-planted-8754"),
            voice: "Puck".into(),
        });
        let lost = Arc::new(net::OwnVoiceLost::default());
        let net = Net::new(config, Arc::new(Vec::new))
            .unwrap()
            .speaking_in_the_persons_gemini_voice_at("http://127.0.0.1:9", lost.clone());
        let (voice, near) = net.turn_voice();
        assert!(near.is_none());
        assert!(
            matches!(&voice, Voice::OwnGemini(_, lamps, _) if matches!(**lamps, Voice::Configured(..)))
        );
        assert!(voice.speaks_the_persons());
        lost.refused_by(401, "Gemini");
        assert!(!net.voice().speaks_the_persons());
        assert_eq!(net.voice().name(), net.config.tts_provider.name());
    }

    /// A `pai-phonon` of the test's own at a socket in a fresh folder,
    /// answering each connection with `samples` then the end; what it was
    /// asked. The folder is removed by the caller's [`PhononFolder`].
    async fn phonon_service(samples: Vec<i16>) -> (PhononFolder, Arc<Mutex<Vec<String>>>) {
        use tokio::io::AsyncBufReadExt;
        let folder = PhononFolder::new();
        let listener = tokio::net::UnixListener::bind(folder.socket()).unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let kept = asked.clone();
        tokio::spawn(async move {
            while let Ok((connection, _)) = listener.accept().await {
                let (kept, samples) = (kept.clone(), samples.clone());
                tokio::spawn(async move {
                    let mut connection = tokio::io::BufReader::new(connection);
                    let mut line = String::new();
                    connection.read_line(&mut line).await.unwrap();
                    kept.lock().unwrap().push(line);
                    let mut connection = connection.into_inner();
                    let _ = connection
                        .write_all(&pai_msgs::phonon::frame(&samples))
                        .await;
                    let _ = connection.write_all(&pai_msgs::phonon::END).await;
                });
            }
        });
        (folder, asked)
    }

    /// A folder short enough for a socket's path, removed when dropped.
    struct PhononFolder(std::path::PathBuf);

    impl PhononFolder {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "phs{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn socket(&self) -> std::path::PathBuf {
            self.0.join("p.sock")
        }
    }

    impl Drop for PhononFolder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// #8754: with Phonon chosen, every sentence is Phonon's while its
    /// service answers, in the chosen voice and with no tags, and the
    /// lamp's one voice is never asked.
    #[tokio::test]
    async fn phonon_says_each_sentence_and_the_lamps_voice_is_not_asked() {
        let (folder, asked) = phonon_service(vec![3, 4]).await;
        let (lamps_url, lamps_asked) = recording(
            answer_head(200, 4),
            bytes(&[5, 6]),
            LAMPS_KEY,
            std::time::Duration::ZERO,
        )
        .await;
        let lamps = Tts::with(TtsProvider::ElevenLabs, &lamps_url, LAMPS_KEY, None).unwrap();
        let voice = Voice::Phonon(
            Arc::new(net::PhononTts::new(
                folder.socket(),
                pai_msgs::phonon::voice("Toby").unwrap(),
            )),
            Box::new(Voice::Configured(Arc::new(lamps), "ElevenLabs")),
        );
        assert_eq!(voice.name(), "Phonon");
        assert!(!voice.speaks_the_persons());
        for text in ["Hello there.", "[warmly] And again."] {
            assert_eq!(
                spoken(in_one_voice(voice.clone(), text.into(), turn_of(8754))).await,
                Ok(vec![3, 4]),
                "{text}"
            );
        }
        let asked: Vec<_> = asked
            .lock()
            .unwrap()
            .iter()
            .map(|line| pai_msgs::phonon::parse_request(line).unwrap())
            .map(|(text, voice)| (text, voice.name))
            .collect();
        assert_eq!(
            asked,
            [
                ("Hello there.".to_owned(), "Toby"),
                ("And again.".to_owned(), "Toby")
            ]
        );
        assert!(lamps_asked.lock().unwrap().is_empty());
    }

    /// #8754, lamp-6377 on 26 Nov: a reply's pieces are asked together, and
    /// `pai-phonon` makes one sentence at a time. A second piece waiting
    /// behind a first that takes longer than [`START_WITHIN`] to make is
    /// still Phonon's: its window starts with its turn, so the lamp's voice
    /// is never asked.
    #[tokio::test]
    async fn a_piece_waiting_for_phonons_turn_is_not_timed_out() {
        use tokio::io::AsyncBufReadExt;
        let folder = PhononFolder::new();
        let listener = tokio::net::UnixListener::bind(folder.socket()).unwrap();
        // One sentence at a time, as pai-phonon: the first frame at once,
        // then the rest over START_WITHIN + 1 s, then the end.
        tokio::spawn(async move {
            while let Ok((connection, _)) = listener.accept().await {
                let mut connection = tokio::io::BufReader::new(connection);
                let mut line = String::new();
                connection.read_line(&mut line).await.unwrap();
                let mut connection = connection.into_inner();
                let slow = line.contains("First");
                let first = vec![1; net::PACKET_SAMPLES];
                let _ = connection.write_all(&pai_msgs::phonon::frame(&first)).await;
                // The first sentence's making runs past START_WITHIN in
                // all, each frame well inside the read's own stall.
                for _ in 0..if slow { 4 } else { 0 } {
                    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                    let _ = connection.write_all(&pai_msgs::phonon::frame(&[3])).await;
                }
                let _ = connection.write_all(&pai_msgs::phonon::frame(&[2])).await;
                let _ = connection.write_all(&pai_msgs::phonon::END).await;
            }
        });
        let (lamps_url, lamps_asked) = recording(
            answer_head(200, 4),
            bytes(&[5, 6]),
            LAMPS_KEY,
            std::time::Duration::ZERO,
        )
        .await;
        let lamps = Tts::with(TtsProvider::ElevenLabs, &lamps_url, LAMPS_KEY, None).unwrap();
        let voice = Voice::Phonon(
            Arc::new(net::PhononTts::new(
                folder.socket(),
                pai_msgs::phonon::voice("Freya").unwrap(),
            )),
            Box::new(Voice::Configured(Arc::new(lamps), "ElevenLabs")),
        );
        let first = in_one_voice(voice.clone(), "First sentence.".into(), turn_of(8754));
        let second = in_one_voice(voice, "Second sentence.".into(), turn_of(8754));
        let (first, second) = tokio::join!(spoken(first), spoken(second));
        let first_whole: Vec<i16> = [vec![1; net::PACKET_SAMPLES], vec![3; 4], vec![2]].concat();
        let second_whole: Vec<i16> = [vec![1; net::PACKET_SAMPLES], vec![2]].concat();
        assert_eq!(first, Ok(first_whole));
        assert_eq!(second, Ok(second_whole));
        assert!(lamps_asked.lock().unwrap().is_empty());
    }

    /// A `pai-phonon` of the test's own that makes one sentence at a time
    /// for every asker, as the service does: a sentence holding `slow` in
    /// its text sends its first frame at once, then `frames` more of `[3]`
    /// one every `every` ms; any other sentence `[1; PACKET_SAMPLES]` at once.
    async fn one_at_a_time_service(slow: &'static str, frames: usize, every: u64) -> PhononFolder {
        use tokio::io::AsyncBufReadExt;
        let folder = PhononFolder::new();
        let listener = tokio::net::UnixListener::bind(folder.socket()).unwrap();
        let one_at_a_time = Arc::new(tokio::sync::Mutex::new(()));
        tokio::spawn(async move {
            while let Ok((connection, _)) = listener.accept().await {
                let one_at_a_time = one_at_a_time.clone();
                tokio::spawn(async move {
                    let mut connection = tokio::io::BufReader::new(connection);
                    let mut line = String::new();
                    connection.read_line(&mut line).await.unwrap();
                    let mut connection = connection.into_inner();
                    let _turn = one_at_a_time.lock().await;
                    let first = vec![1; net::PACKET_SAMPLES];
                    if connection
                        .write_all(&pai_msgs::phonon::frame(&first))
                        .await
                        .is_err()
                    {
                        return;
                    }
                    for _ in 0..if line.contains(slow) { frames } else { 0 } {
                        tokio::time::sleep(std::time::Duration::from_millis(every)).await;
                        if connection
                            .write_all(&pai_msgs::phonon::frame(&[3]))
                            .await
                            .is_err()
                        {
                            return;
                        }
                    }
                    let _ = connection.write_all(&pai_msgs::phonon::END).await;
                });
            }
        });
        folder
    }

    /// The Reviewer-lead's P2 on #8754's pull request: the speech cache asks
    /// `pai-phonon` for a say line on a connection of its own, apart from
    /// the reply's turn, and `pai-phonon` makes one sentence at a time for
    /// every asker. A reply's piece waiting behind that line ran out its
    /// first-sound window just as Phonon's read gave up, so the lamp's voice
    /// was never asked, both tries failed and the piece went unsaid. Now
    /// Phonon's first sound is due well inside the window, and the lamp's
    /// voice says the piece, inside the window.
    #[tokio::test]
    async fn a_piece_is_said_in_the_lamps_voice_while_lamp_phonon_is_busy_with_another_asker() {
        let folder = one_at_a_time_service("say line", 8, 1_000).await;
        let freya = || pai_msgs::phonon::voice("Freya").unwrap();
        // The speech cache's say line, as `tts_cache::render_phonon` asks it.
        let cache = net::PhononTts::new(folder.socket(), freya());
        let say_line = tokio::spawn(async move {
            let speech = cache.speak("A long say line.").await.unwrap();
            speech
                .map(|packet| packet.unwrap().len())
                .collect::<Vec<_>>()
                .await
        });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let (lamps_url, lamps_asked) = recording(
            answer_head(200, 4),
            bytes(&[5, 6]),
            LAMPS_KEY,
            std::time::Duration::ZERO,
        )
        .await;
        let lamps = Tts::with(TtsProvider::ElevenLabs, &lamps_url, LAMPS_KEY, None).unwrap();
        let voice = Voice::Phonon(
            Arc::new(net::PhononTts::new(folder.socket(), freya())),
            Box::new(Voice::Configured(Arc::new(lamps), "ElevenLabs")),
        );
        let started = std::time::Instant::now();
        assert_eq!(
            spoken(in_one_voice(
                voice,
                "A reply's piece.".into(),
                turn_of(8754)
            ))
            .await,
            Ok(vec![10, 12]),
            "said in the lamp's voice"
        );
        assert!(started.elapsed() < START_WITHIN, "{:?}", started.elapsed());
        assert_eq!(texts(&lamps_asked), ["A reply's piece."]);
        say_line.abort();
    }

    /// The Reviewer-lead's P3 1 on #8754's pull request: a piece waited for
    /// Phonon's turn with no bound, so a `pai-phonon` sending a sentence's
    /// sound slowly held back every piece after it. A piece with one short
    /// sentence ahead waits at most [`net::PHONON_TURN_LEAST`], then the
    /// lamp's voice says it.
    #[tokio::test]
    async fn a_piece_waits_for_phonons_turn_no_longer_than_its_bound() {
        let folder = one_at_a_time_service("First", 10, 1_500).await;
        let (lamps_url, lamps_asked) = recording(
            answer_head(200, 4),
            bytes(&[5, 6]),
            LAMPS_KEY,
            std::time::Duration::ZERO,
        )
        .await;
        let lamps = Tts::with(TtsProvider::ElevenLabs, &lamps_url, LAMPS_KEY, None).unwrap();
        let voice = Voice::Phonon(
            Arc::new(net::PhononTts::new(
                folder.socket(),
                pai_msgs::phonon::voice("Freya").unwrap(),
            )),
            Box::new(Voice::Configured(Arc::new(lamps), "ElevenLabs")),
        );
        let mut first = in_one_voice(voice.clone(), "First sentence.".into(), turn_of(8754));
        assert_eq!(
            first.next().await.unwrap().unwrap(),
            vec![1; net::PACKET_SAMPLES],
            "Phonon's"
        );
        let started = std::time::Instant::now();
        assert_eq!(
            spoken(in_one_voice(
                voice,
                "Second sentence.".into(),
                turn_of(8754)
            ))
            .await,
            Ok(vec![10, 12]),
            "said in the lamp's voice"
        );
        let waited = started.elapsed();
        assert!(
            waited >= net::PHONON_TURN_LEAST
                && waited < net::PHONON_TURN_LEAST + std::time::Duration::from_secs(2),
            "{waited:?}"
        );
        assert_eq!(texts(&lamps_asked), ["Second sentence."]);
    }

    /// Fifth's P3 2 on #8768's pull request: Phonon's model speaks English
    /// only, and the say path keeps a line in another script from it, but a
    /// reply's piece with a name in another script went to Phonon. Such a
    /// piece is the lamp's one voice's, Phonon never asked; the next English
    /// piece is Phonon's again.
    #[tokio::test]
    async fn a_reply_piece_in_another_script_is_the_lamps_voice_never_phonons() {
        let (folder, asked) = phonon_service(vec![3, 4]).await;
        let (lamps_url, lamps_asked) = recording(
            answer_head(200, 4),
            bytes(&[5, 6]),
            LAMPS_KEY,
            std::time::Duration::ZERO,
        )
        .await;
        let lamps = Tts::with(TtsProvider::ElevenLabs, &lamps_url, LAMPS_KEY, None).unwrap();
        let voice = Voice::Phonon(
            Arc::new(net::PhononTts::new(
                folder.socket(),
                pai_msgs::phonon::voice("Freya").unwrap(),
            )),
            Box::new(Voice::Configured(Arc::new(lamps), "ElevenLabs")),
        );
        assert_eq!(
            spoken(in_one_voice(
                voice.clone(),
                "Message from 李明.".into(),
                turn_of(8768)
            ))
            .await,
            Ok(vec![10, 12]),
            "said in the lamp's voice"
        );
        assert_eq!(texts(&lamps_asked), ["Message from 李明."]);
        assert!(asked.lock().unwrap().is_empty(), "Phonon never asked");
        assert_eq!(
            spoken(in_one_voice(voice, "Hello there.".into(), turn_of(8768))).await,
            Ok(vec![3, 4])
        );
        assert_eq!(asked.lock().unwrap().len(), 1);
    }

    /// The Reviewer-lead's P3 1 on #8768's pull request: a piece waited for
    /// Phonon's turn at most a fixed 10 s, and the turn comes back only once
    /// the sentence before it is made. With two long sentences ahead, made
    /// at a healthy pace in 14 s together, the third piece ran out its wait
    /// and the reply ended in the lamp's voice. The wait is bounded by the
    /// sentences actually ahead of the piece, so it is Phonon's.
    #[tokio::test]
    async fn a_piece_behind_two_long_sentences_waits_for_phonon_as_long_as_they_take() {
        let folder = one_at_a_time_service("long", 7, 1_000).await;
        let (lamps_url, lamps_asked) = recording(
            answer_head(200, 4),
            bytes(&[5, 6]),
            LAMPS_KEY,
            std::time::Duration::ZERO,
        )
        .await;
        let lamps = Tts::with(TtsProvider::ElevenLabs, &lamps_url, LAMPS_KEY, None).unwrap();
        let voice = Voice::Phonon(
            Arc::new(net::PhononTts::new(
                folder.socket(),
                pai_msgs::phonon::voice("Freya").unwrap(),
            )),
            Box::new(Voice::Configured(Arc::new(lamps), "ElevenLabs")),
        );
        let long = |name: &str| {
            format!(
                "{name} is a long sentence of the reply, the kind a story has, that runs on for about seven seconds."
            )
        };
        let mut first = in_one_voice(voice.clone(), long("First"), turn_of(8768));
        assert_eq!(
            first.next().await.unwrap().unwrap(),
            vec![1; net::PACKET_SAMPLES],
            "Phonon's"
        );
        let started = std::time::Instant::now();
        let second = in_one_voice(voice.clone(), long("Second"), turn_of(8768));
        let third = in_one_voice(voice, "The end.".into(), turn_of(8768));
        let (_, second, third) = tokio::join!(spoken(first), spoken(second), spoken(third));
        assert!(second.is_ok());
        assert_eq!(
            third,
            Ok(vec![1; net::PACKET_SAMPLES]),
            "Phonon's, not the lamp's"
        );
        assert!(
            started.elapsed() > std::time::Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
        assert!(lamps_asked.lock().unwrap().is_empty());
    }

    /// #8754: with no service (not ready yet, stopped, crashed), a sentence
    /// is said in the lamp's one voice, as it is, and the next one asks
    /// Phonon again.
    #[tokio::test]
    async fn without_phonon_the_lamps_voice_says_the_sentence() {
        let folder = PhononFolder::new();
        let (lamps_url, lamps_asked) = recording(
            answer_head(200, 4),
            bytes(&[5, 6]),
            LAMPS_KEY,
            std::time::Duration::ZERO,
        )
        .await;
        let lamps = Tts::with(TtsProvider::ElevenLabs, &lamps_url, LAMPS_KEY, None).unwrap();
        let voice = Voice::Phonon(
            Arc::new(net::PhononTts::new(
                folder.socket(),
                pai_msgs::phonon::VOICES[0],
            )),
            Box::new(Voice::Configured(Arc::new(lamps), "ElevenLabs")),
        );
        assert_eq!(
            spoken(in_one_voice(
                voice.clone(),
                "Hello there.".into(),
                turn_of(8754)
            ))
            .await,
            Ok(vec![10, 12])
        );
        assert_eq!(texts(&lamps_asked), ["Hello there."]);
        // The service comes up: the next sentence is Phonon's.
        drop(folder);
        let (folder, _asked) = phonon_service(vec![7]).await;
        let voice = match voice {
            Voice::Phonon(_, lamps) => Voice::Phonon(
                Arc::new(net::PhononTts::new(
                    folder.socket(),
                    pai_msgs::phonon::VOICES[0],
                )),
                lamps,
            ),
            _ => unreachable!(),
        };
        assert_eq!(
            spoken(in_one_voice(voice, "Next.".into(), turn_of(8755))).await,
            Ok(vec![7])
        );
        assert_eq!(lamps_asked.lock().unwrap().len(), 1);
    }

    /// The test lamp's row on #8768: with Phonon chosen ("Freya",
    /// `PAI_OWN_KEYS=on`) and the lamp's own ElevenLabs voice behind it,
    /// a reply's pieces, asked of the services as the worker builds them
    /// ([`super::super::worker::services`], with the lamp's switches to
    /// open the voice's connection and socket ahead), are Phonon's at its
    /// socket, and the lamp's voice is never asked: not for a piece, and
    /// not to open its connection ahead as a line begins, which before
    /// went to ElevenLabs at every line ("the speech connection opened
    /// ahead in 407 ms").
    #[tokio::test]
    async fn a_reply_from_the_services_the_worker_builds_is_said_by_phonon_when_chosen() {
        use std::os::unix::fs::PermissionsExt;
        let (folder, asked) = phonon_service(vec![3, 4]).await;
        let (lamps_url, lamps_asked) = recording(
            answer_head(200, 4),
            bytes(&[5, 6]),
            LAMPS_KEY,
            std::time::Duration::ZERO,
        )
        .await;
        let config = config_at("phonon-route", LAMPS_KEY, &lamps_url, &lamps_url);
        let unit = PhononFolder::new();
        let private = |name: &str, text: &str| {
            let path = unit.0.join(name);
            std::fs::write(&path, text).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
            path
        };
        private(pai_msgs::phonon::CHOSEN_CREDENTIAL, "Freya\n");
        let llm = private("llm.key", LAMPS_KEY);
        let provider: crate::config::ProviderConfig = serde_json::from_str(&format!(
            r#"{{"endpoint":"wss://relay.example.invalid/ws","model":"m","voice":"Kore","credential_file":"{}"}}"#,
            llm.display()
        ))
        .unwrap();
        let route = super::super::worker::RouteFlags {
            speech: Some(super::super::worker::SpeechRoute::ElevenLabs),
            ..Default::default()
        };
        let net = super::super::worker::services_on_the_lamp(
            config,
            &provider,
            route,
            Some(unit.0.as_os_str()),
            Arc::new(Vec::new),
            (true, &folder.socket()),
        )
        .unwrap()
        .warming_the_speech(true)
        .speaking_on_a_socket(true);
        net.turn_begins();
        net.warm().await;
        net.open_speech_ahead(8768);
        for text in ["Here is a story.", "Once upon a time."] {
            let turn = turn_of(8768).unwrap();
            assert_eq!(
                spoken(net.speak_for(text.into(), turn)).await,
                Ok(vec![3, 4]),
                "{text}"
            );
        }
        assert_eq!(
            spoken(net.speak("A fixed line.".into())).await,
            Ok(vec![3, 4])
        );
        let asked: Vec<_> = asked
            .lock()
            .unwrap()
            .iter()
            .map(|line| pai_msgs::phonon::parse_request(line).unwrap())
            .map(|(text, voice)| (text, voice.name))
            .collect();
        assert_eq!(
            asked,
            [
                ("Here is a story.".to_owned(), "Freya"),
                ("Once upon a time.".to_owned(), "Freya"),
                ("A fixed line.".to_owned(), "Freya"),
            ]
        );
        assert!(lamps_asked.lock().unwrap().is_empty());
    }

    /// The Reviewer-lead's P3 2 on #8768's pull request: with Phonon chosen
    /// but not up (stopped, crashed, fetching its model the first time),
    /// every piece falls back to the lamp's voice, and nothing warmed it, so
    /// each paid a cold connection (about 400 ms on a lamp). While Phonon is
    /// not up the lamp's voice is warmed ahead as a line begins; once it
    /// serves, it is not.
    #[tokio::test]
    async fn the_lamps_voice_is_warmed_ahead_while_phonon_is_not_up() {
        let (lamps_url, lamps_asked) = recording(
            answer_head(200, 0),
            Vec::new(),
            LAMPS_KEY,
            std::time::Duration::ZERO,
        )
        .await;
        let config = config_at("phonon-down-warm", LAMPS_KEY, &lamps_url, &lamps_url);
        let folder = PhononFolder::new();
        let net = Net::new(config, Arc::new(Vec::new))
            .unwrap()
            .speaking_on_the_lamp_at(&folder.socket())
            .warming_the_speech(true);
        assert!(net.phonon_down(), "no socket: not up");
        net.warm().await;
        assert_eq!(lamps_asked.lock().unwrap().len(), 1, "warmed ahead");

        let (up, _asked) = phonon_service(vec![3]).await;
        let config = config_at("phonon-up-warm", LAMPS_KEY, &lamps_url, &lamps_url);
        let net = Net::new(config, Arc::new(Vec::new))
            .unwrap()
            .speaking_on_the_lamp_at(&up.socket())
            .warming_the_speech(true);
        assert!(!net.phonon_down());
        net.warm().await;
        assert_eq!(
            lamps_asked.lock().unwrap().len(),
            1,
            "not warmed while it serves"
        );
    }

    /// #8754: Phonon is the turn's voice at its own socket, never a near
    /// one, with the lamp's one voice kept behind it.
    #[test]
    fn phonon_is_never_near_and_keeps_the_lamps_voice_behind_it() {
        let config = config_at(
            "phonon",
            "k-relay",
            "http://127.0.0.1:9",
            "http://127.0.0.1:9",
        );
        let folder = PhononFolder::new();
        let net = Net::new(config, Arc::new(Vec::new))
            .unwrap()
            .speaking_on_the_lamp_at(&folder.socket());
        let (voice, near) = net.turn_voice();
        assert!(near.is_none());
        assert!(
            matches!(&voice, Voice::Phonon(_, lamps) if matches!(**lamps, Voice::Configured(..)))
        );
    }

    /// Nothing to say asks no voice at all.
    #[tokio::test]
    async fn only_tags_ask_neither_voice() {
        let (gemini_url, gemini_asked) = server(PCM, Vec::new(), "g-tags-only").await;
        let (openai, openai_asked) = server(PCM, Vec::new(), "k-tags-only").await;
        let gemini = Arc::new(GeminiTts::new(&gemini_url, "tts", "g-tags-only", "Kore").unwrap());
        let tts = Arc::new(Tts::with(TtsProvider::OpenAi, &openai, "k-tags-only", None).unwrap());
        let samples = said(in_one_voice(Voice::Gemini(gemini), "[sigh]".into(), None)).await;
        assert!(samples.is_empty());
        let samples = said(in_one_voice(
            Voice::Configured(tts, "OpenAI"),
            "[sigh]".into(),
            None,
        ))
        .await;
        assert!(samples.is_empty());
        assert_eq!(
            (gemini_asked.await.unwrap(), openai_asked.await.unwrap()),
            (0, 0)
        );
    }

    /// #2882's stand-ins: a local plain HTTP server answering each request
    /// carrying `key`, each on its own connection, by the first of `answers`
    /// whose text is in its request line: that head and body, or, for
    /// `None`, nothing ever. Every request line of the test's own is kept.
    pub(crate) struct Stub {
        pub(crate) url: String,
        seen: Arc<Mutex<Vec<String>>>,
        task: tokio::task::JoinHandle<()>,
    }

    impl Stub {
        pub(crate) fn seen(&self) -> Vec<String> {
            self.seen.lock().unwrap().clone()
        }
        pub(crate) fn asked(&self, path: &str) -> usize {
            self.seen()
                .iter()
                .filter(|line| line.contains(path))
                .count()
        }
    }

    impl Drop for Stub {
        fn drop(&mut self) {
            self.task.abort();
        }
    }

    /// A loopback port that refuses every connection for as long as the
    /// returned socket is kept: it is bound but never listens, so no other
    /// test can take the port. A listener bound and dropped frees its port,
    /// and under a full run another test's stub took it and answered 404
    /// (ARM64 job 139804348272 on #8745).
    pub(crate) fn refusing_port() -> (tokio::net::TcpSocket, std::net::SocketAddr) {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let at = socket.local_addr().unwrap();
        (socket, at)
    }

    pub(crate) type Answers = Vec<(&'static str, Option<(&'static str, Vec<u8>)>)>;

    pub(crate) async fn stub(key: &'static str, answers: Answers) -> Stub {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let seen: Arc<Mutex<Vec<String>>> = Arc::default();
        let answers = Arc::new(answers);
        let kept = seen.clone();
        let task = tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let seen = kept.clone();
                let answers = answers.clone();
                tokio::spawn(async move {
                    let Ok(Some(head)) = tokio::time::timeout(
                        std::time::Duration::from_secs(2),
                        head_of(&mut socket),
                    )
                    .await
                    else {
                        return;
                    };
                    let text = String::from_utf8_lossy(&head).into_owned();
                    if !text.contains(key) {
                        let _ = socket.write_all(NOT_HERE.as_bytes()).await;
                        return;
                    }
                    // The body read to its end, so the answer is not lost to
                    // a reset.
                    let ends = text.find("\r\n\r\n").unwrap() + 4;
                    let length: usize = text
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|n| n.trim().parse().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    let mut left = length.saturating_sub(head.len() - ends);
                    let mut buffer = [0; 4096];
                    while left > 0 {
                        match socket.read(&mut buffer).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => left = left.saturating_sub(n),
                        }
                    }
                    let line = text.lines().next().unwrap_or_default().to_owned();
                    seen.lock().unwrap().push(line.clone());
                    match answers.iter().find(|(path, _)| line.contains(path)) {
                        Some((_, Some((head, body)))) => {
                            let _ = socket.write_all(head.as_bytes()).await;
                            let _ = socket.write_all(body).await;
                        }
                        Some((_, None)) => {
                            tokio::time::sleep(std::time::Duration::from_secs(600)).await;
                        }
                        None => {
                            let _ = socket.write_all(NOT_HERE.as_bytes()).await;
                        }
                    }
                });
            }
        });
        Stub {
            url: format!("http://{address}"),
            seen,
            task,
        }
    }

    pub(crate) const CHAT: &str = "/chat/completions";
    const SPEECH: &str = "/text-to-speech/";
    /// A near route on another host is a whole API base, as the unit's own
    /// addresses are (`net::openai_base` adds `/v1` to the company's alone).
    pub(crate) const BASE: &str = "/api/v1/ai/v1";
    pub(crate) const ROUTES: &str = "/relay/routes";

    pub(crate) fn answered(words: &str) -> Option<(&'static str, Vec<u8>)> {
        Some((
            SSE,
            format!(
                "data: {{\"choices\":[{{\"delta\":{{\"content\":\"{words}\"}},\"finish_reason\":\"stop\"}}]}}\n\ndata: [DONE]\n\n"
            )
            .into_bytes(),
        ))
    }

    pub(crate) fn json_answer(body: serde_json::Value) -> Option<(&'static str, Vec<u8>)> {
        Some((
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nconnection: close\r\n\r\n",
            body.to_string().into_bytes(),
        ))
    }

    const UNAVAILABLE: &str =
        "HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
    const UNAUTHORIZED: &str =
        "HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
    const BAD_REQUEST: &str =
        "HTTP/1.1 400 Bad Request\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";

    /// The route at `relay` (its chat, speech and the routes asked of it),
    /// ElevenLabs through the relay, the relay's key `key`, and listening at `listening`.
    /// #8420: the person's own OpenRouter model is asked as OpenRouter's
    /// chat (the fastest provider first, the lamp's reasoning effort) at
    /// OpenRouter's own API with their key and model, never searching: the
    /// search stays on the lamp's own.
    #[test]
    fn the_persons_openrouter_model_is_asked_as_openrouters_chat_without_search() {
        use std::os::unix::fs::PermissionsExt;
        let config = config_at(
            "own-openrouter",
            "relay-key",
            "http://127.0.0.1:9",
            "http://127.0.0.1:9",
        );
        let units = std::env::temp_dir().join(format!(
            "lamp-voice-own-openrouter-units-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&units).unwrap();
        for (file, text) in [
            ("own_openrouter.key", "sk-or-planted-8420"),
            ("own_openrouter.model", "openai/gpt-4o-mini"),
        ] {
            std::fs::write(units.join(file), text).unwrap();
            std::fs::set_permissions(units.join(file), std::fs::Permissions::from_mode(0o600))
                .unwrap();
        }
        let (config, _) = config.with_own_keys(true, Some(units.as_os_str()));
        let effort = config.hosted.openrouter_effort.clone();
        let key = crate::second_provider::worker::deepseek_key(&config, None).unwrap();
        let net = Net::new(config, Arc::new(Vec::new))
            .unwrap()
            .chatting_with_deepseek(key.expose())
            .unwrap();
        let body = net.chat.body(&[Message::user("What time is it?")]);
        assert_eq!(body["model"], "openai/gpt-4o-mini");
        assert_eq!(body["provider"], serde_json::json!({"sort": "latency"}));
        assert_eq!(body["reasoning"], serde_json::json!({"effort": effort}));
        assert!(body.get("plugins").is_none(), "{body}");
        assert!(body.get("thinking").is_none(), "{body}");
        let _ = std::fs::remove_dir_all(&units);
    }

    /// The person's own Gemini key and model, as `with_own_keys` reads them
    /// from the keys' folder `name`, over [`config_at`]'s relay.
    fn own_gemini(name: &str, relay: &str) -> SecondConfig {
        use std::os::unix::fs::PermissionsExt;
        let config = config_at(name, "relay-key-8420", relay, relay);
        let units =
            std::env::temp_dir().join(format!("lamp-voice-{name}-units-{}", std::process::id()));
        std::fs::create_dir_all(&units).unwrap();
        for (file, text) in [
            ("own_gemini.key", "AIza-own-8420"),
            ("own_gemini.model", "gemini-2.5-flash"),
        ] {
            std::fs::write(units.join(file), text).unwrap();
            std::fs::set_permissions(units.join(file), std::fs::Permissions::from_mode(0o600))
                .unwrap();
        }
        let (config, _) = config.with_own_keys(true, Some(units.as_os_str()));
        let _ = std::fs::remove_dir_all(&units);
        config
    }

    /// #8420: the person's own Gemini model is asked as Gemini's chat, at
    /// Google's OpenAI-compatible endpoint with their key and model, with
    /// the lamp's Gemini reasoning floor (`reasoning_effort: minimal`). A
    /// 2.5-series model may refuse that floor: this pins the body the row
    /// with the person's own model plays.
    #[test]
    fn the_persons_gemini_model_is_asked_as_geminis_chat() {
        let config = own_gemini("own-gemini-body", "http://127.0.0.1:9");
        let key = crate::second_provider::worker::deepseek_key(&config, None).unwrap();
        assert_eq!(key.expose(), "AIza-own-8420");
        let net = Net::new(config, Arc::new(Vec::new))
            .unwrap()
            .chatting_with_deepseek(key.expose())
            .unwrap();
        let (url, auth, body) = net.chat.wire(&[Message::user("What time is it?")]);
        assert_eq!(
            url,
            "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"
        );
        assert_eq!(auth, "Bearer AIza-own-8420");
        assert_eq!(body["model"], "gemini-2.5-flash");
        assert_eq!(body["reasoning_effort"], "minimal");
        for field in ["provider", "reasoning", "plugins", "thinking"] {
            assert!(body.get(field).is_none(), "{field}: {body}");
        }
    }

    /// #8420: Gemini refuses a bad key with a 400, not a 401. The person's
    /// own Gemini key refused so (the body seen live on 24 Nov, "Please pass
    /// a valid API key", or the native API's `API_KEY_INVALID`) sends the
    /// request to the lamp's own model at the relay, told as a refusal. Any
    /// other 400 goes there too, as every failure before the first word does
    /// (the first builder's gate on #8393): a 2.5 model may refuse the
    /// effort it's asked for, and a model the check found may not chat.
    #[tokio::test]
    async fn the_persons_gemini_key_refused_by_its_400_falls_back_and_a_plain_400_too() {
        const REFUSED: &str = "HTTP/1.1 400 Bad Request\r\ncontent-type: application/json\r\nconnection: close\r\n\r\n";
        for (name, body, falls) in [
            (
                "live",
                r#"[{"error":{"code":400,"message":"Please pass a valid API key","status":"INVALID_ARGUMENT"}}]"#,
                true,
            ),
            (
                "native",
                r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"API_KEY_INVALID"}]}}"#,
                true,
            ),
            (
                "plain",
                r#"[{"error":{"code":400,"message":"Invalid JSON payload received.","status":"INVALID_ARGUMENT"}}]"#,
                true,
            ),
        ] {
            let own = stub(
                "AIza-own-8420",
                vec![(CHAT, Some((REFUSED, body.as_bytes().to_vec())))],
            )
            .await;
            let relay = stub("relay-key-8420", vec![(CHAT, answered("lamp's own"))]).await;
            let mut config = own_gemini(&format!("own-gemini-400-{name}"), &relay.url);
            config.hosted.deepseek_base_url = Some(format!("{}/v1beta", own.url));
            let told = Arc::new(Mutex::new(Vec::new()));
            let telling = told.clone();
            let net = Net::new(config, Arc::new(Vec::new))
                .unwrap()
                .chatting_with_deepseek("AIza-own-8420")
                .unwrap()
                .falling_back_to_the_relay(
                    &relay.url,
                    Arc::new(move |status| telling.lock().unwrap().push(status)),
                )
                .unwrap();
            let events: Vec<_> = net.chat(vec![Message::user("hello")]).collect().await;
            assert_eq!(own.asked("/v1beta/openai/chat/completions"), 1, "{name}");
            if falls {
                let words: String = events
                    .into_iter()
                    .filter_map(|event| match event {
                        Ok(ChatEvent::Text(text)) => Some(text),
                        _ => None,
                    })
                    .collect();
                assert_eq!(words, "lamp's own", "{name}");
                assert_eq!(relay.asked(CHAT), 1, "{name}");
                assert_eq!(*told.lock().unwrap(), [400], "{name}");
            } else {
                assert_eq!(events, [Err(net::Error::Status(400))], "{name}");
                assert_eq!(relay.asked(CHAT), 0, "{name}");
                assert!(told.lock().unwrap().is_empty(), "{name}");
            }
        }
    }

    /// The first builder's gate on #8393: a held line's request (asked
    /// without some functions, `chat_without`) gives way to the lamp's own
    /// model as a spoken turn's does. It failed even on a 401 before. And a
    /// person's endpoint that gives no answer at all gives way too, told as
    /// [`NO_HTTP_ANSWER`], never as 0.
    #[tokio::test]
    async fn a_held_line_and_an_unreached_model_give_way_to_the_lamps_own() {
        const REFUSED: &str = "HTTP/1.1 401 Unauthorized\r\ncontent-type: application/json\r\nconnection: close\r\n\r\n";
        // A port nothing listens on: the connection is refused.
        let (_refusing, closed) = refusing_port();
        let closed = closed.port();
        for (name, refused) in [("held", true), ("unreached", false)] {
            let own = stub(
                "AIza-own-8393",
                vec![(CHAT, Some((REFUSED, br#"{"error":"refused"}"#.to_vec())))],
            )
            .await;
            let relay = stub("relay-key-8420", vec![(CHAT, answered("lamp's own"))]).await;
            let mut config = own_gemini(&format!("own-gives-way-{name}"), &relay.url);
            config.hosted.deepseek_base_url = Some(if refused {
                format!("{}/v1beta", own.url)
            } else {
                format!("http://127.0.0.1:{closed}/v1beta")
            });
            let told = Arc::new(Mutex::new(Vec::new()));
            let telling = told.clone();
            let net = Net::new(config, Arc::new(Vec::new))
                .unwrap()
                .chatting_with_deepseek("AIza-own-8393")
                .unwrap()
                .falling_back_to_the_relay(
                    &relay.url,
                    Arc::new(move |status| telling.lock().unwrap().push(status)),
                )
                .unwrap();
            let events: Vec<_> = if refused {
                net.chat_without(vec![Message::user("hello")], &["take_a_look"])
                    .collect()
                    .await
            } else {
                net.chat(vec![Message::user("hello")]).collect().await
            };
            let words: String = events
                .into_iter()
                .filter_map(|event| match event {
                    Ok(ChatEvent::Text(text)) => Some(text),
                    _ => None,
                })
                .collect();
            assert_eq!(words, "lamp's own", "{name}");
            assert_eq!(relay.asked(CHAT), 1, "{name}");
            let status = if refused { 401 } else { NO_HTTP_ANSWER };
            assert_eq!(*told.lock().unwrap(), [status], "{name}");
        }
    }

    /// What a fallback was told, and how often the person's model answered.
    type Told = (Arc<Mutex<Vec<u16>>>, Arc<Mutex<u32>>);

    /// The person's own model with the relay's fallback, over stubs `own` and
    /// `relay`; what is told, and how often its answers cleared the warning.
    fn own_with_fallback(name: &str, own_base: String, relay: &str) -> (Net, Told) {
        let mut config = own_gemini(name, relay);
        config.hosted.deepseek_base_url = Some(own_base);
        let told = Arc::new(Mutex::new(Vec::new()));
        let telling = told.clone();
        let answered = Arc::new(Mutex::new(0));
        let counting = answered.clone();
        let net = Net::new(config, Arc::new(Vec::new))
            .unwrap()
            .chatting_with_deepseek("AIza-own-8543")
            .unwrap()
            .falling_back_to_the_relay(
                relay,
                Arc::new(move |status| telling.lock().unwrap().push(status)),
            )
            .unwrap()
            .telling_the_own_answered(Arc::new(move || *counting.lock().unwrap() += 1));
        (net, (told, answered))
    }

    fn words_of(events: Vec<net::Result<ChatEvent>>) -> String {
        events
            .into_iter()
            .filter_map(|event| match event {
                Ok(ChatEvent::Text(text)) => Some(text),
                _ => None,
            })
            .collect()
    }

    /// Fifth's P2 on #8543: "before its first word" means the word, not the
    /// HTTP head. A 200 whose stream then carries only an error, or that ends
    /// with no word, gives way too, told as no answer.
    #[tokio::test]
    async fn a_200_with_no_word_gives_way_to_the_lamps_own() {
        for (name, body) in [
            (
                "error-chunk",
                "data: {\"error\":{\"message\":\"Overloaded\",\"code\":529}}\n\ndata: [DONE]\n\n",
            ),
            ("empty", "data: [DONE]\n\n"),
        ] {
            let own = stub(
                "AIza-own-8543",
                vec![(CHAT, Some((SSE, body.as_bytes().to_vec())))],
            )
            .await;
            let relay = stub("relay-key-8420", vec![(CHAT, answered("lamp's own"))]).await;
            let (net, (told, cleared)) = own_with_fallback(
                &format!("own-no-word-{name}"),
                format!("{}/v1beta", own.url),
                &relay.url,
            );
            let events: Vec<_> = net.chat(vec![Message::user("hello")]).collect().await;
            assert_eq!(own.asked("/v1beta/openai/chat/completions"), 1, "{name}");
            assert_eq!(words_of(events), "lamp's own", "{name}");
            assert_eq!(relay.asked(CHAT), 1, "{name}");
            assert_eq!(*told.lock().unwrap(), [NO_HTTP_ANSWER], "{name}");
            assert_eq!(*cleared.lock().unwrap(), 0, "{name}");
        }
    }

    /// The Reviewer-lead's must-fix on #8543, before `PAI_OWN_KEYS` goes on:
    /// an own endpoint that takes the connection and never answers
    /// gives way to the lamp's own once [`OWN_HEAD_WITHIN`] passes, not after
    /// the client's 30 s read timeout. This times the Net, not the turn: the
    /// turn's own wait is shorter (see [`OWN_HEAD_WITHIN`]). It is told as no answer once the relay
    /// has answered, and the person's model is never counted as having
    /// answered. Fails on the old `own_or_relay`, which waited out the 30 s
    /// (seen: failed at 30.0 s with the deadline removed).
    #[tokio::test]
    async fn a_hung_own_model_gives_way_to_the_lamps_own_in_time() {
        // Takes every connection and never writes a byte back.
        let hung = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = hung.local_addr().unwrap().port();
        let _held = tokio::spawn(async move {
            let mut kept = Vec::new();
            while let Ok((socket, _)) = hung.accept().await {
                kept.push(socket);
            }
        });
        let relay = stub("relay-key-8420", vec![(CHAT, answered("lamp's own"))]).await;
        let (net, (told, cleared)) = own_with_fallback(
            "own-hung",
            format!("http://127.0.0.1:{port}/v1beta"),
            &relay.url,
        );
        let started = std::time::Instant::now();
        let events: Vec<_> = net.chat(vec![Message::user("hello")]).collect().await;
        let took = started.elapsed();
        assert_eq!(words_of(events), "lamp's own");
        assert_eq!(relay.asked(CHAT), 1);
        assert!(took >= OWN_HEAD_WITHIN, "{took:?}");
        assert!(
            took < OWN_HEAD_WITHIN + std::time::Duration::from_secs(3),
            "{took:?}"
        );
        assert_eq!(*told.lock().unwrap(), [NO_HTTP_ANSWER]);
        assert_eq!(*cleared.lock().unwrap(), 0);
    }

    /// A failed personal endpoint gives way to the relay once, with the
    /// original status available for the warning (#8362, #8393).
    #[tokio::test]
    async fn the_persons_endpoint_down_or_spent_falls_back_to_the_lamps_own() {
        for (status, head) in [
            (503, "HTTP/1.1 503 Unavailable\r\nConnection: close\r\n\r\n"),
            (
                429,
                "HTTP/1.1 429 Too Many Requests\r\nConnection: close\r\n\r\n",
            ),
            (
                402,
                "HTTP/1.1 402 Payment Required\r\nConnection: close\r\n\r\n",
            ),
            (404, "HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n"),
            (400, "HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n"),
        ] {
            let own = stub("AIza-own-8543", vec![(CHAT, Some((head, Vec::new())))]).await;
            let relay = stub("relay-key-8420", vec![(CHAT, answered("lamp's own"))]).await;
            let (net, (told, _)) = own_with_fallback(
                &format!("own-down-{status}"),
                format!("{}/v1beta", own.url),
                &relay.url,
            );
            let events = net.chat(vec![Message::user("hello")]).collect().await;
            assert_eq!(words_of(events), "lamp's own", "{status}");
            assert_eq!(own.asked(CHAT), 1);
            assert_eq!(relay.asked(CHAT), 1);
            assert_eq!(*told.lock().unwrap(), [status]);
        }
        for error in [
            net::Error::Transport("connect"),
            net::Error::Timeout("the first event"),
            net::Error::Protocol("event"),
            net::Error::Url,
        ] {
            assert_eq!(gives_way(&error), NO_HTTP_ANSWER, "{error}");
        }
        assert_ne!(NO_HTTP_ANSWER, 0);
        assert_eq!(gives_way(&net::Error::KeyInvalid), 400);
        assert_eq!(gives_way(&net::Error::UsageLimit(None)), 429);
    }

    /// Fifth's P2 on #8543: the warning clears when the person's own model
    /// answers again, and a request no one answered (the lamp's own link down)
    /// is never told as the person's model's failure.
    #[tokio::test]
    async fn the_warning_clears_and_a_lamp_off_its_network_blames_no_one() {
        let own = stub("AIza-own-8543", vec![(CHAT, answered("own words"))]).await;
        let relay = stub("relay-key-8420", vec![(CHAT, answered("lamp's own"))]).await;
        let (net, (told, cleared)) =
            own_with_fallback("own-answers", format!("{}/v1beta", own.url), &relay.url);
        let events: Vec<_> = net.chat(vec![Message::user("hello")]).collect().await;
        assert_eq!(words_of(events), "own words");
        assert_eq!(*cleared.lock().unwrap(), 1);
        assert!(told.lock().unwrap().is_empty());
        assert_eq!(relay.asked(CHAT), 0);
        // Neither the person's endpoint nor the relay answers: nothing told.
        let (_refusing, closed) = refusing_port();
        let closed = closed.port();
        let no_relay = stub("relay-key-8420", vec![]).await;
        let (net, (told, cleared)) = own_with_fallback(
            "own-unreached",
            format!("http://127.0.0.1:{closed}/v1beta"),
            &no_relay.url,
        );
        let events: Vec<_> = net.chat(vec![Message::user("hello")]).collect().await;
        assert!(events.iter().any(Result::is_err), "{events:?}");
        assert!(
            told.lock().unwrap().is_empty(),
            "{:?}",
            told.lock().unwrap()
        );
        assert_eq!(*cleared.lock().unwrap(), 0);
    }

    /// The person's own Anthropic key and model, as `with_own_keys` reads
    /// them from the keys' folder `name`, over [`config_at`]'s relay.
    fn own_anthropic(name: &str, relay: &str) -> SecondConfig {
        use std::os::unix::fs::PermissionsExt;
        let config = config_at(name, "relay-key-8420", relay, relay);
        let units =
            std::env::temp_dir().join(format!("lamp-voice-{name}-units-{}", std::process::id()));
        std::fs::create_dir_all(&units).unwrap();
        for (file, text) in [
            ("own_anthropic.key", "sk-ant-own-8420"),
            ("own_anthropic.model", "claude-sonnet-4-5"),
        ] {
            std::fs::write(units.join(file), text).unwrap();
            std::fs::set_permissions(units.join(file), std::fs::Permissions::from_mode(0o600))
                .unwrap();
        }
        let (config, _) = config.with_own_keys(true, Some(units.as_os_str()));
        let _ = std::fs::remove_dir_all(&units);
        config
    }

    /// #8420: the person's own Anthropic model is asked at Anthropic's
    /// OpenAI-compatible chat with their key as the bearer (a made-up one
    /// answered there 401 "Invalid Anthropic API Key" on 24 Nov, so the
    /// endpoint takes a bearer), with an explicit `max_tokens` and none of
    /// DeepSeek's, OpenRouter's or Gemini's own fields.
    #[test]
    fn the_persons_anthropic_model_is_asked_with_its_max_tokens() {
        let config = own_anthropic("own-anthropic-body", "http://127.0.0.1:9");
        let key = crate::second_provider::worker::deepseek_key(&config, None).unwrap();
        assert_eq!(key.expose(), "sk-ant-own-8420");
        let net = Net::new(config, Arc::new(Vec::new))
            .unwrap()
            .chatting_with_deepseek(key.expose())
            .unwrap();
        let (url, auth, body) = net.chat.wire(&[Message::user("What time is it?")]);
        assert_eq!(url, "https://api.anthropic.com/v1/chat/completions");
        assert_eq!(auth, "Bearer sk-ant-own-8420");
        assert_eq!(body["model"], "claude-sonnet-4-5");
        assert_eq!(body["max_tokens"], 4096);
        for field in [
            "provider",
            "reasoning",
            "plugins",
            "thinking",
            "reasoning_effort",
        ] {
            assert!(body.get(field).is_none(), "{field}: {body}");
        }
    }

    /// #8420: Anthropic's model list takes no bearer (a 401 to one, seen
    /// live on 24 Nov), so the chat's warm asks it with the key as
    /// `x-api-key` and `anthropic-version`, never an `authorization`: a
    /// warm's 401 can't stand for a refused key.
    #[tokio::test]
    async fn the_persons_anthropic_chat_warms_with_its_own_headers() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut read = vec![0; 4096];
            let n = socket.read(&mut read).await.unwrap();
            let head = String::from_utf8_lossy(&read[..n]).to_lowercase();
            let body = r#"{"data":[]}"#;
            socket
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
            head
        });
        let mut config = own_anthropic("own-anthropic-warm", "http://127.0.0.1:9");
        config.hosted.deepseek_base_url = Some(format!("http://{address}/v1"));
        let net = Net::new(config, Arc::new(Vec::new))
            .unwrap()
            .chatting_with_deepseek("sk-ant-own-8420")
            .unwrap();
        let (status, _) = net.chat.warm().await.expect("warmed");
        assert_eq!(status, 200);
        let head = server.await.unwrap();
        assert!(head.starts_with("get /v1/models http/1.1"), "{head}");
        assert!(head.contains("x-api-key: sk-ant-own-8420"), "{head}");
        assert!(head.contains("anthropic-version: 2023-06-01"), "{head}");
        assert!(!head.contains("authorization"), "{head}");
    }

    /// #8420: Anthropic's chat refuses a bad key with a 401 (its body as
    /// seen live on 24 Nov): the request goes to the lamp's own model at
    /// the relay, told as a refusal.
    #[tokio::test]
    async fn the_persons_anthropic_key_refused_falls_back_to_the_lamps_own() {
        const REFUSED: &str = "HTTP/1.1 401 Unauthorized\r\ncontent-type: application/json\r\nconnection: close\r\n\r\n";
        let body = r#"{"error":{"code":"authentication_error","message":"Invalid Anthropic API Key","type":"invalid_request_error","param":null}}"#;
        let own = stub(
            "sk-ant-own-8420",
            vec![(CHAT, Some((REFUSED, body.as_bytes().to_vec())))],
        )
        .await;
        let relay = stub("relay-key-8420", vec![(CHAT, answered("lamp's own"))]).await;
        let mut config = own_anthropic("own-anthropic-401", &relay.url);
        config.hosted.deepseek_base_url = Some(format!("{}/v1", own.url));
        let told = Arc::new(Mutex::new(Vec::new()));
        let telling = told.clone();
        let net = Net::new(config, Arc::new(Vec::new))
            .unwrap()
            .chatting_with_deepseek("sk-ant-own-8420")
            .unwrap()
            .falling_back_to_the_relay(
                &relay.url,
                Arc::new(move |status| telling.lock().unwrap().push(status)),
            )
            .unwrap();
        let events: Vec<_> = net.chat(vec![Message::user("hello")]).collect().await;
        assert_eq!(own.asked("/v1/chat/completions"), 1);
        let words: String = events
            .into_iter()
            .filter_map(|event| match event {
                Ok(ChatEvent::Text(text)) => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(words, "lamp's own");
        assert_eq!(relay.asked(CHAT), 1);
        assert_eq!(*told.lock().unwrap(), [401]);
    }

    pub(crate) fn config_at(name: &str, key: &str, relay: &str, listening: &str) -> SecondConfig {
        use std::os::unix::fs::PermissionsExt;
        let directory =
            std::env::temp_dir().join(format!("lamp-voice-routes-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let private = |path: &std::path::Path, text: &str| {
            std::fs::write(path, text).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
        };
        let credential = directory.join("llm.key");
        private(&credential, key);
        let file = directory.join("second.json");
        private(
            &file,
            &format!(
                r#"{{"llm_base_url":"https://relay.example.invalid/api/v1/ai","llm_model":"m","llm_credential_file":"{}","tts_provider":"elevenlabs"}}"#,
                credential.display()
            ),
        );
        let mut config = crate::second_config::load_from_path(&file).unwrap();
        // The file takes https only: pointed at the stand-ins after.
        config.llm_base_url = relay.to_owned();
        config.tts_base_url = relay.to_owned();
        if let Stt::Autonomous { base_url, .. } = &mut config.stt {
            *base_url = listening.to_owned();
        }
        config
    }

    #[test]
    fn agent_requires_its_url_and_refuses_own_chat_credentials() {
        let route = config_at("agent-credentials", "private", "https://relay.invalid", "");
        assert!(matches!(
            Net::with_agent(route.clone()),
            Err(net::Error::Protocol(_))
        ));
        let mut own = route
            .with_environment(|key| {
                (key == crate::second_config::AGENT_URL_ENV)
                    .then(|| "http://127.0.0.1:9876/v1".into())
            })
            .unwrap();
        own.hosted.own_deepseek = Some(own.llm_key.clone());
        assert!(matches!(
            Net::with_agent(own.clone()),
            Err(net::Error::Protocol(_))
        ));
        own.hosted.own_deepseek = None;
        own.hosted.own_chat = Some(OwnChat::OpenAiCompatible);
        assert!(matches!(Net::with_agent(own), Err(net::Error::Protocol(_))));
    }

    #[tokio::test]
    async fn agent_posts_only_one_user_line_without_tools_or_auth_and_never_falls_back() {
        for status in [200, 307, 503] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}/v1", listener.local_addr().unwrap());
            let config = config_at("agent-post", "relay-secret", &base, &base)
                .with_environment(|key| {
                    (key == crate::second_config::AGENT_URL_ENV).then(|| base.clone().into())
                })
                .unwrap();
            let net = Net::with_agent(config).unwrap().warming_the_chat(true);
            assert!(net.agent_route());
            assert!(!net.warm_chat);
            assert!(net.chat_client().is_none());
            assert!(matches!(
                net.chat(vec![]).next().await,
                Some(Err(net::Error::Protocol(_)))
            ));
            assert!(matches!(
                net.chat_without(vec![], &[]).next().await,
                Some(Err(net::Error::Protocol(_)))
            ));
            let server = async {
                let (mut socket, _) = listener.accept().await.unwrap();
                let bytes = head_of(&mut socket).await.unwrap();
                let split = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
                let headers = std::str::from_utf8(&bytes[..split])
                    .unwrap()
                    .to_ascii_lowercase();
                assert!(headers.starts_with("post /v1/chat/completions http/1.1\r\n"));
                assert!(!headers.contains("authorization") && !headers.contains("relay-secret"));
                let size = headers
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .unwrap()
                    .parse::<usize>()
                    .unwrap();
                let mut data = bytes[split..].to_vec();
                let have = data.len();
                data.resize(size, 0);
                socket.read_exact(&mut data[have..]).await.unwrap();
                assert_eq!(
                    serde_json::from_slice::<serde_json::Value>(&data).unwrap(),
                    serde_json::json!({"model":"lamp-mind","stream":true,"messages":[{"role":"user","content":"One line."}]})
                );
                let body = "data: {\"choices\":[{\"delta\":{\"content\":\"Reply.\"}}]}\n\ndata: [DONE]\n\n";
                let response = format!(
                    "HTTP/1.1 {status} Test\r\nlocation: {base}/other\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            };
            let client = async {
                let mut events = net.agent_chat("One line.".into());
                if status == 200 {
                    assert!(
                        matches!(events.next().await, Some(Ok(ChatEvent::Text(t))) if t == "Reply.")
                    );
                    assert!(matches!(events.next().await, Some(Ok(ChatEvent::Done))));
                } else {
                    assert!(
                        matches!(events.next().await, Some(Err(net::Error::Status(code))) if code == status)
                    );
                }
                assert!(events.next().await.is_none());
            };
            tokio::time::timeout(std::time::Duration::from_secs(3), async {
                tokio::join!(server, client)
            })
            .await
            .unwrap();
        }
    }

    const EVERY: Routable = Routable {
        chat: true,
        speech: true,
        listening: true,
        gemini: true,
    };
    /// DeepSeek's chat, the configured voice and the relay's listening.
    const THREE: Routable = Routable {
        gemini: false,
        ..EVERY
    };

    fn routed(config: SecondConfig, routable: Routable) -> Net {
        Net::new(config, Arc::new(Vec::new))
            .unwrap()
            .routing_through_the_relay(routable)
    }

    fn kept(net: &Net) -> Arc<routes::Kept> {
        net.near.as_ref().unwrap().kept.clone()
    }

    fn near_chat(near: &Stub) -> Routes {
        Routes {
            chat: Some(format!("{}{BASE}/deepseek", near.url)),
            ..Routes::default()
        }
    }

    async fn words(net: &Net) -> String {
        net.chat(vec![Message::user("hello")])
            .filter_map(|event| async move {
                match event.unwrap() {
                    ChatEvent::Text(text) => Some(text),
                    _ => None,
                }
            })
            .collect::<Vec<_>>()
            .await
            .concat()
    }

    /// #2882 (b): the routes are read in the background, with the relay's
    /// key, and a turn begun after goes to the near chat they name.
    #[tokio::test]
    async fn the_routes_read_send_the_next_turns_chat_near() {
        let near = stub("k-routes-near", vec![(CHAT, answered("near"))]).await;
        let routes = serde_json::json!({"status": 1, "data": {
            "chat": format!("{}{BASE}/deepseek", near.url), "speech": null,
            "listening": null, "gemini": null, "ttl_seconds": 600}});
        let relay = stub(
            "k-routes-near",
            vec![(ROUTES, json_answer(routes)), (CHAT, answered("relay"))],
        )
        .await;
        let net = routed(
            config_at("near", "k-routes-near", &relay.url, &relay.url),
            EVERY,
        );
        let task = tokio::spawn(net.routes_task().unwrap());
        let read = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while kept(&net).latest().chat.is_none() {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await;
        assert!(read.is_ok(), "the routes never came: {:?}", relay.seen());
        assert_eq!(relay.seen(), ["GET /relay/routes HTTP/1.1"]);
        // Not before a turn begins.
        assert_eq!(words(&net).await, "relay");
        net.turn_begins();
        assert_eq!(words(&net).await, "near");
        assert_eq!(
            near.seen(),
            ["POST /api/v1/ai/v1/deepseek/chat/completions HTTP/1.1"]
        );
        assert_eq!(relay.asked(CHAT), 1);
        task.abort();
    }

    /// #2882: the route's own Gemini chat (`PAI_SECOND_CHAT=gemini`) goes
    /// to the relay's near Gemini from the turn after the routes say so, at
    /// the path its own takes (`/openai/chat/completions` under the base),
    /// and back to its own for the turn when the near one answers a 503.
    #[tokio::test]
    async fn the_routes_gemini_chat_goes_near_and_falls_back() {
        const GEMINI: &str = "/google-search/v1beta";
        let near = stub("k-routes-gemini", vec![(CHAT, answered("near gemini"))]).await;
        let relay = stub("k-routes-gemini", vec![(CHAT, answered("own gemini"))]).await;
        let own = format!("{}{BASE}{GEMINI}", relay.url);
        let net = Net::new(
            config_at("gemini", "k-routes-gemini", &relay.url, &relay.url),
            Arc::new(Vec::new),
        )
        .unwrap()
        .chatting_with_gemini(&GeminiCall {
            base_url: &own,
            key: "k-routes-gemini",
            model: "gemini-test",
        })
        .unwrap()
        .routing_through_the_relay(EVERY);
        kept(&net).set(Routes {
            gemini: Some(format!("{}{BASE}{GEMINI}", near.url)),
            ..Routes::default()
        });
        assert_eq!(words(&net).await, "own gemini");
        net.turn_begins();
        assert_eq!(words(&net).await, "near gemini");
        assert_eq!(
            near.seen(),
            ["POST /api/v1/ai/v1/google-search/v1beta/openai/chat/completions HTTP/1.1"]
        );
        // Not routable: its own.
        let kept_own = Net::new(
            config_at("gemini-own", "k-routes-gemini", &relay.url, &relay.url),
            Arc::new(Vec::new),
        )
        .unwrap()
        .chatting_with_gemini(&GeminiCall {
            base_url: &own,
            key: "k-routes-gemini",
            model: "gemini-test",
        })
        .unwrap()
        .routing_through_the_relay(THREE);
        kept(&kept_own).set(Routes {
            gemini: Some(format!("{}{BASE}{GEMINI}", near.url)),
            ..Routes::default()
        });
        kept_own.turn_begins();
        assert_eq!(words(&kept_own).await, "own gemini");
        assert_eq!(near.asked(CHAT), 1);
        // A near Gemini that answers a 503: its own, for the rest of the turn.
        let down = stub(
            "k-routes-gemini",
            vec![(CHAT, Some((UNAVAILABLE, Vec::new())))],
        )
        .await;
        kept(&net).set(Routes {
            gemini: Some(format!("{}{BASE}{GEMINI}", down.url)),
            ..Routes::default()
        });
        net.turn_begins();
        assert_eq!(words(&net).await, "own gemini");
        assert_eq!(words(&net).await, "own gemini");
        assert_eq!(down.asked(CHAT), 1);
    }

    /// #2882 (c), (d): a route null is the chat's own address, and so is
    /// one for a service the route may not route.
    #[tokio::test]
    async fn null_or_not_routable_is_the_chats_own() {
        let near = stub("k-routes-null", vec![(CHAT, answered("near"))]).await;
        let relay = stub("k-routes-null", vec![(CHAT, answered("relay"))]).await;
        let net = routed(
            config_at("null", "k-routes-null", &relay.url, &relay.url),
            EVERY,
        );
        kept(&net).set(Routes::default());
        net.turn_begins();
        assert_eq!(words(&net).await, "relay");
        let pinned = routed(
            config_at("pinned", "k-routes-null", &relay.url, &relay.url),
            Routable {
                chat: false,
                ..EVERY
            },
        );
        kept(&pinned).set(near_chat(&near));
        pinned.turn_begins();
        assert_eq!(words(&pinned).await, "relay");
        assert!(near.seen().is_empty(), "{:?}", near.seen());
        assert_eq!(relay.asked(CHAT), 2);
    }

    /// #2882 (d): the unit's own address for a service wins over the
    /// relay's, and so does a chat or voice not through the relay's key.
    #[test]
    fn the_units_own_addresses_and_other_chats_are_not_routed() {
        use super::super::worker::{ChatRoute, RouteFlags, SpeechRoute, relay_routable};
        let mut config = config_at("routable", "k-routable", "http://127.0.0.1:9", "x");
        // DeepSeek's own API, not the relay's: not routed (reviewer-two on #2919).
        let own_api = RouteFlags {
            chat: Some(ChatRoute::DeepSeek),
            ..RouteFlags::default()
        };
        assert!(!relay_routable(&config, own_api, None).chat);
        config.hosted.deepseek_base_url =
            Some("https://relay.example.invalid/api/v1/ai/v1/deepseek".into());
        let deepseek = RouteFlags {
            chat: Some(ChatRoute::DeepSeek),
            ..RouteFlags::default()
        };
        assert_eq!(relay_routable(&config, deepseek, None), THREE);
        assert!(!relay_routable(&config, RouteFlags::default(), None).chat);
        let gemini = RouteFlags {
            speech: Some(SpeechRoute::Gemini),
            ..deepseek
        };
        assert!(!relay_routable(&config, gemini, None).speech);
        config.pinned = crate::second_config::Pinned {
            gemini: true,
            chat: true,
            speech: true,
            listening: true,
        };
        assert_eq!(relay_routable(&config, deepseek, None), Routable::default());
        config.pinned = crate::second_config::Pinned::default();
        // Speech or listening with another service's key, not the relay's.
        let relay_key = config.llm_key.clone();
        let other = crate::second_config::Key::for_test("k-another-service");
        config.tts_key = other.clone();
        assert!(!relay_routable(&config, deepseek, None).speech);
        config.tts_key = relay_key.clone();
        if let Stt::Autonomous { key, .. } = &mut config.stt {
            *key = other;
        }
        assert!(!relay_routable(&config, deepseek, None).listening);
        if let Stt::Autonomous { key, .. } = &mut config.stt {
            *key = relay_key;
        }
        assert_eq!(relay_routable(&config, deepseek, None), THREE);
        config.hosted.own_deepseek = config.tts_key.clone().into();
        assert!(!relay_routable(&config, deepseek, None).chat);
        config.stt = Stt::Deepgram {
            key: config.tts_key.clone(),
        };
        assert!(!relay_routable(&config, deepseek, None).listening);
    }

    /// #2882: the route's own Gemini, chat or voice, is routed only when it
    /// already goes to the relay with the relay's key: never with a Google
    /// key, at Google's own address, or at an address the unit gave.
    #[test]
    fn the_routes_gemini_is_routed_only_through_the_relay_with_its_key() {
        use super::super::worker::{ChatRoute, RouteFlags, SpeechRoute, relay_routable};
        let mut config = config_at("routable-gemini", "k-gemini", "http://127.0.0.1:9", "x");
        config.gemini.base_url = "https://relay.example.invalid/v1/google-search/v1beta".into();
        let relay_key = config.llm_key.clone();
        let chat = RouteFlags {
            chat: Some(ChatRoute::Gemini),
            ..RouteFlags::default()
        };
        let speech = RouteFlags {
            speech: Some(SpeechRoute::Gemini),
            ..RouteFlags::default()
        };
        assert!(relay_routable(&config, chat, Some(&relay_key)).gemini);
        assert!(relay_routable(&config, speech, Some(&relay_key)).gemini);
        assert!(!relay_routable(&config, RouteFlags::default(), Some(&relay_key)).gemini);
        let google = crate::second_config::Key::for_test("k-a-google-key");
        assert!(!relay_routable(&config, chat, Some(&google)).gemini);
        assert!(!relay_routable(&config, chat, None).gemini);
        config.pinned.gemini = true;
        assert!(!relay_routable(&config, chat, Some(&relay_key)).gemini);
        config.pinned.gemini = false;
        config.gemini.base_url = crate::second_config::GEMINI_BASE_URL.into();
        assert!(!relay_routable(&config, chat, Some(&relay_key)).gemini);
    }

    /// #2882 (e): a near chat that refuses the connection, answers 503 or
    /// 401 after the plain retry is skipped for the rest of the turn. The
    /// same request goes to the chat’s
    /// own address, and the answer comes. A 400 is not the link's, and
    /// fails as it would.
    #[tokio::test]
    async fn a_near_chat_failing_on_the_link_goes_to_its_own_for_the_turn() {
        let relay = stub("k-routes-fall", vec![(CHAT, answered("relay"))]).await;
        let (_refusing, closed) = refusing_port();
        let closed = format!("http://{closed}");
        for (head, why) in [
            (None, "closed"),
            (Some(UNAVAILABLE), "503"),
            (Some(UNAUTHORIZED), "401"),
        ] {
            let near = stub(
                "k-routes-fall",
                vec![(CHAT, head.map(|head| (head, Vec::new())))],
            )
            .await;
            let at = if head.is_some() { &near.url } else { &closed };
            let net = routed(
                config_at("fall", "k-routes-fall", &relay.url, &relay.url),
                EVERY,
            );
            kept(&net).set(Routes {
                chat: Some(format!("{at}{BASE}/deepseek")),
                ..Routes::default()
            });
            net.turn_begins();
            let before = relay.asked(CHAT);
            assert_eq!(words(&net).await, "relay", "{why}");
            // The rest of the turn at its own address.
            assert_eq!(words(&net).await, "relay", "{why}");
            assert_eq!(relay.asked(CHAT), before + 2, "{why}");
            let expected: &[&str] = if head.is_some() {
                // The compressed request and its single plain retry.
                &["POST /api/v1/ai/v1/deepseek/chat/completions HTTP/1.1"; 2]
            } else {
                &[]
            };
            assert_eq!(near.seen(), expected, "{why}");
            // Nor the next turn: held at its own until the routes are next
            // read (El's P2 on #2919), then tried afresh.
            net.turn_begins();
            assert!(net.near_chat().is_none(), "{why}");
            assert_eq!(words(&net).await, "relay", "{why}");
            assert_eq!(near.seen(), expected, "{why}");
            kept(&net).set(Routes {
                chat: Some(format!("{at}{BASE}/deepseek")),
                ..Routes::default()
            });
            net.turn_begins();
            assert!(net.near_chat().is_some(), "{why}");
        }
        let refusing = stub(
            "k-routes-fall",
            vec![(CHAT, Some((BAD_REQUEST, Vec::new())))],
        )
        .await;
        let net = routed(
            config_at("fall-400", "k-routes-fall", &relay.url, &relay.url),
            EVERY,
        );
        kept(&net).set(Routes {
            chat: Some(format!("{}{BASE}/deepseek", refusing.url)),
            ..Routes::default()
        });
        net.turn_begins();
        let before = relay.asked(CHAT);
        let events: Vec<_> = net.chat(vec![Message::user("hello")]).collect().await;
        assert_eq!(events, [Err(net::Error::Status(400))]);
        assert_eq!(refusing.asked(CHAT), 2);
        assert_eq!(relay.asked(CHAT), before);
    }

    /// #2882 (e): a sentence the near voice can't start for a 503 is said
    /// in the voice at its own address, and so is the rest of the turn's.
    #[tokio::test]
    async fn a_near_voice_failing_goes_to_its_own_for_the_turn() {
        let relay = stub("k-routes-speech", vec![(SPEECH, Some((PCM, bytes(&[5]))))]).await;
        let near = stub(
            "k-routes-speech",
            vec![(SPEECH, Some((UNAVAILABLE, Vec::new())))],
        )
        .await;
        let net = routed(
            config_at("speech", "k-routes-speech", &relay.url, &relay.url),
            EVERY,
        );
        kept(&net).set(Routes {
            speech: Some(format!("{}{BASE}", near.url)),
            ..Routes::default()
        });
        net.turn_begins();
        assert!(!said(net.speak("Hello there.".into())).await.is_empty());
        assert!(!said(net.speak("Hello again.".into())).await.is_empty());
        // ElevenLabs through the near relay, as `service_base` builds it.
        let near_seen = near.seen();
        assert_eq!(near_seen.len(), 1, "{near_seen:?}");
        assert!(
            near_seen[0].starts_with("POST /api/v1/ai/v1/elevenlabs/text-to-speech/")
                && near_seen[0].contains("/stream?output_format=pcm_24000 "),
            "{near_seen:?}"
        );
        assert_eq!(relay.asked(SPEECH), 2);
    }

    /// Reviewer-two's P2 on #2919: a sentence taken for an earlier turn at
    /// near address A (a cue or down line still rendering) that fails there
    /// after the next turn began at B goes to its own address, and leaves B
    /// to that turn: its next sentence is said at B.
    #[tokio::test]
    async fn an_earlier_turns_failure_never_clears_a_later_turns_route() {
        let relay = stub("k-routes-later", vec![(SPEECH, Some((PCM, bytes(&[5]))))]).await;
        let a = stub(
            "k-routes-later",
            vec![(SPEECH, Some((UNAVAILABLE, Vec::new())))],
        )
        .await;
        let b = stub("k-routes-later", vec![(SPEECH, Some((PCM, bytes(&[7]))))]).await;
        let net = routed(
            config_at("later", "k-routes-later", &relay.url, &relay.url),
            EVERY,
        );
        let at = |stub: &Stub| Routes {
            speech: Some(format!("{}{BASE}", stub.url)),
            ..Routes::default()
        };
        kept(&net).set(at(&a));
        net.turn_begins();
        // Taken for the first turn, asked only after the second began.
        let earlier = net.speak("Hold on.".into());
        kept(&net).set(at(&b));
        net.turn_begins();
        assert!(!said(earlier).await.is_empty());
        assert_eq!((a.asked(SPEECH), relay.asked(SPEECH)), (1, 1));
        assert!(!said(net.speak("Hello there.".into())).await.is_empty());
        assert_eq!(b.asked(SPEECH), 1, "the later turn kept B");
        assert_eq!(relay.asked(SPEECH), 1);
    }

    /// #2882 (e): listening that can't open at its near address for a 503
    /// opens once at its own; listening reads the latest routes, with no
    /// turn begun.
    #[tokio::test]
    async fn near_listening_failing_opens_at_its_own() {
        let own = stub("k-routes-hear", vec![]).await;
        let near = stub(
            "k-routes-hear",
            vec![("/ws/audio/transcriptions", Some((UNAVAILABLE, Vec::new())))],
        )
        .await;
        let net = routed(
            config_at("hear", "k-routes-hear", &own.url, &own.url),
            EVERY,
        );
        kept(&net).set(Routes {
            listening: Some(format!("{}{BASE}", near.url)),
            ..Routes::default()
        });
        // The stand-in at its own address is no socket: answered 404.
        assert!(matches!(
            net.listen().await.err(),
            Some(net::Error::Status(404))
        ));
        // The socket's path as `proxied` builds it, ws:// here.
        let near_seen = near.seen();
        assert_eq!(near_seen.len(), 1, "{near_seen:?}");
        assert!(
            near_seen[0].starts_with("GET /api/v1/ai/v1/ws/audio/transcriptions?"),
            "{near_seen:?}"
        );
        assert_eq!(own.asked("/ws/audio/transcriptions"), 1);
        // The next utterance opens at its own at once: the near address is
        // held until the routes are next read (El's P2 on #2919).
        assert!(net.listen().await.is_err());
        assert_eq!(near.seen().len(), 1);
        assert_eq!(own.asked("/ws/audio/transcriptions"), 2);
        kept(&net).set(Routes {
            listening: Some(format!("{}{BASE}", near.url)),
            ..Routes::default()
        });
        assert!(net.listen().await.is_err());
        assert_eq!(near.seen().len(), 2);
    }

    /// #5076 (5 Nov): with `PAI_STOP_WORDS_KEYTERM=on` the cut-in's own
    /// stream asks for "Stop" too, not only the stop stream, and with it off
    /// for the lamp's name and the unit's words only.
    #[tokio::test]
    async fn listening_asks_for_the_stop_words_with_the_switch() {
        for on in [false, true] {
            let own = stub("k-stop-terms", vec![]).await;
            let net = Net::new(
                config_at("stop-terms", "k-stop-terms", &own.url, &own.url),
                Arc::new(Vec::new),
            )
            .unwrap()
            .asking_for_the_stop_words(on);
            assert!(net.listen().await.is_err(), "the stand-in is no socket");
            let seen = own.seen();
            let asked =
                reqwest::Url::parse(&format!("ws://x{}", seen[0].split(' ').nth(1).unwrap()))
                    .unwrap();
            let terms: Vec<String> = asked
                .query_pairs()
                .filter(|(key, _)| key == "keyterm")
                .map(|(_, value)| value.into_owned())
                .collect();
            let stop: &[&str] = if on {
                crate::stop_words::KEY_TERMS
            } else {
                &[]
            };
            let expected: Vec<&str> = ["Lamp"].into_iter().chain(stop.iter().copied()).collect();
            assert_eq!(terms, expected, "switch {on}: {seen:?}");
        }
    }

    /// #2882 (f): a relay that never answers its routes delays no turn: the
    /// chat goes to its own address at once.
    #[tokio::test]
    async fn a_routes_call_that_never_answers_delays_no_turn() {
        let relay = stub(
            "k-routes-slow",
            vec![(ROUTES, None), (CHAT, answered("relay"))],
        )
        .await;
        let net = routed(
            config_at("slow", "k-routes-slow", &relay.url, &relay.url),
            EVERY,
        );
        let task = tokio::spawn(net.routes_task().unwrap());
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while relay.asked(ROUTES) == 0 {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the routes were asked");
        let began = std::time::Instant::now();
        net.turn_begins();
        assert_eq!(words(&net).await, "relay");
        assert!(
            began.elapsed() < std::time::Duration::from_secs(2),
            "{:?}",
            began.elapsed()
        );
        task.abort();
    }

    /// #2882 (g): routes that change while a turn goes on are its chat's
    /// and speech's only from the next turn's beginning.
    #[tokio::test]
    async fn a_route_changed_mid_turn_waits_for_the_next() {
        let near = stub("k-routes-mid", vec![(CHAT, answered("near"))]).await;
        let relay = stub("k-routes-mid", vec![(CHAT, answered("relay"))]).await;
        let net = routed(
            config_at("mid", "k-routes-mid", &relay.url, &relay.url),
            EVERY,
        );
        net.turn_begins();
        kept(&net).set(near_chat(&near));
        assert_eq!(words(&net).await, "relay");
        net.turn_begins();
        assert_eq!(words(&net).await, "near");
        kept(&net).set(Routes::default());
        assert_eq!(words(&net).await, "near");
        net.turn_begins();
        assert_eq!(words(&net).await, "relay");
        // The near chat was made once and kept for its address.
        assert_eq!(near.asked(CHAT), 2);
    }

    /// #2882: a service host answering again asks the relay for its routes
    /// at once, not at their time's end.
    #[tokio::test]
    async fn the_link_back_asks_the_routes_again() {
        let relay = stub(
            "k-routes-back",
            vec![(
                ROUTES,
                json_answer(serde_json::json!({"status": 1, "data": {}})),
            )],
        )
        .await;
        let net = routed(
            config_at("back", "k-routes-back", &relay.url, &relay.url),
            EVERY,
        );
        let task = tokio::spawn(net.routes_task().unwrap());
        let asked = |times: usize| {
            let relay = &relay;
            async move {
                tokio::time::timeout(std::time::Duration::from_secs(5), async {
                    while relay.asked(ROUTES) < times {
                        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                    }
                })
                .await
                .is_ok()
            }
        };
        assert!(asked(1).await);
        net.link_back();
        assert!(asked(2).await, "{:?}", relay.seen());
        task.abort();
    }
}
