//! A single response clock spans chat streams and the tools between them.
//! Playback of an answer already produced has its own audio receipts.
use super::*;
use tokio::time::{Instant as At, sleep_until, timeout_at};
pub const ROUNDS: usize = 4;
pub const WAIT: Duration = Duration::from_millis(1500);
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

pub(super) async fn respond(
    playback: &Playback<'_>,
    start: At,
    writing: impl std::future::Future<Output = Result<(), Stop>>,
) -> Result<(), Stop> {
    let shared = playback.shared;
    let request = playback.request;
    let heard = playback.asked == Asker::Spoken;
    let waiting = async {
        if heard
            && !playback.spoke.load(Ordering::Relaxed)
            && !shared.newer_line_began(request)
            && let Some(clip) = shared.cues.as_ref().and_then(|c| c.next())
        {
            reached(playback.times, |times| &mut times.cue);
            cue(shared, request, clip).await?;
        }
        Ok(())
    };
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
