//! Which browser pages may open the bridge's WebSocket: the bridge takes
//! browser connections only from its own pages and local tools.
//!
//! A native client (`pai`, the Python library, Foxglove's desktop app) sends
//! no `Origin`, and is always taken. A browser always sends one: its page is
//! taken when it is the bridge's own, served from the bridge's address (the
//! one the connection reached) or its name (the machine's host name or
//! `.local` name) at the bridge's port, as Mirror is, by address or by name;
//! or when it is on this machine's loopback, at any port (the simulator, a
//! tunnel). Any other is refused with 403 before the upgrade.
use std::{
    net::{IpAddr, SocketAddr},
    sync::OnceLock,
};

/// Whether a WebSocket upgrade whose `Origin` is `origin` (none: no such
/// header) may go on, for a connection that reached the bridge at `local`
/// on a machine of the `names` ([`own_names`]).
pub fn allowed(origin: Option<&str>, local: SocketAddr, names: &[String]) -> bool {
    let Some(origin) = origin else {
        return true;
    };
    let Some((host, port)) = parse(origin) else {
        return false;
    };
    if loopback(&host) {
        return true;
    }
    if port != local.port() {
        return false;
    }
    match host.parse::<IpAddr>() {
        Ok(ip) => ip.to_canonical() == local.ip().to_canonical(),
        Err(_) => names.contains(&host),
    }
}

/// An origin's host, lower case, without brackets or a final dot, and its
/// port (the scheme's own when it names none); `None` for anything that is
/// not `scheme://host[:port]` (the opaque `null`, say).
fn parse(origin: &str) -> Option<(String, u16)> {
    let (scheme, rest) = origin.trim().split_once("://")?;
    let default = match scheme.to_ascii_lowercase().as_str() {
        "http" | "ws" => 80,
        "https" | "wss" => 443,
        _ => return None,
    };
    if rest.is_empty() || rest.contains(['/', '?', '#', '@', ' ']) {
        return None;
    }
    let (host, port) = if let Some(bracketed) = rest.strip_prefix('[') {
        let (host, after) = bracketed.split_once(']')?;
        let port = match after {
            "" => default,
            port => port.strip_prefix(':')?.parse().ok()?,
        };
        (host, port)
    } else {
        match rest.rsplit_once(':') {
            Some((host, port)) => (host, port.parse().ok()?),
            None => (rest, default),
        }
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    (!host.is_empty()).then_some((host, port))
}

/// This machine's loopback: `localhost`, `127.0.0.0/8`, `::1`.
fn loopback(host: &str) -> bool {
    host == "localhost"
        || host
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.to_canonical().is_loopback())
}

/// The machine's own names, lower case: its host name and its `.local`
/// name (`lamp-1a2b` and `lamp-1a2b.local`).
pub fn own_names() -> Vec<String> {
    let Some(name) = hostname() else {
        return Vec::new();
    };
    let name = name.trim().trim_end_matches('.').to_ascii_lowercase();
    let Some(label) = name.split('.').next().filter(|label| !label.is_empty()) else {
        return Vec::new();
    };
    let local = format!("{label}.local");
    if name == local {
        vec![name]
    } else {
        vec![name, local]
    }
}

/// The host name: Linux's, read each time (setup may name the lamp anew);
/// elsewhere (a developer's computer), `hostname`'s, asked once.
fn hostname() -> Option<String> {
    if let Ok(name) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
        return Some(name);
    }
    static ASKED: OnceLock<Option<String>> = OnceLock::new();
    ASKED
        .get_or_init(|| {
            let out = std::process::Command::new("hostname")
                .stderr(std::process::Stdio::null())
                .output()
                .ok()?;
            out.status
                .success()
                .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        vec!["lamp-1a2b".into(), "lamp-1a2b.local".into()]
    }

    #[test]
    fn a_native_client_its_own_pages_and_local_tools_are_taken() {
        let on_lan: SocketAddr = "192.168.1.20:8765".parse().unwrap();
        let mapped: SocketAddr = "[::ffff:192.168.1.20]:8765".parse().unwrap();
        for (origin, local) in [
            (None, on_lan),
            // Mirror served by the lamp, by its address and by its name.
            (Some("http://192.168.1.20:8765"), on_lan),
            (Some("http://192.168.1.20:8765"), mapped),
            (Some("http://lamp-1a2b.local:8765"), on_lan),
            (Some("http://LAMP-1A2B.local.:8765"), on_lan),
            (Some("http://lamp-1a2b:8765"), on_lan),
            // The simulator and tunnels, at any port.
            (Some("http://localhost:5173"), on_lan),
            (Some("http://127.0.0.1:18765"), on_lan),
            (Some("http://127.1.2.3"), on_lan),
            (Some("http://[::1]:8765"), on_lan),
        ] {
            assert!(allowed(origin, local, &names()), "{origin:?} at {local}");
        }
    }

    #[test]
    fn any_other_page_is_refused() {
        let on_lan: SocketAddr = "192.168.1.20:8765".parse().unwrap();
        for origin in [
            "https://evil.example",
            "http://evil.example:8765",
            // The lamp's own name or address, but not its port.
            "http://lamp-1a2b.local",
            "http://192.168.1.20:9000",
            "https://192.168.1.20",
            // Another lamp, or another machine on the network.
            "http://lamp-9z9z.local:8765",
            "http://192.168.1.21:8765",
            // Not an origin a page of this bridge has.
            "null",
            "",
            "file://",
            "chrome-extension://abcdef",
            "http://user@192.168.1.20:8765",
            "http://192.168.1.20:8765/path",
            "http://:8765",
            "http://[::1",
        ] {
            assert!(!allowed(Some(origin), on_lan, &names()), "{origin}");
        }
        // With no name known, only the address and loopback.
        assert!(!allowed(Some("http://lamp-1a2b.local:8765"), on_lan, &[]));
        assert!(allowed(Some("http://192.168.1.20:8765"), on_lan, &[]));
    }

    #[test]
    fn an_origin_reads_as_its_host_and_port() {
        assert_eq!(
            parse("http://Lamp.local:8765"),
            Some(("lamp.local".into(), 8765))
        );
        assert_eq!(
            parse("https://example.org"),
            Some(("example.org".into(), 443))
        );
        assert_eq!(parse("http://[fe80::1]:80"), Some(("fe80::1".into(), 80)));
        assert_eq!(parse("http://[::1]"), Some(("::1".into(), 80)));
        assert_eq!(parse("http://host:notaport"), None);
    }

    #[test]
    fn the_machine_has_its_own_names() {
        let names = own_names();
        assert!(names.iter().all(|name| name == &name.to_ascii_lowercase()));
        assert!(names.iter().any(|name| name.ends_with(".local")) || names.is_empty());
    }
}
