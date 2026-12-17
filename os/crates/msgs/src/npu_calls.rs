//! pai-npu's calls on the bus (#10152, "100% of vision data over bus
//! topics"): each ask of the NPU and its answer is a private call
//! (`docs/bus.md`, "Private calls"), its picture, crop or tensors an
//! attachment (`docs/bus.md`, "Attachments"), never a socket of pai-npu's
//! own and never a picture inside a message. Each names the one unit that
//! may ask it, and every caller takes answers only from pai-npu's own unit
//! ([`NPU_SERVER`]), as the kernel names each sender. Each call's `STEM`
//! names its two types, `<STEM>Request` and `<STEM>Reply`, as the bus's
//! services make them.
use pai_bus::Writer;

/// pai-npu's unit, run as `pai`: the only one whose answers a caller
/// takes (`Client::new_private_from`).
pub const NPU_SERVER: &[Writer] = &[Writer::new("pai-npu.service", "pai")];

/// `npu/app`: an app's `pose` (its JPEG attached) and `status`, asked by
/// pai-control alone, after its camera grant, local-only and privacy checks
/// (`docs/npu.md`, "Ops and answers"). A name of its own, never `npu/infer`:
/// released builds declare `npu/infer` public (#10823), and the bus refuses a
/// public server on a call made private, so a rollback to one would find its
/// `npu/infer` refused and its lamp-npu down until a reboot (lamp-9e5f,
/// 17 Dec). Every private call here takes a name no released build declares.
pub struct NpuApp;

impl NpuApp {
    pub const NAME: &'static str = "npu/app";
    pub const STEM: &'static str = "pai_msgs/NpuApp";
    pub const CALLERS: &'static [Writer] = &[Writer::new("pai-control.service", "pai")];
}

/// `npu/look`: the eyes' look on the NPU, `faces`, `mesh` and `print`
/// (their picture, crop or aligned face attached; the raw tensors back
/// attached), asked by pai-eyes alone and answered on a thread no
/// Light-ASD run holds up (`docs/npu.md`, "faces"); the gaze's `gaze` and
/// `gaze_mesh` too. Never `npu/faces`, which released builds declare public
/// (#10823), for the reason [`NpuApp`] gives.
pub struct NpuLook;

impl NpuLook {
    pub const NAME: &'static str = "npu/look";
    pub const STEM: &'static str = "pai_msgs/NpuLook";
    pub const CALLERS: &'static [Writer] = &[Writer::new("pai-eyes.service", "pai")];
}

/// `npu/asd`: Light-ASD's two encoders, `asd_visual` and `asd_audio`
/// (a second of crops or MFCCs attached; the embeddings back attached),
/// asked by pai-eyes alone, on a thread of their own so a look never waits
/// behind them.
pub struct NpuAsd;

impl NpuAsd {
    pub const NAME: &'static str = "npu/asd";
    pub const STEM: &'static str = "pai_msgs/NpuAsd";
    pub const CALLERS: &'static [Writer] = &[Writer::new("pai-eyes.service", "pai")];
}

/// `npu/body`: the eyes' body (`humans/bodies/tracked`), pai-npu's `pose`
/// on a look's picture fitted into MoveNet's 192 by 192 (attached), asked by
/// pai-eyes alone, on a thread of its own so a look never waits behind it.
pub struct NpuBody;

impl NpuBody {
    pub const NAME: &'static str = "npu/body";
    pub const STEM: &'static str = "pai_msgs/NpuBody";
    pub const CALLERS: &'static [Writer] = &[Writer::new("pai-eyes.service", "pai")];
}
