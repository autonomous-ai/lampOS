use lamp_setup::wifi::{
    Host, Joined, Observation, Reach, Reason, Refused, WRONG_KEY_STOP, classify, decode_wpa, join,
    wpa_conf, wrong_key_failures,
};
use std::{
    io::{self, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

// V1's real wpa_supplicant lines (intern-v2-d94b, 2026-09-28,
// `system/network/setup_failure_test.go`): a wrong password, then the right one.
fn wrong_password() -> Vec<String> {
    [
        "Successfully initialized wpa_supplicant",
        "wlan0: Trying to associate with 34:3a:20:95:78:93 (SSID='Glinks' freq=5745 MHz)",
        "wlan0: Associated with 34:3a:20:95:78:93",
        "wlan0: WPA: 4-Way Handshake failed - pre-shared key may be incorrect",
        r#"wlan0: CTRL-EVENT-SSID-TEMP-DISABLED id=0 ssid="Glinks" auth_failures=1 duration=10 reason=WRONG_KEY"#,
        "wlan0: CTRL-EVENT-DISCONNECTED bssid=34:3a:20:95:78:93 reason=3",
        "wlan0: WPA: 4-Way Handshake failed - pre-shared key may be incorrect",
        r#"wlan0: CTRL-EVENT-SSID-TEMP-DISABLED id=0 ssid="Glinks" auth_failures=2 duration=30 reason=WRONG_KEY"#,
    ]
    .map(String::from)
    .to_vec()
}

fn connected() -> Vec<String> {
    [
        "wlan0: Trying to associate with 34:3a:20:95:78:93 (SSID='Glinks' freq=5745 MHz)",
        "wlan0: Associated with 34:3a:20:95:78:93",
        "wlan0: WPA: Key negotiation completed with 34:3a:20:95:78:93 [PTK=CCMP GTK=CCMP]",
        "wlan0: CTRL-EVENT-CONNECTED - Connection to 34:3a:20:95:78:93 completed [id=0 id_str=]",
    ]
    .map(String::from)
    .to_vec()
}

fn seen(events: Vec<String>, state: &str, has_ip: bool, ssid_matched: bool) -> Observation {
    Observation {
        events,
        wpa_state: state.into(),
        has_ip,
        ssid_matched,
    }
}

#[test]
fn every_v1_failure_case_gets_v1s_reason() {
    let lines = |lines: &[&str]| lines.iter().map(|line| line.to_string()).collect();
    for (observation, want) in [
        (
            seen(wrong_password(), "SCANNING", false, false),
            Reason::WrongPassword,
        ),
        (
            seen(wrong_password()[..5].to_vec(), "SCANNING", false, false),
            Reason::WrongPassword,
        ),
        (
            seen(
                lines(&[
                    "wlan0: Trying to associate with aa (SSID='Home')",
                    "wlan0: CTRL-EVENT-ASSOC-REJECT bssid=aa status_code=17",
                ]),
                "",
                false,
                false,
            ),
            Reason::AssociationRejected,
        ),
        (
            seen(
                lines(&[
                    "Successfully initialized wpa_supplicant",
                    "wlan0: CTRL-EVENT-NETWORK-NOT-FOUND",
                ]),
                "SCANNING",
                false,
                false,
            ),
            Reason::SsidNotFound,
        ),
        (
            seen(
                lines(&["Successfully initialized wpa_supplicant"]),
                "SCANNING",
                false,
                false,
            ),
            Reason::SsidNotFound,
        ),
        (seen(connected(), "COMPLETED", false, false), Reason::NoDhcp),
        (
            seen(connected(), "COMPLETED", true, true),
            Reason::NoInternet,
        ),
        (Observation::default(), Reason::Unknown),
    ] {
        assert_eq!(classify(&observation), want, "{:?}", observation.events);
    }
}

#[test]
fn wpa_cli_names_are_read_back_to_the_bytes_they_stand_for() {
    // Reviewer, #817: "Nhà Lan" comes back from `wpa_cli status` escaped.
    assert_eq!(decode_wpa(r"Nh\xc3\xa0 Lan"), "Nhà Lan");
    assert_eq!(decode_wpa(r#"My \"Home\" \\ net"#), r#"My "Home" \ net"#);
    assert_eq!(decode_wpa("Home"), "Home");
    assert_eq!(decode_wpa(r"tab\there"), "tab\there");
    // A stray backslash that escapes nothing is kept.
    assert_eq!(decode_wpa(r"a\qb"), r"a\qb");
}

#[test]
fn two_rejected_keys_reach_the_early_stop_and_one_does_not() {
    assert!(wrong_key_failures(&wrong_password()[..5]) < WRONG_KEY_STOP);
    assert!(wrong_key_failures(&wrong_password()) >= WRONG_KEY_STOP);
    assert_eq!(wrong_key_failures(&connected()), 0);
}

#[test]
fn the_file_is_v1s_with_the_name_in_hex_and_nothing_can_add_a_line_to_it() {
    assert_eq!(
        wpa_conf("US", "Home", "password1").unwrap(),
        "ctrl_interface=DIR=/run/wpa_supplicant\nupdate_config=1\ncountry=US\nfast_reauth=1\n\
         ap_scan=1\nnetwork={\n\tssid=486f6d65\n\tpsk=\"password1\"\n\tscan_ssid=1\n}\n"
    );
    assert!(
        wpa_conf("VN", "Cafe", "")
            .unwrap()
            .contains("\tkey_mgmt=NONE\n")
    );
    // wpa_supplicant reads between the first and last quote as it is: no
    // escapes. The name is hex, so its quotes and backslashes are just bytes.
    let quoted = wpa_conf("US", r#"My "Home" \ net"#, r#"pa"ss\word"#).unwrap();
    assert!(
        quoted.contains("\tssid=4d792022486f6d6522205c206e6574\n"),
        "{quoted}"
    );
    // A password holding `"` is its PSK (#2617's P3 7); a `\` alone is raw.
    let psk = lamp_setup::wifi::psk(r#"My "Home" \ net"#, r#"pa"ss\word"#);
    assert!(quoted.contains(&format!("\tpsk={psk}\n")), "{quoted}");
    assert!(
        wpa_conf("US", "Home", r"pass\word")
            .unwrap()
            .contains(r#"psk="pass\word""#)
    );
    // A 63-character password with a backslash stays 63 characters.
    let long = format!("{}\\", "p".repeat(62));
    assert!(wpa_conf("US", "Home", &long).is_ok());
    // Accented names are bytes too.
    assert!(
        wpa_conf("VN", "Nhà Lan", "password1")
            .unwrap()
            .contains("ssid=4e68c3a0204c616e")
    );
    for (ssid, password, why) in [
        ("", "password1", Refused::SsidEmpty),
        ("   ", "password1", Refused::SsidEmpty),
        ("Home\nnetwork={", "password1", Refused::SsidControl),
        (&"x".repeat(33), "password1", Refused::SsidTooLong),
        ("Home", "short", Refused::PasswordLength),
        ("Home", &"p".repeat(64), Refused::PasswordLength),
        ("Home", "pass\nword1", Refused::PasswordCharacters),
        ("Home", "mật khẩu dài", Refused::PasswordCharacters),
    ] {
        assert_eq!(
            wpa_conf("US", ssid, password),
            Err(why),
            "{ssid:?} {password:?}"
        );
    }
    assert_eq!(wpa_conf("us", "Home", "password1"), Err(Refused::Country));
    // 32 bytes is the 802.11 limit, counted in bytes.
    assert!(wpa_conf("US", &"é".repeat(16), "password1").is_ok());
    assert_eq!(
        wpa_conf("US", &"é".repeat(17), "password1"),
        Err(Refused::SsidTooLong)
    );
}

/// A lamp whose network comes up after `connect_after` seconds, or never.
#[derive(Default)]
struct Lamp {
    conf: Option<Vec<u8>>,
    written: Vec<Option<Vec<u8>>>,
    calls: Vec<&'static str>,
    now_ms: u64,
    joined_ssid: Option<String>,
    connect_after_s: Option<u64>,
    events: Vec<String>,
    events_after_s: u64,
    station_fails: bool,
}

impl Host for Lamp {
    fn read_conf(&mut self) -> io::Result<Option<Vec<u8>>> {
        Ok(self.conf.clone())
    }
    fn write_conf(&mut self, bytes: Option<&[u8]>) -> io::Result<()> {
        self.conf = bytes.map(<[u8]>::to_vec);
        self.written.push(self.conf.clone());
        Ok(())
    }
    fn station(&mut self) -> io::Result<()> {
        self.calls.push("station");
        if self.station_fails {
            return Err(io::Error::other("device-sta-mode failed"));
        }
        Ok(())
    }
    fn hotspot(&mut self) -> io::Result<()> {
        self.calls.push("hotspot");
        Ok(())
    }
    fn internet(&mut self) -> bool {
        self.connect_after_s
            .is_some_and(|after| self.now_ms >= after * 1_000)
    }
    fn current_ssid(&mut self) -> Option<String> {
        self.internet().then(|| self.joined_ssid.clone()).flatten()
    }
    fn has_station_ip(&mut self) -> bool {
        self.internet()
    }
    fn wpa_state(&mut self) -> String {
        "SCANNING".into()
    }
    fn wpa_events(&mut self) -> Vec<String> {
        if self.now_ms >= self.events_after_s * 1_000 {
            self.events.clone()
        } else {
            vec![]
        }
    }
    fn now_ms(&mut self) -> u64 {
        self.now_ms
    }
    fn sleep(&mut self, duration: Duration) {
        self.now_ms += duration.as_millis() as u64;
    }
}

const OLD: &[u8] = b"country=US\nctrl_interface=DIR=/run/wpa_supplicant\nupdate_config=1\n";

#[test]
fn a_good_password_joins_and_keeps_the_new_file() {
    let mut lamp = Lamp {
        conf: Some(OLD.to_vec()),
        joined_ssid: Some("Home".into()),
        connect_after_s: Some(9),
        ..Lamp::default()
    };
    assert_eq!(
        join(&mut lamp, "US", " Home ", "password1"),
        Joined::Connected
    );
    assert_eq!(lamp.calls, ["station"]);
    assert!(
        String::from_utf8(lamp.conf.unwrap())
            .unwrap()
            .contains("psk=\"password1\"")
    );
    assert_eq!(lamp.now_ms, 9_000);
}

#[test]
fn a_wrong_password_stops_early_puts_the_old_file_back_and_the_hotspot_up() {
    let mut lamp = Lamp {
        conf: Some(OLD.to_vec()),
        events: wrong_password(),
        events_after_s: 4,
        ..Lamp::default()
    };
    assert_eq!(
        join(&mut lamp, "US", "Glinks", "password1"),
        Joined::Failed {
            reason: Reason::WrongPassword
        }
    );
    // Checked on every third second: the two rejections seen at 4 s end it at 5 s.
    assert_eq!(lamp.now_ms, 5_000);
    assert_eq!(lamp.conf.as_deref(), Some(OLD));
    assert_eq!(lamp.calls, ["station", "hotspot"]);
}

#[test]
fn one_rejected_key_keeps_waiting_and_a_later_join_is_kept() {
    // A router can refuse the first handshake of a right password: one
    // rejection is not the early stop.
    let one_rejection = wrong_password()[..6].to_vec();
    assert_eq!(wrong_key_failures(&one_rejection), 1);
    let mut lamp = Lamp {
        conf: Some(OLD.to_vec()),
        joined_ssid: Some("Glinks".into()),
        connect_after_s: Some(20),
        events: one_rejection.clone(),
        events_after_s: 4,
        ..Lamp::default()
    };
    assert_eq!(
        join(&mut lamp, "US", "Glinks", "password1"),
        Joined::Connected
    );
    assert_eq!(lamp.now_ms, 20_000);
    assert_eq!(lamp.calls, ["station"]);
    assert!(
        String::from_utf8(lamp.conf.unwrap())
            .unwrap()
            .contains("psk=\"password1\"")
    );

    // Never joined: the whole minute, then the one rejection names the password.
    let mut lamp = Lamp {
        conf: Some(OLD.to_vec()),
        events: one_rejection,
        events_after_s: 4,
        ..Lamp::default()
    };
    assert_eq!(
        join(&mut lamp, "US", "Glinks", "password1"),
        Joined::Failed {
            reason: Reason::WrongPassword
        }
    );
    assert_eq!(lamp.now_ms, 60_000);
    assert_eq!(lamp.conf.as_deref(), Some(OLD));
    assert_eq!(lamp.calls, ["station", "hotspot"]);
}

#[test]
fn a_network_never_found_waits_the_full_minute_then_says_so() {
    let mut lamp = Lamp {
        events: vec!["Successfully initialized wpa_supplicant".into()],
        ..Lamp::default()
    };
    assert_eq!(
        join(&mut lamp, "US", "Away", "password1"),
        Joined::Failed {
            reason: Reason::SsidNotFound
        }
    );
    assert_eq!(lamp.now_ms, 60_000);
    // There was no file before, so there is none after.
    assert_eq!(lamp.conf, None);
    assert_eq!(lamp.written.last(), Some(&None));
}

#[test]
fn a_joined_network_with_another_name_is_not_this_join() {
    let mut lamp = Lamp {
        joined_ssid: Some("Neighbour".into()),
        connect_after_s: Some(1),
        ..Lamp::default()
    };
    assert!(matches!(
        join(&mut lamp, "US", "Home", "password1"),
        Joined::Failed { .. }
    ));
    assert_eq!(lamp.now_ms, 60_000);
}

#[test]
fn a_refused_name_touches_nothing_and_a_radio_failure_restores_everything() {
    let mut lamp = Lamp {
        conf: Some(OLD.to_vec()),
        ..Lamp::default()
    };
    assert_eq!(
        join(&mut lamp, "US", &"x".repeat(33), "password1"),
        Joined::Failed {
            reason: Reason::SsidTooLong
        }
    );
    assert_eq!(
        join(&mut lamp, "US", "Home\n}", "password1"),
        Joined::Failed {
            reason: Reason::WifiConnectError
        }
    );
    assert!(lamp.calls.is_empty() && lamp.written.is_empty());

    let mut lamp = Lamp {
        conf: Some(OLD.to_vec()),
        station_fails: true,
        ..Lamp::default()
    };
    assert_eq!(
        join(&mut lamp, "US", "Home", "password1"),
        Joined::Failed {
            reason: Reason::WifiConnectError
        }
    );
    assert_eq!(lamp.conf.as_deref(), Some(OLD));
    assert_eq!(lamp.calls, ["station", "hotspot"]);
}

/// A self-signed certificate for 127.0.0.1 and its P-256 key, DER in hex.
/// Made on 2026-10-15 with `openssl` for these tests and nothing else, valid
/// until 2126. The key is no secret: it protects nothing but a test.
const CERTIFICATE: &str = "3082019c30820142a00302010202143ec3c21dd900ef70ff91028b69b3c76916 \
     01aa0e300a06082a8648ce3d040302301a3118301606035504030c0f6c616d70 \
     2d736574757020746573743020170d3236313031353132303131315a180f3231 \
     3236303932313132303131315a301a3118301606035504030c0f6c616d702d73 \
     6574757020746573743059301306072a8648ce3d020106082a8648ce3d030107 \
     03420004f54b3789a0f796a96723cb64d50c796e52ee8c7adf46c161e2d271ed \
     ac01ba0f82a0bf8559192b2e60270a151c40d1af632845b61bf85325ad39bc01 \
     a4a1a3faa3643062301d0603551d0e04160414e7c77d693020a8e0276837a28b \
     0c7d83ce2da0fa301f0603551d23041830168014e7c77d693020a8e0276837a2 \
     8b0c7d83ce2da0fa300f0603551d130101ff040530030101ff300f0603551d11 \
     0408300687047f000001300a06082a8648ce3d04030203480030450220497953 \
     595b3f478d66b6aadb46f0ae889f16524dc327ce992df2ff18f831468c022100 \
     a7c00924c52ffbb7021f37ce919961516a36db904604f1ad918259cfa42167c6";
const KEY: &str = "308187020100301306072a8648ce3d020106082a8648ce3d030107046d306b02 \
     01010420ddc3a363d8d33889f74ccf9d64cfab6c2a7a06f6476ed4b2b650b4a3 \
     1655e297a14403420004f54b3789a0f796a96723cb64d50c796e52ee8c7adf46 \
     c161e2d271edac01ba0f82a0bf8559192b2e60270a151c40d1af632845b61bf8 \
     5325ad39bc01a4a1a3fa";

fn bytes(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text.bytes().filter(u8::is_ascii_hexdigit).collect();
    digits
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

/// A listener on this machine that hands each connection to `serve`.
fn listen(serve: impl Fn(TcpStream) + Send + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    thread::spawn(move || {
        for socket in listener.incoming().flatten() {
            serve(socket);
        }
    });
    address
}

/// One check, and how long it took.
fn reach(address: &str, timeout: Duration) -> (bool, Duration) {
    let began = Instant::now();
    let reached = Reach::new(address, timeout).check();
    (reached, began.elapsed())
}

#[test]
fn a_listener_that_never_completes_tls_is_not_the_internet() {
    // Reviewer, #817: with ping blocked, a TCP connection alone passed.
    let silent = listen(|socket| {
        thread::sleep(Duration::from_secs(10));
        drop(socket);
    });
    let (reached, took) = reach(&silent, Duration::from_millis(500));
    assert!(!reached, "accepted and said nothing");
    assert!(took < Duration::from_secs(2), "{took:?}");

    // Something that answers in plain text, as a captive page might.
    let plain = listen(|mut socket| {
        let _ = socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
    });
    assert!(!reach(&plain, Duration::from_millis(500)).0, "plain text");
}

#[test]
fn a_completed_tls_handshake_is_the_internet() {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = Arc::new(
        rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(bytes(CERTIFICATE))],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(bytes(KEY))),
            )
            .unwrap(),
    );
    let server = listen(move |mut socket| {
        let _ = socket.set_read_timeout(Some(Duration::from_secs(5)));
        let mut session = rustls::ServerConnection::new(Arc::clone(&config)).unwrap();
        while session.is_handshaking() {
            if session.complete_io(&mut socket).is_err() {
                return;
            }
        }
    });
    // The certificate is checked by nothing, as in V1: a lamp's clock may be
    // far off right after the join.
    let (reached, took) = reach(&server, Duration::from_secs(3));
    assert!(reached);
    assert!(took < Duration::from_secs(3), "{took:?}");
}

static LOOKUPS: AtomicUsize = AtomicUsize::new(0);

fn never_answers(_: &str) -> io::Result<Vec<SocketAddr>> {
    LOOKUPS.fetch_add(1, Ordering::SeqCst);
    thread::sleep(Duration::from_secs(30));
    Ok(vec![])
}

static SHARED_LOOKUPS: AtomicUsize = AtomicUsize::new(0);

fn never_answers_shared(_: &str) -> io::Result<Vec<SocketAddr>> {
    SHARED_LOOKUPS.fetch_add(1, Ordering::SeqCst);
    thread::sleep(Duration::from_secs(30));
    Ok(vec![])
}

#[test]
fn a_lookup_left_by_one_setup_attempt_is_the_next_attempts_never_a_second() {
    // #845: each attempt makes its own host and check; the slot is the
    // service's, so a lookup that outlived a failed join is not doubled.
    let slot = lamp_setup::wifi::LookupSlot::default();
    for _ in 0..3 {
        let mut attempt = lamp_setup::wifi::Reach::with_lookup_in(
            "lamp-setup-shared.invalid:443",
            Duration::from_millis(200),
            never_answers_shared,
            slot.clone(),
        );
        assert!(!attempt.check());
    }
    assert_eq!(SHARED_LOOKUPS.load(Ordering::SeqCst), 1);
    // Nor for another name while that one is out.
    let mut other = lamp_setup::wifi::Reach::with_lookup_in(
        "lamp-setup-other.invalid:443",
        Duration::from_millis(200),
        never_answers_shared,
        slot,
    );
    assert!(!other.check());
    assert_eq!(SHARED_LOOKUPS.load(Ordering::SeqCst), 1);
}

#[test]
fn a_name_that_is_not_found_in_time_is_waited_for_once_and_never_twice() {
    let mut reach = Reach::with_lookup(
        "lamp-setup.invalid:443",
        Duration::from_millis(300),
        never_answers,
    );
    for _ in 0..3 {
        let began = Instant::now();
        assert!(!reach.check());
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "{:?}",
            began.elapsed()
        );
    }
    // The first lookup is still out; the next checks wait on it.
    assert_eq!(LOOKUPS.load(Ordering::SeqCst), 1);
}

#[test]
fn the_internet_checks_tls_with_the_backend_setup_was_given_not_gemini() {
    // #6256: Gemini is blocked in China; the product's relay is not.
    use lamp_setup::wifi::{DEFAULT_REACH, reach_address};
    for (given, address) in [
        (
            "https://campaign-api.autonomous.ai/api/v1/ai/v1",
            "campaign-api.autonomous.ai:443",
        ),
        ("https://backend.example/v1", "backend.example:443"),
        (
            "https://backend.example:8443/api/v1",
            "backend.example:8443",
        ),
        ("http://user:secret@backend.example", "backend.example:443"),
        ("backend.example/v1", "backend.example:443"),
        ("https://[2001:db8::1]/v1", "[2001:db8::1]:443"),
        ("https://[2001:db8::1]:8443", "[2001:db8::1]:8443"),
        (" https://backend.example?mqtt=true ", "backend.example:443"),
        ("", DEFAULT_REACH),
        ("https://", DEFAULT_REACH),
    ] {
        assert_eq!(reach_address(given), address, "{given:?}");
    }
    assert!(!DEFAULT_REACH.contains("googleapis"));
}

fn hangs(_: &str) -> io::Result<Vec<SocketAddr>> {
    thread::sleep(Duration::from_secs(30));
    Ok(vec![])
}

#[test]
fn a_hanging_lookup_fails_the_check_at_5_s_not_3_s() {
    // #6256: a slow first lookup, or a far server, gets 5 s, not V1's 3 s.
    let began = Instant::now();
    let reached = Reach::with_lookup(
        "lamp-setup-hangs.invalid:443",
        lamp_setup::wifi::REACH_TIMEOUT,
        hangs,
    )
    .check();
    let took = began.elapsed();
    assert!(!reached);
    assert!(took >= Duration::from_millis(4900), "{took:?}");
    assert!(took < Duration::from_secs(6), "{took:?}");
}

/// The first builder's P3 7 on #2617: wpa_supplicant 2.10 ends a line at a
/// `#` after a closing quote, so a password holding `"` and then `#` would
/// be cut. Such a password is written as its 64-hex PSK, which holds any
/// characters; IEEE 802.11i's own vector.
#[test]
fn p3_7_a_password_with_a_quote_then_a_hash_is_written_as_its_psk() {
    assert_eq!(
        lamp_setup::wifi::psk("IEEE", "password"),
        "f42c6fc52df0ebef9ebb4b90b38a5f902e83fe1b135a70e23aed762e9710a12e"
    );
    let conf = wpa_conf("US", "Home", r#"pa"ss#word"#).unwrap();
    let psk = lamp_setup::wifi::psk("Home", r#"pa"ss#word"#);
    assert!(conf.contains(&format!("\tpsk={psk}\n")), "{conf}");
    assert!(!conf.contains('#'), "{conf}");
    // Without a quote, the passphrase as before.
    assert!(
        wpa_conf("US", "Home", "pass#word1")
            .unwrap()
            .contains("\tpsk=\"pass#word1\"\n")
    );
}

/// The first builder's P3 6 on #2617: a command that ends while a child of
/// its own keeps its output open is not waited on past the bound.
#[test]
fn p3_6_a_command_whose_child_keeps_its_output_open_is_not_waited_on() {
    let started = std::time::Instant::now();
    let mut command = std::process::Command::new("sh");
    command.args(["-c", "sleep 20 & echo OK"]);
    let (status, out) =
        lamp_setup::wifi::within(&mut command, std::time::Duration::from_secs(3)).unwrap();
    assert!(status.success());
    assert_eq!(out, b"OK\n");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

/// The first builder's P3 6 on #2617: setup's own hotspot waits out a slow
/// hostapd: `device-ap-mode` restarts it twice, each up to systemd's 90 s.
#[test]
fn p3_6_the_hotspot_script_has_room_for_two_slow_hostapd_restarts() {
    assert!(lamp_setup::wifi::HOTSPOT_TIMEOUT >= std::time::Duration::from_secs(2 * 90 + 30));
}

/// A folder of its own for one test, short enough for a socket's path.
fn wpa_place(tag: &str) -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(format!("/tmp/lsq-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// lamp-setup's own socket to wpa_supplicant is bound in a folder of its own,
/// never the shared `/tmp`: the folder is made 0700, refused when it is a link
/// or open to others, and a name already there (a file, or a link to a socket
/// elsewhere) is refused, never removed, followed or reused.
#[test]
fn the_wpa_client_socket_is_in_a_folder_of_its_own_and_never_reused() {
    use lamp_setup::wifi::client_socket;
    use std::os::unix::fs::{PermissionsExt, symlink};
    let base = wpa_place("client");
    // Made when it isn't there, 0700.
    let dir = base.join("wpa");
    let (socket, path) = client_socket(&dir).unwrap();
    assert_eq!(path.parent(), Some(dir.as_path()));
    assert_eq!(
        std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    drop(socket);
    std::fs::remove_file(&path).unwrap();
    // Open to others: refused.
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
    assert!(client_socket(&dir).is_err());
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    // A link in the folder's place: refused, nothing made where it points.
    let away = base.join("away");
    std::fs::create_dir(&away).unwrap();
    std::fs::set_permissions(&away, std::fs::Permissions::from_mode(0o700)).unwrap();
    let linked = base.join("linked");
    symlink(&away, &linked).unwrap();
    assert!(client_socket(&linked).is_err());
    assert_eq!(std::fs::read_dir(&away).unwrap().count(), 0);
    // Every name the next calls could take already there: a file and a link to a listening
    // socket outside. Each is refused, and neither is removed, followed or reused.
    let outside = away.join("listening.sock");
    let listening = std::os::unix::net::UnixDatagram::bind(&outside).unwrap();
    listening.set_nonblocking(true).unwrap();
    let mut planted = Vec::new();
    for _ in 0..2 {
        // Take a name, note it, give it back, then plant something there for the next try.
        let (taken, name) = client_socket(&dir).unwrap();
        drop(taken);
        std::fs::remove_file(&name).unwrap();
        planted.push(name);
    }
    // The counter moves on, so plant at the next names it will try.
    let next = |offset: usize| {
        let last = planted
            .last()
            .unwrap()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        let (pid, count) = last.trim_end_matches(".sock").split_once('-').unwrap();
        dir.join(format!(
            "{pid}-{}.sock",
            count.parse::<usize>().unwrap() + offset
        ))
    };
    std::fs::write(next(1), b"not a socket").unwrap();
    symlink(&outside, next(2)).unwrap();
    assert!(client_socket(&dir).is_err());
    assert!(client_socket(&dir).is_err());
    assert_eq!(std::fs::read(next(1)).unwrap(), b"not a socket");
    assert!(
        std::fs::symlink_metadata(next(2))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let mut buffer = [0u8; 16];
    assert!(listening.recv(&mut buffer).is_err());
    std::fs::remove_dir_all(&base).unwrap();
}

/// `status`, `reconfigure` and `hold` reach wpa_supplicant over its control
/// socket with lamp-setup's own client socket, in its own folder, removed
/// after each exchange: no `wpa_cli`, nothing in the shared `/tmp`.
#[test]
fn wpa_supplicant_is_asked_from_lamp_setups_own_folder() {
    use std::os::unix::net::UnixDatagram;
    let base = wpa_place("ask");
    let control_dir = base.join("control");
    std::fs::create_dir(&control_dir).unwrap();
    let server = UnixDatagram::bind(control_dir.join("wlan9")).unwrap();
    let mut host = lamp_setup::wifi::ImageHost::new();
    host.interface = "wlan9".into();
    host.control_dir = control_dir.clone();
    host.client_dir = base.join("wpa");
    let serving = std::thread::spawn(move || {
        let mut heard = Vec::new();
        let mut buffer = [0u8; 4096];
        for _ in 0..6 {
            let (read, from) = server.recv_from(&mut buffer).unwrap();
            let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
            let path = from.as_pathname().unwrap().to_path_buf();
            let reply = match request.as_str() {
                "RECONFIGURE" => "OK\n".to_owned(),
                "ADD_NETWORK" => "0\n".to_owned(),
                _ => "OK\n".to_owned(),
            };
            server.send_to(reply.as_bytes(), &path).unwrap();
            heard.push((request, path));
        }
        heard
    });
    host.reconfigure().unwrap();
    host.hold(&[
        ("ssid".to_owned(), "\"Home\"".to_owned()),
        ("psk".to_owned(), "\"secret\"".to_owned()),
    ])
    .unwrap();
    let heard = serving.join().unwrap();
    let requests: Vec<&str> = heard.iter().map(|(request, _)| request.as_str()).collect();
    assert_eq!(
        requests,
        [
            "RECONFIGURE",
            "REMOVE_NETWORK all",
            "ADD_NETWORK",
            "SET_NETWORK 0 ssid \"Home\"",
            "SET_NETWORK 0 psk \"secret\"",
            "SELECT_NETWORK 0"
        ]
    );
    for (_, from) in &heard {
        assert_eq!(from.parent(), Some(base.join("wpa").as_path()));
    }
    // Each exchange's socket is gone after it.
    assert_eq!(std::fs::read_dir(base.join("wpa")).unwrap().count(), 0);
    std::fs::remove_dir_all(&base).unwrap();
}
