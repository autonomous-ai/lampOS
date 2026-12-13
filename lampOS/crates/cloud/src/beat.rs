//! The backend's ping, every 15 s (`crate::ping`), sent as V1's
//! `status_reporter` sends it: the voice's key as the bearer, the lamp's
//! state in the body. A reply that hands out a new broker replaces the
//! account, which `crate::online::run` then connects with; the caller keeps
//! it. A ping that fails is said once, and once again when it answers.
use crate::account::Account;
use crate::online::Say;
use crate::ping::{self, Payload};
use crate::signed_out::{self, Answer, Login};
use crate::wire::Identity;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;

/// How long a ping may take, from its connection to its last byte.
pub const WITHIN: Duration = Duration::from_secs(10);
/// The most of a reply read: V1's is a few fields.
const MOST_REPLY: usize = 64 * 1024;

/// TLS 1.2 and 1.3 with the `ring` provider and the webpki roots, as the
/// other lampOS clients have it.
pub(crate) fn tls() -> Result<rustls::ClientConfig, String> {
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| "TLS setup".to_owned())?
        .with_root_certificates(roots)
        .with_no_client_auth())
}

/// A client with no connection kept from before: made again when the
/// lamp's address moves, so no ping waits on a path that is gone (V1's
/// `CloseIdleConnections`). HTTPS only, except to the tests' local server.
pub fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls()?)
        .https_only(!cfg!(test))
        .redirect(reqwest::redirect::Policy::none())
        .timeout(WITHIN)
        .build()
        .map_err(|_| "HTTPS client setup".to_owned())
}

/// Why a ping has no reply, and what that says of the login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed {
    pub why: String,
    pub answer: Answer,
}

fn says_nothing(why: &str) -> Failed {
    Failed {
        why: why.to_owned(),
        answer: Answer::Neither,
    }
}

/// One ping: the reply's body, or why there is none. The key is only in the
/// request's header, never in what is returned.
pub async fn once(
    client: &reqwest::Client,
    url: &str,
    key: &str,
    payload: &Payload,
) -> Result<Vec<u8>, Failed> {
    let body = serde_json::to_string(payload).map_err(|_| says_nothing("the body"))?;
    let mut response = client
        .post(url)
        .header("authorization", format!("Bearer {key}"))
        .header("content-type", "application/json")
        .body(body)
        .send()
        .await
        .map_err(|error| {
            says_nothing(if error.is_timeout() {
                "no answer in time"
            } else {
                "no connection"
            })
        })?;
    if !response.status().is_success() {
        let status = response.status().as_u16();
        return Err(Failed {
            why: format!("status {status}"),
            answer: Answer::of_status(status),
        });
    }
    let mut read = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| says_nothing("the reply broke off"))?
    {
        read.extend_from_slice(&chunk);
        if read.len() > MOST_REPLY {
            return Err(says_nothing("the reply is too long"));
        }
    }
    Ok(read)
}

