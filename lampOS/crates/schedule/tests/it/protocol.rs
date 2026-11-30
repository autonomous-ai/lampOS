use lamp_schedule::protocol::{MAX_LINE_BYTES, Request};

#[test]
fn one_line_requests_reject_unknown_and_duplicate_fields() {
    for line in [
        r#"{"op":"status","extra":true}"#,
        r#"{"op":"list","limit":8,"limit":1}"#,
        r#"{"op":"other"}"#,
        r#"{"op":"get","id":-1}"#,
        r#"{"op":"get","id":1.0}"#,
        r#"[]"#,
        r#"null"#,
    ] {
        assert!(Request::parse(line.as_bytes()).is_err(), "{line}");
    }
}
#[test]
fn mutations_require_a_complete_caller_guard() {
    for line in [
        r#"{"op":"cancel","id":1}"#,
        r#"{"op":"cancel","id":1,"guard":{"revision":0,"request_id":"a"}}"#,
        r#"{"op":"cancel","id":1,"guard":{"store_id":"x","revision":0,"request_id":"a","extra":false}}"#,
    ] {
        assert!(Request::parse(line.as_bytes()).is_err());
    }
}
#[test]
fn request_size_and_utf8_are_checked_without_lossy_conversion() {
    assert_eq!(
        Request::parse(&vec![b' '; MAX_LINE_BYTES + 1]),
        Err("too_long")
    );
    assert!(Request::parse(&[0xff]).is_err());
    assert!(Request::parse(br#"{"op":"status"} trailing"#).is_err());
}
#[test]
fn list_defaults_are_bounded_and_roundtrip_preserves_request_identity() {
    let r = Request::parse(br#"{"op":"list"}"#).unwrap();
    assert_eq!(
        r,
        Request::List {
            after_id: 0,
            limit: 8,
            pending_only: false
        }
    );
    assert_eq!(Request::parse(&serde_json::to_vec(&r).unwrap()).unwrap(), r);
}

#[test]
fn skip_repeat_is_guarded_and_keeps_its_fixed_unsigned_boundary() {
    let request = Request::parse(br#"{"op":"skip_repeat","guard":{"store_id":"0123456789abcdef0123456789abcdef","revision":7,"request_id":"skip-1"},"id":3,"delivery":2,"through_unix_ms":1791964800000}"#).unwrap();
    assert_eq!(request.name(), "skip_repeat");
    assert_eq!(request.guard().unwrap().revision, 7);
    assert!(matches!(
        request,
        Request::SkipRepeat {
            id: 3,
            delivery: 2,
            through_unix_ms: 1_791_964_800_000,
            ..
        }
    ));
    assert_eq!(
        Request::parse(&serde_json::to_vec(&request).unwrap()).unwrap(),
        request
    );
    let wire = serde_json::to_value(&request).unwrap();
    for field in ["guard", "id", "delivery", "through_unix_ms"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(Request::parse(&serde_json::to_vec(&missing).unwrap()).is_err());
    }
    let mut negative = wire;
    negative["through_unix_ms"] = serde_json::json!(-1);
    assert!(Request::parse(&serde_json::to_vec(&negative).unwrap()).is_err());
}
