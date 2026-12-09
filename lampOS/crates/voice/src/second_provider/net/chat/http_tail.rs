//! Finish the HTTP/1.1 body after the final SSE event so a subsequent POST
//! can reuse the socket. Never process trailing bytes as chat events.
use std::{sync::Arc, time::Duration};

const BUDGET: Duration = Duration::from_millis(40);
const MAX_BYTES: usize = 16 * 1024;

#[derive(Clone)]
pub(super) struct HttpTail(Arc<tokio::sync::Semaphore>);

impl HttpTail {
    pub(super) fn configured() -> Option<Self> {
        (std::env::var(crate::second_provider::net::CHAT_HTTP_TAIL_ENVIRONMENT).as_deref()
            == Ok("on"))
        .then(Self::new)
    }

    fn new() -> Self {
        Self(Arc::new(tokio::sync::Semaphore::new(1)))
    }

    pub(super) fn reusable(response: &reqwest::Response) -> bool {
        let protocol = response.version();
        let closing = response
            .headers()
            .get_all("connection")
            .iter()
            .any(|value| {
                value
                    .as_bytes()
                    .split(|&byte| byte == b',')
                    .any(|token| token.trim_ascii().eq_ignore_ascii_case(b"close"))
            });
        eprintln!("lamp-voice second: chat HTTP tail: {protocol:?}, server_close={closing}");
        protocol == reqwest::Version::HTTP_11 && !closing
    }

    pub(super) async fn before_next_request(&self) {
        // Wait only for an already completed answer whose HTTP tail is in flight.
        // Never serialize the model requests themselves.
        if self.0.available_permits() == 0 {
            let _ = tokio::time::timeout(BUDGET, self.0.acquire()).await;
        }
    }

    pub(super) fn finish(&self, mut response: reqwest::Response) {
        let Ok(permit) = self.0.clone().try_acquire_owned() else {
            return;
        };
        let deadline = tokio::time::Instant::now() + BUDGET;
        tokio::spawn(async move {
            let mut bytes = 0;
            let result = tokio::time::timeout_at(deadline, async {
                loop {
                    match response.chunk().await {
                        Ok(Some(chunk)) => bytes += chunk.len(),
                        Ok(None) => return "eof",
                        Err(_) => return "read_error",
                    }
                    if bytes >= MAX_BYTES {
                        return "size_limit";
                    }
                }
            })
            .await
            .unwrap_or("timeout");
            drop(response);
            drop(permit);
            eprintln!("lamp-voice second: chat HTTP tail: {result}, {bytes} bytes");
        });
    }
}

#[cfg(test)]
mod tests;
