//! Whether the voice's own slide reader (`physical_privacy`) may read the
//! privacy line (#9865). It reads v1's slide only: active-low chip 1 line 9,
//! pulled up. On any other wiring, as the lamp's own pins file or its board
//! says, it opens no line and reports muted, so the voice stays muted until
//! lamp-controls owns the slide (`LAMP_PRIVACY_CONTROLS=on`), which reads it
//! as the factory wrote it. The slide is never read with the wrong polarity.

/// The lamp's own pins file, as the factory and the updater keep it.
pub const PINS: &str = "/etc/lampOS/controls/controls-pins.json";

/// Where the board's USB devices are listed.
pub const USB_DEVICES: &str = "/sys/bus/usb/devices";

/// HAT v2's speaker, a ReSpeaker Lite: on a lamp with it the slide is not
/// v1's (#9865, "How to tell a v2 lamp").
pub const HAT_V2_SPEAKER: (&str, &str) = ("2886", "0019");

/// Whether the voice's own reader may read v1's slide.
///
/// `pins` is the lamp's own pins file's text, `None` when there is none (a
/// v1 lamp from before the factory wrote one). `usb` is the board's USB
/// devices' vendor and product IDs, `None` when they could not be listed.
pub fn v1_slide(pins: Option<&str>, usb: Option<&[(String, String)]>) -> Result<(), String> {
    let usb = usb.ok_or("the board's USB devices could not be listed")?;
    if usb
        .iter()
        .any(|(vendor, product)| (vendor.as_str(), product.as_str()) == HAT_V2_SPEAKER)
    {
        return Err("a HAT v2 board (ReSpeaker Lite 2886:0019): its slide is not v1's".into());
    }
    let Some(text) = pins else { return Ok(()) };
    let file: serde_json::Value = serde_json::from_str(text)
        .map_err(|_| "the lamp's pins file does not parse".to_string())?;
    match file.get("privacy") {
        None => Ok(()),
        Some(privacy)
            if privacy.get("chip").and_then(|v| v.as_str()) == Some("/dev/gpiochip1")
                && privacy.get("line").and_then(|v| v.as_u64()) == Some(9)
                && privacy.get("active_low").and_then(|v| v.as_bool()) == Some(true)
                && privacy.get("pull").and_then(|v| v.as_str()) == Some("up") =>
        {
            Ok(())
        }
        Some(_) => Err("the lamp's pins file names a slide that is not v1's".into()),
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

/// The decision on this lamp, from its own files.
pub fn on_this_lamp() -> Result<(), String> {
    let pins = pins_text(std::path::Path::new(PINS))?;
    let usb = usb_ids(std::path::Path::new(USB_DEVICES));
    v1_slide(pins.as_deref(), usb.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usb(ids: &[(&str, &str)]) -> Vec<(String, String)> {
        ids.iter()
            .map(|(v, p)| (v.to_string(), p.to_string()))
            .collect()
    }
    const V1_SPEAKER: (&str, &str) = ("0d8c", "0014");
    const V1_PINS: &str = include_str!("../../../deploy/product/settings/controls-pins.json");
    const V2_PINS: &str = r#"{"chip":"/dev/gpiochip0","buttons":[],"head_pads":[{"name":"head-two","line":98,"active_low":true,"pull":"up"}],"every_ms":10,"privacy":{"chip":"/dev/gpiochip1","line":9,"active_low":false,"pull":"up"}}"#;
    const V2_PINS_NO_SLIDE: &str = r#"{"chip":"/dev/gpiochip0","buttons":[],"head_pads":[{"name":"head-two","line":98,"active_low":true,"pull":"up"}],"every_ms":10}"#;

    #[test]
    fn a_v1_lamp_reads_its_slide_as_before() {
        let v1 = usb(&[V1_SPEAKER, ("1d6b", "0002")]);
        v1_slide(Some(V1_PINS), Some(&v1)).unwrap();
        v1_slide(None, Some(&v1)).unwrap();
        v1_slide(
            Some(r#"{"chip":"/dev/gpiochip0","buttons":[],"head_pads":[],"every_ms":5}"#),
            Some(&v1),
        )
        .unwrap();
    }

    #[test]
    fn a_hat_v2_lamp_is_refused_by_its_pins_file_or_its_board() {
        let v1 = usb(&[V1_SPEAKER]);
        let v2 = usb(&[("2886", "0019")]);
        // The factory's v2 privacy section, on any board.
        assert!(v1_slide(Some(V2_PINS), Some(&v1)).is_err());
        // v2's board, whatever the file says, a v1 section included.
        for pins in [Some(V2_PINS), Some(V2_PINS_NO_SLIDE), Some(V1_PINS), None] {
            assert!(v1_slide(pins, Some(&v2)).is_err());
        }
    }

    #[test]
    fn any_slide_but_v1s_and_anything_unknown_is_refused() {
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
            assert!(v1_slide(Some(&pins), Some(&v1)).is_err(), "{privacy}");
        }
        assert!(v1_slide(Some("{"), Some(&v1)).is_err());
        assert!(v1_slide(Some(V1_PINS), None).is_err());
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
