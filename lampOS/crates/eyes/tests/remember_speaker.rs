use lamp_eyes::who::{MOST_PRINTS, Taking, ask_of};

#[test]
fn a_speaker_bound_enrollment_request_is_refused() {
    let ask = br#"{"remember_speaker":{"name":"Fixture Speaker","face":"boot/f3","began_us":1000000,"ended_us":3000000,"replace":false,"apart":false}}"#;
    assert!(ask_of(ask).is_none());
}

#[test]
fn live_capture_collects_the_requested_prints() {
    let mut taking = Taking::new("Fixture Speaker".into(), 1);
    for _ in 0..MOST_PRINTS {
        taking.look(&[0.2], Some(vec![1.0; lamp_eyes::who::PRINT]));
    }
    assert_eq!(taking.taken().unwrap().len(), MOST_PRINTS);
}

#[test]
fn guarded_proof_cannot_be_mixed_with_a_legacy_operation_or_unknown_fields() {
    for line in [
        r#"{"remember":"Fixture Speaker","speaker":{"face":"boot/f3"}}"#,
        r#"{"remember_speaker":{"name":"Fixture Speaker","face":"boot/f3","began_us":1,"ended_us":2,"replace":false,"apart":false},"remember":"Other"}"#,
        r#"{"remember_speaker":{"name":"Fixture Speaker","face":"boot/f3","began_us":1,"ended_us":2,"replace":false,"apart":false,"fallback":true}}"#,
        r#"{"remember_speaker":{"name":"Fixture Speaker","face":"boot/f3","began_us":1,"ended_us":2}}"#,
    ] {
        assert!(ask_of(line.as_bytes()).is_none(), "{line}");
    }
}
