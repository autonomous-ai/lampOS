//! #10046 gap U3 (`LAMP_WATCH_MARK_SCALE`) through [`run_call`]: a spoken
//! `make_skill`'s `$` mark far off the price a search of the same request
//! found goes on at its plausible scale, whether the price is the search
//! begun from the line's words or the model's own `web_search` that took it
//! (Kai f18); off, as the model wrote it.
use super::{Early, HEARD_FOR_MARK_HERE, MAKE_ASKED_HERE, run_call};
use crate::second_provider::net::search::{NAME, Search};
use serde_json::{Value, json};
use std::sync::Arc;

const HEARD: &str = "Tell me if Bitcoin Cash goes over two twenty.";
const ASKED: &str = "Tell me when Bitcoin Cash goes over $2.20";

fn found() -> Value {
    json!({"results": [{"title": "Bitcoin Cash price", "text": "BCH trades at $184.23."}]})
}

fn call(name: &str, args: Value) -> lamp_gemini::ToolCall {
    lamp_gemini::ToolCall {
        id: String::new(),
        name: name.into(),
        args,
    }
}

/// How the model searched before its make, if it did.
#[derive(Clone, Copy)]
enum Searched {
    /// No `web_search`: the search begun from the words alone.
    Not,
    /// A `web_search` the search begun from the words answered.
    AsHeard,
    /// A `web_search` of its own query, which that search does not answer:
    /// searched at a search service of the test's own, the early search
    /// finding no price.
    OwnQuery,
}

/// A search service of the test's own at its address: one answer, the
/// Bitcoin Cash price, to one request.
fn search_service() -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut read = Vec::new();
        let mut piece = [0u8; 4096];
        // The headers, then the body's length.
        while let Ok(n) = socket.read(&mut piece) {
            read.extend_from_slice(&piece[..n]);
            let text = String::from_utf8_lossy(&read).to_lowercase();
            if let Some(end) = text.find("\r\n\r\n") {
                let length = text
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length:"))
                    .and_then(|length| length.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                if read.len() >= end + 4 + length {
                    break;
                }
            }
            if n == 0 {
                break;
            }
        }
        let body =
            json!({"results": [{"title": "Bitcoin Cash", "summary": "BCH trades at $184.23."}]})
                .to_string();
        let _ = write!(
            socket,
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
    });
    format!("http://{address}")
}

/// Where the make's line heard comes from.
#[derive(Clone, Copy, PartialEq)]
enum Heard {
    /// This test's own line ([`HEARD_FOR_MARK_HERE`]), never raced.
    Seam,
    /// The shared thread's line for the request, as on a lamp.
    Thread,
    /// This test's own line, but the call not heard (an app's or the
    /// lamp's own turn).
    Unheard,
}

/// The request the make went on with for `request`, the switch `on`, after
/// the model searched as `searched`.
fn made_request(request: u64, on: bool, searched: Searched) -> String {
    made_request_heard(request, on, searched, Heard::Seam)
}

/// [`made_request`], its line heard as `heard` says.
fn made_request_heard(request: u64, on: bool, searched: Searched, heard: Heard) -> String {
    made_request_of(request, on, searched, heard, (HEARD, ASKED))
}

