//! One startup HAT decision, before any hand GPIO is acquired (#9865).
//! Positive v2 evidence wins; missing evidence never enables reset.
use crate::{engine::Config, pins::PinsConfig, touch_pins::TouchPinsConfig};
use serde::Serialize;
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

const USB_ENTRIES: usize = 512;
const USB_ROOT: &str = "/sys/bus/usb/devices";
pub const PL4_CHIP: &str = "/dev/gpiochip1";
pub const PL4_LINE: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Board {
    V1,
    V2,
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Usb {
    pub respeaker_lite: bool,
    pub c_media: bool,
    pub complete: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Pl4 {
    WiredLow,
    WiredHigh,
    Floating,
    Inconsistent,
    Unavailable,
}
impl Pl4 {
    pub fn from_biases(read: io::Result<(bool, bool)>) -> Self {
        match read {
            Ok((false, false)) => Self::WiredLow,
            Ok((true, true)) => Self::WiredHigh,
            Ok((false, true)) => Self::Floating,
            Ok((true, false)) => Self::Inconsistent,
            Err(_) => Self::Unavailable,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Detection {
    pub board: Board,
    pub usb: Usb,
    pub pl4: Pl4,
}
impl Detection {
    pub fn from_signals(usb: Usb, pl4: Pl4) -> Self {
        let board = if usb.respeaker_lite || matches!(pl4, Pl4::WiredLow | Pl4::WiredHigh) {
            Board::V2
        } else if usb.complete && usb.c_media && pl4 == Pl4::Floating {
            Board::V1
        } else {
            Board::Unknown
        };
        Self { board, usb, pl4 }
    }

    /// Called once per hardware command, before acquisition. There is no retry,
    /// environment override or later hotplug transition to an armed reset.
    pub fn system() -> Self {
        #[cfg(target_os = "linux")]
        let pl4 = Pl4::from_biases(crate::pins::GpioLines::probe(PL4_CHIP, PL4_LINE));
        #[cfg(not(target_os = "linux"))]
        let pl4 = Pl4::Unavailable;
        Self::from_signals(usb_at(Path::new(USB_ROOT)), pl4)
    }
}

fn usb_id(path: &Path) -> io::Result<u16> {
    let mut value = String::new();
    fs::File::open(path)?.take(17).read_to_string(&mut value)?;
    if value.len() > 16 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "USB id exceeds bound",
        ));
    }
    let value = value.trim();
    if value.len() != 4 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid USB id"));
    }
    u16::from_str_radix(value, 16).map_err(io::Error::other)
}

/// Reads sysfs identities, never device names or ALSA card numbering. Interface
/// entries have neither ID file; unreadable/partial scans cannot prove v1.
pub fn usb_at(root: &Path) -> Usb {
    let Ok(entries) = fs::read_dir(root) else {
        return Usb::default();
    };
    let mut usb = Usb {
        complete: true,
        ..Usb::default()
    };
    for (index, entry) in entries.enumerate() {
        if index == USB_ENTRIES {
            usb.complete = false;
            break;
        }
        let Ok(entry) = entry else {
            usb.complete = false;
            continue;
        };
        let vendor = usb_id(&entry.path().join("idVendor"));
        let product = usb_id(&entry.path().join("idProduct"));
        match (vendor, product) {
            (Ok(0x2886), Ok(0x0019)) => usb.respeaker_lite = true,
            (Ok(0x0d8c), Ok(0x0014)) => usb.c_media = true,
            (Ok(_), Ok(_)) => {}
            (Err(v), Err(p))
                if v.kind() == io::ErrorKind::NotFound
                    && p.kind() == io::ErrorKind::NotFound
                    && entry.file_name().as_encoded_bytes().contains(&b':') => {}
            _ => usb.complete = false,
        }
    }
    usb
}

impl Board {
    /// P1 suppresses the old bank on v2; new v2 inputs belong to part 4.
    /// The v1 branch does not change even an optional field in either value.
    pub fn touch(self, wiring: &mut TouchPinsConfig, config: &mut Config) {
        match self {
            Self::V1 => {}
            Self::Unknown => wiring.reset = None,
            Self::V2 => {
                wiring.reset = None;
                wiring.buttons.clear();
                wiring.head_pads.clear();
                wiring.head_rest = None;
                config.buttons.clear();
                config.head_pads.clear();
            }
        }
    }

    /// Also protect the legacy serve/probe entry points. No GPIO alias in a
    /// caller-supplied file can restore the old bank on a detected v2 board.
    pub fn legacy(self, wiring: &mut PinsConfig, config: &mut Config) {
        match self {
            Self::V1 => return,
            Self::V2 => {
                wiring.buttons.clear();
                wiring.head_pads.clear();
            }
            Self::Unknown => {
                wiring.buttons.retain(|pin| pin.line != 100);
                wiring.head_pads.retain(|pin| pin.line != 100);
            }
        }
        config.buttons = wiring.buttons.iter().map(|pin| pin.name.clone()).collect();
        config.head_pads = wiring
            .head_pads
            .iter()
            .map(|pin| pin.name.clone())
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        input::PinReader,
        pins::{LinePins, Lines, Pin, Pull},
        touch::TouchEngine,
    };
    use lamp_msgs::{TouchEvent, TouchIntent, TouchSource};
    use std::{
        cell::{Cell, RefCell},
        path::PathBuf,
        rc::Rc,
        sync::atomic::{AtomicU64, Ordering},
    };

    fn product() -> (TouchPinsConfig, Config) {
        let wiring = serde_json::from_str(include_str!(
            "../../../deploy/product/settings/controls-pins.json"
        ))
        .unwrap();
        let mut config: Config = serde_json::from_str(include_str!(
            "../../../deploy/product/settings/controls.json"
        ))
        .unwrap();
        config.enabled = true;
        (wiring, config)
    }
    fn c_media() -> Usb {
        Usb {
            c_media: true,
            complete: true,
            ..Usb::default()
        }
    }

    #[test]
    fn either_exact_v2_signal_wins_and_floating_never_means_v2() {
        for pl4 in [
            Pl4::WiredLow,
            Pl4::WiredHigh,
            Pl4::Floating,
            Pl4::Inconsistent,
            Pl4::Unavailable,
        ] {
            assert_eq!(
                Detection::from_signals(
                    Usb {
                        respeaker_lite: true,
                        ..Usb::default()
                    },
                    pl4
                )
                .board,
                Board::V2
            );
            if matches!(pl4, Pl4::WiredLow | Pl4::WiredHigh) {
                assert_eq!(
                    Detection::from_signals(Usb::default(), pl4).board,
                    Board::V2
                );
                assert_eq!(Detection::from_signals(c_media(), pl4).board, Board::V2);
            } else {
                assert_eq!(
                    Detection::from_signals(Usb::default(), pl4).board,
                    Board::Unknown
                );
            }
        }
        assert_eq!(
            Detection::from_signals(c_media(), Pl4::Floating).board,
            Board::V1
        );
        for pl4 in [Pl4::Unavailable, Pl4::Inconsistent] {
            assert_eq!(
                Detection::from_signals(c_media(), pl4).board,
                Board::Unknown
            );
        }
        assert_eq!(
            Detection::from_signals(
                Usb {
                    complete: false,
                    ..c_media()
                },
                Pl4::Floating
            )
            .board,
            Board::Unknown
        );
    }

    #[test]
    fn only_matching_readings_under_both_biases_prove_pl4_wired() {
        for (down, up, expected) in [
            (false, false, Pl4::WiredLow),
            (true, true, Pl4::WiredHigh),
            (false, true, Pl4::Floating),
            (true, false, Pl4::Inconsistent),
        ] {
            assert_eq!(Pl4::from_biases(Ok((down, up))), expected);
        }
        assert_eq!(
            Pl4::from_biases(Err(io::Error::other("busy"))),
            Pl4::Unavailable
        );
    }

    struct UsbTree(PathBuf);
    impl UsbTree {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "hat-usb-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn device(&self, name: &str, vendor: &str, product: &str) {
            let path = self.0.join(name);
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("idVendor"), vendor).unwrap();
            fs::write(path.join("idProduct"), product).unwrap();
        }
    }
    impl Drop for UsbTree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn usb_ids_are_exact_and_partial_scans_cannot_arm_reset() {
        let tree = UsbTree::new();
        tree.device("cmedia", "0D8C\n", "0014\n");
        tree.device("fake-name-ReSpeaker-Lite", "2886\n", "0018\n");
        fs::create_dir(tree.0.join("1-1:1.0")).unwrap();
        assert_eq!(usb_at(&tree.0), c_media());
        fs::create_dir(tree.0.join("not-enumerated-yet")).unwrap();
        assert!(!usb_at(&tree.0).complete);
        tree.device("bad", "2886xxxxxxxxxxxxxxxxxxxxxxxx", "0019");
        assert_eq!(
            Detection::from_signals(usb_at(&tree.0), Pl4::Floating).board,
            Board::Unknown
        );
        tree.device("actual", "2886\n", "0019\n");
        assert_eq!(
            Detection::from_signals(usb_at(&tree.0), Pl4::Unavailable).board,
            Board::V2
        );
        assert!(!usb_at(&tree.0).complete);
        assert!(!usb_at(&tree.0.join("absent")).complete);
    }

    #[test]
    fn absent_usb_at_start_stays_unknown_for_that_run_after_enumeration() {
        let tree = UsbTree::new();
        let decision = Detection::from_signals(usb_at(&tree.0), Pl4::Floating);
        assert_eq!(decision.board, Board::Unknown);
        tree.device("later", "0d8c", "0014");
        assert_eq!(
            Detection::from_signals(usb_at(&tree.0), Pl4::Floating).board,
            Board::V1
        );
        let (mut wiring, mut config) = product();
        decision.board.touch(&mut wiring, &mut config);
        assert!(wiring.reset.is_none());
        let journal = serde_json::to_value(decision).unwrap();
        assert_eq!(journal["board"], "unknown");
        assert_eq!(journal["pl4"], "floating");
    }

    #[test]
    fn v1_is_byte_identical_unknown_only_removes_reset_and_v2_has_no_hand_bank() {
        let (wiring, config) = product();
        for board in [Board::V1, Board::Unknown, Board::V2] {
            let (mut pins, mut cfg) = (wiring.clone(), config.clone());
            board.touch(&mut pins, &mut cfg);
            match board {
                Board::V1 => {
                    assert_eq!(
                        serde_json::to_vec(&pins).unwrap(),
                        serde_json::to_vec(&wiring).unwrap()
                    );
                    assert_eq!(
                        serde_json::to_vec(&cfg).unwrap(),
                        serde_json::to_vec(&config).unwrap()
                    );
                    pins.check(&cfg).unwrap();
                }
                Board::Unknown => {
                    let mut expected = wiring.clone();
                    expected.reset = None;
                    assert_eq!(pins, expected);
                    assert_eq!(cfg, config);
                    pins.check(&cfg).unwrap();
                }
                Board::V2 => {
                    assert!(pins.gpio_config().is_none());
                    assert!(cfg.buttons.is_empty() && cfg.head_pads.is_empty());
                    assert_eq!(pins.privacy, wiring.privacy);
                    assert_eq!(pins.base, wiring.base);
                    assert!(pins.privacy_only(&cfg).unwrap());
                }
            }
        }
    }

    #[test]
    fn legacy_aliases_cannot_restore_the_v2_bank_or_line_344() {
        let mut pins = PinsConfig {
            chip: "/dev/gpiochip0".into(),
            every_ms: 5,
            privacy: None,
            head_pads: vec![],
            buttons: [37, 96, 97, 98, 99, 100, 344]
                .into_iter()
                .map(|line| Pin {
                    name: format!("alias{line}"),
                    line,
                    active_low: true,
                    pull: Pull::Up,
                })
                .collect(),
        };
        let mut cfg = Config {
            buttons: pins.buttons.iter().map(|p| p.name.clone()).collect(),
            ..Config::default()
        };
        let original = pins.clone();
        let original_cfg = cfg.clone();
        Board::V1.legacy(&mut pins, &mut cfg);
        assert_eq!(pins, original);
        assert_eq!(cfg, original_cfg);
        Board::Unknown.legacy(&mut pins, &mut cfg);
        assert!(!pins.buttons.iter().any(|p| p.line == 100));
        Board::V2.legacy(&mut pins, &mut cfg);
        assert!(pins.buttons.is_empty() && pins.head_pads.is_empty());
        assert!(cfg.buttons.is_empty() && cfg.head_pads.is_empty());
    }

    struct Levels {
        primary: Rc<Cell<bool>>,
        reset: Rc<Cell<bool>>,
        reads: Rc<RefCell<Vec<u32>>>,
    }
    impl Lines for Levels {
        fn high(&mut self, line: u32) -> io::Result<bool> {
            self.reads.borrow_mut().push(line);
            Ok(match line {
                99 => !self.primary.get(),
                100 => !self.reset.get(),
                37 | 96 | 97 | 98 => false,
                _ => panic!("unexpected acquisition {line}"),
            })
        }
    }
    fn events(board: Option<Board>) -> (Vec<TouchEvent>, Vec<u32>) {
        let (mut wiring, mut config) = product();
        if let Some(board) = board {
            board.touch(&mut wiring, &mut config);
        }
        let Some((pins, controls)) = wiring.gpio_config() else {
            return (vec![], vec![]);
        };
        let mut engine =
            TouchEngine::new(wiring.check(&config).unwrap(), "boot", "controls").unwrap();
        engine.set_shutdown(true);
        let primary = Rc::new(Cell::new(false));
        let reset = Rc::new(Cell::new(false));
        let reads = Rc::new(RefCell::new(vec![]));
        let mut reader = LinePins::new(
            Levels {
                primary: primary.clone(),
                reset: reset.clone(),
                reads: reads.clone(),
            },
            pins,
            &controls,
            "boot",
            "gpio".into(),
        )
        .unwrap();
        let mut events = vec![];
        for at in (0..=6_300_000).step_by(50_000) {
            primary.set((1_050_000..1_150_000).contains(&at));
            reset.set((1_200_000..6_250_000).contains(&at));
            let observation = reader.read(at).unwrap().unwrap();
            engine
                .ingest_gpio(at, wiring.gpio_sample(observation).unwrap())
                .unwrap();
            events.extend(engine.tick(at).events);
        }
        let read = reads.borrow().clone();
        (events, read)
    }

    #[test]
    fn v1_primary_and_reset_events_still_arrive_unknown_never_acquires_reset() {
        let (before, _) = events(None);
        let (v1, reads) = events(Some(Board::V1));
        assert_eq!(
            serde_json::to_vec(&before).unwrap(),
            serde_json::to_vec(&v1).unwrap()
        );
        assert!(reads.contains(&99) && reads.contains(&100));
        assert!(
            v1.iter()
                .any(|e| e.source == TouchSource::Primary && e.when_quiet == TouchIntent::Stop)
        );
        assert!(
            v1.iter().any(
                |e| e.source == TouchSource::Reset && e.when_quiet == TouchIntent::FactoryReset
            )
        );
        let (unknown, reads) = events(Some(Board::Unknown));
        assert!(!reads.contains(&100));
        assert!(unknown.iter().any(|e| e.source == TouchSource::Primary));
        assert!(
            unknown.iter().all(
                |e| e.source != TouchSource::Reset && e.when_quiet != TouchIntent::FactoryReset
            )
        );
        let (v2, reads) = events(Some(Board::V2));
        assert!(reads.is_empty() && v2.is_empty());
    }
}
