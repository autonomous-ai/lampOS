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

/// `npu/infer`: an app's `pose` (its JPEG attached) and `status`, asked by
/// pai-control alone, after its camera grant, local-only and privacy checks
/// (`docs/npu.md`, "Ops and answers").
pub struct NpuInfer;

impl NpuInfer {
    pub const NAME: &'static str = "npu/infer";
    pub const STEM: &'static str = "pai_msgs/NpuInfer";
    pub const CALLERS: &'static [Writer] = &[Writer::new("pai-control.service", "pai")];
}

/// `npu/faces`: the eyes' look on the NPU, `faces`, `mesh` and `print`
/// (their picture, crop or aligned face attached; the raw tensors back
/// attached), asked by pai-eyes alone and answered on a thread no
/// Light-ASD run holds up (`docs/npu.md`, "faces").
pub struct NpuFaces;

impl NpuFaces {
    pub const NAME: &'static str = "npu/faces";
    pub const STEM: &'static str = "pai_msgs/NpuFaces";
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
