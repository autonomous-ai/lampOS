//! Counts connection attempts for the chat journal and reports successful
//! openings to the public endpoint selector.
use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    task::{Context, Poll},
};
use tower_layer::Layer;
use tower_service::Service;

/// Called after a connection opens.
pub type OpeningTold = Arc<dyn Fn() + Send + Sync>;

/// A client's connector, watched ([`Layer`]).
#[derive(Clone, Default)]
pub(crate) struct Opens(Arc<OpensState>);

#[derive(Default)]
struct OpensState {
    began: AtomicU64,
    told: Option<OpeningTold>,
}

impl Opens {
    pub(crate) fn telling(told: OpeningTold) -> Self {
        Self(Arc::new(OpensState {
            told: Some(told),
            ..OpensState::default()
        }))
    }

    /// How many connections the client has begun to open.
    pub(crate) fn began(&self) -> u64 {
        self.0.began.load(Ordering::SeqCst)
    }
}

impl<S> Layer<S> for Opens {
    type Service = Watched<S>;

    fn layer(&self, inner: S) -> Watched<S> {
        Watched {
            inner,
            opens: self.clone(),
        }
    }
}

/// The connector's service, with its openings counted.
#[derive(Clone)]
pub(crate) struct Watched<S> {
    inner: S,
    opens: Opens,
}

impl<S, R> Service<R> for Watched<S>
where
    S: Service<R>,
    S::Future: Send + 'static,
    S::Response: 'static,
    S::Error: 'static,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<S::Response, S::Error>> + Send>>;

    fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<Result<(), S::Error>> {
        self.inner.poll_ready(context)
    }

    fn call(&mut self, request: R) -> Self::Future {
        self.opens.0.began.fetch_add(1, Ordering::SeqCst);
        let opens = self.opens.clone();
        let opening = self.inner.call(request);
        Box::pin(async move {
            let opened = opening.await;
            if opened.is_ok()
                && let Some(told) = &opens.0.told
            {
                told();
            }
            opened
        })
    }
}
