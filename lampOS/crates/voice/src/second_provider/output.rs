//! One output path per turn. Clean streamed text before it reaches the
//! transcript or speech. Each synthesis job has its own bounded receiver.
//! The single reader drains receivers in order and drops them on stop.
use super::*;

/// The coordinator grants one turn. Within it, the first accepted source
/// retains the speaker. A recording includes the spoken confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Speaker {
    Answer,
    Quote,
    App,
    Skill,
    Recording,
}

impl Speaker {
    pub(super) fn new(quoted: bool) -> Self {
        if quoted { Self::Quote } else { Self::Answer }
    }

    pub(super) fn blocks(self, name: &str) -> bool {
        self != Self::Answer
            && (name == crate::app_triggers::START_APP
                || name == crate::made_skill::MAKE
                || crate::sleep_asked::is_tool(name))
    }

    /// Only successful tool results can transfer output. Non-speaking
    /// calls in the batch still run. An app consumes its own tool answer.
    pub(super) fn accept(
        &mut self,
        call: &net::ToolCall,
        answer: &mut crate::tools::ToolAnswer,
    ) -> bool {
        if *self == Self::Answer {
            if call.name == crate::app_triggers::START_APP && answer.told["started"] == true {
                *self = Self::App;
                return true;
            }
            if answer.requested_audio.is_some() {
                *self = Self::Recording;
            } else if call.id == crate::skill_named::CALL_ID
                && crate::made_run::speaks_itself(&answer.told)
            {
                *self = Self::Skill;
            }
        } else if answer.requested_audio.is_some() {
            *answer = crate::tools::ToolAnswer::plain(
                serde_json::json!({"error":"speaker already assigned"}),
            );
        }
        false
    }

    pub(super) fn handoff(self) -> Option<Result<(), Stop>> {
        match self {
            Self::App => Some(Err(Stop::Taken)),
            Self::Skill => Some(Ok(())),
            _ => None,
        }
    }
}

pub(crate) fn quoted_refused(quoted: bool, role: &str) -> Option<&'static str> {
    (quoted && role != "second").then_some("add-on says need the second route")
}

/// Discard pending output and provider commands together before notifying
/// the speaker or recording a cancellation.
pub(crate) fn discard<T, P>(commands: &mut std::collections::VecDeque<T>, pending: &mut Option<P>) {
    commands.clear();
    *pending = None;
}

pub(super) const FIRST_WORDS: usize = 4;

/// A complete tag leaves its suffix. An unclosed tag can still arrive
/// until the round ends or we have held 24 bytes after the bracket.
pub(crate) enum Tag<'a> {
    Closed(&'a str),
    Invalid,
}

pub(crate) fn after_open_bracket(tag: &str, ended: bool) -> Option<Tag<'_>> {
    match tag.split_once(']') {
        Some((_, rest)) => Some(Tag::Closed(rest)),
        None if !ended && tag.len() < 24 => None,
        None => Some(Tag::Invalid),
    }
}

pub(super) fn first(split: &mut Sentences, checking_numbers: bool) -> Option<String> {
    // A period at the stream boundary can still be a decimal point or
    // abbreviation. Let the sentence reader resolve it on the next event
    // or at end of stream instead of slicing a complete line into two.
    if !checking_numbers && split.pending().ends_with('.') {
        return None;
    }
    if checking_numbers {
        split
            .clause_unless(crate::live_fact::is_number)
            .or_else(|| split.words_before(FIRST_WORDS, crate::live_fact::is_number))
    } else {
        split
            .at_mark()
            .or_else(|| split.clause())
            .or_else(|| split.words(FIRST_WORDS))
    }
}

/// Filter before any transcript or synthesis. Hold only an undecided
/// opening, and release ordinary words as soon as the grammar permits.
#[derive(Default)]
pub(super) struct Cleaner {
    stage: Stage,
    opening: String,
    passed: bool,
    pub(super) declined: bool,
}
impl Cleaner {
    pub(super) fn piece(&mut self, text: &str) -> String {
        let clean = self.stage.piece(text);
        self.filter(clean, false)
    }
    pub(super) fn finish(&mut self) -> String {
        let clean = self.stage.finish();
        self.filter(clean, true)
    }
    fn filter(&mut self, clean: String, ended: bool) -> String {
        if self.passed {
            return clean;
        }
        self.opening.push_str(&clean);
        let Some(call) = crate::not_speech::opens_with_a_call_aloud(&self.opening, ended) else {
            return String::new();
        };
        self.passed = true;
        let text = std::mem::take(&mut self.opening);
        if let Some((end, name)) = call {
            self.declined = name == NOT_FOR_ME;
            text[end..].trim_start().to_owned()
        } else {
            text
        }
    }
}