/// [`made_request_heard`] of the line `said` and the model's request
/// `asked`.
fn made_request_of(
    request: u64,
    on: bool,
    searched: Searched,
    heard: Heard,
    (said, asked): (&str, &str),
) -> String {
    if heard != Heard::Thread {
        HEARD_FOR_MARK_HERE.with(|line| *line.borrow_mut() = Some(said.to_owned()));
    }
    crate::watch_mark::set_on_here(Some(on));
    MAKE_ASKED_HERE.with(|asked| *asked.borrow_mut() = None);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let early = Arc::new(Early::default());
        let heard_query = "Bitcoin Cash goes over two twenty".to_owned();
        let (query, base, early_told) = match searched {
            Searched::OwnQuery => (
                "BCH price today USD".to_owned(),
                search_service(),
                json!({"results": []}),
            ),
            // Never reached: the search begun from the words answers it.
            _ => (
                heard_query.clone(),
                "http://127.0.0.1:9".to_owned(),
                found(),
            ),
        };
        early.begin(request, heard_query, Box::pin(async move { early_told }));
        tokio::task::yield_now().await;
        let search = Arc::new(Search::deepseek_at(&base, "test").unwrap());
        if !matches!(searched, Searched::Not) {
            let told = run_call(
                crate::tools::Settings::default(),
                Some(search.clone()),
                Some(early.clone()),
                (request, true, false),
                call(NAME, json!({"query": query})),
                None,
                None,
            )
            .await;
            assert_eq!(
                crate::watch_mark::price_in(&told.told, &["bitcoin".into(), "cash".into()]),
                Some(184.23),
                "{}",
                told.told
            );
        }
        if heard == Heard::Thread {
            crate::thread::THREAD.lock().unwrap().line_of(request, said);
        }
        let _ = run_call(
            crate::tools::Settings::default(),
            Some(search),
            Some(early),
            (request, heard != Heard::Unheard, false),
            call(crate::made_skill::MAKE, json!({"request": asked})),
            None,
            None,
        )
        .await;
    });
    crate::watch_mark::set_on_here(None);
    HEARD_FOR_MARK_HERE.with(|line| *line.borrow_mut() = None);
    MAKE_ASKED_HERE
        .with(|asked| asked.borrow_mut().take())
        .unwrap()["request"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn with_the_switch_a_make_reads_the_mark_against_the_early_search() {
    assert_eq!(
        made_request(9_100_461, true, Searched::Not),
        "Tell me when Bitcoin Cash goes over $220"
    );
}

#[test]
fn with_the_switch_a_make_after_the_models_web_search_still_reads_its_price() {
    assert_eq!(
        made_request(9_100_462, true, Searched::AsHeard),
        "Tell me when Bitcoin Cash goes over $220"
    );
}

#[test]
fn with_the_switch_off_the_make_goes_on_as_the_model_wrote_it() {
    assert_eq!(made_request(9_100_463, false, Searched::Not), ASKED);
    assert_eq!(made_request(9_100_464, false, Searched::AsHeard), ASKED);
    assert_eq!(made_request(9_100_466, false, Searched::OwnQuery), ASKED);
}

#[test]
fn with_the_switch_a_make_after_the_models_own_query_reads_that_searchs_price() {
    assert_eq!(
        made_request(9_100_465, true, Searched::OwnQuery),
        "Tell me when Bitcoin Cash goes over $220"
    );
}

#[test]
fn with_the_switch_a_make_reads_the_line_the_shared_thread_holds_for_it() {
    assert_eq!(
        made_request_heard(9_100_467, true, Searched::Not, Heard::Thread),
        "Tell me when Bitcoin Cash goes over $220"
    );
}

#[test]
fn with_the_switch_a_make_not_heard_goes_on_as_the_model_wrote_it() {
    assert_eq!(
        made_request_heard(9_100_468, true, Searched::Not, Heard::Unheard),
        ASKED
    );
}

/// Nova f18, 11 Dec: speech to text wrote "two twenty" as "$2.20". The
/// early search's query of that line is the 53 characters the journal
/// says; the line said as words would be 58.
#[test]
fn with_the_switch_f18s_line_written_with_its_dollar_sign_is_read_at_220() {
    const SAID: &str = "Tell me if Bitcoin Cash goes over $2.20.";
    let month = || Some("December 2026".to_owned());
    let query = |line: &str| super::early_query(line, month()).unwrap().chars().count();
    assert_eq!(query(SAID), 53);
    assert_eq!(query(HEARD), 58);
    assert_eq!(
        made_request_of(
            9_100_469,
            true,
            Searched::Not,
            Heard::Thread,
            (SAID, "Tell me if Bitcoin Cash goes over $2.20")
        ),
        "Tell me if Bitcoin Cash goes over $220"
    );
}
