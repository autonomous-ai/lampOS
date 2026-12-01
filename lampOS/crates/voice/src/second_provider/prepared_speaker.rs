//! Personal round one may start only after the completed line proves its speaker.
use super::*;
use crate::memory_scope::ScopeLease;
use futures_util::FutureExt;

pub(super) type Called = Arc<dyn Fn(u64, (u64, u64)) -> bool + Send + Sync>;

pub(super) struct Switch {
    called: Called,
    pub(super) privacy: AtomicU64,
    worker: Arc<tokio::sync::Semaphore>,
}

impl Switch {
    pub(super) fn new(called: Called) -> Self {
        Self {
            called,
            privacy: AtomicU64::new(0),
            worker: Arc::new(tokio::sync::Semaphore::new(1)),
        }
    }
}

pub(super) fn stamp(shared: &Shared) -> Option<(u64, u64)> {
    let switch = shared.prepare_seen.as_ref()?;
    (!shared.private_now.load(Ordering::SeqCst)).then(|| {
        (
            switch.privacy.load(Ordering::Acquire),
            shared.send_content_epoch.load(Ordering::Acquire),
        )
    })
}

#[derive(Clone)]
pub(super) struct Grant {
    pub(super) lease: ScopeLease,
    person: String,
    face: String,
    sent: Arc<std::sync::OnceLock<(Value, Value)>>,
    cancelled: Arc<AtomicBool>,
    stamp: (u64, u64),
    marks: Arc<Marks>,
    shared: Arc<Shared>,
}

impl Grant {
    pub(super) fn current(&self) -> bool {
        !self.cancelled.load(Ordering::Acquire)
            && !self.marks.count_only.load(Ordering::Acquire)
            && !self.marks.step_call.load(Ordering::Acquire)
            && stamp(&self.shared) == Some(self.stamp)
            && !another_voice_heard(self.shared.one_face.as_deref())
            && self.lease.directly_admitted_person() == Some(self.person.as_str())
    }

    pub(super) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    // Record the actual wire offer, including narrowed schemas and forced tool.
    // A changed fallback cannot quietly reuse a different set of permissions.
    pub(super) fn allows_send(&self, body: &Value) -> bool {
        if !self.current() {
            return false;
        }
        let sent = self
            .sent
            .get_or_init(|| (body["tools"].clone(), body["tool_choice"].clone()));
        if sent.0 != body["tools"] || sent.1 != body["tool_choice"] {
            self.cancel();
            return false;
        }
        if !self.current() {
            return false;
        }
        eprintln!(
            "lamp-voice second: request {}: verified personal chat cleared for transport (LAMP_SECOND_PREPARED_SEEN)",
            self.lease.key().request
        );
        true
    }

    pub(super) fn tools_still_fit(&self, messages: &[Message], told: ChatTold) -> bool {
        let fits = self.sent.get().is_some_and(|sent| {
            self.shared.services.offered_tools(messages, told).as_ref() == Some(sent)
        }) && self.current();
        if !fits {
            self.cancel();
            eprintln!(
                "lamp-voice second: request {}: the verified early chat is dropped: its send, scope or tool offer changed",
                self.lease.key().request
            );
        }
        fits
    }

    fn same_identity(&self, pair: Option<&(String, String)>) -> bool {
        pair.is_some_and(|(name, face)| {
            face == &self.face && crate::known_faces::memory_person(name) == self.person
        })
    }

    /// Re-read the direct print even if the ordinary verdict accepts a recent held name.
    fn direct_identity(&self, finished: Instant) -> bool {
        let Some((eyes, known)) = &self.shared.speaking else {
            return false;
        };
        self.current()
            && !self
                .shared
                .past_silent
                .as_ref()
                .is_some_and(|other| other())
            && !crate::known_faces::held_mark(known)
            && !crate::speaking_faces::known_unsure(known)
            && !eyes.follow_of(&self.face, finished)
            && self.same_identity(eyes.matched_with_boot(known).as_ref())
    }

    pub(super) async fn confirmed_at_final(
        &self,
        speakers: &[String],
        pair: Option<&(String, String)>,
        finished: Instant,
    ) -> bool {
        if speakers != [self.face.as_str()] || !self.same_identity(pair) {
            return false;
        }
        let grant = self.clone();
        tokio::task::spawn_blocking(move || grant.direct_identity(finished))
            .await
            .unwrap_or(false)
    }
}

pub(super) fn words(event: net::Early) -> Option<String> {
    match event {
        net::Early::Words(words) if words.chars().any(char::is_alphanumeric) => Some(words),
        _ => None,
    }
}

/// Capture bounds of exactly the source blocks handed to this listener.
#[derive(Default)]
pub(super) struct AudioCoverage {
    last: Option<lamp_audio::capture::SampleSpan>,
    pub(super) interval: Option<(u64, u64)>,
}

impl AudioCoverage {
    pub(super) fn add(&mut self, block: Option<lamp_audio::capture::SampleSpan>) -> bool {
        let Some(block) = block else {
            return false;
        };
        if block.boot.is_none()
            || block.epoch == 0
            || block.sequence == 0
            || block.from_us == 0
            || block.from_us >= block.to_us
            || self.last.is_some_and(|last| {
                last.boot != block.boot
                    || last.epoch != block.epoch
                    || last.sequence.checked_add(1) != Some(block.sequence)
                    || block.from_us < last.from_us
                    || block.to_us <= last.to_us
            })
        {
            return false;
        }
        let first = self.interval.map_or(block.from_us, |(first, _)| first);
        self.interval = Some((first, block.to_us));
        self.last = Some(block);
        true
    }
}