/// The longest `\…\`, `<…>` or `[…]` span [`Stage`] holds for its close,
/// in characters with its opener. Past it the span is no markup: it is said
/// as plain words without its opener, so a stray `[` can never swallow a
/// long answer, and a later stray `]` then drops only itself.
const STAGE_HELD_MOST: usize = 200;

/// Tool text, markup and stage directions taken out of one round of a
/// reply, piece by piece, before anything else reads it: what is spoken,
/// the lamp's words, the thread and the chat's own history all get what is
/// left (lamp-29e7, 29e7 item 5: `\light_dimmer\</antml> The light's…` and
/// `…soft warm white]` were kept as said). Always on, every voice.
///
/// - `\word\`: a backslash followed by a letter, digit or `_` opens a span
///   the next backslash closes. A backslash before anything else is a
///   character.
/// - `<tag>` and `</tag>`: a `<` followed by a letter, `/` or `!` opens a span
///   the next `>` closes; `3 < 5` is words.
/// - Drop bracketed directions, including nested brackets.
/// - A `]` with no `[` open drops only itself. What came before it was
///   already passed on toward the voice: holding every word in case a `]`
///   follows would delay all speech.
/// - An opener still unclosed at the round's end drops what follows it,
///   at most [`STAGE_HELD_MOST`] characters (longer was already said).
/// - Where a span was taken out, the whitespace around it closes to one
///   space, none at the reply's start or before `.`, `,`, `!`, `?`, `;`,
///   `:`, `…` or `)`. Elsewhere spaces are as written. Whitespace at a
///   piece's end goes on with it, so a sentence's end is never held back
///   for the next piece, unless a span was just taken out before it.
// ponytail: a space passed on at a piece's end can't be taken back, so
// "Fine " then "[smiles]." is said "Fine ." (one stray space); holding it
// would delay every sentence ending a piece.
#[derive(Debug, Default)]
struct Stage {
    /// The span being taken out, its opener first.
    span: String,
    span_chars: usize,
    depth: usize,
    /// A `<` or `\` at a piece's end, waiting to see what follows it.
    maybe: Option<char>,
    /// Whitespace not yet passed on.
    space: String,
    /// A span was taken out since the last character passed on.
    cut: bool,
    /// Something other than whitespace was passed on this round.
    emitted: bool,
    /// The last thing passed on was whitespace.
    after_space: bool,
}

impl Stage {
    /// A piece of the round: what is left of it to pass on.
    pub fn piece(&mut self, piece: &str) -> String {
        let mut out = String::with_capacity(piece.len());
        for c in piece.chars() {
            self.char(c, &mut out);
        }
        if !self.cut && !self.space.is_empty() {
            out.push_str(&std::mem::take(&mut self.space));
            self.after_space = true;
        }
        out
    }

    /// The round is over: a `<` or `\` left waiting is a character; a span
    /// still open, and trailing whitespace, are dropped. Ready for the next
    /// round.
    pub fn finish(&mut self) -> String {
        let mut out = String::new();
        if let Some(c) = self.maybe.take() {
            self.emit(c, &mut out);
        }
        *self = Self::default();
        out
    }

    fn char(&mut self, c: char, out: &mut String) {
        if let Some(opener) = self.maybe.take() {
            let opens = match opener {
                '<' => c.is_ascii_alphabetic() || c == '/' || c == '!',
                _ => c.is_alphanumeric() || c == '_',
            };
            if opens {
                self.open(opener);
            } else {
                self.emit(opener, out);
            }
        }
        if let Some(opener) = self.span.chars().next() {
            self.span.push(c);
            self.span_chars += 1;
            let closed = match (opener, c) {
                ('[', '[') => {
                    self.depth += 1;
                    false
                }
                ('[', ']') => {
                    self.depth -= 1;
                    self.depth == 0
                }
                ('<', '>') | ('\\', '\\') => true,
                _ => false,
            };
            if closed {
                self.span.clear();
                self.cut = true;
            } else if self.span_chars > STAGE_HELD_MOST {
                // No markup this long: its words are said, its opener not.
                let span = std::mem::take(&mut self.span);
                for c in span.chars().skip(1) {
                    self.char(c, out);
                }
            }
            return;
        }
        match c {
            '[' => self.open('['),
            '<' | '\\' => self.maybe = Some(c),
            ']' => self.cut = true,
            c if c.is_whitespace() => self.space.push(c),
            c => self.emit(c, out),
        }
    }

