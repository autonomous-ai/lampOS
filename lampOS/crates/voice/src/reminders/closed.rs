//! Finite requested output is separate from conversational microphone turns.
use super::*;
#[cfg(test)]
use crate::scenario_clock::monotonic_us;
#[cfg(not(test))]
use lamp_ipc::monotonic_us;
use lamp_schedule::delivery::QualifiedClosedCompletion;

pub(super) struct Progress {
    pub token: PreparedToken,
    id: ScheduledOutputId,
    qualified: bool,
    pub live: bool,
    pub settlement: Option<ToWorker>,
}

/// The final output owner calls completed only after the exact whole manifest
/// has drained. Drop performs no I/O and never asserts unproven completion.
pub(crate) struct ClosedReceipt(Rc<RefCell<Progress>>);
impl ClosedReceipt {
    #[cfg(test)]
    pub fn invalidate(&mut self) {
        let mut state = self.0.borrow_mut();
        state.qualified = false;
        state.settlement = None;
    }
    pub fn completed(
        &mut self,
        manifest: [u8; 32],
        expected_frames: u64,
        accepted_frames: u64,
        final_epoch: u64,
        final_frame: u64,
    ) -> bool {
        let mut state = self.0.borrow_mut();
        if !state.qualified || !state.live || state.settlement.is_some() {
            return false;
        }
        let proof = QualifiedClosedCompletion {
            correlation: state.token.correlation.clone(),
            output_boot: state.id.boot().bytes(),
            output_sequence: state.id.sequence(),
            manifest,
            expected_frames,
            accepted_frames,
            final_epoch,
            final_frame,
        };
        if !proof.check() {
            return false;
        }
        state.settlement = Some(ToWorker::CompleteClosed {
            token: state.token.clone(),
            proof,
        });
        true
    }
    #[cfg(test)]
    pub fn completion_recorded(&self) -> bool {
        matches!(
            self.0.borrow().settlement,
            Some(ToWorker::CompleteClosed { .. })
        )
    }
}
impl Drop for ClosedReceipt {
    fn drop(&mut self) {
        let mut state = self.0.borrow_mut();
        state.live = false;
        if state.settlement.is_none() {
            state.settlement = Some(ToWorker::HoldClosed {
                token: state.token.clone(),
            });
        }
    }
}

impl Reminders {
    /// A stop received after an offer but before speaker admission holds that
    /// exact reserved occurrence. No writer has received it, so no fence is
    /// owed. Keep the settlement until the consumer acknowledges it; a later
    /// fresh offer must not turn the accepted stop into delayed playback.
    pub fn hold_closed_offer(&mut self) {
        if self.failed
            || self.active.is_some()
            || self.closed_active.is_some()
            || self.unadmitted.is_some()
        {
            return;
        }
        if self.offer.as_ref().is_some_and(|offer| offer.closed_output)
            && let Some(offer) = self.offer.take()
        {
            self.unadmitted = Some(ToWorker::HoldClosed { token: offer.token });
            self.sent = false;
        }
    }

    /// Root supplies fresh post-drain slide evidence AND independent Controls
    /// permission. Never derive this from cached on_state or from person id.
    pub fn availability_closed(&mut self, allowed: bool, now_us: u64) {
        if self.failed {
            return;
        }
        if let Err(error) = self.availability.observe_closed(allowed, now_us) {
            eprintln!("lamp-voice: closed reminder availability failed: {error}");
            self.failed = true;
            self.transport.stop();
        }
    }
    pub fn closed_offer(&self, now_us: u64) -> Option<Offer> {
        if self.failed
            || !self.availability.closed_available(now_us)
            || self.active.is_some()
            || self.closed_active.is_some()
            || self.unadmitted.is_some()
            || !self.transport.claim_held()
        {
            return None;
        }
        self.offer
            .as_ref()
            .filter(|offer| offer.closed_output && offer.also.is_empty() && offer.fresh(now_us))
            .cloned()
    }
    pub fn admitted_closed(
        &mut self,
        offer: Offer,
        id: ScheduledOutputId,
    ) -> io::Result<ClosedReceipt> {
        if self.closed_offer(monotonic_us()).is_none_or(|current| {
            current.token != offer.token
                || current.text != offer.text
                || !offer.closed_output
                || !offer.also.is_empty()
        }) {
            return Err(io::Error::other(
                "closed reminder offer is no longer eligible",
            ));
        }
        let state = Rc::new(RefCell::new(Progress {
            token: offer.token,
            id,
            qualified: true,
            live: true,
            settlement: None,
        }));
        self.closed_active = Some(Rc::clone(&state));
        self.sent = false;
        Ok(ClosedReceipt(state))
    }
    pub fn closed_active_valid(&self, id: ScheduledOutputId, now_us: u64) -> bool {
        self.closed_active.as_ref().is_some_and(|active| {
            let state = active.borrow();
            state.id == id
                && state.qualified
                && state.live
                && !self.failed
                && self.availability.closed_available(now_us)
                && self.transport.claim_held()
                && self.offer.as_ref().is_some_and(|offer| {
                    offer.closed_output
                        && offer.also.is_empty()
                        && offer.token == state.token
                        && offer.fresh(now_us)
                })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn receipt() -> (ClosedReceipt, Rc<RefCell<Progress>>) {
        let state = Rc::new(RefCell::new(Progress {
            token: PreparedToken {
                key: lamp_schedule::delivery::DeliveryKey {
                    store_id: "07".repeat(16),
                    id: 1,
                    delivery: 1,
                },
                attempt: 1,
                correlation: lamp_schedule::delivery::Correlation {
                    consumer_session: "receipt-test".into(),
                    sequence: 1,
                },
            },
            id: ScheduledOutputId::new(lamp_turn_owner::BootId::new([7; 16]).unwrap(), 1).unwrap(),
            qualified: true,
            live: true,
            settlement: None,
        }));
        (ClosedReceipt(Rc::clone(&state)), state)
    }
    #[test]
    fn partial_or_invalidated_output_only_leaves_hold_when_fenced_receipt_drops() {
        for invalidated in [false, true] {
            let (mut receipt, state) = receipt();
            if invalidated {
                receipt.invalidate();
            }
            assert!(!receipt.completed([8; 32], 24_000, 23_999, 0, 24_000));
            assert!(!receipt.completion_recorded());
            drop(receipt);
            assert!(!state.borrow().live);
            assert!(matches!(
                state.borrow().settlement,
                Some(ToWorker::HoldClosed { .. })
            ));
        }
    }
    #[test]
    fn exact_drained_output_records_independent_proof_and_can_be_invalidated_before_settlement() {
        for invalidate in [false, true] {
            let (mut receipt, state) = receipt();
            assert!(receipt.completed([8; 32], 24_000, 24_000, 0, 24_000));
            assert!(receipt.completion_recorded());
            if invalidate {
                receipt.invalidate();
            }
            drop(receipt);
            assert_eq!(
                matches!(
                    state.borrow().settlement,
                    Some(ToWorker::CompleteClosed { .. })
                ),
                !invalidate
            );
        }
    }
}