pub(super) struct Line<'a> {
    pub(super) shared: &'a Arc<Shared>,
    pub(super) marks: &'a Arc<Marks>,
    pub(super) scope: Option<&'a ScopeLease>,
    pub(super) audio: Option<(u64, u64)>,
    pub(super) call_span: Option<(u64, u64)>,
    pub(super) spoken: (Instant, Instant),
}

impl Line<'_> {
    fn callable(&self) -> bool {
        self.shared.simple_call
            && !self.marks.cut_in
            && !self.marks.folded
            && !self.marks.over_the_lamps_voice
            && !self.marks.sound.load(Ordering::Acquire)
            && !self.marks.step_call.load(Ordering::Acquire)
            && !self.marks.count_only.load(Ordering::Acquire)
            && self.marks.name_of.lock().is_ok_and(|name| name.is_none())
            && self
                .marks
                .words_back
                .lock()
                .is_ok_and(|back| back.1.is_none())
    }

    async fn prompt(
        &self,
        early: &mut Option<mpsc::UnboundedReceiver<net::Early>>,
        mut pending: Option<String>,
    ) -> Option<(Grant, PreparedPrompt)> {
        let lease = self.scope?;
        let person = lease.directly_admitted_person()?.to_owned();
        if !self.callable() || self.shared.scoped_system.is_none() {
            return None;
        }
        let call_span = self.call_span?;
        let (from, to) = self.audio?;
        let (eyes, _) = self.shared.speaking.as_ref()?;
        let face = eyes.completed_speaker(from, to).await?;
        let grant = Grant {
            lease: lease.clone(),
            person,
            face,
            sent: Arc::default(),
            cancelled: Arc::default(),
            stamp: self.marks.prepare_stamp?,
            marks: self.marks.clone(),
            shared: self.shared.clone(),
        };
        if !grant.current() {
            return None;
        }
        let permit = self
            .shared
            .prepare_seen
            .as_ref()?
            .worker
            .clone()
            .try_acquire_owned()
            .ok()?;
        while let Some(event) = early.as_mut().and_then(|r| r.try_recv().ok()) {
            pending = Some(words(event)?);
        }
        let raw = match pending {
            Some(words) => words,
            None => words(early.as_mut()?.recv().await?)?,
        };
        let words = if self.shared.unfinished_words {
            crate::unfinished_words::without_fillers(&raw)
        } else {
            raw
        };
        if !words.chars().any(char::is_alphanumeric) {
            return None;
        }
        let (shared, check, eyes) = (self.shared.clone(), grant.clone(), eyes.clone());
        let (begun, finished) = self.spoken;
        // Dropping this future when Finalize wins also closes the receiver.
        // A queued blocking read then does nothing and can never start a POST.
        let (window, _until_final) = tokio::sync::oneshot::channel::<()>();
        let prompt = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let current = || !window.is_closed() && check.current();
            if !current()
                || !shared
                    .prepare_seen
                    .as_ref()
                    .is_some_and(|s| (s.called)(check.lease.key().request, call_span))
            {
                return None;
            }
            let speakers = eyes.speakers_with_boot(begun, finished);
            let direct = || speakers == [check.face.as_str()] && check.direct_identity(finished);
            if !direct() {
                return None;
            }
            let prompt = PreparedPrompt::build(
                &shared,
                Some(&check.lease),
                check.lease.key().request,
                words,
                &[],
                Some(&check.person),
                current,
            )?;
            (current() && direct()).then_some(prompt)
        })
        .await
        .ok()??;
        (self.callable() && grant.current()).then_some((grant, prompt))
    }

    pub(super) async fn finish(
        &self,
        mut finish: BoxFuture<'static, net::Result<String>>,
        early: &mut Option<mpsc::UnboundedReceiver<net::Early>>,
        pending: Option<String>,
    ) -> (net::Result<String>, Option<Prepared>) {
        let candidate = tokio::select! {
            biased;
            final_words = &mut finish => return (final_words, None),
            candidate = self.prompt(early, pending) => candidate,
        };
        let Some((grant, prompt)) = candidate else {
            return (finish.await, None);
        };
        // A resume or revision during lookup takes the ordinary final path.
        while let Some(event) = early.as_mut().and_then(|r| r.try_recv().ok()) {
            if !self.same_words(&prompt.words, event) {
                return (finish.await, None);
            }
        }
        if let Some(final_words) = finish.as_mut().now_or_never() {
            return (final_words, None);
        }
        if !grant.current() || !self.callable() {
            return (finish.await, None);
        }
        let request = grant.lease.key().request;
        let mut prepared = Some(Prepared::begin(
            self.shared,
            self.scope,
            prompt,
            Some(grant),
        ));
        eprintln!(
            "lamp-voice second: request {request}: its chat is begun on the line's early words (verified speaker)"
        );
        let final_words = loop {
            tokio::select! {
                biased;
                final_words = &mut finish => break final_words,
                Some(event) = next_early(early) => {
                    if !prepared.as_ref().is_some_and(|p| self.same_words(&p.words,event) && p.scope_still_fits(self.scope)) {
                        prepared = None;
                        break finish.await;
                    }
                }
            }
        };
        while let Some(event) = early.as_mut().and_then(|r| r.try_recv().ok()) {
            if !prepared
                .as_ref()
                .is_some_and(|p| self.same_words(&p.words, event))
            {
                prepared = None;
            }
        }
        (final_words, prepared)
    }

    fn same_words(&self, expected: &str, event: net::Early) -> bool {
        words(event).is_some_and(|words| {
            if self.shared.unfinished_words {
                crate::unfinished_words::without_fillers(&words) == expected
            } else {
                words == expected
            }
        })
    }
}