    fn open(&mut self, opener: char) {
        self.span.push(opener);
        self.span_chars = 1;
        self.depth = 1;
    }

    fn emit(&mut self, c: char, out: &mut String) {
        let space = std::mem::take(&mut self.space);
        if !self.cut {
            out.push_str(&space);
        } else if self.emitted
            && !self.after_space
            && !matches!(c, '.' | ',' | '!' | '?' | ';' | ':' | '…' | ')')
        {
            out.push(' ');
        }
        out.push(c);
        self.cut = false;
        self.emitted = true;
        self.after_space = false;
    }
}
/// Sentences on their way to being said, each with its speech started.
pub(super) struct Queue<'a> {
    pub(super) speaker: Speaker,
    pub(super) shared: &'a Shared,
    pub(super) speech: &'a mut JoinSet<()>,
    /// Said before the first sentence of the answer, if due.
    pub(super) announcement: Option<Packets>,
    /// Each piece with whether its generation completes once it is played
    /// (the make's waiting lines on the one run path, #7371).
    pub(super) sentences: mpsc::Sender<(String, Packets, bool)>,
    /// Some of the answer itself is on its way.
    pub(super) started: bool,
    /// How many pieces of it went to the voice: whether a round said any.
    pub(super) pieces: usize,
    /// Whose, and when its words were heard: for the journal's line when
    /// the first piece goes to the voice (#1712, the first builder at 17:27:
    /// the chat's first clause in about 0.9 s and the voice's first audio in
    /// about 0.3 s, but the first answer audio 1.4 to 3.9 s after the words).
    pub(super) request: u64,
    pub(super) heard_at: Instant,
    /// The turn's line and notes: while the walk is under way, the step
    /// words they do not say are not said ([`crate::onboarding::model_words`]).
    pub(super) line: String,
    /// Trusted context alone may authorize an exact walk quote. The
    /// person's spoken or typed words in `line` never grant that exemption.
    pub(super) walk_notes: String,
    /// A made skill with code not on, whose claim to be on is never said
    /// (`LAMP_MADE_NOT_ON_TOLD`, #7270).
    pub(super) made_not_on: Option<crate::made_not_on::Guard>,
    /// The round's words, held to its end while a `make_skill` turn's
    /// candidates wait for the model's choice (`LAMP_MADE_SKILL_OFF_SAID`,
    /// [`crate::made_turn::unchosen_note`]); `None`, said as they come.
    pub(super) choice_held: Option<Vec<String>>,
    /// The person's line, for a turn they spoke (`Asker::Spoken`) alone, and
    /// the reply watched for a claim to have stopped looking with desk
    /// noticing on and no stop called ([`crate::seen_yes::ClaimWatch`],
    /// #7767): the stop is run before the piece that claims it is said.
    /// `None` for a written turn or a reminder, where the stop call never
    /// runs: nothing is watched (the Reviewer-lead's must-fix 2 on #8674).
    pub(super) heard_line: Option<String>,
    pub(super) claimed_stop: crate::seen_yes::ClaimWatch,
    /// Once a closed setup step or premature completion is suppressed, its
    /// remaining streamed pieces cannot reintroduce the same claim.
    pub(super) after_its_step: bool,
    /// Code-owned walk and skill lines bypass model-only reply guards.
    pub(super) own_words: bool,
}
impl Drop for Queue<'_> {
    fn drop(&mut self) {
        // A last piece with no stop of its own is judged for a claimed stop
        // now ([`crate::seen_yes::ClaimWatch::end`]).
        self.claimed_stop.end(
            self.shared.desk_noticing.as_deref(),
            self.request,
            self.heard_line.as_deref(),
        );
    }
}
impl Queue<'_> {
    pub(super) async fn announce(&mut self) -> Result<(), Stop> {
        match self.announcement.take() {
            Some(packets) => self.send(ANNOUNCEMENT.to_owned(), packets, false).await,
            None => Ok(()),
        }
    }

    pub(super) async fn push(&mut self, text: String) -> Result<(), Stop> {
        self.push_ending(text, false).await
    }

    /// [`Self::push`], and with `ends` its generation completes once it is
    /// played whole: `GenerationComplete` and then
    /// [`ProviderOutput::MakeWaiting`] go just after its last audio, in
    /// order, from the saying half (#7371).
    pub(super) async fn push_ending(&mut self, text: String, ends: bool) -> Result<(), Stop> {
        // `LAMP_MADE_SKILL_OFF_SAID` (#7562): a round after a turn's
        // candidates waits for its end, when its calls say whether it chose.
        if self.speaker.handoff().is_some() {
            return Ok(());
        }
        let walks_own = walk_owns_reply(&self.walk_notes, &text, self.own_words);
        if !walks_own && let Some(held) = self.choice_held.as_mut() {
            held.push(text);
            return Ok(());
        }
        // `LAMP_MADE_NOT_ON_TOLD` (#7270): a claim that a made skill not on
        // is on, and the rest of its round, wait for the round's end.
        if !walks_own
            && let Some(guard) = self.made_not_on.as_mut()
            && guard.judge(&text, Instant::now()) == crate::made_not_on::Judged::Held
        {
            return Ok(());
        }
        let Some(text) = walk_reply_piece(
            text,
            &self.line,
            &self.walk_notes,
            self.own_words,
            &mut self.after_its_step,
        ) else {
            return Ok(());
        };
        // A "sentence" with no word in it is not said: as the first words
        // of an answer, the coordinator would take it for silence.
        if !text.chars().any(char::is_alphanumeric) {
            return Ok(());
        }
        // A function call written as words is never said: `not_for_me{}`
        // is the call, so the turn ends in silence as for the real one; any
        // other is left out, and not run (its arguments are not read).
        if crate::not_speech::bare_call(&text) {
            if text.trim_start().starts_with(NOT_FOR_ME) {
                return Err(Stop::Declined);
            }
            return Ok(());
        }
        // A claim to have stopped looking, with desk noticing still on and
        // no stop called (lamp-06c1's third re-row of #8674, 26 Nov, Q3):
        // the stop is run now, before the words are said, so they are true.
        // The pieces are sentences and clauses with the whitespace between
        // them trimmed off (`Sentences`), so it is given back.
        self.claimed_stop.piece(
            self.shared.desk_noticing.as_deref(),
            self.request,
            &format!(" {text}"),
            self.heard_line.as_deref(),
        );
        self.announce().await?;
        if !self.started {
            eprintln!(
                "lamp-voice second: request {} first piece to the voice {} ms after the words were heard, {} words",
                self.request,
                self.heard_at.elapsed().as_millis(),
                text.split_whitespace().count()
            );
        }
        self.started = true;
        self.pieces += 1;
        if let Ok(mut said) = self.shared.lamp_said.lock() {
            if said.0 != self.request {
                *said = (self.request, String::new());
            }
            said.1.push(' ');
            said.1.push_str(&text);
        }
        let turn = net::Turn {
            request: self.request,
            heard_at: self.heard_at,
        };
        let packets = start_speech(self.shared, self.speech, text.clone(), turn);
        self.send(text, packets, ends).await
    }

    /// A fixed line (`line`) said from its clip rendered ahead, as the
    /// answer's piece: the same as [`Self::push`], but the voice not asked.
    pub(super) async fn push_clip(&mut self, line: &str, clip: Vec<i16>) -> Result<(), Stop> {
        self.announce().await?;
        if !self.started {
            eprintln!(
                "lamp-voice second: request {} first piece to the voice {} ms after the words were heard, {} words, its clip rendered ahead",
                self.request,
                self.heard_at.elapsed().as_millis(),
                line.split_whitespace().count()
            );
        }
        self.started = true;
        self.pieces += 1;
        if let Ok(mut said) = self.shared.lamp_said.lock() {
            if said.0 != self.request {
                *said = (self.request, String::new());
            }
            said.1.push(' ');
            said.1.push_str(line);
        }
        let (packets, queued) = mpsc::channel(SENTENCE_PACKETS);
        self.speech.spawn(async move {
            for part in clip.chunks(PACKET_SAMPLES) {
                if packets.send(Ok(part.to_vec())).await.is_err() {
                    break;
                }
            }
        });
        self.send(line.to_owned(), queued, false).await
    }

    pub(super) async fn send(
        &mut self,
        text: String,
        packets: Packets,
        ends: bool,
    ) -> Result<(), Stop> {
        // Closed only when the saying half stopped; its error is the one kept.
        self.sentences
            .send((text, packets, ends))
            .await
            .map_err(|_| Stop::Gone)
    }
}
/// Both answer sources use the same bounded audio queue, delivery accounting,
/// privacy-aware monitoring and end-of-turn events.
pub(super) struct Playback<'a> {
    pub(super) agent: bool,
    pub(super) shared: &'a Shared,
    pub(super) request: u64,
    pub(super) asked: Asker,
    pub(super) heard_at: Instant,
    pub(super) began: Instant,
    pub(super) times: &'a Mutex<Times>,
    pub(super) spoke: &'a AtomicBool,
    pub(super) answered: &'a AtomicBool,
    pub(super) words_out: &'a AtomicUsize,
    pub(super) first_reply_ms: &'a Mutex<Option<u32>>,
    pub(super) carrying: Option<&'a Carrying<'a>>,
}

