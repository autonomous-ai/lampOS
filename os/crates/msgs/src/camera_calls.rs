//! The eyes' camera helper's private call on the bus (#2892, #10152, "100%
//! of vision data over bus topics"): pai-eyes asks the root helper to
//! re-authorize the camera's USB device on `camera/reauthorize`, a private
//! call (`docs/bus.md`, "Private calls"), in place of the helper's own
//! socket. The helper takes the ask only from pai-eyes' unit
//! ([`CameraReauthorize::CALLERS`]), and the eyes take the answer only from
//! the helper's ([`CameraReauthorize::SERVER`]), as the kernel names each
//! sender. The ask carries nothing the helper reads: the device is the one
//! its own unit names.
use pai_bus::Writer;
use serde::{Deserialize, Serialize};

/// `camera/reauthorize`: re-authorize the camera's USB device, as an unplug
/// and a plug would, at most once a minute (`docs/eyes.md`, "The camera's
/// helper"). The type stem names its two types, `<STEM>Request` and
/// `<STEM>Reply`, as the bus's services make them.
pub struct CameraReauthorize;

impl CameraReauthorize {
    pub const NAME: &'static str = "camera/reauthorize";
    pub const STEM: &'static str = "pai_msgs/CameraReauthorize";
    /// pai-eyes, run as `pai`: the only caller.
    pub const CALLERS: &'static [Writer] = &[Writer::new("pai-eyes.service", "pai")];
    /// The helper's unit, run as root: the only one whose answers the eyes
    /// take, and whose service socket alone they send to
    /// (`Client::new_private_from`).
    pub const SERVER: &'static [Writer] = &[Writer::new("pai-eyes-camera-helper.service", "root")];
}

/// The helper's answer: re-authorized, or why not. Its fields serialize in
/// this order, so the line the eyes say in the journal is the one the
/// helper's socket answered before (`{"reauthorized":false,"why":"too_soon",
/// "ago_s":12}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CameraReauthorized {
    pub reauthorized: bool,
    /// Why not: `too_soon`, `no_device`, `not_the_camera`, `several` or
    /// `error`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// With `too_soon`: how many seconds ago it last did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ago_s: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_keeps_the_helpers_line_and_its_order() {
        let said = |answer: &CameraReauthorized| serde_json::to_string(answer).unwrap();
        let yes = CameraReauthorized {
            reauthorized: true,
            why: None,
            ago_s: None,
        };
        assert_eq!(said(&yes), r#"{"reauthorized":true}"#);
        let soon = CameraReauthorized {
            reauthorized: false,
            why: Some("too_soon".into()),
            ago_s: Some(12),
        };
        assert_eq!(
            said(&soon),
            r#"{"reauthorized":false,"why":"too_soon","ago_s":12}"#
        );
        // Read back from the bus's reply, whatever the order of its keys.
        let back: CameraReauthorized =
            serde_json::from_str(r#"{"ago_s":12,"reauthorized":false,"why":"too_soon"}"#).unwrap();
        assert_eq!(back, soon);
    }
}
