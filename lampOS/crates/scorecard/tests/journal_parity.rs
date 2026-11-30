use lamp_scorecard::journal::{Error, Reducer, Window};
use serde_json::{Value, json};

const START: u64 = 1_795_910_400_000_000;
const CANARY: &str = "SYNTHETIC_PRIVATE_CANARY";

fn window() -> Window {
    Window {
        start_us: START,
        end_us: START + 600_000_000,
    }
}

fn fixtures() -> Vec<Value> {
    let value: Value = serde_json::from_str(include_str!("fixtures/journal-parity.json")).unwrap();
    assert_eq!(
        value["sourcePin"],
        "097f4f78ce890ec3b1b69737077e0d110c3ade0a"
    );
    value["cases"].as_array().unwrap().clone()
}

fn input(case: &Value) -> Vec<u8> {
    if let Some(hex) = case["hex"].as_str() {
        return hex
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
    }
    case["journal"].as_str().unwrap().as_bytes().to_vec()
}

fn selected(case: &Value) -> Window {
    Window {
        start_us: case["window"]["start_us"].as_u64().unwrap(),
        end_us: case["window"]["end_us"].as_u64().unwrap(),
    }
}

#[test]
fn reference_oracles_match_independent_of_chunk_boundaries() {
    for case in fixtures() {
        let bytes = input(&case);
        for size in [1, 2, 3, 7, 31, 255, 4096, 65536, bytes.len().max(1)] {
            let mut reducer = Reducer::new(selected(&case)).unwrap();
            let mut failed = None;
            for chunk in bytes.chunks(size) {
                if let Err(error) = reducer.feed(chunk) {
                    failed = Some(error);
                    break;
                }
                reducer.feed(&[]).unwrap();
            }
            if case["error"] == "InvalidEncoding" {
                assert_eq!(
                    failed.or_else(|| reducer.finish().err()),
                    Some(Error::InvalidEncoding)
                );
            } else {
                assert_eq!(failed, None, "{} at chunk {size}", case["name"]);
                let result = reducer.finish().unwrap();
                let encoded = serde_json::to_value(&result).unwrap();
                assert_eq!(
                    encoded, case["expected"],
                    "{} at chunk {size}",
                    case["name"]
                );
                let text = serde_json::to_string(&result).unwrap();
                for private in [
                    CANARY,
                    "lamp-eyes:",
                    "lamp-voice:",
                    "9876543210",
                    "_BOOT_ID",
                    "MESSAGE",
                ] {
                    assert!(
                        !text.contains(private),
                        "{} leaked a raw field",
                        case["name"]
                    );
                }
            }
        }
    }
}

#[test]
fn every_split_preserves_multibyte_json_and_unterminated_lines() {
    let bytes = format!("{}", json!({"MESSAGE":"lamp-voice: onboarding: setup_step step touch outcome skipped: refused (é🙂)",
        "__REALTIME_TIMESTAMP":START.to_string(),"_SYSTEMD_UNIT":"lamp-voice.service"})).into_bytes();
    let mut whole = Reducer::new(window()).unwrap();
    whole.feed(&bytes).unwrap();
    let expected = serde_json::to_value(whole.finish().unwrap()).unwrap();
    assert_eq!(expected["setup"]["toolRefused"], 1);
    assert_eq!(expected["journal"]["unterminatedLines"], 1);
    for split in 0..=bytes.len() {
        let mut reducer = Reducer::new(window()).unwrap();
        reducer.feed(&bytes[..split]).unwrap();
        reducer.feed(&bytes[split..]).unwrap();
        assert_eq!(
            serde_json::to_value(reducer.finish().unwrap()).unwrap(),
            expected
        );
    }
}

#[test]
fn line_limit_is_exact_and_a_failed_feed_cannot_be_finished_as_success() {
    let mut reducer = Reducer::new(window()).unwrap();
    reducer.feed(&vec![b'x'; 256 * 1024]).unwrap();
    reducer.feed(b"\n").unwrap();
    let result = reducer.finish().unwrap();
    assert_eq!(result.journal["unparsed"], 1);
    assert_eq!(result.journal["bytes"], 256 * 1024 + 1);
    let mut reducer = Reducer::new(window()).unwrap();
    reducer.feed(&vec![b'x'; 256 * 1024]).unwrap();
    assert_eq!(reducer.feed(b"x"), Err(Error::InputLimit));
    assert_eq!(reducer.feed(b"\n"), Err(Error::InputLimit));
    assert_eq!(reducer.finish().unwrap_err(), Error::InputLimit);
}

#[test]
fn total_byte_limit_accepts_exact_boundary_and_refuses_next_byte() {
    let mut block = vec![b'x'; 256 * 1024];
    *block.last_mut().unwrap() = b'\n';
    let mut reducer = Reducer::new(window()).unwrap();
    for _ in 0..512 {
        reducer.feed(&block).unwrap();
    }
    // No large retained fixture or contiguous 128 MiB test allocation is needed.
    assert_eq!(reducer.feed(b"x"), Err(Error::InputLimit));
    assert_eq!(reducer.finish().unwrap_err(), Error::InputLimit);
}

#[test]
fn two_million_lines_are_bounded_even_when_empty() {
    let block = vec![b'\n'; 10_000];
    let mut reducer = Reducer::new(window()).unwrap();
    for _ in 0..200 {
        reducer.feed(&block).unwrap();
    }
    let result = reducer.finish().unwrap();
    assert_eq!(result.journal["lines"], 2_000_000);
    assert_eq!(result.clusters, 0);
    let mut reducer = Reducer::new(window()).unwrap();
    for _ in 0..200 {
        reducer.feed(&block).unwrap();
    }
    assert_eq!(reducer.feed(b"\n"), Err(Error::InputLimit));
    assert_eq!(reducer.finish().unwrap_err(), Error::InputLimit);
}

#[test]
fn invalid_utf8_including_a_partial_final_character_has_safe_errors() {
    for bytes in [vec![0xff, b'\n'], vec![0xf0, 0x9f], vec![0xc0, 0xaf]] {
        let mut reducer = Reducer::new(window()).unwrap();
        let error = match reducer.feed(&bytes) {
            Err(error) => error,
            Ok(()) => reducer.finish().unwrap_err(),
        };
        assert_eq!(error, Error::InvalidEncoding);
        assert_eq!(
            error.to_string(),
            "Journal reduction refused: invalid UTF-8."
        );
        assert!(!format!("{error:?}").contains(CANARY));
    }
}

#[test]
fn invalid_windows_fail_before_accepting_input() {
    for selected in [
        Window {
            start_us: 0,
            end_us: START,
        },
        Window {
            start_us: START,
            end_us: START,
        },
        Window {
            start_us: START + 1,
            end_us: START,
        },
        Window {
            start_us: START,
            end_us: START + 32 * 86_400 * 1_000_000,
        },
        Window {
            start_us: START,
            end_us: u64::MAX,
        },
    ] {
        assert!(matches!(Reducer::new(selected), Err(Error::InvalidWindow)));
    }
    Reducer::new(Window {
        start_us: START,
        end_us: START + 1,
    })
    .unwrap();
}