impl Playback<'_> {
    pub(super) async fn say(
        &self,
        mut queued: mpsc::Receiver<(String, Packets, bool)>,
        mut round_waited: tokio::sync::watch::Receiver<bool>,
    ) -> Result<String, Stop> {
        let Self {
            shared,
            request,
            asked,
            heard_at: _,
            began,
            times,
            spoke,
            answered,
            words_out,
            first_reply_ms,
            carrying,
            agent,
        } = *self;
        let mut after = false;
        // The answer's words, for a holding answer's check.
        let mut whole = String::new();
        // When the answer's audio given so far ends, for the gap's wait
        // sound ([`GAP_CUE_AFTER`]); spent once it sounded, once a reply.
        let gap_cues = shared
            .cues
            .as_deref()
            .filter(|_| asked == Asker::Spoken && !agent);
        let mut audio_end: Option<tokio::time::Instant> = None;
        let mut gap_spent = false;
        // The answer's pieces handed to the speaker, for their journal line.
        let mut pieces_said = 0;
        loop {
            let next = match (gap_cues, audio_end.filter(|_| !gap_spent)) {
                (Some(cues), Some(end)) => tokio::select! {
                    next = queued.recv() => next,
                    () = round_still_out(end + GAP_CUE_AFTER, &mut round_waited) => {
                        gap_spent = true;
                        gap_cue(shared, request, cues).await?;
                        continue;
                    }
                },
                _ => queued.recv().await,
            };
            let Some((text, mut packets, ends)) = next else {
                break;
            };
            // Nothing of it goes out while its pause's grace keeps it back
            // (`LAMP_ENDPOINT_PAUSE_JOIN`): a line begun meanwhile cuts it
            // short unheard, and it says nothing more.
            if !shared.kept_for_the_pause(request).await {
                eprintln!(
                    "lamp-voice second: request {request}: a line began in its pause's grace: none of its answer is said (LAMP_ENDPOINT_PAUSE_JOIN)"
                );
                return Err(Stop::Gone);
            }
            // The announcement is heard, not written: the coordinator reads
            // an answer's opening words for its look ("Let me look.") and
            // for the body's gesture, and they are the model's (#1075 on
            // lamp-52e6: "My voice sounds… Let me look." took no look).
            // Sentences come trimmed: each after the first is said after a
            // space, so the lamp's words read "just now. Hmm," (#1014).
            let answering = agent || text != ANNOUNCEMENT;
            // The announcement's time counts in what was heard, its words
            // don't: they are never kept as the lamp's. Nor are the make's
            // opening's (#7554, [`crate::make_skill_agent::is_opening`]).
            shared.said_piece(
                request,
                (answering && (agent || !crate::make_skill_agent::is_opening(&text)))
                    .then_some(text.as_str()),
            );
            if answering {
                words_out.fetch_add(text.split_whitespace().count(), Ordering::Relaxed);
                if !agent {
                    whole.push(' ');
                }
                whole.push_str(&text);
                let words = ProviderOutput::Transcript {
                    request: Some(request),
                    text: if std::mem::replace(&mut after, true) && !agent {
                        format!(" {text}")
                    } else {
                        text
                    },
                    finished: false,
                };
                if !shared.emit(words).await {
                    return Err(Stop::Gone);
                }
            }
            let mut played = false;
            let mut piece_samples = 0;
            loop {
                // Its first audio, too, is the next audio the gap's sound
                // waits for: the piece's words may come in time and its
                // audio not (row-8646).
                let packet = match (gap_cues, audio_end.filter(|_| !gap_spent && !played)) {
                    (Some(cues), Some(end)) => tokio::select! {
                        packet = packets.recv() => packet,
                        () = round_still_out(end + GAP_CUE_AFTER, &mut round_waited) => {
                            gap_spent = true;
                            gap_cue(shared, request, cues).await?;
                            continue;
                        }
                    },
                    _ => packets.recv().await,
                };
                let Some(packet) = packet else {
                    break;
                };
                let samples = packet.map_err(|error| Stop::Failed(fault(&error)))?;
                played = true;
                if answering {
                    piece_samples += samples.len();
                    let now = tokio::time::Instant::now();
                    let length = Duration::from_micros(
                        samples.len() as u64 * 1_000_000 / u64::from(net::TTS_SAMPLE_RATE),
                    );
                    audio_end = Some(audio_end.map_or(now, |end| end.max(now)) + length);
                }
                for part in samples.chunks(PACKET_SAMPLES) {
                    let audio = ProviderOutput::Audio {
                        spoken: answering,
                        request,
                        sequence: shared.sequence.fetch_add(1, Ordering::Relaxed) + 1,
                        provider_event_at_us: monotonic_us(),
                        source_frames: part.len(),
                        source_offset: 0,
                        samples: part.to_vec(),
                    };
                    // Its answer's first sound is handed on now: its words
                    // are no longer carried, before the await a newer line's
                    // cut could take them in, so words carried, joined and
                    // unsaid never had a sample at the speaker (El's and
                    // Fourteen's P3 on #3129).
                    if answering
                        && !answered.load(Ordering::Relaxed)
                        && let Ok(mut in_flight) = shared.in_flight.lock()
                    {
                        in_flight.take_if(|carried| carried.request == request);
                    }
                    // A carried look ends with this line, told before its
                    // answer's first audio (`LAMP_LOOK_CARRIES_STILL`).
                    if answering
                        && !answered.load(Ordering::Relaxed)
                        && let Some(carrying) = carrying
                    {
                        carrying.ended();
                    }
                    if !shared.emit(audio).await {
                        return Err(Stop::Gone);
                    }
                    shared.said_samples(request, part.len());
                    spoke.store(true, Ordering::Relaxed);
                    // The answer's, never the announcement's or a cue's.
                    if answering && !answered.swap(true, Ordering::Relaxed) {
                        if let Ok(mut last) = shared.answered_request.lock() {
                            *last = Some(request);
                        }
                        // Answered: a put-back it owed is never told.
                        shared.line_answered(request);
                        // The air's note, if this request was given it, is
                        // spent now its answer is heard.
                        if let Some((_, heard)) = &shared.air {
                            heard(request);
                        }
                        // An answer to someone, or the lamp's own turn or a
                        // reminder, which is no answer.
                        room(|room| {
                            if asked == Asker::Spoken {
                                room.spoke(request, monotonic_us());
                            } else {
                                room.spoke_unasked(request, monotonic_us());
                            }
                        });
                        // Its own turn heard: news someone may reply to.
                        if asked != Asker::Spoken
                            && let Some(did) = &shared.did
                        {
                            did(Did::Spoke(monotonic_us()));
                        }
                        reached(times, |times| &mut times.audio);
                        let first_ms = began.elapsed().as_millis();
                        eprintln!(
                            "lamp-voice second: request {request} first answer audio {first_ms} ms after the words were heard"
                        );
                        if let Ok(mut first) = first_reply_ms.lock() {
                            *first = Some(u32::try_from(first_ms).unwrap_or(u32::MAX));
                        }
                        if asked == Asker::Spoken {
                            worker::name_sounded(request);
                        }
                    }
                    if let Ok(mut at) = shared.answered_at.lock() {
                        *at = Some((shared.clock)());
                    }
                }
                // Each packet's words, as long as it plays, after the one
                // before it or from now.
                // Also kept for the echo's tail (`LAMP_SECOND_OWN_ECHO`).
                // And for a stop said just after it (`LAMP_SPOKEN_STOP_ENDS`).
                if answering && (shared.did.is_some() || shared.own_echo || shared.spoken_stop_ends)
                {
                    let until = shared.said_through(samples.len(), monotonic_us());
                    if let Some(did) = &shared.did {
                        did(Did::Said(request, until));
                    }
                    // Where a skill's yes is carried from (#7148).
                    if shared.skill_yes_carry {
                        crate::skill_write_yes::played_until(request, until);
                    }
                }
            }
            if answering && played {
                pieces_said += 1;
                eprintln!("{}", piece_audio_line(request, pieces_said, piece_samples));
            }
            // A make's waiting line on the one run path (#7371), played
            // whole: its generation is over, after its last audio, so the
            // lamp's playback ends and it thinks until the make's answer.
            if ends
                && played
                && (!shared
                    .emit(ProviderOutput::GenerationComplete { request })
                    .await
                    || !shared.emit(ProviderOutput::MakeWaiting { request }).await)
            {
                return Err(Stop::Gone);
            }
        }
        // The lamp's words for the turn are over, said as the Live route
        // says its own are over: a last piece, empty and finished. Without
        // it, what reads the lamp's words line by line (the session's
        // records, `voice/said`) never had a line from this route (the
        // first builder, 19 Oct, lamp-4ace).
        if after {
            let done = ProviderOutput::Transcript {
                request: Some(request),
                text: String::new(),
                finished: true,
            };
            if !shared.emit(done).await {
                return Err(Stop::Gone);
            }
        }
        Ok(whole)
    }
}

