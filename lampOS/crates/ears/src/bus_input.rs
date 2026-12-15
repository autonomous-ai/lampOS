//! The room microphone read off the bus: `--device bus:mic1`, for a developer's computer beside
//! `lamp-sim --microphone`, which publishes the host's microphone on `mic1/audio` as
//! `lamp_msgs::Audio` (20 ms, 320 samples, 16 kHz mono S16LE). Off unless asked for and in no
//! product unit. It is a [`Capture`], so the privacy owner above it (the lease, the classes, the
//! body sounds, `ears/level`, `ears/sudden`) is the lamp's own and does not know the sound came
//! off the bus. Nothing is waited on and nothing is kept: sound the owner has not read for a second
//! is dropped, oldest first. It writes nothing to disk.
use crate::privacy::Capture;
use lamp_bus::{Bus, Subscriber};
use lamp_msgs::Audio;
use std::{collections::VecDeque, io, time::Duration};

/// The device name that selects it.
pub const DEVICE: &str = "bus:mic1";
const TOPIC: &str = "mic1/audio";
const NAME: &str = "ears_bus_input";
/// The most sound held for a slow reader: a second at 16 kHz.
const HELD_MAX: usize = 16_000;

/// Whether `device` is the bus's microphone.
pub fn is_bus_device(device: &str) -> bool {
    device == DEVICE
}

/// The bus microphone with raw export on would publish its own input back onto the topic it reads (a loop) and make this
/// program a raw-sound publisher: refused, as lamp-voice refuses `bus:mic1` with `LAMP_BUS_AUDIO=on`. `audio` is the
/// variable's value, and only the exact `on` selects export (`pcm::export_enabled`).
pub fn refuse_with_export(device: &str, audio: Option<&str>) -> io::Result<()> {
    if is_bus_device(device) && audio == Some("on") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "--device bus:mic1 reads mic1/audio, which LAMP_BUS_AUDIO=on would publish too: leave LAMP_BUS_AUDIO off",
        ));
    }
    Ok(())
}

pub struct BusInput {
    sound: Subscriber,
    held: VecDeque<i16>,
    said_malformed: bool,
}

impl BusInput {
    /// Reading `mic1/audio` of `bus`.
    pub fn on(bus: &Bus) -> io::Result<Self> {
        Ok(Self {
            sound: bus.subscribe_typed(TOPIC, NAME, Audio::TYPE)?,
            held: VecDeque::new(),
            said_malformed: false,
        })
    }

    /// Takes in every block the bus has now, none waited for.
    fn take_in(&mut self) -> io::Result<()> {
        while let Some(message) = self.sound.recv(Duration::ZERO)? {
            let usable = Audio::split(&message.payload)
                .ok()
                .filter(|(header, bytes)| {
                    header.sample_rate == 16_000
                        && header.channels == 1
                        && header.sample_format == Audio::S16LE
                        && bytes.len() % 2 == 0
                });
            let Some((_, bytes)) = usable else {
                if !self.said_malformed {
                    self.said_malformed = true;
                    eprintln!(
                        "lamp-ears: bus mic1: dropped a block that is not mono 16 kHz S16LE (further ones not logged)"
                    );
                }
                continue;
            };
            self.held.extend(
                bytes
                    .chunks_exact(2)
                    .map(|pair| i16::from_le_bytes([pair[0], pair[1]])),
            );
            if self.held.len() > HELD_MAX {
                let extra = self.held.len() - HELD_MAX;
                self.held.drain(..extra);
            }
        }
        Ok(())
    }
}

impl Capture for BusInput {
    /// What is there, up to `samples.len()`; none yet is `Ok(0)`, as a microphone with no block ready.
    fn read(&mut self, samples: &mut [i16]) -> io::Result<usize> {
        self.take_in()?;
        let count = samples.len().min(self.held.len());
        for (target, sample) in samples.iter_mut().zip(self.held.drain(..count)) {
            *target = sample;
        }
        Ok(count)
    }

    fn discard(&mut self) -> io::Result<()> {
        self.held.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(first: i16) -> Vec<u8> {
        let samples: Vec<u8> = (0..320i16)
            .flat_map(|k| (first + k).to_le_bytes())
            .collect();
        Audio {
            sample_rate: 16_000,
            channels: 1,
            sample_format: Audio::S16LE.to_owned(),
            sequence: 0,
        }
        .block(&samples)
        .unwrap()
    }

    fn read_some(input: &mut BusInput, into: &mut [i16]) -> usize {
        for _ in 0..200 {
            let count = input.read(into).unwrap();
            if count > 0 {
                return count;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        0
    }

    #[test]
    fn a_block_is_read_in_order_nothing_waited_for_and_old_sound_dropped_past_a_second() {
        let root = std::path::PathBuf::from(format!("/tmp/lbi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bus = Bus::new(&root).unwrap();
        let mut publisher = bus
            .publisher_declared(TOPIC, &Audio::declaration(), "sim")
            .unwrap();
        let mut input = BusInput::on(&bus).unwrap();
        let mut into = [0i16; 320];
        assert_eq!(input.read(&mut into).unwrap(), 0, "nothing yet, no wait");
        publisher
            .publish_bytes(lamp_ipc::monotonic_us(), Audio::ENCODING, &block(100))
            .unwrap();
        assert_eq!(read_some(&mut input, &mut into), 320);
        assert_eq!((into[0], into[319]), (100, 419));
        assert_eq!(input.read(&mut into).unwrap(), 0);
        // A second and a half is more than it holds: the oldest goes.
        for k in 0..75i16 {
            publisher
                .publish_bytes(lamp_ipc::monotonic_us(), Audio::ENCODING, &block(k))
                .unwrap();
        }
        let mut seen = 0;
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(5));
            input.take_in().unwrap();
            seen = input.held.len();
            if seen >= HELD_MAX {
                break;
            }
        }
        assert!(seen <= HELD_MAX, "{seen}");
        input.discard().unwrap();
        assert_eq!(input.read(&mut into).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_bus_microphone_is_refused_with_raw_export_on_and_only_then() {
        let refused = refuse_with_export("bus:mic1", Some("on")).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidInput);
        assert!(refused.to_string().contains("LAMP_BUS_AUDIO"), "{refused}");
        for ok in [None, Some(""), Some("off"), Some("ON")] {
            assert!(refuse_with_export("bus:mic1", ok).is_ok(), "{ok:?}");
        }
        // A lamp's own microphone with export on is the product's own (export_enabled judges it).
        assert!(refuse_with_export("plug:device_micro1", Some("on")).is_ok());
    }

    #[test]
    fn only_the_bus_microphone_names_it() {
        assert!(is_bus_device("bus:mic1"));
        for other in ["bus:mic2", "plug:device_micro1", "", "bus:"] {
            assert!(!is_bus_device(other), "{other}");
        }
    }
}
