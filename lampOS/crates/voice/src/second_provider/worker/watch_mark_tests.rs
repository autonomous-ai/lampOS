//! #10046 gap U3 (`LAMP_WATCH_MARK_SCALE`) through [`run_call`]: a spoken
//! `make_skill`'s `$` mark far off the price a search of the same request
//! found goes on at its plausible scale, whether the price is the search
//! begun from the line's words or the model's own `web_search` that took it
//! (Kai f18); off, as the model wrote it.
use super::{Early, MAKE_ASKED_HERE, run_call};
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

/// The request the make went on with for `request`, the switch `on`, after
/// the model's `web_search` first when `searched_first`.
fn made_request(request: u64, on: bool, searched_first: bool) -> String {
    crate::thread::THREAD
        .lock()
        .unwrap()
        .line_of(request, HEARD);
    crate::watch_mark::set_on_here(Some(on));
    MAKE_ASKED_HERE.with(|asked| *asked.borrow_mut() = None);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let early = Arc::new(Early::default());
        let query = "Bitcoin Cash goes over two twenty".to_owned();
        early.begin(request, query.clone(), Box::pin(async { found() }));
        tokio::task::yield_now().await;
        // Never reached: the search begun from the words answers it.
        let search = Arc::new(Search::deepseek_at("http://127.0.0.1:9", "test").unwrap());
        if searched_first {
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
            assert_eq!(told.told, found());
        }
        let _ = run_call(
            crate::tools::Settings::default(),
            Some(search),
            Some(early),
            (request, true, false),
            call(crate::made_skill::MAKE, json!({"request": ASKED})),
            None,
            None,
        )
        .await;
    });
    crate::watch_mark::set_on_here(None);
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
        made_request(9_100_461, true, false),
        "Tell me when Bitcoin Cash goes over $220"
    );
}

#[test]
fn with_the_switch_a_make_after_the_models_web_search_still_reads_its_price() {
    assert_eq!(
        made_request(9_100_462, true, true),
        "Tell me when Bitcoin Cash goes over $220"
    );
}

#[test]
fn with_the_switch_off_the_make_goes_on_as_the_model_wrote_it() {
    assert_eq!(made_request(9_100_463, false, false), ASKED);
    assert_eq!(made_request(9_100_464, false, true), ASKED);
}