pub(super) type Packets = mpsc::Receiver<net::Result<Vec<i16>>>;

/// Speech of `text` downloading into its own queue, in the turn's set so
/// that it stops with the turn.
pub(super) fn start_speech(
    shared: &Shared,
    speech: &mut JoinSet<()>,
    text: String,
    turn: net::Turn,
) -> Packets {
    let (packets, queued) = mpsc::channel(SENTENCE_PACKETS);
    let mut stream = shared.services.speak_for(text, turn);
    speech.spawn(async move {
        while let Some(packet) = stream.next().await {
            let failed = packet.is_err();
            if packets.send(packet).await.is_err() || failed {
                break;
            }
        }
    });
    queued
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_split_of_markup_and_a_tool_opening_leaves_the_same_words() {
        let line = "[smiles] Calling recall about Lily. She's coming on Sunday.";
        for at in 0..=line.len() {
            let mut clean = Cleaner::default();
            let mut words = clean.piece(&line[..at]);
            words.push_str(&clean.piece(&line[at..]));
            words.push_str(&clean.finish());
            assert_eq!(words.trim(), "She's coming on Sunday.", "split {at}");
        }
    }

    #[test]
    fn first_words_need_no_timer_and_leave_the_rest_in_order() {
        let mut split = Sentences::default();
        assert!(split.push("One two three fou").is_empty());
        assert_eq!(first(&mut split, false), None);
        assert!(split.push("r five").is_empty());
        assert_eq!(
            first(&mut split, false).as_deref(),
            Some("One two three four")
        );
        assert_eq!(split.finish().as_deref(), Some("five"));
    }

    #[test]
    fn an_app_or_speaking_skill_holds_the_turn_once() {
        for (id, name, told, owner) in [
            (
                "a",
                crate::app_triggers::START_APP,
                serde_json::json!({"started":true}),
                Speaker::App,
            ),
            (
                crate::skill_named::CALL_ID,
                "fixture",
                serde_json::json!({"ran":true,"says":true}),
                Speaker::Skill,
            ),
        ] {
            let mut speaker = Speaker::new(false);
            let call = net::ToolCall {
                id: id.into(),
                name: name.into(),
                args: serde_json::json!({}),
                extra: None,
            };
            let mut refused =
                crate::tools::ToolAnswer::plain(serde_json::json!({"error":"unavailable"}));
            assert!(!speaker.accept(&call, &mut refused));
            assert!(speaker.handoff().is_none());
            let mut ok = crate::tools::ToolAnswer::plain(told);
            speaker.accept(&call, &mut ok);
            assert_eq!(speaker, owner);
            assert!(speaker.handoff().is_some());
            assert!(speaker.blocks(crate::app_triggers::START_APP));
            assert!(!speaker.blocks("set_volume"));
        }
    }

    #[test]
    fn stop_drops_both_queues_before_returning() {
        let mut commands = std::collections::VecDeque::from([1, 2]);
        let mut pending = Some(vec![1, 2]);
        discard(&mut commands, &mut pending);
        assert!(commands.is_empty());
        assert!(pending.is_none());
    }
    fn staged(pieces: &[&str]) -> String {
        let mut stage = Stage::default();
        let mut out: String = pieces.iter().map(|piece| stage.piece(piece)).collect();
        out.push_str(&stage.finish());
        out
    }

    /// 29e7 item 5's first line, as the lamp kept it.
    const TOOL_LINE: &str = "\\light_dimmer\\</antml> The light's already at its dimmest…";
    /// 29e7 item 5's second line: the end of a `[` opened in an earlier
    /// piece, then the answer.
    const STAGE_LINE: &str = "…lights warm up fromblue into a soft warm white]";
    const STAGE_ANSWER: &str = " How's that — warm white instead of blue";

    #[test]
    fn tool_text_and_tags_before_an_answer_are_not_said() {
        assert_eq!(staged(&[TOOL_LINE]), "The light's already at its dimmest…");
    }

    #[test]
    fn a_stage_direction_opened_in_an_earlier_piece_is_not_said() {
        assert_eq!(
            staged(&["[The ", STAGE_LINE, STAGE_ANSWER]),
            "How's that — warm white instead of blue"
        );
        assert_eq!(
            staged(&["Sure. [The ", STAGE_LINE, STAGE_ANSWER]),
            "Sure. How's that — warm white instead of blue"
        );
    }

    #[test]
    fn a_reply_cut_into_two_pieces_anywhere_is_staged_as_whole() {
        for (whole, said) in [
            (TOOL_LINE.to_owned(), "The light's already at its dimmest…"),
            (
                format!("[The {STAGE_LINE}{STAGE_ANSWER}"),
                "How's that — warm white instead of blue",
            ),
            (
                "Okay <b>so</b> the \\set_timer\\ timer [beeps] is set [for ten minutes] now."
                    .to_owned(),
                "Okay so the timer is set now.",
            ),
        ] {
            assert_eq!(staged(&[&whole]), said);
            for (at, _) in whole.char_indices() {
                assert_eq!(staged(&[&whole[..at], &whole[at..]]), said, "cut at {at}");
            }
            let each: Vec<String> = whole.chars().map(String::from).collect();
            let each: Vec<&str> = each.iter().map(String::as_str).collect();
            assert_eq!(staged(&each), said, "a character a piece");
        }
    }

    #[test]
    fn nested_stray_and_odd_markup() {
        // Nested brackets close with their outer one.
        assert_eq!(staged(&["A [b [c] d] e."]), "A e.");
        // A stray `]` drops only itself.
        assert_eq!(staged(&["Done] and dusted."]), "Done and dusted.");
        // No space is left before punctuation, none at the start.
        assert_eq!(staged(&["  [nods] Fine [smiles]."]), "Fine.");
        // Whitespace ending a piece goes on with it: one space, not two.
        assert_eq!(staged(&["Fine ", "[smiles] ok."]), "Fine ok.");
        assert_eq!(staged(&["Fine. ", "Next."]), "Fine. Next.");
        // A `<` or backslash before no word is a character.
        assert_eq!(
            staged(&["3 < 5, and 2 <", " 4 \\ ok"]),
            "3 < 5, and 2 < 4 \\ ok"
        );
        assert_eq!(staged(&["Ends with <"]), "Ends with <");
        // A span still open at the end is dropped, the rest kept (the
        // space before it went on with its piece; sentences are trimmed).
        assert_eq!(staged(&["Fine. [nods slowly"]), "Fine. ");
        assert_eq!(staged(&["Fine. <thinking"]), "Fine. ");
        assert_eq!(staged(&["Fine. \\light_dim"]), "Fine. ");
        assert_eq!(staged(&["Fine. </ant"]), "Fine. ");
        assert_eq!(staged(&["[laughs] Ha. [clears throat] Ok."]), "Ha. Ok.");
        assert_eq!(staged(&["[laughs] Ha."]), "Ha.");
    }

    #[test]
    fn plain_words_are_untouched() {
        for words in [
            "It's four,  more or less.",
            " Leading space and a trailing one",
            "Chào bạn, hôm nay trời đẹp quá! Đèn đã ở mức thấp nhất rồi.",
            "Mix 3 < 4 and a > b, a \\ b too.",
        ] {
            assert_eq!(staged(&[words]), words.trim_end());
        }
    }

    #[test]
    fn an_unclosed_opener_past_the_cap_is_said_without_it() {
        let long = "word ".repeat(50);
        assert!(long.chars().count() > STAGE_HELD_MOST);
        let said = staged(&["Okay [", &long, "and more] then."]);
        assert_eq!(said, format!("Okay {long}and more then."));
        // Under the cap at the end: dropped.
        let short = "word ".repeat(30);
        assert_eq!(staged(&["Okay [", &short]), "Okay ");
    }

    /// A sentence ending a piece goes on with its space at once: the
    /// sentence splitter needs that space to end it, and a stream that
    /// pauses after it (a slow chat, a call coming) must not hold it back.
    /// Held, `a_turn_spoken_over_stops_its_chat_and_speech_and_sends_nothing_more`
    /// never spoke and hung.
    #[test]
    fn a_pieces_last_sentence_is_never_held_for_the_next_piece() {
        let mut stage = Stage::default();
        assert_eq!(stage.piece("Long story. "), "Long story. ");
        assert_eq!(stage.piece("Then [pause] "), "Then");
        // Only around a span just taken out does the space wait.
        assert_eq!(stage.piece("more."), " more.");
    }

    #[test]
    fn each_round_begins_clean() {
        let mut stage = Stage::default();
        assert_eq!(stage.piece("Yes. [nods"), "Yes. ");
        assert_eq!(stage.finish(), "");
        assert_eq!(stage.piece("Next round."), "Next round.");
    }
}
