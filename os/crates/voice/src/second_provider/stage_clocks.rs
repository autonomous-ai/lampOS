//! Numeric monotonic observations from the HTTP chat stream being polled for a turn.
//! A rejected private chat keeps its own observations. A fallback or race that polls
//! two POSTs reports the attempt count alone, so two connections cannot be spliced.
use crate::provider_worker::ProviderStageClocks;
use futures_util::{StreamExt, stream::BoxStream};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub(super) struct Wire(Arc<Mutex<ProviderStageClocks>>);

tokio::task_local! { static CURRENT: Wire; }

impl Wire {
    pub(super) fn snapshot(&self) -> Option<ProviderStageClocks> {
        self.0.lock().ok().map(|marks| *marks)
    }

    pub(super) fn observing<T: Send + 'static>(
        wire: Option<&Self>,
        mut stream: BoxStream<'static, T>,
    ) -> BoxStream<'static, T> {
        let Some(wire) = wire.cloned() else {
            return stream;
        };
        futures_util::stream::poll_fn(move |cx| {
            CURRENT.sync_scope(wire.clone(), || stream.as_mut().poll_next(cx))
        })
        .boxed()
    }
    pub(super) fn post_polled() -> Option<Self> {
        let wire = CURRENT.try_with(Clone::clone).ok()?;
        {
            let mut marks = wire.0.lock().ok()?;
            marks.http_posts = marks.http_posts.saturating_add(1);
            if marks.http_posts == 1 {
                marks.post_poll_us = Some(lamp_ipc::monotonic_us());
            } else {
                marks.post_poll_us = None;
                marks.success_headers_us = None;
                marks.first_text_delta_us = None;
            }
        }
        Some(wire)
    }

    pub(super) fn success_headers(&self) {
        if let Ok(mut marks) = self.0.lock()
            && marks.http_posts == 1
        {
            marks.success_headers_us = Some(lamp_ipc::monotonic_us());
        }
    }

    pub(super) fn first_text(&self) {
        if let Ok(mut marks) = self.0.lock()
            && marks.http_posts == 1
        {
            marks.first_text_delta_us = Some(lamp_ipc::monotonic_us());
        }
    }
}
