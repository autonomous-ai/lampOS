//! Voice's short capture lease. Controls observations never grant permission.
use crate::{ClockStamp, Invalid};
use lamp_bus::{Declaration, Kind, Message};
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const MICROPHONE_PRIVACY_FRESH_US: u64 = 50_000;

/// Permission for an independent capture owner, renewed only by Voice while
/// both its controller and the original physical observation remain valid
/// (on a lamp with no slide, the Controls publication saying so).
/// Expiry is on the named kernel boot's CLOCK_MONOTONIC, not wall time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MicrophonePrivacy {
    pub stamp: ClockStamp,
    /// The Bus publisher's sixteen-hex-character boot, not the controller boot.
    pub session_id: String,
    /// The private IPC controller's 32-hex-character boot.
    pub controller_boot: String,
    pub microphone_generation: u64,
    /// Original switch acquisition; zero when physical state is unknown.
    pub observed_us: u64,
    pub expires_at_us: u64,
    pub permitted: bool,
    /// Unknown is neither permission nor evidence of a deliberate user mute.
    pub physical_muted: Option<bool>,
    /// A lamp with no slide (`LAMP_PRIVACY_CONTROLS=no-slide`): Controls said
    /// so, `observed_us` is that Controls publication, and `physical_muted`
    /// stays unknown. Only Voice's controller (its software mute) closes it.
    /// Absent, and so left out, on a slide lamp, whose lease is byte for
    /// byte as before. An Ears built before this field ignores it and finds
    /// a no-slide lease invalid (a permit with unknown physical state, or an
    /// acquisition with no level), so it stays closed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_slide: bool,
}

impl MicrophonePrivacy {
    pub const TYPE: &str = "lamp_msgs/MicrophonePrivacy";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "voice/privacy";

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Duration::from_millis(10))
            .lasting(Duration::from_millis(50))
    }

    pub fn check(&self) -> Result<(), Invalid> {
        self.stamp.check()?;
        let hex = |text: &str, length| {
            text.len() == length && text.bytes().all(|byte| byte.is_ascii_hexdigit())
        };
        if !hex(&self.session_id, 16)
            || !hex(&self.controller_boot, 32)
            || self.controller_boot.bytes().all(|byte| byte == b'0')
            || self.stamp.sequence == 0
            || self.microphone_generation == 0
            || self.expires_at_us <= self.stamp.at_us
            || self.expires_at_us - self.stamp.at_us > MICROPHONE_PRIVACY_FRESH_US
            // A permit needs a switch read open, or a lamp with no slide,
            // whose physical state is never inferred.
            || (self.permitted
                && self.physical_muted != Some(false)
                && !(self.no_slide && self.physical_muted.is_none()))
            || (self.no_slide && self.physical_muted.is_some())
        {
            return Err(Invalid("invalid microphone privacy lease".into()));
        }
        // A switch reading, or on a lamp with no slide the Controls
        // publication that said so, is fenced the same way.
        if self.physical_muted.is_some() || self.no_slide {
            if self.observed_us == 0
                || self.observed_us > self.stamp.at_us
                || self.stamp.at_us - self.observed_us >= MICROPHONE_PRIVACY_FRESH_US
                || self.expires_at_us.saturating_sub(self.observed_us) > MICROPHONE_PRIVACY_FRESH_US
            {
                return Err(Invalid(
                    "privacy lease outlives its switch acquisition".into(),
                ));
            }
        } else if self.observed_us != 0 {
            return Err(Invalid("unknown privacy has no acquisition".into()));
        }
        Ok(())
    }

    pub fn fresh_at(&self, clock_id: &str, now_us: u64) -> bool {
        self.check().is_ok()
            && self.stamp.clock_id == clock_id
            && self.stamp.at_us <= now_us
            && now_us < self.expires_at_us
    }

    /// Validate the complete typed envelope without doing I/O. Consumers must
    /// additionally fence gaps, publisher changes, sequence/time regressions
    /// and queue loss before accepting permission from this value.
    pub fn from_message(
        message: &Message,
        clock_id: &str,
        now_us: u64,
        now_unix_ms: u64,
    ) -> Result<Self, Invalid> {
        let header = &message.header;
        if header.topic != Self::TOPIC
            || header.source != "voice"
            || header.type_name.as_deref() != Some(Self::TYPE)
            || header.kind != Kind::Latest
            || header.enc != lamp_bus::JSON
            || header.seq == 0
            || header.expires_ms != Some(50)
            || message.expired
            || header.expired_at(now_unix_ms)
            || header.at_unix_ms > now_unix_ms.saturating_add(lamp_bus::EXPIRY_GRACE_MS)
        {
            return Err(Invalid("invalid microphone privacy envelope".into()));
        }
        let value: Self = message
            .parse()
            .map_err(|error| Invalid(error.to_string()))?;
        if value.session_id != header.boot
            || value.stamp.at_us != header.at_us
            || value.stamp.sequence != header.seq
            || !value.fresh_at(clock_id, now_us)
        {
            return Err(Invalid(
                "stale, foreign or mismatched microphone privacy".into(),
            ));
        }
        Ok(value)
    }
}

