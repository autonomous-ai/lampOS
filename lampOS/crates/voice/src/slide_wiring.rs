//! Whether the voice's own slide reader (`physical_privacy`) may read the
//! privacy line (#9865). It reads v1's slide only: active-low chip 1 line 9,
//! pulled up, and only once the board is positively v1 ([`Board::V1`]).
//! Until then, and on any other wiring, it opens no line and reports muted,
//! so the voice stays muted until lamp-controls owns the slide
//! (`LAMP_PRIVACY_CONTROLS=on`), which reads it as the factory wrote it. The
//! slide is never read with the wrong polarity.

/// The lamp's own pins file, as the factory and the updater keep it.
pub const PINS: &str = "/etc/lampOS/controls/controls-pins.json";

/// Where the board's USB devices are listed.
pub const USB_DEVICES: &str = "/sys/bus/usb/devices";

/// HAT v2's speaker, a ReSpeaker Lite: on a lamp with it the slide is not
/// v1's (#9865, "How to tell a v2 lamp").
pub const HAT_V2_SPEAKER: (&str, &str) = ("2886", "0019");

/// v1's speaker, the C-Media: with it, and with no v2 speaker, the board is
/// v1 (#9865).
pub const V1_SPEAKER: (&str, &str) = ("0d8c", "0014");

/// What the lamp's own files say of its slide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Board {
    /// v1, positively: v1's speaker, no v2 speaker, and a pins file with no
    /// privacy section or v1's. The voice's own reader reads the slide.
    V1,
    /// Not v1's slide: it is never read by the voice's own reader.
    NotV1(String),
    /// Not yet known (the board's USB devices not listed, or v1's speaker
    /// not seen): muted, and asked again.
    Unknown(String),
}

/// The board, from `pins`, the lamp's own pins file's text (`None` when
/// there is none), and `usb`, its USB devices' IDs (`None` when they could
/// not be listed). Only positive evidence makes it v1.
pub fn board(pins: Option<&str>, usb: Option<&[(String, String)]>) -> Board {
    let has = |usb: &[(String, String)], id: (&str, &str)| {
        usb.iter()
            .any(|(vendor, product)| (vendor.as_str(), product.as_str()) == id)
    };
    if usb.is_some_and(|usb| has(usb, HAT_V2_SPEAKER)) {
        return Board::NotV1("a HAT v2 board (ReSpeaker Lite 2886:0019)".into());
    }
    if let Some(text) = pins {
        let Ok(file) = serde_json::from_str::<serde_json::Value>(text) else {
            return Board::NotV1("the lamp's pins file does not parse".into());
        };
        if let Some(privacy) = file.get("privacy")
            && !(privacy.get("chip").and_then(|v| v.as_str()) == Some("/dev/gpiochip1")
                && privacy.get("line").and_then(|v| v.as_u64()) == Some(9)
                && privacy.get("active_low").and_then(|v| v.as_bool()) == Some(true)
                && privacy.get("pull").and_then(|v| v.as_str()) == Some("up"))
        {
            return Board::NotV1("the lamp's pins file names a slide that is not v1's".into());
        }
    }
    match usb {
        None => Board::Unknown("the board's USB devices could not be listed".into()),
        Some(usb) if has(usb, V1_SPEAKER) => Board::V1,
        Some(_) => Board::Unknown("v1's speaker (C-Media 0d8c:0014) is not seen yet".into()),
    }
}

/// The lamp's own USB devices' IDs, `None` if they could not be listed.
pub fn usb_ids(root: &std::path::Path) -> Option<Vec<(String, String)>> {
    let mut ids = Vec::new();
    for entry in std::fs::read_dir(root).ok()? {
        let path = entry.ok()?.path();
        let read = |name: &str| std::fs::read_to_string(path.join(name)).ok();
        if let (Some(vendor), Some(product)) = (read("idVendor"), read("idProduct")) {
            ids.push((vendor.trim().to_lowercase(), product.trim().to_lowercase()));
        }
    }
    Some(ids)
}

/// The lamp's own pins file's text: `Ok(None)` when there is none.
pub fn pins_text(path: &std::path::Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("the lamp's pins file could not be read".into()),
    }
}

