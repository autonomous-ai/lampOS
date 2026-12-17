//! pai-npu's private calls on the bus (#10152, "100% of vision data over
//! bus topics"): an ask of the NPU and its answer as a private call
//! (`docs/bus.md`, "Private calls"), its picture an attachment
//! (`docs/bus.md`, "Attachments"), never a picture inside a message. Each
//! names the one unit that may ask it, and every caller takes answers only
//! from pai-npu's own unit ([`NPU_SERVER`]), as the kernel names each
//! sender. Each call's `STEM` names its two types, `<STEM>Request` and
//! `<STEM>Reply`, as the bus's services make them. Only `npu/app` is here
//! so far; the eyes' `npu/faces` is still public, as released builds
//! declare it.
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