/// Whether the camera may be open: the voice's grant to the eyes
/// (`voice/camera_permit`, #10152; until then the datagrams on the eyes'
/// `permit.sock`). The voice says `allowed` every 0.5 s while the microphone
/// is permitted, and `allowed: false` once, at once, when it is not; the
/// eyes close the camera on a no, or when no yes has come for 1.5 s. After a
/// no it may ask the eyes for a receipt of that close (`close_receipt`, its
/// token, #1802), which the eyes say on `eyes/camera_closed` once the camera
/// is shut. Carries nothing of a person.
///
/// It is the camera's gate, so its writer is checked: the eyes take it only
/// from [`CameraPermit::WRITERS`], as the kernel names each message's sender
/// (`lamp_bus::Bus::subscribe_from`), and never from the kept file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CameraPermit {
    /// Yes, the camera may be open now; no, it must close now.
    pub allowed: bool,
    /// With a no: the voice's token for this close, for the eyes' receipt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close_receipt: Option<u64>,
}

impl CameraPermit {
    pub const TYPE: &str = "lamp_msgs/CameraPermit";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "voice/camera_permit";
    /// A yes is said this often while it holds.
    pub const PERIOD: Duration = Duration::from_millis(500);
    /// A yes older than this has run out: the eyes close the camera.
    pub const LIFESPAN: Duration = Duration::from_millis(1_500);
    /// The one unit the eyes take it from: the voice's service run as root
    /// (`deploy/product/lamp-voice.service`), as the permit socket's caller
    /// check had it (#10556). Root in another unit, a part run as `lampos`,
    /// a login shell and the voice's name in a login user's own units are
    /// refused.
    pub const WRITERS: &'static [lamp_bus::Writer] =
        &[lamp_bus::Writer::new("lamp-voice.service", "root")];

    /// Kept, said twice a second while it holds, and good for 1.5 s: the
    /// eyes read only its datagrams, never the kept file, which any group
    /// member could write.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Self::PERIOD)
            .lasting(Self::LIFESPAN)
    }
}

/// The eyes' receipt that the camera was closed for one close the voice
/// asked about (`close_receipt` on `voice/camera_permit`, #1802): sent
/// once the camera is shut, never while it is open. `released` says that
/// the last stop of the capture device returned without a fault (STREAMOFF,
/// buffers freed, file closed); a camera never opened since start is
/// released. It is the process's own release, not the sensor's power.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraClosed {
    /// The voice's token for the close, as asked.
    pub close: u64,
    pub released: bool,
}

impl CameraClosed {
    pub const TYPE: &str = "lamp_msgs/CameraClosed";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "eyes/camera_closed";

    /// Kept: the voice reads it when the switch opens again, after a wait
    /// with no voice cycle running to listen.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
    }
}

/// Kept separate from the original topic catalogue so the disabled runtime
/// creates no new topics or declarations.
pub fn privacy_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (MicrophonePrivacy::TOPIC, MicrophonePrivacy::declaration()),
        (CameraClosed::TOPIC, CameraClosed::declaration()),
        (CameraPermit::TOPIC, CameraPermit::declaration()),
    ]
}