/// The board on this lamp now, from its own files. A pins file that could
/// not be read is not yet known.
pub fn on_this_lamp() -> Board {
    let pins = match pins_text(std::path::Path::new(PINS)) {
        Ok(pins) => pins,
        Err(why) => return Board::Unknown(why),
    };
    let usb = usb_ids(std::path::Path::new(USB_DEVICES));
    board(pins.as_deref(), usb.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usb(ids: &[(&str, &str)]) -> Vec<(String, String)> {
        ids.iter()
            .map(|(v, p)| (v.to_string(), p.to_string()))
            .collect()
    }
    const V1_PINS: &str = include_str!("../../../deploy/product/settings/controls-pins.json");
    const V2_PINS: &str = r#"{"chip":"/dev/gpiochip0","buttons":[],"head_pads":[{"name":"head-two","line":98,"active_low":true,"pull":"up"}],"every_ms":10,"privacy":{"chip":"/dev/gpiochip1","line":9,"active_low":false,"pull":"up"}}"#;
    const V2_PINS_NO_SLIDE: &str = r#"{"chip":"/dev/gpiochip0","buttons":[],"head_pads":[{"name":"head-two","line":98,"active_low":true,"pull":"up"}],"every_ms":10}"#;

    #[test]
    fn a_v1_lamp_reads_its_slide_as_before() {
        let v1 = usb(&[V1_SPEAKER, ("1d6b", "0002")]);
        assert_eq!(board(Some(V1_PINS), Some(&v1)), Board::V1);
        assert_eq!(board(None, Some(&v1)), Board::V1);
        assert_eq!(
            board(
                Some(r#"{"chip":"/dev/gpiochip0","buttons":[],"head_pads":[],"every_ms":5}"#),
                Some(&v1)
            ),
            Board::V1
        );
    }

    #[test]
    fn a_hat_v2_lamp_is_refused_by_its_pins_file_or_its_board() {
        let v1 = usb(&[V1_SPEAKER]);
        let v2 = usb(&[("2886", "0019")]);
        assert!(matches!(board(Some(V2_PINS), Some(&v1)), Board::NotV1(_)));
        assert!(matches!(board(Some(V2_PINS), None), Board::NotV1(_)));
        for pins in [Some(V2_PINS), Some(V2_PINS_NO_SLIDE), Some(V1_PINS), None] {
            assert!(matches!(board(pins, Some(&v2)), Board::NotV1(_)));
        }
    }

    /// The board is v1 only on positive evidence: with neither speaker seen
    /// yet (a v2 lamp's ReSpeaker not enumerated, no pins file), or the USB
    /// devices not listed, it is not yet known, never v1.
    #[test]
    fn a_board_not_positively_v1_is_not_yet_known_never_v1() {
        let neither = usb(&[("1d6b", "0002")]);
        for pins in [None, Some(V1_PINS), Some(V2_PINS_NO_SLIDE)] {
            assert!(matches!(board(pins, Some(&neither)), Board::Unknown(_)));
            assert!(matches!(board(pins, Some(&[])), Board::Unknown(_)));
            assert!(matches!(board(pins, None), Board::Unknown(_)));
        }
        // Once v1's speaker is seen, it is v1; once v2's, not.
        assert_eq!(
            board(None, Some(&usb(&[("1d6b", "0002"), V1_SPEAKER]))),
            Board::V1
        );
        assert!(matches!(
            board(None, Some(&usb(&[V1_SPEAKER, HAT_V2_SPEAKER]))),
            Board::NotV1(_)
        ));
    }

    #[test]
    fn any_slide_but_v1s_and_a_broken_file_are_refused() {
        let v1 = usb(&[V1_SPEAKER]);
        for privacy in [
            r#"{"chip":"/dev/gpiochip1","line":9,"active_low":true,"pull":"down"}"#,
            r#"{"chip":"/dev/gpiochip1","line":10,"active_low":true,"pull":"up"}"#,
            r#"{"chip":"/dev/gpiochip0","line":9,"active_low":true,"pull":"up"}"#,
            r#"{"chip":"/dev/gpiochip1","line":9}"#,
        ] {
            let pins = format!(
                r#"{{"chip":"/dev/gpiochip0","buttons":[],"head_pads":[],"every_ms":5,"privacy":{privacy}}}"#
            );
            assert!(
                matches!(board(Some(&pins), Some(&v1)), Board::NotV1(_)),
                "{privacy}"
            );
        }
        assert!(matches!(board(Some("{"), Some(&v1)), Board::NotV1(_)));
    }

    #[test]
    fn usb_ids_and_the_pins_file_are_read_from_the_lamps_own_places() {
        let root = std::env::temp_dir().join(format!("slide-wiring-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (name, ids) in [
            ("1-1", Some(("2886\n", "0019\n"))),
            ("usb1", Some(("1D6B\n", "0002\n"))),
            ("1-0:1.0", None),
        ] {
            let dir = root.join("devices").join(name);
            std::fs::create_dir_all(&dir).unwrap();
            if let Some((vendor, product)) = ids {
                std::fs::write(dir.join("idVendor"), vendor).unwrap();
                std::fs::write(dir.join("idProduct"), product).unwrap();
            }
        }
        let mut ids = usb_ids(&root.join("devices")).unwrap();
        ids.sort();
        assert_eq!(ids, usb(&[("1d6b", "0002"), ("2886", "0019")]));
        assert_eq!(usb_ids(&root.join("none")), None);
        assert_eq!(pins_text(&root.join("none.json")).unwrap(), None);
        std::fs::write(root.join("pins.json"), V1_PINS).unwrap();
        assert_eq!(
            pins_text(&root.join("pins.json")).unwrap().as_deref(),
            Some(V1_PINS)
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
