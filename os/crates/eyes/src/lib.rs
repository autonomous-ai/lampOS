//! The lamp's eyes: where a face is in what its camera sees.
//!
//! [`picture`] turns a camera frame into what the detector takes, [`faces`]
//! runs the detector and makes its outputs into boxes, and [`sight`] picks
//! the one face the lamp should look at and says where it is. `pai-eyes`
//! (`src/main.rs`) owns the camera and sends that to the body. The one file
//! it keeps a frame in for other programs is `camera/image`'s (below, with
//! [`kept`]); the sight file it kept for the voice is gone (#10152). With
//! `PAI_BUS=on`, [`bus_out`] publishes
//! the faces in view on the lamp's bus: boxes and whether each is turned to
//! the lamp, never a picture. [`who`] says whose face it is, for the people
//! who asked the lamp to remember them, and nobody else; [`who_callers`]
//! says which part may ask it what, as the kernel names the caller. With
//! `--full-look`, [`full_look`] keeps the camera's stream at that larger
//! size (`camera/image`'s frame, take a look's picture); the eyes make no
//! still of their own (#10152). [`permit`] says
//! whether the camera may be open. With
//! `PAI_PRESENCE=on`, [`away`] says whether anyone is at the lamp, from the
//! faces and the voice's lines, on `room/presence` (#1677).
//! [`answered`] picks the face seen asking as an
//! answer begins, for the body to turn to while it lasts (#1810). With the
//! bus on (always, no switch of its own), [`camera_image`] keeps the camera's newest
//! frame in a file the `lampos` group may read and says it on
//! `camera/image`, where subscribers can find it (#9416). [`visits`] says
//! whether visits are counted (`humans/familiar`, #1670): the owner's
//! opt-in on `seen/opt_in`, from `pai-seen` alone. With
//! `PAI_EYES_NPU=shadow` or `on`, [`npu`] sends each look's 320x256
//! picture to pai-npu's `faces` socket for YuNet on the NPU, kept by
//! neither side past the ask (#8964). With `PAI_EYES_SPEECH_OWN=on`,
//! [`own_speech`] hears for itself, from `mic2/audio`, whether someone is
//! talking, for the speaking read's line in place of `voice/heard` (#9157).
//! With the NPU's mesh on and `,gaze`, [`gaze`] reads whether the largest
//! face looks at the lamp, from the mesh's points on the frame's own crop and
//! the gaze model's patch, on [`gaze_worker`]'s thread after each look, and
//! the bus says it as that face's `looking`.
//! With the NPU, [`hands_look`] finds the hands of a person near the lamp
//! (pai-npu's `palm` and `hand` on the same socket, [`hands`]: crops cut
//! from the look's frame, kept by neither side past the ask) and
//! [`gestures`] judges a raised hand from them, said on `humans/gestures`;
//! never a picture.
pub mod activity;
pub mod answered;
pub mod asd;
pub mod away;
pub mod blendshapes;
pub mod bodies;
pub mod bus_out;
pub mod camera_helper;
pub mod camera_image;
pub mod dark;
pub mod doing_now;
pub mod expression;
pub mod face_repair;
pub mod faces;
pub mod facing;
pub mod friend;
pub mod full_look;
pub mod gaze;
pub mod gaze_worker;
pub mod gestures;
pub mod hands;
pub mod hands_look;
pub mod identity;
pub mod kept;
pub mod latest;
pub mod look_decode;
pub mod mesh;
pub mod npu;
pub mod own_speech;
pub mod pace;
pub mod permit;
pub mod photo;
pub mod picture;
pub mod read_rt;
pub mod record;
pub mod reopen;
pub mod repair_writer;
pub mod required_face;
pub mod seems;
pub mod seems_log;
pub mod services;
pub mod sight;
pub mod sitting;
pub mod speaking;
pub mod visits;
pub mod who;
pub mod who_callers;

/// The camera's one capture rate, whoever reads its frames (#10152): the
/// eyes, Light-ASD and `camera/image` alike. Every other program on the lamp
/// takes its frames from `camera/image` (pai-control's fast stream since
/// the eyes' frames socket went).
pub const CAMERA_FPS: u32 = 25;
/// Buffers queued at that rate: a frame every 40 ms with room for a slow
/// look.
pub const CAMERA_BUFFERS: u8 = 4;