/// Pings every `every` with the newest account and identity until
/// `accounts` closes. `key` is the bearer. `keep` is given each account a
/// reply moved to, before it is sent on. `heard` is given each reply, for
/// its region (`ping::Region`, #6414) and its WSS address (#6256 F9):
/// neither is part of the account, so neither moves the broker. With
/// `LAMP_SERVICES=on`, `login` is told what each
/// ping's answer says of the login. `engines`, the lamp's bus with
/// `LAMP_BEAT_ENGINES=on` only (#8881), is where each ping reads
/// lamp-update's kept `update/status` for OpenClaw's and Hermes's install
/// states and Harness's version ([`Payload::with_engines`]), the last
/// said kept for a stale status; lamp-tasks is asked for the default's
/// gateway (#9210, [`crate::engine_default::gateway`]) on a blocking
/// thread, the ping awaiting it within its short wait.
#[allow(clippy::too_many_arguments)]
pub async fn pings(
    accounts: watch::Sender<Option<Account>>,
    identity: watch::Receiver<Identity>,
    key: String,
    every: Duration,
    say: &mut impl Say,
    keep: &mut impl FnMut(&Account),
    heard: &mut impl FnMut(&ping::Reply),
    mut login: Option<&mut Login>,
    engines: Option<lamp_bus::Bus>,
) {
    let mut client = match client() {
        Ok(client) => client,
        Err(why) => {
            say.line(&format!("no backend ping: {why}"));
            return;
        }
    };
    let mut address = identity.borrow().local_ip.clone();
    // The unit's switch, read once: the ping says it (#6031).
    let tls = crate::online::tls_on();
    // The ping's last state, said only when it changes.
    let mut failing: Option<String> = None;
    // The heartbeat's engines part last said, with LAMP_BEAT_ENGINES=on
    // (#8881): said at the first ping and again only when it changes.
    let mut parts_said: Option<String> = None;
    // The agents last said fresh (#9210): sent again, marked stale, while
    // lamp-update's status is stale.
    let mut last_engines = None;
    loop {
        if accounts.is_closed() {
            return;
        }
        let account = accounts.borrow().clone();
        let me = identity.borrow().clone();
        if me.local_ip != address {
            address = me.local_ip.clone();
            if let Ok(fresh) = self::client() {
                client = fresh;
            }
        }
        if let Some(account) = account
            && let Some(url) = ping::url(&account)
        {
            let mut payload = Payload::of(&me).with_tls(tls).with_engines(
                engines.is_some(),
                engines
                    .as_ref()
                    .and_then(|bus| bus.latest(lamp_msgs::UpdateStatus::TOPIC).ok().flatten()),
                &mut last_engines,
            );
            if let Some(agents) = payload
                .engines
                .as_ref()
                .and_then(|engines| serde_json::to_value(engines).ok())
            {
                let asked = tokio::task::spawn_blocking(move || {
                    crate::engine_default::gateway(
                        std::path::Path::new(crate::harness_sign_in::SOCKET),
                        &agents,
                    )
                });
                if let Ok(gateway) = asked.await {
                    payload = payload.with_gateway(gateway);
                }
            }
            if engines.is_some() {
                let parts = payload.engines_part();
                if parts_said.as_deref() != Some(parts.as_str()) {
                    say.line(&format!("the heartbeat says {parts}"));
                    parts_said = Some(parts);
                }
            }
            let result = once(&client, &url, &key, &payload).await;
            if let Some(login) = login.as_deref_mut() {
                let answer = match &result {
                    Ok(body) => Answer::of_body(body),
                    Err(failed) => failed.answer,
                };
                login.observe(answer, signed_out::now_s(), &mut |line| say.line(line));
            }
            match result {
                Ok(body) => {
                    if failing.take().is_some() {
                        say.line("the backend's ping answers again");
                    }
                    let reply = ping::reply(&body);
                    if let Some(reply) = &reply {
                        heard(reply);
                    }
                    if let Some(next) = reply.and_then(|reply| ping::after(&account, &reply)) {
                        keep(&next);
                        say.line(&format!(
                            "the backend gave a new broker: {}:{}",
                            next.mqtt_endpoint, next.mqtt_port
                        ));
                        let _ = accounts.send(Some(next));
                    }
                }
                Err(Failed { why, .. }) => {
                    if failing.as_deref() != Some(why.as_str()) {
                        say.line(&format!("the backend's ping fails: {why}"));
                        failing = Some(why);
                    }
                }
            }
        }
        tokio::time::sleep(every).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// A backend on a free local port: it keeps each request and answers
    /// with `status` and `body`, then, after `fails` requests, 200 and
    /// `{}`.
    async fn backend(answers: Vec<(u16, &'static str)>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let kept = requests.clone();
        tokio::spawn(async move {
            let mut answers = answers.into_iter();
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut request = Vec::new();
                let mut chunk = [0u8; 4096];
                // Headers, then the body's length of bytes.
                loop {
                    let n = socket.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&request).to_string();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let length = text
                            .lines()
                            .find_map(|line| {
                                line.to_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|n| n.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if request.len() >= end + 4 + length {
                            break;
                        }
                    }
                }
                kept.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&request).into_owned());
                let (status, body) = answers.next().unwrap_or((200, "{}"));
                let reply = format!(
                    "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        (base, requests)
    }

    fn account(base: &str) -> Account {
        Account {
            device_id: "d-42".into(),
            mqtt_endpoint: "broker.test".into(),
            mqtt_port: 1883,
            mqtt_username: "lamp".into(),
            mqtt_password: "s3cret-pw".into(),
            fa_channel: "fa/d-42".into(),
            fd_channel: "fd/d-42".into(),
            llm_base_url: base.into(),
        }
    }

    /// #1396, the first builder's 22:00: the ping is V1's, with the voice's
    /// key as the bearer; failures are said once and the recovery once; a
    /// reply's new broker is kept and replaces the account.
    #[tokio::test]
    async fn the_ping_says_the_lamp_and_takes_a_new_broker_from_its_reply() {
        let (base, requests) = backend(vec![
            (401, ""),
            (401, ""),
            (
                200,
                r#"{"status":"ok","mqtt":{"mqtt_server":"b2.test","mqtt_port":"1884","mqtt_usr":"u2","mqtt_pwd":"p2"}}"#,
            ),
        ])
        .await;
        let (accounts, mut watched) = watch::channel(Some(account(&base)));
        let (_me_tx, me) = watch::channel(Identity {
            device: "lamp".into(),
            version: "0.1.0+abc".into(),
            id: "d-42".into(),
            mac: "lamp-7f72".into(),
            timezone: String::new(),
            local_ip: "192.168.1.42".into(),
        });
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let kept = Arc::new(Mutex::new(Vec::<Account>::new()));
        let (said, keeping) = (lines.clone(), kept.clone());
        let pinging = tokio::spawn(async move {
            let mut say = |line: &str| said.lock().unwrap().push(line.to_owned());
            let mut keep = |account: &Account| keeping.lock().unwrap().push(account.clone());
            pings(
                accounts,
                me,
                "voice-key".into(),
                Duration::from_millis(20),
                &mut say,
                &mut keep,
                &mut |_: &ping::Reply| {},
                None,
                None,
            )
            .await;
        });
        tokio::time::timeout(Duration::from_secs(5), watched.changed())
            .await
            .unwrap()
            .unwrap();
        let next = watched.borrow().clone().unwrap();
        assert_eq!(
            (next.mqtt_endpoint.as_str(), next.mqtt_port),
            ("b2.test", 1884)
        );
        drop(watched);
        pinging.await.unwrap();
        let requests = requests.lock().unwrap().clone();
        assert!(requests.len() >= 3, "{requests:?}");
        let first = &requests[0];
        assert!(first.starts_with("POST /ping HTTP/1.1"), "{first}");
        assert!(
            first
                .to_lowercase()
                .contains("authorization: bearer voice-key"),
            "{first}"
        );
        assert!(
            first.contains(r#""status":"working""#)
                && first.contains(r#""local_ip":"192.168.1.42""#)
        );
        assert_eq!(kept.lock().unwrap().as_slice(), [next]);
        let lines = lines.lock().unwrap().clone();
        assert_eq!(
            lines,
            [
                "the backend's ping fails: status 401",
                "the backend's ping answers again",
                "the backend gave a new broker: b2.test:1884",
            ]
        );
        for line in &lines {
            assert!(
                !line.contains("voice-key") && !line.contains("p2") && !line.contains("s3cret")
            );
        }
    }

    /// The ping against a backend: twelve rejected pings in a row with
    /// failing answers among them are signed out, and the first accepted
    /// one after that is not. A login signed out says so once.
    #[tokio::test]
    async fn rejected_pings_sign_out_failing_ones_say_nothing_and_an_accepted_one_clears() {
        use crate::signed_out::REJECTED_IN_A_ROW;
        let mut answers = Vec::new();
        for _ in 0..REJECTED_IN_A_ROW - 1 {
            answers.push((401, ""));
            answers.push((503, ""));
            answers.push((429, ""));
        }
        // A success that is not the backend's says nothing either.
        answers.push((200, "<html>"));
        answers.push((401, ""));
        answers.push((401, ""));
        let (base, _requests) = backend(answers).await;
        let (accounts, watched) = watch::channel(Some(account(&base)));
        let (_me_tx, me) = watch::channel(Identity::default());
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let said = lines.clone();
        let mut login = Login::open("voice-key", None, &mut |_| {});
        let mut since = login.watch();
        let pinging = tokio::spawn(async move {
            let mut say = |line: &str| said.lock().unwrap().push(line.to_owned());
            pings(
                accounts,
                me,
                "voice-key".into(),
                Duration::from_millis(2),
                &mut say,
                &mut |_: &Account| {},
                &mut |_: &ping::Reply| {},
                Some(&mut login),
                None,
            )
            .await;
        });
        // Signed out, then signed in again by the `{}` after the script.
        let mut seen = Vec::new();
        tokio::time::timeout(Duration::from_secs(10), async {
            while seen.len() < 2 {
                since.changed().await.unwrap();
                seen.push(since.borrow_and_update().is_some());
            }
        })
        .await
        .unwrap();
        assert_eq!(seen, [true, false]);
        drop(watched);
        pinging.await.unwrap();
        let lines = lines.lock().unwrap().clone();
        let said = |words: &str| lines.iter().filter(|line| line.contains(words)).count();
        assert_eq!(said("this lamp is signed out: 12 pings"), 1, "{lines:?}");
        assert_eq!(said("a ping was accepted"), 1, "{lines:?}");
    }

    /// #8881: with the lamp's bus handed in (`LAMP_BEAT_ENGINES=on`), each
    /// ping reads lamp-update's kept `update/status` and its body says the
    /// versions; without it, the body has none.
    #[tokio::test]
    async fn the_beat_reads_the_kept_status_from_the_bus_it_is_given() {
        let (_root, bus, _kept) = ping::said_status(true);
        let mut bodies = Vec::new();
        for engines in [Some(bus), None] {
            let (base, requests) = backend(vec![]).await;
            let (accounts, watched) = watch::channel(Some(account(&base)));
            let (_me_tx, me) = watch::channel(Identity::default());
            let pinging = tokio::spawn(async move {
                pings(
                    accounts,
                    me,
                    "voice-key".into(),
                    Duration::from_millis(20),
                    &mut |_: &str| {},
                    &mut |_: &Account| {},
                    &mut |_: &ping::Reply| {},
                    None,
                    engines,
                )
                .await;
            });
            tokio::time::timeout(Duration::from_secs(5), async {
                while requests.lock().unwrap().is_empty() {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();
            drop(watched);
            pinging.await.unwrap();
            let first = requests.lock().unwrap()[0].clone();
            bodies.push(first[first.find("\r\n\r\n").unwrap() + 4..].to_owned());
        }
        let on: serde_json::Value = serde_json::from_str(&bodies[0]).unwrap();
        assert_eq!(on["engines"]["openclaw"]["version"], "2026.11.2", "{on}");
        assert_eq!(on["engines"]["hermes"]["version"], "0.9.1", "{on}");
        assert_eq!(on["harness"]["version"], "1.4.0", "{on}");
        assert_eq!(
            bodies[1],
            serde_json::to_string(&Payload::of(&Identity::default())).unwrap(),
            "without the bus, today's body"
        );
    }

    /// #8881: with the switch on, the engines part of the very body sent is
    /// said once at the first ping and again only when it changes; never with
    /// the switch off. The line holds `engines` and `harness` alone: nothing
    /// of the identity, the key or the rest of the body.
    #[tokio::test]
    async fn the_heartbeat_s_engines_are_said_once_and_again_on_a_change() {
        use lamp_msgs::UpdateStatus;
        const PREFIX: &str = "the heartbeat says ";
        let identity = Identity {
            device: "lamp-device-zz91".into(),
            version: "build-ver-qq77".into(),
            id: "device-id-xx55".into(),
            mac: "mac-ww33".into(),
            timezone: "Zone/Tz-vv22".into(),
            local_ip: "10.77.66.55".into(),
        };
        let run = |engines: Option<lamp_bus::Bus>, identity: Identity| async move {
            let (base, requests) = backend(vec![]).await;
            let (accounts, watched) = watch::channel(Some(account(&base)));
            let (me_tx, me) = watch::channel(identity);
            let lines = Arc::new(Mutex::new(Vec::<String>::new()));
            let said = lines.clone();
            let pinging = tokio::spawn(async move {
                let mut say = |line: &str| said.lock().unwrap().push(line.to_owned());
                pings(
                    accounts,
                    me,
                    "voice-key-SECRET-uu11".into(),
                    Duration::from_millis(10),
                    &mut say,
                    &mut |_: &Account| {},
                    &mut |_: &ping::Reply| {},
                    None,
                    engines,
                )
                .await;
            });
            (requests, watched, me_tx, lines, pinging)
        };
        let pings_at_least = |requests: Arc<Mutex<Vec<String>>>, n: usize| async move {
            tokio::time::timeout(Duration::from_secs(5), async {
                while requests.lock().unwrap().len() < n {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();
        };
        // On: said once over several unchanged pings.
        let (_root, bus, _kept) = ping::said_status(true);
        let (requests, watched, me_tx, lines, pinging) =
            run(Some(bus.clone()), identity.clone()).await;
        pings_at_least(requests.clone(), 4).await;
        let first = r#"{"engines":{"hermes":{"version":"0.9.1","installed":true,"state":"installed","at_unix_ms":5},"openclaw":{"version":"2026.11.2","installed":true,"state":"installed","at_unix_ms":5}},"harness":{"version":"1.4.0","installed":true}}"#;
        let ours = |lines: &Arc<Mutex<Vec<String>>>| -> Vec<String> {
            lines
                .lock()
                .unwrap()
                .iter()
                .filter(|line| line.starts_with(PREFIX))
                .cloned()
                .collect()
        };
        let parts = |line: &str| -> serde_json::Value {
            serde_json::from_str(line.strip_prefix(PREFIX).unwrap()).unwrap()
        };
        let said = ours(&lines);
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!(
            parts(&said[0]),
            serde_json::from_str::<serde_json::Value>(first).unwrap()
        );
        // A changed identity alone changes nothing said.
        me_tx.send_modify(|me| me.local_ip = "10.77.66.56".into());
        let seen = requests.lock().unwrap().len();
        pings_at_least(requests.clone(), seen + 3).await;
        assert_eq!(ours(&lines).len(), 1, "{:?}", ours(&lines));
        // Hermes moves on: said again, once.
        let mut says = bus
            .publisher_declared(UpdateStatus::TOPIC, &UpdateStatus::declaration(), "update")
            .unwrap();
        let mut next: UpdateStatus = bus
            .latest(UpdateStatus::TOPIC)
            .unwrap()
            .unwrap()
            .parse()
            .unwrap();
        next.engines
            .as_mut()
            .unwrap()
            .get_mut("hermes")
            .unwrap()
            .version = Some("0.9.2".into());
        says.publish_json(0, &next).unwrap();
        let seen = requests.lock().unwrap().len();
        pings_at_least(requests.clone(), seen + 4).await;
        drop(watched);
        pinging.await.unwrap();
        let said = ours(&lines);
        assert_eq!(said.len(), 2, "{said:?}");
        assert_eq!(parts(&said[1])["engines"]["hermes"]["version"], "0.9.2");
        // Only `engines` and `harness`, and nothing of the rest.
        for line in &said {
            let keys: Vec<String> = parts(line).as_object().unwrap().keys().cloned().collect();
            assert_eq!(keys, ["engines", "harness"], "{line}");
            for secret in [
                "lamp-device-zz91",
                "build-ver-qq77",
                "device-id-xx55",
                "d-42",
                "mac-ww33",
                "Zone/Tz-vv22",
                "10.77.66.5",
                "voice-key",
                "SECRET",
                "s3cret",
                "working",
                "voice_input_mode",
            ] {
                assert!(!line.contains(secret), "{secret} in {line}");
            }
        }
        // Off: never said.
        let (requests, watched, _me_tx, lines, pinging) = run(None, identity).await;
        pings_at_least(requests.clone(), 4).await;
        drop(watched);
        pinging.await.unwrap();
        assert!(ours(&lines).is_empty(), "{:?}", ours(&lines));
    }

    /// #8874: a switch under a running pinger, and its next ping names the
    /// new build. lamp-cloud started on build A; lamp-update then says the
    /// lamp runs B, with no restart of lamp-cloud, and the next ping says B.
    #[tokio::test]
    async fn a_switch_under_a_running_pinger_and_its_next_ping_names_the_new_build() {
        let dir = tempfile::tempdir().unwrap();
        let bus = lamp_bus::Bus::new(dir.path()).unwrap();
        let places = crate::lamp::Places {
            actions: dir.path().join("call.sock"),
            proc: dir.path().join("proc"),
            sys: dir.path().join("sys"),
            etc: dir.path().join("etc"),
            run: dir.path().join("run"),
        };
        let lamp = crate::lamp::bare(places, Some(bus.clone()), "812+460a1a1aa2b3");
        let (identity_tx, me) = watch::channel(lamp.identity());
        let (base, requests) = backend(Vec::new()).await;
        let (accounts, watched) = watch::channel(Some(account(&base)));
        let pinging = tokio::spawn(async move {
            pings(
                accounts,
                me,
                "voice-key".into(),
                Duration::from_millis(20),
                &mut |_: &str| {},
                &mut |_: &Account| {},
                &mut |_: &ping::Reply| {},
                None,
                None,
            )
            .await;
        });
        let pinged = |build: &str| {
            let said = format!(r#""version":"{build}""#);
            let requests = requests.clone();
            async move {
                while !requests
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|request| request.contains(&said))
                {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
        };
        let switching = async {
            pinged("812+460a1a1aa2b3").await;
            let mut says = bus
                .publisher_declared(
                    lamp_msgs::UpdateStatus::TOPIC,
                    &lamp_msgs::UpdateStatus::declaration(),
                    "update",
                )
                .unwrap();
            says.publish_json(
                lamp_ipc::monotonic_us(),
                &lamp_msgs::UpdateStatus {
                    running: Some(lamp_msgs::UpdateBuild {
                        sequence: 813,
                        commit: "9f00aa11bb22cc33dd44".into(),
                    }),
                    now: "idle".into(),
                    last: None,
                    harness: None,
                    round: None,
                    engines: None,
                    refused: None,
                },
            )
            .unwrap();
            pinged("813+9f00aa11bb22").await;
        };
        tokio::select! {
            () = crate::lamp::look(identity_tx, lamp, Duration::from_millis(20)) => {}
            switched = tokio::time::timeout(Duration::from_secs(5), switching) => {
                assert!(switched.is_ok(), "no ping named the new build");
            }
        }
        drop(watched);
        pinging.await.unwrap();
    }

    /// #8884: a quiet lamp-update never makes the ping name an older build.
    /// After a switch to B, lamp-update says nothing for 200 s (its status
    /// has expired), and the pings still name B, never the build lamp-cloud
    /// started with.
    #[tokio::test]
    async fn a_quiet_lamp_update_never_makes_the_ping_name_an_older_build() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let dir = tempfile::tempdir().unwrap();
        let wall = Arc::new(AtomicU64::new(1_790_000_000_000));
        let monotonic = Arc::new(AtomicU64::new(1_000_000_000));
        let (w, m) = (wall.clone(), monotonic.clone());
        let bus = lamp_bus::Bus::new(dir.path())
            .unwrap()
            .clocks(
                move || w.load(Ordering::SeqCst),
                move || m.load(Ordering::SeqCst),
            )
            .boot_id(Some("boot-a"));
        let places = crate::lamp::Places {
            actions: dir.path().join("call.sock"),
            proc: dir.path().join("proc"),
            sys: dir.path().join("sys"),
            etc: dir.path().join("etc"),
            run: dir.path().join("run"),
        };
        let lamp = crate::lamp::bare(places, Some(bus.clone()), "812+460a1a1aa2b3");
        let (identity_tx, me) = watch::channel(lamp.identity());
        let (base, requests) = backend(Vec::new()).await;
        let (accounts, watched) = watch::channel(Some(account(&base)));
        let pinging = tokio::spawn(async move {
            pings(
                accounts,
                me,
                "voice-key".into(),
                Duration::from_millis(20),
                &mut |_: &str| {},
                &mut |_: &Account| {},
                &mut |_: &ping::Reply| {},
                None,
                None,
            )
            .await;
        });
        let pinged_after = |from: usize, build: &str| {
            let said = format!(r#""version":"{build}""#);
            let requests = requests.clone();
            async move {
                while !requests.lock().unwrap()[from..]
                    .iter()
                    .any(|request| request.contains(&said))
                {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
        };
        let quiet = async {
            let mut says = bus
                .publisher_declared(
                    lamp_msgs::UpdateStatus::TOPIC,
                    &lamp_msgs::UpdateStatus::declaration(),
                    "update",
                )
                .unwrap();
            assert!(says.stamp_monotonic_clock());
            says.publish_json(
                monotonic.load(Ordering::SeqCst),
                &serde_json::json!({
                    "running": {"sequence": 813, "commit": "9f00aa11bb22cc33dd44"},
                    "now": "idle", "last": null,
                }),
            )
            .unwrap();
            pinged_after(0, "813+9f00aa11bb22").await;
            // 200 s with nothing from lamp-update: its word has expired.
            wall.fetch_add(200_000, Ordering::SeqCst);
            monotonic.fetch_add(200_000_000, Ordering::SeqCst);
            let kept = bus.latest(lamp_msgs::UpdateStatus::TOPIC).unwrap().unwrap();
            assert!(kept.expired, "the status is 200 s old");
            let from = requests.lock().unwrap().len();
            // Long enough for the identity to be looked at again and pinged.
            tokio::time::sleep(Duration::from_millis(200)).await;
            pinged_after(from, "813+9f00aa11bb22").await;
            from
        };
        let from = tokio::select! {
            () = crate::lamp::look(identity_tx, lamp, Duration::from_millis(20)) => unreachable!(),
            from = tokio::time::timeout(Duration::from_secs(5), quiet) => {
                from.expect("no ping named the new build after the quiet")
            }
        };
        let after: Vec<String> = requests.lock().unwrap()[from..].to_vec();
        assert!(after.len() >= 2, "{}", after.len());
        assert!(
            after
                .iter()
                .all(|request| !request.contains(r#""version":"812+460a1a1aa2b3""#)),
            "a ping named the older build after the quiet"
        );
        drop(watched);
        pinging.await.unwrap();
    }
}
