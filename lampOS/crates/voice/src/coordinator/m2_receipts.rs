//! Measurement arm only (#9697). The coordinator offers numbers without
//! waiting. A lost row breaks continuity, including a lost last write
//! followed only by heartbeats. Never put words or PCM on this channel.
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub(crate) struct Slice {
    pub session: u64,
    pub request: u64,
    pub sequence: u64,
    pub epoch: u64,
    pub first_sample: u64,
    pub end_sample: u64,
    pub accepted_frames: usize,
    pub chunk_accepted: usize,
    pub queued_frames: usize,
    pub queue_observed_at_us: u64,
    pub level: u8,
    pub answer: bool,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub(super) struct Row {
    serial: u64,
    at_us: u64,
    kind: &'static str,
    #[serde(flatten)]
    slice: Option<Slice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_us: Option<u64>,
}

pub(crate) struct Feed {
    tx: SyncSender<Row>,
    serial: u64,
    next_beat: u64,
}

impl Feed {
    pub(super) fn channel(capacity: usize) -> (Self, Receiver<Row>) {
        let (tx, rx) = sync_channel(capacity);
        (
            Self {
                tx,
                serial: 0,
                next_beat: 0,
            },
            rx,
        )
    }

    pub(crate) fn start() -> Option<Self> {
        let (feed, rx) = Self::channel(256);
        std::thread::Builder::new()
            .name("m2-receipts".into())
            .spawn(move || {
                use std::io::Write;
                for row in rx {
                    if let Ok(line) = serde_json::to_string(&row)
                        && writeln!(std::io::stderr(), "m2_receipt {line}").is_err()
                    {
                        break;
                    }
                }
            })
            .ok()?;
        Some(feed)
    }

    fn send(&mut self, at_us: u64, kind: &'static str, slice: Option<Slice>) {
        self.serial = self.serial.saturating_add(1);
        let end_us = slice.map(|s| {
            crate::expression_out::sounds(
                s.accepted_frames,
                s.queued_frames,
                s.queue_observed_at_us,
            )
            .1
        });
        let _ = self.tx.try_send(Row {
            serial: self.serial,
            at_us,
            kind,
            slice,
            end_us,
        });
    }

    pub(crate) fn beat(&mut self, now: u64) {
        if now >= self.next_beat {
            self.next_beat = now.saturating_add(500_000);
            self.send(now, "beat", None);
        }
    }

    pub(crate) fn invalidate(&mut self, kind: &'static str) {
        self.send(lamp_ipc::monotonic_us(), kind, None);
    }

    pub(crate) fn accepted(&mut self, at_us: u64, slice: Slice) {
        if slice.accepted_frames == 0
            || slice.chunk_accepted > 240
            || slice.accepted_frames > slice.chunk_accepted
            || slice.first_sample.checked_add(slice.accepted_frames as u64)
                != Some(slice.end_sample)
            || at_us > slice.queue_observed_at_us
        {
            self.invalidate("invalid");
            return;
        }
        self.send(at_us, "accepted", Some(slice));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece() -> Slice {
        Slice {
            session: 4,
            request: 8,
            sequence: 13,
            epoch: 1,
            first_sample: 91,
            end_sample: 211,
            accepted_frames: 120,
            chunk_accepted: 120,
            queued_frames: 480,
            queue_observed_at_us: 100_000,
            level: 37,
            answer: true,
        }
    }

    #[test]
    fn m2_partial_write_keeps_queue_time_and_chunk_progress() {
        let (mut feed, rx) = Feed::channel(2);
        let mut s = piece();
        feed.accepted(99_800, s);
        s.first_sample = s.end_sample;
        s.end_sample += 120;
        s.chunk_accepted = 240;
        feed.accepted(99_900, s);
        for progress in [120, 240] {
            let row = serde_json::to_value(rx.try_recv().unwrap()).unwrap();
            assert_eq!(row["kind"], "accepted");
            assert_eq!(row["chunk_accepted"], progress);
            assert_eq!(row["level"], 37);
            assert_eq!(row["sequence"], 13);
            assert_eq!(
                row["end_us"],
                100_000 + 480_000_000 / lamp_audio::RENDER_RATE
            );
        }
    }

    #[test]
    fn m2_invalid_slice_and_full_channel_cannot_look_continuous() {
        let (mut feed, rx) = Feed::channel(1);
        feed.accepted(100_001, piece());
        feed.accepted(99_900, piece());
        let row = rx.try_recv().unwrap();
        assert_eq!(row.kind, "invalid");
        assert!(row.slice.is_none());
        feed.beat(500_000);
        let next = rx.try_recv().unwrap();
        assert_eq!(next.serial, row.serial + 2);
        assert_eq!(next.kind, "beat");
        feed.beat(500_001);
        assert!(rx.try_recv().is_err());
    }
}
