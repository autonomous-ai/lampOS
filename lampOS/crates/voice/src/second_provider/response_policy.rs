//! A single response clock spans chat streams and the tools between them.
//! Playback of an answer already produced has its own audio receipts.
use super::*;
use tokio::time::{Instant as At, sleep_until, timeout_at};
pub const ROUNDS: usize = 4;
use lamp_expression::status::STATUS;
pub const WAIT: Duration = STATUS.slow_answer;
pub const BUDGET: Duration = Duration::from_secs(12);
pub const FAILURE: &str = "Sorry, I can't answer just now.";

/// A first picture refused by the provider cannot be answered without it.
pub(super) fn rejected_picture(seeing: bool, first: bool, round: usize) -> bool {
    seeing && first && round == 1
}

/// Only a confirmed usage limit permits a due ring to replace the chat.
/// Missing audio leaves the existing error handling in charge.
pub(super) async fn ring_due(
    shared: &Shared,
    request: u64,
    timer: Option<bool>,
    limited: bool,
) -> Option<Result<(), Stop>> {
    let timer = timer.filter(|_| limited)?;
    match limit_ring(shared, request, timer).await {
        Ok(false) => None,
        Ok(true) => Some(Ok(())),
        Err(stop) => Some(Err(stop)),
    }
}

pub(super) async fn within<T, E>(
    start: At,
    work: impl std::future::Future<Output = Result<T, E>>,
    waiting: impl std::future::Future<Output = Result<(), E>>,
) -> Result<Result<T, E>, tokio::time::error::Elapsed> {
    timeout_at(start + BUDGET, async {
        tokio::pin!(work);
        tokio::select! {
            biased;
            result=&mut work=>return result,
            ()=sleep_until(start+WAIT)=>waiting.await?,
        }
        work.await
    })
    .await
}

// The first wait and the gap after a tool lead-in share the turn's cue
// timestamp. No lock spans a pause, rendering or delivery.
async fn wait_sound(playback: &Playback<'_>, still_waiting: impl Fn() -> bool) -> Result<(), Stop> {
    let shared = playback.shared;
    let request = playback.request;
    let eligible =
        || playback.asked == Asker::Spoken && still_waiting() && !shared.newer_line_began(request);
    let Some(cues) = shared.cues.as_ref().filter(|_| eligible()) else {
        return Ok(());
    };
    if !shared.kept_for_the_pause(request).await {
        return Err(Stop::Gone);
    }
    if !eligible() {
        return Ok(());
    }
    let clip = {
        let Ok(mut times) = playback.times.lock() else {
            return Ok(());
        };
        if times.cue.is_some() {
            return Ok(());
        }
        let Some(clip) = cues.next() else {
            return Ok(());
        };
        times.cue = Some(u64::try_from(times.from.elapsed().as_millis()).unwrap_or(u64::MAX));
        clip
    };
    emit_cue(shared, request, clip).await
}

#[derive(Default)]
pub(super) struct Gap {
    lead_in: Option<tokio::sync::watch::Receiver<usize>>,
    audio_end: Option<At>,
}

impl Gap {
    pub(super) fn channel() -> (tokio::sync::watch::Sender<usize>, Self) {
        let (tx, rx) = tokio::sync::watch::channel(0);
        (
            tx,
            Self {
                lead_in: Some(rx),
                audio_end: None,
            },
        )
    }

    pub(super) fn play(&mut self, samples: usize) {
        let now = At::now();
        let duration =
            Duration::from_micros(samples as u64 * 1_000_000 / u64::from(net::TTS_SAMPLE_RATE));
        self.audio_end = Some(self.audio_end.unwrap_or(now).max(now) + duration);
    }

    pub(super) async fn recv<T>(
        &mut self,
        playback: &Playback<'_>,
        played: usize,
        receiver: &mut mpsc::Receiver<T>,
    ) -> Result<Option<T>, Stop> {
        if let (Some(end), Some(lead_in)) = (self.audio_end, self.lead_in.as_mut())
            && played > 0
            && playback.asked == Asker::Spoken
            && playback.shared.cues.is_some()
        {
            let due = async {
                sleep_until(end + STATUS.lead_in_gap).await;
                if lead_in.wait_for(|last| *last == played).await.is_err() {
                    std::future::pending::<()>().await;
                }
            };
            tokio::select! {
                biased;
                next = receiver.recv() => return Ok(next),
                () = due => {}
            }
            self.lead_in = None;
            wait_sound(playback, || receiver.is_empty() && !receiver.is_closed()).await?;
        }
        Ok(receiver.recv().await)
    }
}

pub(super) async fn respond(
    playback: &Playback<'_>,
    start: At,
    writing: impl std::future::Future<Output = Result<(), Stop>>,
) -> Result<(), Stop> {
    let shared = playback.shared;
    let request = playback.request;
    let heard = playback.asked == Asker::Spoken;
    let waiting = wait_sound(playback, || !playback.spoke.load(Ordering::Relaxed));
    match within(start, writing, waiting).await {
        Ok(done) => done,
        Err(_) => {
            crate::turn_ledger::timed_out(
                request,
                lamp_msgs::doctor::CallKind::Llm,
                start.elapsed(),
            );
            crate::long_make::let_go(request, crate::app_make::now_unix_ms());
            if shared.newer_line_began(request) {
                return Err(Stop::Gone);
            }
            if !playback.spoke.load(Ordering::Relaxed) {
                say_cannot(
                    shared,
                    request,
                    heard || matches!(playback.asked, Asker::Written { looking: true, .. }),
                )
                .await?;
            }
            Err(Stop::GaveUp)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::sleep;
    #[tokio::test(start_paused = true)]
    async fn one_cue_and_one_deadline_across_rounds() {
        let start = At::now();
        let mut cues = 0;
        let work = async {
            for _ in 0..ROUNDS {
                sleep(Duration::from_secs(4)).await;
            }
            Ok::<_, ()>(())
        };
        assert!(
            within(start, work, async {
                cues += 1;
                Ok(())
            })
            .await
            .is_err()
        );
        assert_eq!(cues, 1);
        assert_eq!(start.elapsed(), BUDGET);
    }
    #[tokio::test(start_paused = true)]
    async fn a_ready_result_wins_without_a_cue() {
        let mut cues = 0;
        let answer = within(At::now(), async { Ok::<_, ()>(7) }, async {
            cues += 1;
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(answer, Ok(7));
        assert_eq!(cues, 0);
    }
}
