//! The lamp's eyes: one process that owns the camera, finds a face in what
//! it sees and tells the body where it is. It opens the camera only while
//! the voice service keeps saying it may, and sends nothing but the face's
//! place in the picture. With `--sight-file` it also keeps its newest frame,
//! that one only, in a private file for the voice service, and with
//! `--full-look-file` one still the voice service asked for, in another.
//! With the bus on it keeps the camera's newest frame for any program on
//! the lamp, and says where on `camera/image` (#9416), always: the switch it
//! had is gone.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

const USAGE: &str = "lamp-eyes (--usb VENDOR:PRODUCT@TOPOLOGY [--device ABSOLUTE_PATH] | --usb VENDOR:PRODUCT) --lock-directory PRIVATE_ABSOLUTE_DIRECTORY --model ABSOLUTE_PATH --permit-socket ABSOLUTE_PATH --body-socket ABSOLUTE_PATH [--sight-file ABSOLUTE_PATH] [--recogniser ABSOLUTE_PATH --people ABSOLUTE_PATH --who-socket ABSOLUTE_PATH [--known-file ABSOLUTE_PATH] [--visits on|off]] [--leave-still-faces on|off] [--steady-rate on|off] [--look-on-change on|off [--change-persist on|off] [--glance-log /var/lib/lampos-eyes/glance.log]] [--full-look WIDTHxHEIGHT --full-look-file ABSOLUTE_PATH [--full-look-movement on|off] [--sight-from-look on|off]] [--mouth-model ABSOLUTE_PATH [--mouth-on-heard on|off] [--mouth-runtime ABSOLUTE_PATH]] [--seems ABSOLUTE_PATH] [--seems-blendshapes ABSOLUTE_PATH] [--seems-log ABSOLUTE_PATH] [--photo-dir ABSOLUTE_PATH] [--mouth-diagnostics on|off] [--camera-helper ABSOLUTE_PATH] [--frames-socket ABSOLUTE_PATH] [--record on|off]\n\nOwns the camera at --device (checked against the USB identity given, hex vendor and\nproduct and the port topology, for example 01da:5875@3-1.1.4; without --device, the one\ncamera with those ids at that port, found at each open, never one on another port; with\nVENDOR:PRODUCT alone, the one camera with those ids on any port; none or two refused\nwith a reason) and looks for a face in\nits frames four times a second while there is one and less than twice a second when\nthere is none, with the pinned YuNet model at --model. With --steady-rate on, it looks\ntwice a second while one face has sat still for 3 s (off unless given). With\n--look-on-change on, once no face has been found for 4 s, a frame like the last one the\ndetector ran on is said to hold no face without it, and the detector runs at least every\n3 s (off unless given). With --change-persist on (with --look-on-change on), a cell
counts as changed only if it changed in this glance and the one compared before it, so a
one-glance flicker is not a change and a person costs at most one glance more (off unless
given). With --glance-log /var/lib/lampos-eyes/glance.log (with --look-on-change on;
that path only, the one place a reset wipes), each compared glance is written to that
file, made new each start (0600, in a folder of the owner's only), as one JSON line of
numbers: the rule's verdict, the cells past the bar and, per cell, its change over its
noise and its change in greys after its row's median change; no grey, pixel or picture,
and it stops after 20 minutes or 50 MB. A test flag: no unit lampOS deploys passes it
(off unless given). With --record on, each look's frame is kept as the camera made it,
under /var/lib/lampos-eyes/record/START_UNIX_MS/frames (that place only, the one a reset
wipes; owner-only folders, 0600 files), with one JSON line per look in looks.jsonl: the
faces' boxes and scores, the near face, a recognition check's likeness to each known
person, the path it took and the name held after the look; a writer thread does the disk
work and a frame it cannot take is dropped and counted, never waited for; it stops after
90 minutes or 8 GB. For measuring vision (docs/vision-eval.md); a test flag: no unit
lampOS deploys passes it (off unless given). Each look\nsends one datagram to --body-socket: {\"face\":{\"x\":..,\"y\":..,\"size\":..,\"turned\":..}} or\n{\"face\":null}. The camera is open only while {\"camera\":true} keeps arriving on\n--permit-socket, at least every 1.5 s; {\"camera\":false} closes it at once;\n{\"close_receipt\":N} after it asks for N on eyes/camera_closed (LAMP_BUS=on) once the\ncamera is shut, with whether its last stop released the device. Without\n--sight-file, --full-look-file, LAMP_EYES_CAMERA_IMAGE=on and LAMP_EYES_NPU (below) no frame is written anywhere and none leaves this process. With it the\nnewest frame, and only that one, is kept in that file (mode 0600) while the camera is\nopen and removed when it closes: it is what the voice service shows the model. With\nLAMP_BUS=on the near face's height as a share of the picture's is said on eyes/near after\neach look that finds a face: no picture, only that number. With\n--recogniser (the pinned SFace model), --people and --who-socket, the eyes remember\na face when the voice service asks ({\"remember\":\"NAME\"} on the socket), forget it\n({\"forget\":\"NAME\"}), list the names ({\"list\":true}) and say whose face is at the\nlamp ({\"who\":true}). Only the prints of people who asked are kept, in --people\n(mode 0600); no picture. With --known-file, the name of the one known at the lamp is\nkept fresh in that file while they are there, and `tellable` beside it holds the names\nof those who said yes to being named in Who was here ({\"visits_yes\":\"NAME\"} on the\nsocket, taken only from the face at the lamp now; {\"visits_no\":\"NAME\"} takes it back). With --visits on, each remembered person\nhas one familiarity number, rising once a day they are seen and halving every 14 days,\nwith no date or time of a visit kept, and with LAMP_BUS=on the level of the one at the\nlamp is said on humans/familiar, with no name (off unless given). With --leave-still-faces on, a face at a place\nwhere faces have come from for half an hour, every one small (under 0.14 of the height)\nand faint (scored under 0.8), is not a person: it is left out of what the body is told,\nthe bus and recognition (off unless given). With --full-look and --full-look-file the\ncamera runs at that size, the working frame is kept in --sight-file at 320 across as before, and {\"look_full\":ID} on\n--permit-socket asks for one still: taken once the head has settled\n(body/joint_states on the bus, at most 2 s), at most 1024 across and 64 KiB, or with\n{\"look_full\":ID,\"side\":PIXELS} at most that side across and 184 KiB, marked\nwith the ID in a JPEG comment, kept in --full-look-file for 15 s and removed (off unless given).\nWith --full-look-movement on the head settles on movement only: the camera's aim, the arm's\njoints with the head's, and never a joint's distance to its goal (off unless given).\nWith --sight-from-look on (with --full-look and --sight-file), the sight file's 320-across\nframe is encoded from the look's own decoded picture instead of the full frame being decoded\nand shrunk again (off unless given).\nWith --mouth-model (the pinned Face Mesh V2), the largest face's mouth is read each look\n(with --mouth-diagnostics on, the journal says how open, each look), and with LAMP_EYES_SPEAKING=on that face's speaking reads it\n(off unless given); with LAMP_EYES_SPEAKING_ALL_FACES=on, up to three faces' mouths, largest first,\nwhile the look's meshing stays within 200 ms (off unless set). With --mouth-on-heard on, the mesh runs only while the voice hears a\nline (voice/heard on the bus, from its first words until 2 s after it ends).\nWith LAMP_EYES_SPEAKING_HEARD=on (with LAMP_BUS=on and LAMP_EYES_SPEAKING=on), a face is read\nspeaking only while the voice hears a line, by the look-to-look score or the lips opening and\nshutting; with none heard a `yes` is `no` (off unless set; #9157).\nWith LAMP_EYES_SPEAKING_ONE_FACE=on too, while a line is heard the one face near enough to be at the\nlamp is read speaking (from: heard) when the mesh read judged its window, it is turned 40 deg or\nless and its mouth moved; with two or more, as without it (off unless set; for a quiet room: a TV or a\ncall on speaker is read as that face's; never a remember-speaker anchor; #9157).\nWith LAMP_EYES_SPEECH_OWN=on too, the line is the eyes' own speech spans (Silero VAD on mic2/audio, the pinned\nmodel at /opt/lampOS/eyes/models/silero_vad_16k_op15.onnx or LAMP_EYES_SPEECH_OWN_MODEL) or the voice's own\nspeech parts (voice/activity, each held 0.5 s), in place of voice/heard; without voice/activity, the spans\nalone; the sound is in memory only, a window at a time (off unless set; #9157).\nWith LAMP_EYES_SPEAKING_ASD=on too (with LAMP_EYES_NPU's ,asd and the voice's MFCCs), while a line is heard each\nnear face's lips are read against the sound by Light-ASD a second at a time (the camera at 25 fps while it is on): its crops,\nkept in memory 2 s at most and none once the camera closes, to lamp-npu's asd_visual, the sound's MFCCs to asd_audio, its head here (LAMP_EYES_ASD_HEAD);\na face with half its frames over the bar reads speaking, else not; with no verdict, as without it (off unless set; #9157).\nWith LAMP_EYES_ASD_MFCC=own too (with LAMP_EYES_SPEECH_OWN in force), those MFCCs are the eyes' own, made from\nmic2/audio on the speech detector's thread while the camera is open and looks are made, in memory only, in place of\nthe voice's socket (off unless set; #9157).\nWith --mouth-runtime (the voice's pinned ONNX Runtime library, checked before it is loaded),\nthe mesh runs under ONNX Runtime on one thread instead of tract.\nWith --seems (the pinned FER+ expression model), how the near face seems is read at\nmost every 2 s, as positive, negative or unsure with a confidence, and with LAMP_BUS=on\nsaid on humans/seems, with no name and no picture, and only while the lamp's yes (for everyone it sees) is kept\nin /var/lib/lampOS/consent/face-expressions.json ({\"face_expressions\":\"yes\"}; none, no\nread: the eyes still look); the journal says only how many reads\nthere were, how long one took and the longest, once a minute (off unless given; #1671).\nWith --seems-log (with --seems or --seems-blendshapes), each read is also written to that\nfile (0600) as its time, kind, confidence and reader, nothing of whose face, up to 20,000\nlines, for the measure; lamp-seems-measure counts it against a labelled session and\nremoves both (off unless given; #1671).\nWith --seems-blendshapes (the pinned Blendshape V2 model, with --mouth-model), the same is\nread from the mesh's points: the smiles, frowns and sneers of the near face, said and\njournaled the same way and with the same yes, each read naming its reader, so both may run\nside by side (off unless given; #1671). This read then runs on its own thread, from the\npoints of the look's own mesh of that face (or of that thread's mesh of its crop, for another\nface), and no look waits on it. With LAMP_SEEMS_BROW_LOW=on, it also names a face negative with\nthe brows drawn down at or over 0.80 and the smiles under 0.3 (off unless set; #2132).\nWith LAMP_REMEMBER_SPEAKER=on (with --recogniser, LAMP_BUS and LAMP_EYES_SPEAKING),\nlive enrollment requires the internal remember_speaker operation and an existing print\nof the face seen speaking that line; plain live remember is refused (off unless set).\nWith LAMP_FACE_FULL_CROP=on (with --recogniser), faces are remembered and recognised from the\nframe at its own size, and the one known is held through a miss for 4 s after their last\nmatch, unless an unknown face is near; the camera closed lets them go at once (off unless set; #3126).\nWith LAMP_FACE_KNOWN_HOLD=on (with --recogniser), the one known is held the same way without\nthat crop (off unless set; #4493). While held, the known file is kept as it was, its time renewed.\nWith LAMP_FACE_KNOWN_ON_ID=on (with the hold), a print under 0.30 on the held face's own passing id,\nin every look since their match, holds them too, as no print would (off unless set; #7424).\nWith LAMP_FACE_REFOUND=on (with --recogniser and LAMP_EYES_SPEAKING), a near face whose passing id\nhas no print read for it yet is recognised at once, and again at most every 0.5 s while\nits alignment or print fails (off unless set; #4486). With both it and LAMP_FACE_KNOWN_HOLD on, a new\npassing id that follows the held face's (the one lost id beside it) carries the hold once a\nprint of it passes 0.30 (unprinted, it lets go as any new id), and humans/faces/tracked says\nwhich id it follows (#4885).\nWith LAMP_EYES_MOUTH_FULL_LOOK=on (with --full-look and --mouth-model), the mouths are cut\nfrom the frame at its own size and their eye distance counted in its pixels (off unless set; #1711).\nWith LAMP_EYES_YAWN=on (with --mouth-model, --seems-blendshapes and LAMP_ACTIVITY), the largest\nface's yawns are counted into the sitting, as yawns on room/activity: its mouth held wide for\n1.5 s with no smile and the brows not raised, and only while the face-expressions yes is kept; a\ncount only (off unless set; #3709).\nWith LAMP_EYES_PITCH_GAZE=on (with LAMP_BUS=on), each face on humans/faces/tracked also says how far\nits head is tipped (pitch, from the five marks), and the face the Blendshape V2 seems read ran on\nwhether its eyes look toward the lamp (looking), for 2.5 s after its frame; with no face-expressions\nyes that read still runs on the same timing for looking only, every other score dropped at once:\nnothing on humans/seems, in --seems-log or toward a yawn (off unless set; #7442).\nWith --photo-dir (the eyes' own folder, with --recogniser), {\"remember\":\"NAME\",\"photo\":\"FILE\"}\non the who socket takes the one face in that JPEG in the folder and removes the file once\nread (no picture is kept); the face is kept unconfirmed until its person says yes at the\nlamp, and deleted if not (off unless given).\nWith LAMP_TURN_TO_ANSWERED=on (with LAMP_BUS=on and LAMP_EYES_SPEAKING=on), as the voice\nbegins an answer (voice/state on the bus), the one face seen speaking just before is the\none sent to --body-socket until the answer ends; while it is out of view nothing is sent (off unless given; #1810).\nWith --mouth-diagnostics on (off by default), one numeric journal record per look explains\nthe largest detection's speaking decision. Requires LAMP_BUS=on and LAMP_EYES_SPEAKING=on;\nnever enables inference and records no IDs, landmarks, images, sound or words.\nWith --camera-helper (the camera's helper's socket, #2892), after three opens in a row that did\nnot open, while seeing is permitted, the helper is asked, on a thread of its own, to re-authorize\nthe camera's USB device, then at most once a minute while they go on failing, and its answer\nis said in the journal (off unless given).\nWith --frames-socket, one reader at a time (its owner's; a second is refused) that says its size,\n640x480, 1280x720 or 1280x960 (the product's own, for a measurement), gets every frame the camera makes while it is connected, as the camera\nmade it (MJPEG, never decoded for this), each as its length (4 bytes, big-endian) and its JPEG:\nthe camera runs at that size at 25 fps then, with 4 buffers (reopened only if it isn't in\nthat mode already), and at its own size again when the reader goes (reopened only if its\nown mode is another); each frame goes whole through a writer that holds two at most (eight\nfor a 1280x960 reader), a newer frame past that dropped, never the reader, so the eyes never wait (off unless given). With\nLAMP_EYES_FAST_STREAM=on and no --frames-socket, the frames are served at\n/run/lampos-eyes/frames.sock, where lamp-control looks by default (off unless set).\nWith LAMP_EYES_CAMERA_IMAGE=on and LAMP_BUS=on, while the camera is open its newest frame, as the camera made\nit (never decoded or encoded for this), replaces /run/lampos-eyes-image/camera.jpg (0640: the group may read it)\nat most four times a second, written beside it and renamed over it, and each is said on camera/image\n(lamp_msgs::ImageRef: the file's path, the frame's width and height, jpeg, and when it was captured);\nthe file is removed when the camera closes (off unless set; #9416).\nWith --frame-link (a socket in a directory of this user's with no group or other access)\nand --frame-link-boots (the file lamp-seen frame-link keeps, this user's, 0600 or 0640, in a\nfolder with no other access; its two boots are read there at start, never from the command\nline, and with no file no link is served), the eyes serve the camera's private frame link\n(lamp_camera::frames) to lamp-seen, its perception reader: only a peer the kernel names as\nlamp-seen.service run as this user is taken (SO_PEERCRED and its cgroup), any other is\nrefused and counted; one frame per request, copied only for a reader that asked, each with\nits camera grant; bound only while the camera is permitted and closed, with any frame in\ntransit, when that ends, the journal saying the reader was cut; a reader that leaves a\nframe unread for 0.5 s is dropped, never waited for (off unless given; #6543).\nWith LAMP_EYES_NPU=shadow, each look also sends its 320x256 picture to lamp-npu's faces socket\n(/run/lampos-npu/faces.sock) for YuNet on the NPU and keeps the CPU's faces, the journal saying\nevery 10 s how the two agreed; with LAMP_EYES_NPU=on the NPU's faces are the look's, and the\nCPU's for any look the NPU fails, counted. With ,mesh after either (shadow,mesh or on,mesh), each\nmeshed face whose eyes are 12 px or more apart in the picture is meshed by lamp-npu's mesh on\nthe same socket too: compared every minute with the CPU's mesh in shadow, used in on with the\nCPU's for a face it fails; a face under that stays on the CPU. With ,print too (or ,print=shadow,\nits own mode), each recognition check's aligned face is printed by lamp-npu's print (SFace) on the\nsame socket: in shadow the CPU's print decides and every minute the journal says how the two\nagreed, naming nobody; in on the NPU's decides, the CPU's when it fails or a likeness it decides by\nis within 0.005 of a bar; a print that may be kept (remembering, or any while a face from a photo\nwaits for its yes) is always the CPU's (off unless set; #8964). With ,asd too (shadow or on\nfirst), lamp-npu's socket also answers Light-ASD's two encoders: the looks, meshes and prints are as\nwithout it, a look's op answered busy while an encoder runs made on the CPU, and only\nLAMP_EYES_SPEAKING_ASD=on (above) asks the encoders (off unless set; #9157). With LAMP_EYES_MESH_SMALL_SKIP=on (with\nLAMP_EYES_NPU's ,mesh), a face under 12 px between the eyes is not meshed on the look at all\ninstead of on the CPU, counted in the mesh's minute line: the speaking read judges meshed faces\nfrom 16 px, and a Blendshape V2 seems read due on one meshes its crop on its own thread, as for\nany face the look did not mesh (off unless set).\n\nlamp-eyes reauthorize-camera --usb VENDOR:PRODUCT[@TOPOLOGY] is that helper, run as root by its\nsocket for each connection: it checks the device at that port is that camera, or with no port\nfinds the one USB device with those ids on any port (none or two: refused), writes its\nauthorized 0 then 1, as an unplug and a plug would, at most once a minute, answers one line,\nand reads nothing from whoever connected.\n";

#[derive(Clone, Debug, Eq, PartialEq)]
struct Usb {
    vendor: u16,
    product: u16,
    /// The port, or empty for any (#2190). Without `--device` the one camera
    /// with the ids, at this port when it is named (#3504), is found at each
    /// open.
    topology: String,
}

#[derive(Debug, Eq, PartialEq)]
struct Arguments {
    /// The camera's node; none when it is found at each open by `--usb`,
    /// at its port when it names one (#3504).
    device: Option<PathBuf>,
    lock_directory: PathBuf,
    usb: Usb,
    model: PathBuf,
    permit_socket: PathBuf,
    body_socket: PathBuf,
    sight_file: Option<PathBuf>,
    /// The recogniser, the people's file and the request socket: all three
    /// or none.
    who: Option<(PathBuf, PathBuf, PathBuf)>,
    /// The name of whoever known is at the lamp, kept fresh while they are.
    known_file: Option<PathBuf>,
    /// How often each remembered person comes by is counted, and the level
    /// of the one at the lamp said (`--visits on`, #1670). Off unless set.
    visits: bool,
    /// Leave out a face that never moves (#763).
    leave_still: bool,
    /// Look half as often while one face sits still (#705).
    steady_rate: bool,
    /// With nobody in view, run no detector on a frame like the last (#705).
    look_on_change: bool,
    /// With it, a change counts only where it held two glances (persist-2).
    change_persist: bool,
    glance_log: Option<PathBuf>,
    /// Keep each look's frame and what the eyes made of it, for measuring
    /// vision (`lamp_eyes::record`). A test flag: nothing deployed passes it.
    record: bool,
    /// The camera's size for a full look (#836), when one may be asked for.
    full_look: Option<(u32, u32)>,
    /// Where a full look's still is kept, apart from the working frame.
    full_look_file: Option<PathBuf>,
    /// A full look's head settles on movement only (#842).
    full_look_movement: bool,
    /// With `--full-look`, the sight file's working frame from the look's
    /// own decoded picture (`--sight-from-look on`).
    sight_from_look: bool,
    /// Face Mesh V2, to measure how open the largest face's mouth is a
    /// look (#720). Nothing without it.
    mouth_model: Option<PathBuf>,
    /// The mesh only while the voice hears a line (#705's heat).
    mouth_on_heard: bool,
    /// ONNX Runtime for the mesh, the voice's pinned library, instead of tract.
    mouth_runtime: Option<PathBuf>,
    /// The eyes' photo folder: a face is remembered from a photo put there
    /// (`{"remember":NAME,"photo":FILE}`), the file removed once read
    /// (#1722, faces from a photo). Nothing without it.
    photo_dir: Option<PathBuf>,
    /// The pinned FER+ model: how the near face seems is read at most every
    /// 2 s and, with LAMP_BUS=on, said on `humans/seems` (#1671). Nothing
    /// without it.
    seems: Option<PathBuf>,
    /// The pinned Blendshape V2 model, the product's reader for the same
    /// `humans/seems`, from the mesh's points (#1671, the lead's 20 Oct
    /// 08:16). Needs `--mouth-model`; beside `--seems` for the measure.
    seems_blendshapes: Option<PathBuf>,
    /// One line a face read, its time, kind, confidence and reader, for the
    /// measure (#1671, step 0). Needs a reader; removed with the measure.
    seems_log: Option<PathBuf>,
    /// Numeric explanations of the speaking judge, never another inference.
    mouth_diagnostics: bool,
    /// The camera's helper's socket (#2892): asked to re-authorize the
    /// camera's USB device after opens that did not open. Nothing without it.
    camera_helper: Option<PathBuf>,
    /// The camera's frames for one reader at a time (`--frames-socket`,
    /// `lamp_eyes::tap`): every frame at 25 fps, as the camera made it.
    frames_socket: Option<PathBuf>,
    /// The camera's private frame link for lamp-seen (`--frame-link`,
    /// `lamp_eyes::frame_link`, #6543): its socket and the file its two
    /// boots are read from (`--frame-link-boots`), never argv. Nothing
    /// without it.
    frame_link: Option<(PathBuf, PathBuf)>,
}

/// `VENDOR:PRODUCT@TOPOLOGY`, the two numbers as four hex digits each, or
/// `VENDOR:PRODUCT` alone for the one camera with them on any port (#2190).
fn usb_of(value: &str) -> Option<Usb> {
    let (numbers, topology) = value.split_once('@').unwrap_or((value, ""));
    let (vendor, product) = numbers.split_once(':')?;
    let hex = |text: &str| {
        (text.len() == 4 && text.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .then(|| u16::from_str_radix(text, 16).ok())
            .flatten()
            .filter(|number| *number != 0)
    };
    let plain = (topology.is_empty() && !value.contains('@'))
        || topology.len() <= 64
            && !topology.is_empty()
            && topology
                .bytes()
                .all(|byte| byte.is_ascii_digit() || b"-.".contains(&byte));
    plain.then_some(())?;
    Some(Usb {
        vendor: hex(vendor)?,
        product: hex(product)?,
        topology: topology.into(),
    })
}

/// Resets the camera's USB device at `port`, said in the journal, as an
/// unplug would (#2126); `reset_usb` checks the ids there first.
#[cfg(target_os = "linux")]
fn reset_camera(usb: &Usb, port: &str, reopen: &mut lamp_eyes::reopen::Reopen) {
    let identity = lamp_camera::linux::UsbIdentity {
        vendor: usb.vendor,
        product: usb.product,
        topology: port.to_owned(),
        serial: None,
        interface_number: 0,
        capture_index: 0,
    };
    match lamp_camera::linux::reset_usb(&identity) {
        Ok(node) => {
            reopen.reset();
            eprintln!(
                "lamp-eyes: camera's USB device {port} reset ({}), as an unplug would; tried again in {} s",
                node.display(),
                lamp_eyes::reopen::RETRY_STUCK.as_secs()
            );
        }
        Err(error) => eprintln!("lamp-eyes: camera's USB device {port} not reset: {error:?}"),
    }
}

/// The camera's working size, the only one without `--full-look`.
const WORKING: (u32, u32) = (320, 240);

/// The size the camera is opened at: the working size without a full look,
/// and with one after it last failed to open at the full size.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn opened_at(full_look: Option<(u32, u32)>, failures: u32) -> (u32, u32) {
    full_look
        .filter(|_| lamp_eyes::full_look::full_next(failures))
        .unwrap_or(WORKING)
}

/// Whether a frames reader that came or went needs the camera reopened: the
/// camera as opened (its size, and whether for a reader), the reader's size
/// if one is connected, and the eyes' own size. The camera runs at one rate,
/// [`lamp_eyes::tap::FAST_FPS`], whoever reads it (#10152), so only a size
/// reopens it: a reader is served in the mode the camera already runs if it
/// is the size asked for, and the eyes keep a reader's mode once it goes if
/// it is their own: a reopen blinds them for about a second and clears
/// Light-ASD's read (#9157).
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn reopen_for_reader(
    opened_as: Option<((u32, u32), bool)>,
    reader: Option<(u32, u32)>,
    own: (u32, u32),
) -> bool {
    match (opened_as, reader) {
        (Some((size, _)), Some(want)) => size != want,
        (Some((size, true)), None) => size != own,
        _ => false,
    }
}

/// `WIDTHxHEIGHT`, each even, from 320 by 240 to 3264 by 2448: the camera's
/// bounds (`lamp_camera::MAX_WIDTH`, `MAX_HEIGHT`), so that a size it would
/// refuse is refused here, at start, and not at every open.
fn size_of(value: &str) -> Option<(u32, u32)> {
    let (width, height) = value.split_once('x')?;
    let (width, height) = (width.parse::<u32>().ok()?, height.parse::<u32>().ok()?);
    ((320..=3_264).contains(&width)
        && (240..=2_448).contains(&height)
        && width % 2 == 0
        && height % 2 == 0)
        .then_some((width, height))
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Option<Arguments>, &'static str> {
    let mut args = args.into_iter();
    let (mut device, mut lock_directory, mut usb) = (None, None, None);
    let (mut model, mut permit_socket, mut body_socket) = (None, None, None);
    let mut sight_file = None;
    // `--presence-file`, which units from before #10152 still pass: taken once and ignored.
    let mut presence_given = false;
    let (mut recogniser, mut people, mut who_socket, mut known_file) = (None, None, None, None);
    let (mut leave_still, mut full_look, mut full_look_file) = (None, None, None);
    let (mut steady_rate, mut full_look_movement, mut look_on_change) = (None, None, None);
    let mut sight_from_look = None;
    let (mut visits, mut glance_log, mut change_persist) = (None, None, None);
    let mut record = None;
    let (mut mouth_model, mut mouth_on_heard, mut mouth_runtime) = (None, None, None);
    let (mut seems, mut seems_blendshapes, mut seems_log) = (None, None, None);
    let mut photo_dir = None;
    let mut mouth_diagnostics = None;
    let mut camera_helper = None;
    let mut frames_socket = None;
    let (mut frame_link, mut link_boots) = (None, None);
    while let Some(key) = args.next() {
        if key == "--help" {
            let alone = device.is_none()
                && lock_directory.is_none()
                && usb.is_none()
                && model.is_none()
                && permit_socket.is_none()
                && body_socket.is_none()
                && sight_file.is_none()
                && recogniser.is_none()
                && people.is_none()
                && who_socket.is_none()
                && known_file.is_none()
                && leave_still.is_none()
                && steady_rate.is_none()
                && visits.is_none()
                && look_on_change.is_none()
                && glance_log.is_none()
                && record.is_none()
                && change_persist.is_none()
                && full_look_movement.is_none()
                && sight_from_look.is_none()
                && full_look.is_none()
                && full_look_file.is_none()
                && mouth_model.is_none()
                && mouth_on_heard.is_none()
                && mouth_runtime.is_none()
                && seems.is_none()
                && seems_blendshapes.is_none()
                && seems_log.is_none()
                && photo_dir.is_none()
                && mouth_diagnostics.is_none()
                && frame_link.is_none()
                && link_boots.is_none()
                && args.next().is_none();
            return if alone {
                Ok(None)
            } else {
                Err("--help must be used alone")
            };
        }
        let value = args.next().ok_or("every option requires a value")?;
        match key.to_str() {
            Some("--device") if device.is_none() => device = Some(PathBuf::from(value)),
            Some("--lock-directory") if lock_directory.is_none() => {
                lock_directory = Some(PathBuf::from(value));
            }
            Some("--model") if model.is_none() => model = Some(PathBuf::from(value)),
            Some("--permit-socket") if permit_socket.is_none() => {
                permit_socket = Some(PathBuf::from(value));
            }
            Some("--body-socket") if body_socket.is_none() => {
                body_socket = Some(PathBuf::from(value));
            }
            Some("--presence-file") if !presence_given => {
                // Units from before #10152 still pass it: the eyes must start under them.
                presence_given = true;
                eprintln!(
                    "lamp-eyes: --presence-file is no longer used: the near face's size is said on eyes/near (#10152)"
                );
            }
            Some("--sight-file") if sight_file.is_none() => {
                sight_file = Some(PathBuf::from(value));
            }
            Some("--recogniser") if recogniser.is_none() => recogniser = Some(PathBuf::from(value)),
            Some("--people") if people.is_none() => people = Some(PathBuf::from(value)),
            Some("--who-socket") if who_socket.is_none() => who_socket = Some(PathBuf::from(value)),
            Some("--known-file") if known_file.is_none() => known_file = Some(PathBuf::from(value)),
            Some("--leave-still-faces") if leave_still.is_none() => {
                leave_still = Some(match value.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("--leave-still-faces is on or off"),
                });
            }
            Some("--visits") if visits.is_none() => {
                visits = Some(match value.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("--visits is on or off"),
                });
            }
            Some("--steady-rate") if steady_rate.is_none() => {
                steady_rate = Some(match value.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("--steady-rate is on or off"),
                });
            }
            Some("--look-on-change") if look_on_change.is_none() => {
                look_on_change = Some(match value.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("--look-on-change is on or off"),
                });
            }
            Some("--change-persist") if change_persist.is_none() => {
                change_persist = Some(match value.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("--change-persist is on or off"),
                });
            }
            Some("--sight-from-look") if sight_from_look.is_none() => {
                sight_from_look = Some(match value.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("--sight-from-look is on or off"),
                });
            }
            Some("--full-look-movement") if full_look_movement.is_none() => {
                full_look_movement = Some(match value.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("--full-look-movement is on or off"),
                });
            }
            Some("--full-look-file") if full_look_file.is_none() => {
                full_look_file = Some(PathBuf::from(value));
            }
            Some("--mouth-diagnostics") if mouth_diagnostics.is_none() => {
                mouth_diagnostics = Some(match value.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("--mouth-diagnostics is on or off"),
                });
            }
            Some("--mouth-model") if mouth_model.is_none() => {
                mouth_model = Some(PathBuf::from(value));
            }
            Some("--mouth-runtime") if mouth_runtime.is_none() => {
                mouth_runtime = Some(PathBuf::from(value));
            }
            Some("--seems") if seems.is_none() => seems = Some(PathBuf::from(value)),
            Some("--seems-blendshapes") if seems_blendshapes.is_none() => {
                seems_blendshapes = Some(PathBuf::from(value));
            }
            Some("--seems-log") if seems_log.is_none() => seems_log = Some(PathBuf::from(value)),
            Some("--glance-log") if glance_log.is_none() => {
                glance_log = Some(PathBuf::from(value));
            }
            Some("--record") if record.is_none() => {
                record = Some(match value.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("--record is on or off"),
                });
            }
            Some("--photo-dir") if photo_dir.is_none() => photo_dir = Some(PathBuf::from(value)),
            Some("--camera-helper") if camera_helper.is_none() => {
                camera_helper = Some(PathBuf::from(value));
            }
            Some("--frames-socket") if frames_socket.is_none() => {
                frames_socket = Some(PathBuf::from(value));
            }
            Some("--frame-link") if frame_link.is_none() => {
                frame_link = Some(PathBuf::from(value));
            }
            Some("--frame-link-boots") if link_boots.is_none() => {
                link_boots = Some(PathBuf::from(value));
            }
            // The boots were once given here: any process of the same user
            // could read them in /proc/<pid>/cmdline (#6645's P2).
            Some("--frame-link-controller" | "--frame-link-reader") => {
                return Err(
                    "the frame link's boots are never given on the command line: --frame-link-boots FILE",
                );
            }
            Some("--mouth-on-heard") if mouth_on_heard.is_none() => {
                mouth_on_heard = Some(match value.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("--mouth-on-heard is on or off"),
                });
            }
            Some("--full-look") if full_look.is_none() => {
                full_look = Some(value.to_str().and_then(size_of).ok_or(
                    "--full-look is WIDTHxHEIGHT, for example 1280x960, from 320x240 to 3264x2448",
                )?);
            }
            Some("--usb") if usb.is_none() => {
                usb =
                    Some(value.to_str().and_then(usb_of).ok_or(
                        "--usb is VENDOR:PRODUCT@TOPOLOGY, for example 01da:5875@3-1.1.4, or VENDOR:PRODUCT for any port",
                    )?);
            }
            _ => return Err("unknown or duplicate option"),
        }
    }
    let result = Arguments {
        device,
        lock_directory: lock_directory.ok_or("--lock-directory is required")?,
        usb: usb.ok_or("--usb is required")?,
        model: model.ok_or("--model is required")?,
        permit_socket: permit_socket.ok_or("--permit-socket is required")?,
        body_socket: body_socket.ok_or("--body-socket is required")?,
        sight_file,
        who: match (recogniser, people, who_socket) {
            (Some(model), Some(people), Some(socket)) => Some((model, people, socket)),
            (None, None, None) => None,
            _ => return Err("--recogniser, --people and --who-socket go together"),
        },
        known_file,
        leave_still: leave_still.unwrap_or(false),
        steady_rate: steady_rate.unwrap_or(false),
        visits: visits.unwrap_or(false),
        look_on_change: look_on_change.unwrap_or(false),
        change_persist: change_persist.unwrap_or(false),
        glance_log,
        record: record.unwrap_or(false),
        full_look,
        full_look_file,
        full_look_movement: full_look_movement.unwrap_or(false),
        sight_from_look: sight_from_look.unwrap_or(false),
        mouth_model,
        mouth_on_heard: mouth_on_heard.unwrap_or(false),
        mouth_runtime,
        seems,
        seems_blendshapes,
        seems_log,
        photo_dir,
        mouth_diagnostics: mouth_diagnostics.unwrap_or(false),
        camera_helper,
        frames_socket,
        frame_link: match (frame_link, link_boots) {
            (Some(path), Some(boots)) => Some((path, boots)),
            (None, None) => None,
            _ => return Err("--frame-link and --frame-link-boots go together"),
        },
    };
    // Without --device the camera is found by --usb, at its port when it
    // names one (#3504): a second camera that enumerated first as video0 is
    // not taken in its place.
    if result.device.is_some() && result.usb.topology.is_empty() {
        return Err(
            "--usb VENDOR:PRODUCT finds the camera on any port; leave out --device, or name the port",
        );
    }
    if result.full_look.is_some() != result.full_look_file.is_some()
        || (result.full_look_file.is_some() && result.full_look_file == result.sight_file)
    {
        return Err("--full-look and --full-look-file go together, apart from --sight-file");
    }
    if result.sight_from_look && (result.full_look.is_none() || result.sight_file.is_none()) {
        return Err("--sight-from-look needs --full-look and --sight-file");
    }
    if result.known_file.is_some() && result.who.is_none() {
        return Err("--known-file needs --recogniser, --people and --who-socket");
    }
    if result.visits && result.who.is_none() {
        return Err("--visits needs --recogniser, --people and --who-socket");
    }
    if result.photo_dir.is_some() && result.who.is_none() {
        return Err("--photo-dir needs --recogniser, --people and --who-socket");
    }
    if result.mouth_on_heard && result.mouth_model.is_none() {
        return Err("--mouth-on-heard needs --mouth-model");
    }
    if result.mouth_runtime.is_some() && result.mouth_model.is_none() {
        return Err("--mouth-runtime needs --mouth-model");
    }
    if result.seems_log.is_some() && result.seems.is_none() && result.seems_blendshapes.is_none() {
        return Err("--seems-log needs --seems or --seems-blendshapes");
    }
    if result
        .seems_log
        .as_deref()
        .is_some_and(|path| path != std::path::Path::new(lamp_eyes::seems_log::PATH))
    {
        return Err("--seems-log is /var/lib/lampos-eyes/seems.log, the one place a reset wipes");
    }
    if result.change_persist && !result.look_on_change {
        return Err("--change-persist needs --look-on-change on");
    }
    if result.glance_log.is_some() && !result.look_on_change {
        return Err("--glance-log needs --look-on-change on");
    }
    if result
        .glance_log
        .as_deref()
        .is_some_and(|path| path != std::path::Path::new(lamp_eyes::glance_log::PATH))
    {
        return Err("--glance-log is /var/lib/lampos-eyes/glance.log, the one place a reset wipes");
    }
    if result.seems_blendshapes.is_some() && result.mouth_model.is_none() {
        return Err("--seems-blendshapes needs --mouth-model");
    }
    for path in [
        &result.lock_directory,
        &result.model,
        &result.permit_socket,
        &result.body_socket,
    ]
    .into_iter()
    .chain(&result.device)
    .chain(&result.sight_file)
    .chain(&result.full_look_file)
    .chain(
        result
            .who
            .iter()
            .flat_map(|(model, people, socket)| [model, people, socket]),
    )
    .chain(&result.known_file)
    .chain(&result.mouth_model)
    .chain(&result.mouth_runtime)
    .chain(&result.seems)
    .chain(&result.seems_blendshapes)
    .chain(&result.seems_log)
    .chain(&result.glance_log)
    .chain(&result.photo_dir)
    .chain(&result.camera_helper)
    .chain(&result.frames_socket)
    .chain(
        result
            .frame_link
            .iter()
            .flat_map(|(path, boots)| [path, boots]),
    ) {
        if !path.is_absolute()
            || path.as_os_str().len() > 200
            || path.to_str().is_none()
            || path
                .components()
                .any(|part| matches!(part, std::path::Component::ParentDir))
        {
            return Err("paths must be short absolute UTF-8 paths without parent traversal");
        }
    }
    Ok(Some(result))
}

fn diagnostic_requirements(enabled: bool, bus: bool, speaking: bool) -> Result<(), &'static str> {
    if enabled && (!bus || !speaking) {
        return Err("--mouth-diagnostics needs LAMP_BUS=on and LAMP_EYES_SPEAKING=on");
    }
    Ok(())
}

/// The switch for a computer's fast camera stream, in the eyes'
/// environment: `on` exactly, off unless set (docs/switches.md).
const FAST_STREAM_ENVIRONMENT: &str = "LAMP_EYES_FAST_STREAM";
/// Where the frames are served with the switch on and no `--frames-socket`:
/// the path lamp-control reads by default (`lamp-control --frames-socket`).
const FAST_STREAM_SOCKET: &str = "/run/lampos-eyes/frames.sock";

/// With `LAMP_REMEMBER_SPEAKER` (B3472), the voice and the eyes both set:
/// a remember asked the other way is refused before any other check. On, a
/// plain `remember`/`remember_one` is `speaker_required`, so no face is
/// kept that is not bound to its speaker; off, a speaker-bound one is
/// `not_understood`. Anything else is `None`.
#[cfg(any(target_os = "linux", test))]
fn speaker_refusal(ask: &lamp_eyes::who::Ask, remember_speaker: bool) -> Option<&'static str> {
    use lamp_eyes::who::Ask;
    match ask {
        Ask::RememberSpeaker(_) if !remember_speaker => Some("not_understood"),
        Ask::Remember(_) | Ask::RememberOne { .. } if remember_speaker => Some("speaker_required"),
        _ => None,
    }
}

/// Whether a frame's near print may be stored as the speaker's anchor
/// (`LAMP_REMEMBER_SPEAKER`): exactly one face is near, and that face's
/// passing id (`f3`) is one talking now. A second near face, or a near face
/// not talking, anchors nothing.
#[cfg(any(target_os = "linux", test))]
fn anchors_the_speaker(heights: &[f32], near_id: Option<&str>, talking: &[u32]) -> bool {
    heights
        .iter()
        .filter(|height| **height >= lamp_eyes::who::NEAR_ENOUGH)
        .count()
        == 1
        && near_id.is_some_and(|near| talking.iter().any(|id| near == format!("f{id}")))
}

/// The frames socket the eyes serve: `--frames-socket` when given, else the
/// default path with `LAMP_EYES_FAST_STREAM=on`, else none. The eyes' own
/// cost is nil (9 Nov, lamp-75c9: CPU and look time unchanged with a 640x480
/// or 1280x720 reader), so the switch only decides whether a paired
/// computer may get every frame.
fn frames_socket_of(given: Option<PathBuf>, switch: Option<&str>) -> Option<PathBuf> {
    given.or_else(|| (switch == Some("on")).then(|| PathBuf::from(FAST_STREAM_SOCKET)))
}

/// `LAMP_EYES_SPEAKING_ASD=on`: Light-ASD's read, when every part it
/// needs is there (`lamp_eyes::asd`); else said once, and `None`. With
/// `own_sound` (`LAMP_EYES_ASD_MFCC=own` and the eyes' own speech detector
/// in force), its MFCCs are made on that detector's thread from mic2/audio
/// (`lamp_eyes::asd::mfcc`), and the voice's socket is not read.
#[cfg(target_os = "linux")]
fn start_asd(
    speaking_heard: bool,
    bus: bool,
    own_sound: Option<&lamp_eyes::own_speech::Shared>,
) -> Option<lamp_eyes::asd::Asd> {
    use lamp_eyes::{asd, npu};
    let npu_asd = npu::Switch::parse(std::env::var(npu::ENVIRONMENT).ok().as_deref())
        .is_ok_and(|switch| switch.asd && switch.mode != npu::Mode::Off);
    let missing: Vec<&str> = [
        (speaking_heard, "LAMP_EYES_SPEAKING_HEARD=on"),
        (bus, "the bus (LAMP_BUS=on)"),
        (npu_asd, "LAMP_EYES_NPU's ,asd"),
    ]
    .into_iter()
    .filter(|(there, _)| !there)
    .map(|(_, what)| what)
    .collect();
    if !missing.is_empty() {
        eprintln!(
            "lamp-eyes: {}=on without {}: LAMP_EYES_SPEAKING_HEARD's reading",
            asd::ENVIRONMENT,
            missing.join(", ")
        );
        return None;
    }
    let path = asd::head_path();
    let head = match asd::Head::load_pinned(&path) {
        Ok(head) => head,
        Err(why) => {
            eprintln!(
                "lamp-eyes: {}=on without its head ({why}): LAMP_EYES_SPEAKING_HEARD's reading",
                asd::ENVIRONMENT
            );
            return None;
        }
    };
    let started = match own_sound {
        Some(_) => asd::Asd::start_own_sound(head, std::path::PathBuf::from(npu::SOCKET)),
        None => asd::Asd::start(
            head,
            std::path::PathBuf::from(npu::SOCKET),
            std::path::PathBuf::from(asd::MFCC_SOCKET),
        ),
    };
    match started {
        Ok(read) => {
            eprintln!(
                "lamp-eyes: {}=on: while a line is heard, each near face's crops (the camera at 25 a second) and {} go to Light-ASD a second at a time (lamp-npu's asd_visual and asd_audio, the head here); a face with half its frames over {} reads speaking, its verdict standing {} ms; kept in memory only, {} ms at most, none once the camera closes",
                asd::ENVIRONMENT,
                if own_sound.is_some() {
                    "the eyes' own MFCCs"
                } else {
                    "the voice's MFCCs"
                },
                asd::ASD_BAR,
                asd::FRESH_US / 1000,
                asd::RING_US / 1000
            );
            if let Some(own) = own_sound {
                own.send_mfcc_to(read.mfcc_target());
                eprintln!(
                    "lamp-eyes: {}=own: Light-ASD's MFCCs are made from {} on the eyes' own speech detector's thread while the camera is open and looks are made, in place of the voice's {}",
                    asd::mfcc::ENVIRONMENT,
                    lamp_eyes::own_speech::TOPIC,
                    asd::MFCC_SOCKET
                );
            }
            Some(read)
        }
        Err(error) => {
            eprintln!(
                "lamp-eyes: {}=on, its thread not started ({error}): LAMP_EYES_SPEAKING_HEARD's reading",
                asd::ENVIRONMENT
            );
            None
        }
    }
}

fn main() -> std::process::ExitCode {
    // Its log lines never block it or end it, and its last ones reach the
    // journal (`lamp_ipc::log_relay`).
    let _log = lamp_ipc::log_relay::guard();
    // The camera's helper (#2892): root's, started by its socket, the one
    // thing it does.
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(REAUTHORIZE)) {
        return reauthorize_camera(std::env::args_os().skip(2));
    }
    let mut arguments = match parse(std::env::args_os().skip(1)) {
        Ok(None) => {
            print!("{USAGE}");
            return std::process::ExitCode::SUCCESS;
        }
        Ok(Some(arguments)) => arguments,
        Err(error) => {
            eprintln!("{error}\n{USAGE}");
            return std::process::ExitCode::from(2);
        }
    };
    arguments.frames_socket = frames_socket_of(
        arguments.frames_socket.take(),
        std::env::var(FAST_STREAM_ENVIRONMENT).ok().as_deref(),
    );
    if let Err(error) = diagnostic_requirements(
        arguments.mouth_diagnostics,
        std::env::var("LAMP_BUS").ok().as_deref() == Some("on"),
        std::env::var("LAMP_EYES_SPEAKING").ok().as_deref() == Some("on"),
    ) {
        eprintln!("{error}");
        return std::process::ExitCode::from(2);
    }
    match run(arguments) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("lamp-eyes failed: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// The helper's command: `lamp-eyes reauthorize-camera --usb
/// VENDOR:PRODUCT[@TOPOLOGY]` (#2892; any port without one, #4074).
const REAUTHORIZE: &str = "reauthorize-camera";
/// Where the helper keeps when it last re-authorized: its socket's folder,
/// root's.
const REAUTHORIZED_AT: &str = "/run/lampos-eyes-camera/last";

/// The camera's helper: one answer line on its standard output (the
/// connection), what it did said once in the journal, never anything read
/// from whoever connected.
fn reauthorize_camera(
    mut args: impl Iterator<Item = std::ffi::OsString>,
) -> std::process::ExitCode {
    let usb = match (args.next(), args.next(), args.next()) {
        (Some(key), Some(value), None) if key == "--usb" => value.to_str().and_then(usb_of),
        _ => None,
    };
    let Some(usb) = usb else {
        eprintln!("lamp-eyes {REAUTHORIZE}: --usb VENDOR:PRODUCT[@TOPOLOGY]");
        return std::process::ExitCode::from(2);
    };
    let now_s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (devices, stamp) = (
        Path::new("/sys/bus/usb/devices"),
        Path::new(REAUTHORIZED_AT),
    );
    let outcome = if usb.topology.is_empty() {
        lamp_eyes::camera_helper::reauthorize_any(devices, usb.vendor, usb.product, stamp, now_s)
    } else {
        lamp_eyes::camera_helper::reauthorize_at(
            devices,
            &usb.topology,
            usb.vendor,
            usb.product,
            stamp,
            now_s,
        )
    };
    match outcome {
        Ok(outcome) => {
            eprintln!(
                "lamp-eyes {REAUTHORIZE}: camera {:04x}:{:04x} at {}: {}",
                usb.vendor,
                usb.product,
                if usb.topology.is_empty() {
                    "any port"
                } else {
                    &usb.topology
                },
                outcome.line()
            );
            println!("{}", outcome.line());
            if outcome == lamp_eyes::camera_helper::Outcome::Reauthorized {
                std::process::ExitCode::SUCCESS
            } else {
                std::process::ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("lamp-eyes {REAUTHORIZE}: not re-authorized: {error}");
            println!(r#"{{"reauthorized":false,"why":"error"}}"#);
            std::process::ExitCode::FAILURE
        }
    }
}

/// After an open that did not open, the `failed`th in a row: the camera's
/// helper asked, if there is one and it's time (`asked`, the last ask, in
/// seconds of the monotonic clock), on a thread of its own so the loop
/// never waits for it; its answer said once (#2892). Linux only, as its
/// callers are.
#[cfg(target_os = "linux")]
fn ask_helper(helper: Option<&Path>, failed: u32, asked: &mut Option<u64>) {
    let Some(helper) = helper else {
        return;
    };
    let now_s = lamp_ipc::monotonic_us() / 1_000_000;
    if !lamp_eyes::camera_helper::ask_now(failed, *asked, now_s) {
        return;
    }
    *asked = Some(now_s);
    let helper = helper.to_path_buf();
    std::thread::spawn(move || match lamp_eyes::camera_helper::ask(&helper) {
        Ok(answer) => eprintln!(
            "lamp-eyes: camera did not open {failed} times in a row: its helper asked to re-authorize its USB device: {answer}"
        ),
        Err(error) => eprintln!(
            "lamp-eyes: camera did not open {failed} times in a row: its helper could not be asked: {error}"
        ),
    });
}

/// Legacy reads remain compatible while the isolated v2 owner is enabled.
/// Its separately authenticated app erase is the only legacy mutation.
#[cfg(any(target_os = "linux", test))]
fn required_face_legacy_read_only(ask: &lamp_eyes::who::Ask) -> bool {
    matches!(
        ask,
        lamp_eyes::who::Ask::Who | lamp_eyes::who::Ask::List | lamp_eyes::who::Ask::ListWaiting
    )
}

#[cfg(any(target_os = "linux", test))]
enum LegacyDispatch {
    Pass,
    Immediate(serde_json::Value),
    Pending(u64, lamp_eyes::required_face::runtime::ForgetReply),
}

/// Cloud retains its legacy wire format, but may only erase through the typed
/// owner. Caller identity comes from the socket, never the JSON frame.
#[cfg(any(target_os = "linux", test))]
fn dispatch_required_legacy(
    trial: bool,
    ask: Option<&lamp_eyes::who::Ask>,
    caller: Option<&lamp_ipc::caller::Caller>,
    cloud_uid: Option<u32>,
    required: Option<&mut lamp_eyes::required_face::runtime::Runtime>,
    pending: usize,
) -> LegacyDispatch {
    use lamp_eyes::required_face::runtime::Dispatch;
    use lamp_eyes::who::Ask;
    if !trial || ask.is_some_and(required_face_legacy_read_only) {
        return LegacyDispatch::Pass;
    }
    let Some(Ask::Forget(name)) = ask else {
        return LegacyDispatch::Immediate(
            serde_json::json!({"error":"required_face_legacy_mutation_unavailable"}),
        );
    };
    if !lamp_ipc::caller::is_unit_as(caller, cloud_uid, "lamp-cloud.service") {
        return LegacyDispatch::Immediate(serde_json::json!({"error":"authority"}));
    }
    if pending >= 4 {
        return LegacyDispatch::Immediate(serde_json::json!({"error":"busy"}));
    }
    let Some(required) = required else {
        return LegacyDispatch::Immediate(serde_json::json!({"error":"required_face_unavailable"}));
    };
    match required.forget_named(name, lamp_ipc::monotonic_us()) {
        Ok((Dispatch::Pending(id), metadata)) => LegacyDispatch::Pending(id, metadata),
        Ok((Dispatch::Immediate(reply), metadata)) => {
            LegacyDispatch::Immediate(metadata.finish(reply))
        }
        Err(reply) => LegacyDispatch::Immediate(reply),
    }
}

/// One bounded pending call retains its response dialect until the durable
/// writer completes. Typed Voice replies and legacy app replies cannot mix.
#[cfg(any(target_os = "linux", test))]
struct RequiredCall {
    id: u64,
    stream: std::os::unix::net::UnixStream,
    legacy: Option<lamp_eyes::required_face::runtime::ForgetReply>,
}

#[cfg(any(target_os = "linux", test))]
impl RequiredCall {
    fn finish(mut self, reply: lamp_msgs::required_face::Reply) {
        use std::io::Write;
        let _ = self.stream.set_nonblocking(true);
        if let Some(metadata) = self.legacy {
            let _ = writeln!(self.stream, "{}", metadata.finish(reply));
        } else if let Ok(bytes) = lamp_msgs::required_face::encode_reply(&reply) {
            let _ = self.stream.write_all(&bytes);
            let _ = self.stream.write_all(b"\n");
        }
    }
}

/// A retained frame keeps the same permission hold observed on both sides of
/// its dequeue. Processing it later must not assign a newly granted hold.
#[cfg(any(target_os = "linux", test))]
fn frame_dequeue_hold(before: Option<u64>, after: Option<u64>) -> Option<u64> {
    before.filter(|hold| after == Some(*hold))
}

#[cfg(not(target_os = "linux"))]
fn run(arguments: Arguments) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let _ = arguments;
    Err("the eyes require Linux; no camera was opened".into())
}

#[cfg(target_os = "linux")]
fn run(arguments: Arguments) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // An explicitly requested diagnostic must have a usable judge and bus
    // before loading models or opening sockets/camera. Off keeps the old order.
    let diagnostic_bus = if arguments.mouth_diagnostics {
        let mut bus = lamp_eyes::bus_out::BusOut::from_environment(
            arguments.visits,
            arguments.seems.is_some() || arguments.seems_blendshapes.is_some(),
        )
        .ok_or("--mouth-diagnostics needs LAMP_BUS=on and a usable bus")?;
        bus.enable_mouth_diagnostics()?;
        Some(bus)
    } else {
        None
    };
    use lamp_camera::{
        CaptureConfig, CaptureId, DRIVER_TEARDOWN_BUDGET_US, FrameInterval, MAX_FRAME_BYTES,
        OPEN_BUDGET_US, OperationBudget, PortIo, READ_BUDGET_US, SourceId,
        linux::{LinuxConfig, LinuxPort, UsbIdentity},
    };
    use lamp_eyes::{
        faces::Detector,
        full_look::Head,
        kept::{Kept, Presence},
        picture::Picture,
        sight::{Seen, choose},
        who::{self, Ask, NEAR_ENOUGH, People, Recogniser, Taking, align, ask_of, plain_name},
    };
    use lamp_turn_owner::{BootId, MonoTime};
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::{
        num::NonZeroU64,
        os::unix::net::UnixDatagram,
        time::{Duration, Instant},
    };

    /// A permission older than this is none.
    /// The newest frame is looked at this often at most while there is a
    /// face to follow, and for a few seconds after the last one.
    const LOOK_EVERY: Duration = Duration::from_millis(250);
    /// And this often with nobody there: often enough to notice someone
    /// sitting down within a second, at a quarter of the work. Looking six
    /// times a second all day kept lamp-4ace's processor 8 to 10 degrees
    /// warmer (63 to 64 degrees C with the eyes stopped, 70 to 75 with them),
    /// above the 70 at which its kernel begins to hold it back.
    const GLANCE_EVERY: Duration = Duration::from_millis(600);
    const FOLLOW_FOR: Duration = Duration::from_secs(4);
    /// And this often while one face has sat still (`steady.rs`, #705).
    const STEADY_EVERY: Duration = Duration::from_millis(lamp_eyes::steady::STEADY_EVERY_MS);
    /// Time for STREAMOFF and the buffers' release to return when the camera
    /// is closed, so it is left stopped and freed before its file is closed.
    const STOP: u64 = DRIVER_TEARDOWN_BUDGET_US;
    /// A camera that failed while open is tried again after this.
    const RETRY: Duration = lamp_eyes::reopen::RETRY;
    const REPORT_EVERY: Duration = Duration::from_secs(10);
    /// Who was at the lamp is said for this long after the last look.
    const KNOWN_FOR: Duration = Duration::from_secs(3);

    /// Remembering faces, for the people who asked.
    struct Who {
        recogniser: Recogniser,
        people: People,
        listener: UnixListener,
        /// Isolated v2 owns all gallery writes for its entire enabled lifetime.
        required_trial: bool,
        required: Option<lamp_eyes::required_face::runtime::Runtime>,
        required_calls: Vec<RequiredCall>,
        known_v2: Option<lamp_msgs::required_face::KnownObservation>,
        known: Option<(String, f32, Instant)>,
        looked_for: Option<Instant>,
        /// The passing ids a print was read for, the newest
        /// `who::PRINTED_IDS_KEPT` (`LAMP_FACE_REFOUND`, #4486).
        printed_ids: std::collections::VecDeque<String>,
        /// `LAMP_FACE_STICKY`: a newly seen near face is checked at once
        /// while a name is held (`who::NewFace`).
        new_face: lamp_eyes::who::NewFace,
        /// `LAMP_FACE_REFOUND=on`: a new near id is recognised at once.
        refound: bool,
        taking: Option<(Taking, UnixStream)>,
        /// How often each remembered person comes by is counted
        /// (`--visits on`, #1670).
        visits: bool,
        /// When the day's visits were last looked at for writing.
        scored_looked: Option<Instant>,
        /// The lamp's zone, for the hour the day's visits are written.
        zone: Option<lamp_local_time::LocalTime>,
        /// With `--photo-dir`: the faces added from photos, unconfirmed
        /// until their person says yes, in their own file (#1968).
        unconfirmed: Option<lamp_eyes::photo::Unconfirmeds>,
        /// The unconfirmed face at the lamp now, its passing id under the
        /// faces publisher's boot while speaking is judged (`boot/f3`), and
        /// when it was last seen.
        photo_here: Option<(String, Option<String>, Instant)>,
        /// `LAMP_PHOTO_SPEAKER=on` (#2856): a yes is kept only with that id.
        photo_speaker: bool,
        /// `LAMP_FACE_NO_ASK=on`: a photo's face kept at once, no yes.
        photo_no_ask: bool,
        remember_speaker: bool,
        speaker_anchors: lamp_eyes::remember_speaker::Anchors,
        /// With it on, a yes that passed, waiting for the look forced after
        /// it (`photo::PendingYes`).
        photo_yes: Option<lamp_eyes::photo::PendingYes<UnixStream>>,
        /// When each unconfirmed face was last seen, monotonic, for the end
        /// of a meeting with no answer.
        photo_seen: Vec<(String, u64)>,
        /// When the faces from photos were last looked at for expiry and
        /// meetings with no answer.
        photos_looked: Option<Instant>,
        /// `LAMP_FACE_FULL_CROP=on`: faces cut from the frame at its own
        /// size, and the known person held through a short miss.
        held: lamp_eyes::who::Held,
        /// `LAMP_FACE_STICKY=on`: another enrolled person's first look,
        /// waiting for a second before it takes the name (T4).
        takeover: lamp_eyes::who::Takeover,
        /// `LAMP_FACE_STICKY=on`: who was last matched, for a match again
        /// at the lower bar (T7). In memory only.
        recent: lamp_eyes::who::Recent,
        /// `LAMP_FACE_MISMATCH_LETS_GO=on`: clear prints not like the one
        /// held let them go; a print not clear enough counts neither way.
        mismatch: lamp_eyes::identity::Mismatch,
        /// The bars a check matches at: the product's, or with
        /// `LAMP_FACE_STRICT_MATCH=on` the strict ones.
        bars: lamp_eyes::identity::Bars,
    }
    /// A held check keeps the known file as it was, its time renewed; with
    /// the hold carried to a followed passing id by its print (`who::Held::carry`,
    /// #4885), the known face beside it is rewritten to that id.
    fn keep_held(path: &std::path::Path, who: &Who, carried: bool, near_id: Option<&str>) {
        // With `LAMP_FACE_STICKY`, the held mark first, so no reader takes the
        // held name for a match (`who::known_held_of`).
        if who.held.is_sticky() {
            if let Some((name, ..)) = who.known.as_ref().filter(|_| carried) {
                lamp_eyes::who::keep_known_held(
                    path,
                    name,
                    who.people.id_of(name).as_deref(),
                    near_id,
                );
                return;
            }
            if !lamp_eyes::who::known_unsure_of(path).exists() {
                lamp_eyes::who::mark_held(path);
                lamp_eyes::who::renew_known(path);
                return;
            }
        }
        // Held unsure, the known file moved aside (`who::hold_unsure`): this
        // print keeps them, so it is written again, on the carried id or the
        // one held (#5738).
        let unsure = lamp_eyes::who::known_unsure_of(path).exists();
        if unsure && let Some((name, ..)) = who.known.as_ref() {
            let face = if carried {
                near_id.map(str::to_owned)
            } else {
                lamp_eyes::who::unsure_face(path)
            };
            lamp_eyes::who::keep_known(
                path,
                Some(name),
                who.people.id_of(name).as_deref(),
                face.as_deref(),
            );
            return;
        }
        match who.known.as_ref().filter(|_| carried) {
            Some((name, ..)) => lamp_eyes::who::keep_known(
                path,
                Some(name),
                who.people.id_of(name).as_deref(),
                near_id,
            ),
            None => lamp_eyes::who::renew_known(path),
        }
    }
    /// Counts the remembered person recognised at the lamp, at most once in
    /// sixteen hours, and says how familiar they are (#1670). A count that
    /// cannot be written is said and the level read as it was.
    fn familiar(
        people: &mut People,
        known: Option<&(String, f32, Instant)>,
    ) -> Option<lamp_msgs::FamiliarLevel> {
        let (name, _, _) = known?;
        let now_unix_s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        people.seen(name, now_unix_s);
        people.familiar(name, now_unix_s).map(|level| match level {
            lamp_eyes::who::Familiar::New => lamp_msgs::FamiliarLevel::New,
            lamp_eyes::who::Familiar::Regular => lamp_msgs::FamiliarLevel::Regular,
            lamp_eyes::who::Familiar::Close => lamp_msgs::FamiliarLevel::Close,
        })
    }
    /// A yes or no to being named in Who was here (#1997), saved, and what
    /// the voice is answered; the journal says which, never the name.
    fn visits_reply(people: &mut People, name: &str, yes: bool) -> serde_json::Value {
        let said = if yes { "yes" } else { "no" };
        match people.tell_visits(name, yes) {
            Ok(true) => {
                eprintln!(
                    "lamp-eyes: someone the lamp knows said {said} to being named in Who was here"
                );
                serde_json::json!({ "visits": said })
            }
            Ok(false) => serde_json::json!({"error": "not_known"}),
            Err(_) => serde_json::json!({"error": "storage"}),
        }
    }
    // What a remembering answers, said in the journal with no name: the
    // name kept and the people it replaced (`who::Remembered::answer`), or why
    // not. The journal counts the replaced, never names them.
    fn kept_reply(
        kept: std::result::Result<who::Remembered, who::Refused>,
        visits: bool,
        known: usize,
    ) -> serde_json::Value {
        match kept {
            Ok(kept) => {
                eprintln!(
                    "lamp-eyes: remembered a face; {} replaced; {known} people known",
                    kept.replaced.len()
                );
                // With visits counted, the voice tells them so in one line
                // (the first builder on #1670, 12:19).
                kept.answer(visits)
            }
            // The face is known by another name: the voice asks the person
            // before it is replaced.
            Err(who::Refused::KnownAs(known)) => {
                eprintln!("lamp-eyes: did not remember a face: it is known by another name");
                serde_json::json!({"error": "known_as", "known_as": known})
            }
            // Near someone known by a name one letter off: the voice asks
            // whether they are that person (#2176 row 4).
            Err(who::Refused::NearTo(near)) => {
                eprintln!(
                    "lamp-eyes: did not remember a face: it is near someone known by a near name"
                );
                serde_json::json!({"error": "near_to", "near_to": near})
            }
            // A name the lamp knows, said by a face that isn't near theirs.
            Err(who::Refused::NotLikeThem) => {
                eprintln!(
                    "lamp-eyes: did not remember a face: its name is someone's whose face it isn't"
                );
                serde_json::json!({"error": "not_like_them"})
            }
            // Asked to keep only a face it knows (#7704): the voice asks
            // the face question.
            Err(who::Refused::NotKnown) => {
                eprintln!(
                    "lamp-eyes: did not remember a face: asked for a known face only, it is known as nobody"
                );
                serde_json::json!({"error": "not_known"})
            }
            Err(who::Refused::NotAName) => serde_json::json!({"error": "not_a_name"}),
            Err(who::Refused::Store(error)) => {
                eprintln!("lamp-eyes: could not remember a face: {error}");
                serde_json::json!({"error": "full"})
            }
        }
    }
    /// A face from a photo, confirmed by its person: kept as an ordinary
    /// print, or why not.
    fn keep_photo_yes(who: &mut Who, name: &str) -> serde_json::Value {
        let Some(unconfirmed) = who.unconfirmed.as_mut() else {
            return serde_json::json!({"error": "photos_off"});
        };
        match unconfirmed.confirmed(name) {
            Ok(Some(taken)) => {
                let now_unix_s = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |since| since.as_secs());
                // A face its person confirmed by name: no
                // near-name question (`apart`).
                let kept = who.people.remember_one_replacing(
                    taken.name(),
                    taken.prints(),
                    now_unix_s,
                    false,
                    true,
                );
                if let Err(who::Refused::Store(_)) = &kept {
                    // Refused by the store: unconfirmed again.
                    let _ = unconfirmed.put_back(taken);
                } else {
                    eprintln!("lamp-eyes: a face from a photo was confirmed by its person");
                    who.photo_here = None;
                    who.photo_seen.retain(|(seen, _)| seen != name);
                }
                kept_reply(kept, who.visits, who.people.names().len())
            }
            Ok(None) => serde_json::json!({"error": "not_unconfirmed"}),
            Err(_) => serde_json::json!({"error": "storage"}),
        }
    }
    /// A waiting photo yes ended: kept, or answered why not.
    fn photo_yes_ended(
        who: &mut Who,
        ended: lamp_eyes::photo::YesEnded<UnixStream>,
        known_file: Option<&std::path::Path>,
    ) {
        // The commit point (Fourth's 17:01 on #2856): `fenced` checks the
        // voice's connection right before `confirmed()`. A close observed
        // there refuses and nothing is kept; a close after it cannot undo
        // the save. A close is not an atomic revocation across the two
        // processes: one that lands after this fence is too late.
        let (mut stream, reply) = match ended.fenced() {
            lamp_eyes::photo::YesEnded::Keep(name, stream) => (stream, keep_photo_yes(who, &name)),
            lamp_eyes::photo::YesEnded::Refuse(stream, why) => {
                eprintln!("lamp-eyes: a yes to a face from a photo was not kept: {why}");
                (stream, serde_json::json!({"error": why}))
            }
        };
        answer(&mut stream, reply);
        if let Some(known) = known_file {
            lamp_eyes::who::keep_tellable(
                &lamp_eyes::who::tellable_of(known),
                &who.people.tellable(),
            );
        }
    }
    fn answer(stream: &mut UnixStream, value: serde_json::Value) {
        // A caller that is gone or slow changes nothing here.
        let _ = writeln!(stream, "{value}");
    }

    fn answer_required(stream: &mut UnixStream, reply: lamp_msgs::required_face::Reply) {
        // Never wait for a client while the camera loop is responsible for
        // privacy. A partial/nonreading client has an unknown RPC outcome and
        // must query the same attempt, never guess a rollback.
        let _ = stream.set_nonblocking(true);
        if let Ok(bytes) = lamp_msgs::required_face::encode_reply(&reply) {
            let _ = stream.write_all(&bytes);
            let _ = stream.write_all(b"\n");
        }
    }

    // The photo folder (`/run/lampos-photos` on a lamp, made at boot by the
    // product's tmpfiles, docs/cloud.md), before anything is asked of it.
    // One that can't be made or is open to others stops only photos, never
    // the camera, presence or recognition: each photo asked checks it again
    // (Reviewer-lead on #2273).
    if let Some(dir) = &arguments.photo_dir
        && let Err(error) = lamp_eyes::photo::ready(dir)
    {
        eprintln!("lamp-eyes: photos are off until the photo folder is ready: {error}");
    }
    let detector = Detector::load(&arguments.model)?;
    let load_mesh = || -> Result<_, Box<dyn std::error::Error + Send + Sync>> {
        Ok(match (&arguments.mouth_model, &arguments.mouth_runtime) {
            (Some(model), Some(runtime)) => {
                Some(lamp_eyes::mesh::Mesh::load_with_runtime(model, runtime)?)
            }
            (Some(model), None) => Some(lamp_eyes::mesh::Mesh::load(model)?),
            (None, _) => None,
        })
    };
    // The mouth's pass runs on the look, one mesh a look, with or without
    // --seems-blendshapes: on lamp-52e6 the seems thread meshing every look's
    // crop instead cost 60% of the looks (97 a minute against 234) and gave
    // 39 of them the lips (#3158). A seems read due on the face it meshed
    // takes the same points.
    let mut mesh = load_mesh()?;
    // With --seems and/or --seems-blendshapes, how the near face seems
    // (#1671), each reader on its own: the reads, and how many there were
    // and how long they took, for the journal once a minute. With both, the
    // two run side by side for the measure (the first builder, 09:51).
    /// One read's outcome, how long it took, when its face was seen, and
    /// for Blendshape V2 that face's passing id and whether its eyes looked
    /// toward the lamp (`looking`, #7442). A gaze-only read (no yes, with
    /// LAMP_EYES_PITCH_GAZE=on) is `Ok(None)`: no kind, only `looking`.
    type SeemsRead = (
        Result<Option<lamp_msgs::HumanSeems>, String>,
        Duration,
        u64,
        Option<(u32, Option<bool>)>,
    );
    /// One face offered to the seems worker: the look's mesh points or its
    /// crop, the eye line, when it was seen, its passing id, and whether
    /// the read is gaze-only (`seems::Due::GazeOnly`, #7442).
    type SeemsOffer = (
        lamp_eyes::blendshapes::Input,
        (f32, f32),
        u64,
        Option<u32>,
        bool,
    );
    enum Reader {
        FerPlus(lamp_eyes::seems::Reader),
        /// On its own thread: the look offers the face's mesh points, or
        /// its crop for the thread's own mesh when the look did not mesh
        /// it, newest only, and takes the reads that are done.
        Blendshapes {
            latest: lamp_eyes::latest::Latest<SeemsOffer>,
            done: std::sync::mpsc::Receiver<SeemsRead>,
        },
    }
    struct Seems {
        reader: Reader,
        read_at: Option<Instant>,
        reads: u32,
        spent: Duration,
        /// The longest read: the most one look was held back by it.
        longest: Duration,
        told_at: Instant,
    }
    let mut readers = Vec::new();
    if let Some(model) = &arguments.seems {
        readers.push(Reader::FerPlus(lamp_eyes::seems::Reader::load(model)?));
    }
    if let Some(model) = &arguments.seems_blendshapes {
        let reader = lamp_eyes::blendshapes::Reader::load(model)?.with_brow_low(
            std::env::var(lamp_eyes::blendshapes::BROW_LOW_ENVIRONMENT)
                .ok()
                .as_deref()
                == Some("on"),
        );
        let mut mesh = load_mesh()?.ok_or("--seems-blendshapes needs --mouth-model")?;
        let (latest, done) = lamp_eyes::latest::worker(
            "eyes-seems",
            move |(input, eye_line, at_us, id, gaze_only): SeemsOffer| -> SeemsRead {
                let began = Instant::now();
                let landmarks = match input {
                    lamp_eyes::blendshapes::Input::Landmarks(landmarks) => Ok(landmarks),
                    lamp_eyes::blendshapes::Input::Crop(crop) => {
                        mesh.landmarks_of(crop).map_err(|error| error.to_string())
                    }
                };
                let mut looking = None;
                let read = landmarks.and_then(|landmarks| {
                    let points = lamp_eyes::blendshapes::points(&landmarks, eye_line)
                        .ok_or("no face to read")?;
                    let (read, gaze) = reader
                        .read_looking(&points, gaze_only)
                        .map_err(|error| error.to_string())?;
                    looking = gaze;
                    Ok(read)
                });
                (read, began.elapsed(), at_us, id.map(|id| (id, looking)))
            },
        )?;
        readers.push(Reader::Blendshapes { latest, done });
    }
    let mut seems: Vec<Seems> = readers
        .into_iter()
        .map(|reader| Seems {
            reader,
            read_at: None,
            reads: 0,
            spent: Duration::ZERO,
            longest: Duration::ZERO,
            told_at: Instant::now(),
        })
        .collect();
    // Whether the lamp's yes to face reads, for everyone it sees, was there
    // at the last ask, for the journal's one line each time it changes.
    let mut face_yes_told: Option<bool> = None;
    // With --seems-log, each read's time, kind, confidence and reader, for
    // the measure (#1671, step 0): nothing of whose face.
    let mut seems_log = match &arguments.seems_log {
        Some(path) => Some(lamp_eyes::seems_log::Log::open(path)?),
        None => None,
    };
    // With --mouth-on-heard on, the voice's lines (`voice/heard`), so the
    // mesh runs only while one is heard; with LAMP_EYES_SPEAKING_HEARD=on,
    // so a face is read speaking only while one is.
    let heard_asked = std::env::var(lamp_eyes::speaking::HEARD_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on");
    let speaking_heard = heard_asked
        && std::env::var("LAMP_BUS").ok().as_deref() == Some("on")
        && std::env::var("LAMP_EYES_SPEAKING").ok().as_deref() == Some("on");
    if heard_asked && !speaking_heard {
        eprintln!(
            "lamp-eyes: LAMP_EYES_SPEAKING_HEARD=on needs LAMP_BUS=on and LAMP_EYES_SPEAKING=on: nothing changes"
        );
    }
    if std::env::var(lamp_eyes::speaking::ONE_FACE_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on")
    {
        if speaking_heard {
            eprintln!(
                "lamp-eyes: LAMP_EYES_SPEAKING_ONE_FACE=on: while a line is heard, the one face near enough to be at the lamp is read speaking (from: heard, never a remember-speaker anchor) when its window passed the mesh read's refusals, its turn was measured at {} deg or less and its mouth moved {} or more; with two or more, LAMP_EYES_SPEAKING_HEARD's reading",
                lamp_eyes::speaking::ONE_FACE_MOST_TURN_DEG,
                lamp_eyes::speaking::ONE_FACE_LEAST_MOVEMENT
            );
        } else {
            eprintln!(
                "lamp-eyes: LAMP_EYES_SPEAKING_ONE_FACE=on without LAMP_EYES_SPEAKING_HEARD=on: nothing changes"
            );
        }
    }
    let subscribe_heard = || -> Result<_, Box<dyn std::error::Error + Send + Sync>> {
        Ok(lamp_bus::Bus::from_environment()?.subscribe_typed(
            lamp_msgs::Speech::TOPICS[0],
            "eyes_mouth",
            lamp_msgs::Speech::TYPE,
        )?)
    };
    // With LAMP_EYES_SPEECH_OWN=on too (#9157), the line gate is the eyes'
    // own speech detector's spans on mic2/audio, in place of voice/heard. A
    // model or a bus that cannot be had is said once and the switch is
    // dropped: the gate reads voice/heard as without it.
    let own_asked = lamp_eyes::own_speech::on(
        std::env::var(lamp_eyes::own_speech::ENVIRONMENT)
            .ok()
            .as_deref(),
    );
    let own_speech = if own_asked && speaking_heard {
        let model = lamp_eyes::own_speech::model_path();
        // SPAN's voice line by its speech marks needs LAMP_EYES_HEARD_ACTIVITY,
        // as without the eyes' own detector.
        let voice_line = std::env::var(lamp_eyes::mesh::HEARD_ACTIVITY_ENVIRONMENT)
            .ok()
            .as_deref()
            == Some("on");
        match lamp_eyes::own_speech::start(&model, voice_line) {
            Ok(spans) => {
                eprintln!(
                    "lamp-eyes: LAMP_EYES_SPEECH_OWN=on: the speaking read's line is the eyes' own speech spans on {} (Silero VAD, {}) or the voice's own speech parts on voice/activity, in place of voice/heard",
                    lamp_eyes::own_speech::TOPIC,
                    model.display()
                );
                Some(spans)
            }
            Err(error) => {
                eprintln!(
                    "lamp-eyes: LAMP_EYES_SPEECH_OWN=on but its detector cannot start ({error}): voice/heard's line, as without it"
                );
                None
            }
        }
    } else {
        if own_asked {
            eprintln!(
                "lamp-eyes: LAMP_EYES_SPEECH_OWN=on without LAMP_EYES_SPEAKING_HEARD in force: nothing changes"
            );
        }
        None
    };
    // With LAMP_EYES_SPEAKING_HEARD alone, a bus that cannot be read is said
    // once and the switch is dropped (`speaking_heard_lost`): the eyes start
    // and read speaking as without it. --mouth-on-heard needs it, as before.
    let mut speaking_heard_lost = false;
    // With LAMP_EYES_SPEECH_OWN in force the eyes' own spans are the line
    // (`own_speech::feed_heard`), for --mouth-on-heard too: voice/heard is
    // not read.
    let mut heard_lines = if own_speech.is_some() {
        None
    } else if arguments.mouth_on_heard {
        Some(subscribe_heard()?)
    } else if speaking_heard {
        match subscribe_heard() {
            Ok(lines) => Some(lines),
            Err(error) => {
                eprintln!(
                    "lamp-eyes: LAMP_EYES_SPEAKING_HEARD=on but voice/heard cannot be read ({error}): read as without it"
                );
                speaking_heard_lost = true;
                None
            }
        }
    } else {
        None
    };
    // With LAMP_EYES_HEARD_ACTIVITY=on too (development, #9157): the voice's
    // own detector (`voice/activity`) opens the line while the words come,
    // as the product voice says a line on voice/heard only once finished.
    let mut activity_lines = if speaking_heard
        && heard_lines.is_some()
        && std::env::var(lamp_eyes::mesh::HEARD_ACTIVITY_ENVIRONMENT)
            .ok()
            .as_deref()
            == Some("on")
    {
        let subscribe = || -> Result<_, Box<dyn std::error::Error + Send + Sync>> {
            Ok(lamp_bus::Bus::from_environment()?.subscribe_typed(
                lamp_msgs::PersonActivity::TOPIC,
                "eyes_activity",
                lamp_msgs::PersonActivity::TYPE,
            )?)
        };
        match subscribe() {
            Ok(activity) => {
                eprintln!(
                    "lamp-eyes: {}=on: a line is heard from the voice's own speech marks (voice/activity) too",
                    lamp_eyes::mesh::HEARD_ACTIVITY_ENVIRONMENT
                );
                Some(activity)
            }
            Err(error) => {
                eprintln!(
                    "lamp-eyes: {}=on but voice/activity cannot be read ({error}): lines from voice/heard alone",
                    lamp_eyes::mesh::HEARD_ACTIVITY_ENVIRONMENT
                );
                None
            }
        }
    } else {
        None
    };
    let mut heard = lamp_eyes::mesh::Heard::default();
    let span_asked = std::env::var(lamp_eyes::speaking::SPAN_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on");
    // SPAN's line: the eyes' own spans (LAMP_EYES_SPEECH_OWN), else
    // voice/activity's. With neither the switch is dropped (below), never
    // `no` for every face.
    let span_lost =
        span_asked && !(speaking_heard && (activity_lines.is_some() || own_speech.is_some()));
    let span_on = span_asked && !span_lost;
    if span_on {
        // Its line as read here: the voice's speech marks (voice/activity),
        // the eyes' own spans (LAMP_EYES_SPEECH_OWN), or both joined.
        let marks = format!(
            "the voice's speech marks until {} ms past the last",
            lamp_eyes::mesh::SPAN_HOLD_US / 1_000
        );
        // With the eyes' own detector, the voice's marks come in through it
        // (`own_speech::start`'s voice line) when LAMP_EYES_HEARD_ACTIVITY is on;
        // without it, through `activity_lines`.
        let heard_activity = std::env::var(lamp_eyes::mesh::HEARD_ACTIVITY_ENVIRONMENT)
            .ok()
            .as_deref()
            == Some("on");
        let line = match (
            own_speech.is_some(),
            activity_lines.is_some() || heard_activity,
        ) {
            (true, true) => format!("{marks}, joined with the eyes' own spans"),
            (true, false) => "the eyes' own spans; voice/activity is not read".to_owned(),
            (false, _) => marks,
        };
        eprintln!(
            "lamp-eyes: {}=on: while its line is open ({line}), the one near face is read speaking, vetoed when its Light-ASD reads since the line began average under {}; with two or more, LAMP_EYES_SPEAKING_HEARD's reading; with none open, no",
            lamp_eyes::speaking::SPAN_ENVIRONMENT,
            lamp_eyes::speaking::SPAN_ASD_VETO
        );
        if std::env::var(lamp_eyes::asd::ENVIRONMENT).ok().as_deref() != Some("on") {
            eprintln!(
                "lamp-eyes: {}=on without LAMP_EYES_SPEAKING_ASD=on: no Light-ASD read, so nothing is vetoed",
                lamp_eyes::speaking::SPAN_ENVIRONMENT
            );
        }
    }
    // With LAMP_EYES_ASD_LONG_SPAN=on (development, #9157): SPAN's veto also
    // reads the face's last Light-ASD second once a line is over 10 s old.
    if std::env::var(lamp_eyes::speaking::LONG_SPAN_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on")
    {
        if span_on {
            eprintln!(
                "lamp-eyes: {}=on: once SPAN's line is over {} s old, a yes is also no when the face's last Light-ASD read averages under {}",
                lamp_eyes::speaking::LONG_SPAN_ENVIRONMENT,
                lamp_eyes::speaking::LONG_SPAN_AFTER_US / 1_000_000,
                lamp_eyes::speaking::LONG_SPAN_ASD_VETO
            );
        } else {
            eprintln!(
                "lamp-eyes: {}=on without {} in force: read as without it",
                lamp_eyes::speaking::LONG_SPAN_ENVIRONMENT,
                lamp_eyes::speaking::SPAN_ENVIRONMENT
            );
        }
    }
    // With LAMP_EYES_ASD_CARRY=on (development, #9157): a SPAN line with no
    // Light-ASD read of its own yet takes the one near face's last veto.
    if std::env::var(lamp_eyes::speaking::CARRY_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on")
    {
        if span_on {
            eprintln!(
                "lamp-eyes: {}=on: while a SPAN line has no Light-ASD read of its own yet, the lone face reads no if its own reads, as they stood at its last look judged on reads, averaged under {} over {} s or more of its sound, the newest at most {} s old",
                lamp_eyes::speaking::CARRY_ENVIRONMENT,
                lamp_eyes::speaking::SPAN_ASD_VETO,
                lamp_eyes::speaking::CARRY_SOUND_US / 1_000_000,
                lamp_eyes::speaking::CARRY_US / 1_000_000
            );
        } else {
            eprintln!(
                "lamp-eyes: {}=on without {} in force: read as without it",
                lamp_eyes::speaking::CARRY_ENVIRONMENT,
                lamp_eyes::speaking::SPAN_ENVIRONMENT
            );
        }
    }
    if span_lost {
        eprintln!(
            "lamp-eyes: {}=on needs LAMP_EYES_SPEAKING_HEARD and a line to read, LAMP_EYES_SPEECH_OWN in force or a readable LAMP_EYES_HEARD_ACTIVITY: dropped, read as without it",
            lamp_eyes::speaking::SPAN_ENVIRONMENT
        );
    }
    // With LAMP_EYES_ASD_LOOK_WAITS=on (development, #9157): a look due while
    // Light-ASD asks lamp-npu waits for it, at most ASD_LOOK_WAIT, instead of
    // falling to the CPU: a slow CPU look stops the frames being read and
    // the camera drops them (9 Dec: 22.5 of 25 a second, gaps a second apart).
    // While lamp-npu runs looks first (its answers say `looks_first`), it
    // holds Light-ASD for the look instead, so this one stands aside, said
    // once (`npu::asd_look_waits`).
    let asd_look_waits = std::env::var("LAMP_EYES_ASD_LOOK_WAITS").ok().as_deref() == Some("on");
    const ASD_LOOK_WAIT: Duration = Duration::from_millis(400);
    let mut asd_look_waited: u64 = 0;
    let mut asd_look_waits_aside_said = false;
    // With LAMP_EYES_YAWN=on (#3709): the largest face's yawns, from the
    // look's own mesh and, while its mouth is open wide, a Blendshape V2 read
    // of its points on a thread of its own, so the look never waits (the
    // reviewer-lead on #3842, as the seems read's #2872); and only while the
    // face-expressions yes is kept (asked at most every 2 s).
    /// One look's largest face for the yawn thread: the grant its frame was
    /// captured under (`yawn::Grant`), the frame's time, and its
    /// `mouth_open` with, while open wide, its Blendshape V2 points.
    type YawnOffer = (lamp_eyes::yawn::Grant, u64, Option<(f32, Option<Vec<f32>>)>);
    let mut yawning = match (&arguments.seems_blendshapes, mesh.is_some()) {
        (Some(model), true)
            if std::env::var(lamp_eyes::yawn::ENVIRONMENT).as_deref() == Ok("on") =>
        {
            let reader = lamp_eyes::blendshapes::Reader::load(model)?;
            let mut yawns = lamp_eyes::yawn::Generations::default();
            let (offer, yawned) = lamp_eyes::latest::worker(
                "eyes-yawn",
                move |(grant, frame_us, face): YawnOffer| -> Option<(lamp_eyes::yawn::Grant, u64)> {
                    let mouth = face.map(|(open, points)| {
                        let scores = points
                            .and_then(|points| reader.scores(&points).ok())
                            .and_then(|scores| lamp_eyes::blendshapes::yawn_scores(&scores));
                        lamp_eyes::yawn::Mouth {
                            open,
                            smile: scores.map(|(smile, _)| smile),
                            brow_up: scores.map(|(_, up)| up),
                        }
                    });
                    yawns.look(grant, mouth, frame_us)
                },
            )?;
            Some((offer, yawned, None::<(Instant, bool)>, 0u64))
        }
        _ => {
            if std::env::var(lamp_eyes::yawn::ENVIRONMENT).as_deref() == Ok("on") {
                eprintln!(
                    "lamp-eyes: {} is on without --mouth-model and --seems-blendshapes: no yawn is counted",
                    lamp_eyes::yawn::ENVIRONMENT
                );
            }
            None
        }
    };
    // Resolve once, outside the camera loop. Missing lampos fails closed.
    let cloud_uid = lamp_ipc::caller::uid_named("lampos");
    // `LAMP_FACE_STRICT_MATCH=on`: the stricter match and hold bars.
    let strict = lamp_eyes::identity::strict_on();
    let mut who = match &arguments.who {
        Some((model, people_path, socket)) => {
            let recogniser = Recogniser::load(model)?;
            let required_trial = std::env::var(lamp_eyes::required_face::runtime::ENVIRONMENT)
                .as_deref()
                == Ok("on");
            let people = if required_trial {
                People::inert_for_required_face(people_path.clone())
            } else {
                People::open(people_path.clone())?
            };
            // Who was here's names (#1997): those who said yes, as they are now.
            if let Some(known) = &arguments.known_file {
                lamp_eyes::who::keep_tellable(
                    &lamp_eyes::who::tellable_of(known),
                    &people.tellable(),
                );
            }
            match std::fs::remove_file(socket) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
            let listener = UnixListener::bind(socket)?;
            listener.set_nonblocking(true)?;
            eprintln!(
                "lamp-eyes: remembers a face when asked; {} people known",
                people.names().len()
            );
            if lamp_eyes::who::full_crop_on() {
                eprintln!(
                    "lamp-eyes: {}=on: faces cut from the frame at its own size, the one known held {} s through a miss",
                    lamp_eyes::who::FULL_CROP_ENVIRONMENT,
                    lamp_eyes::who::KNOWN_HOLD.as_secs()
                );
            }
            Some(Who {
                recogniser,
                people,
                listener,
                required_trial,
                required: None,
                required_calls: Vec::with_capacity(4),
                known_v2: None,
                known: None,
                looked_for: None,
                printed_ids: std::collections::VecDeque::new(),
                new_face: lamp_eyes::who::NewFace::default(),
                refound: lamp_eyes::who::refound_on(),
                taking: None,
                visits: arguments.visits && !required_trial,
                scored_looked: None,
                zone: arguments
                    .visits
                    .then(|| match lamp_local_time::LocalTime::zone("system") {
                        Ok(zone) => Some(zone),
                        Err(error) => {
                            eprintln!(
                                "lamp-eyes: the lamp's zone can't be read ({error}); visits are written at 03:00 UTC"
                            );
                            None
                        }
                    })
                    .flatten(),
                unconfirmed: arguments.photo_dir.as_ref().filter(|_| !required_trial).map(|_| {
                    lamp_eyes::photo::Unconfirmeds::open(
                        lamp_eyes::photo::Unconfirmeds::beside(people_path),
                    )
                }),
                photo_here: None,
                photo_speaker: lamp_eyes::photo::speaker_from_environment(),
                photo_no_ask: lamp_eyes::photo::no_ask_from_environment(),
                remember_speaker: lamp_eyes::remember_speaker::from_environment() && !required_trial,
                speaker_anchors: lamp_eyes::remember_speaker::Anchors::default(),
                photo_yes: None,
                photo_seen: Vec::new(),
                photos_looked: None,
                held: lamp_eyes::who::Held::new(lamp_eyes::who::hold_on(
                    lamp_eyes::who::full_crop_on(),
                    lamp_eyes::who::known_hold_on(),
                ))
                .following(lamp_eyes::bus_out::follows_from_environment())
                .unsure_holds(lamp_eyes::who::known_unsure_on())
                .holds_on_id(lamp_eyes::who::known_on_id_on())
                .sticky(lamp_eyes::who::sticky_on())
                .follows_near(lamp_eyes::who::follow_near_new_id_on())
                .follows_within_gap(lamp_eyes::who::session_person_on())
                .holds_at(if strict {
                    lamp_eyes::identity::STRICT_HOLD
                } else {
                    lamp_eyes::who::HOLD_LIKENESS
                }),
                takeover: lamp_eyes::who::Takeover::default(),
                recent: lamp_eyes::who::Recent::default(),
                mismatch: lamp_eyes::identity::Mismatch::from_environment(),
                bars: lamp_eyes::identity::Bars::of(strict),
            })
        }
        None => None,
    };
    if strict && who.is_some() {
        eprintln!(
            "lamp-eyes: a match needs {}, a miss still like the one held {} (LAMP_FACE_STRICT_MATCH)",
            lamp_eyes::identity::STRICT_SAME,
            lamp_eyes::identity::STRICT_HOLD
        );
    }
    // Said once, so a trial can tell the switch took.
    if let Some(gate) = who.as_ref().and_then(|who| who.mismatch.gate) {
        eprintln!(
            "lamp-eyes: {} clear prints in a row under {} to the one held let them go, or {} of any score from whole faces scored {} or more, {} px or more between the eyes and turned at most {} deg; a print scored under {}, eyes under {} px apart, turned over {} deg, tilted over {} deg or cut off at the picture's edge is not clear; a new face away from the one held counts neither way while they were seen at their place within {} ms (LAMP_FACE_MISMATCH_LETS_GO)",
            gate.after,
            gate.below,
            gate.after_any,
            gate.least_any_score,
            gate.least_any_eyes_px,
            gate.most_any_turned_deg,
            gate.least_score,
            gate.least_eyes_px,
            gate.most_turned_deg,
            gate.most_tilted_deg,
            gate.away_while_seen_ms
        );
    }
    // A socket file left by an earlier run is not a listener: replace it.
    match std::fs::remove_file(&arguments.permit_socket) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let permits = UnixDatagram::bind(&arguments.permit_socket)?;
    let out = UnixDatagram::unbound()?;
    out.set_nonblocking(true)?;
    let tell = |seen: Seen| {
        if let Ok(text) = serde_json::to_vec(&seen) {
            // A body that is absent or slow changes nothing here.
            let _ = out.send_to(&text, &arguments.body_socket);
        }
    };

    let source = SourceId::new("lamp-eyes").map_err(|error| format!("{error:?}"))?;
    let mut boot = [0u8; 16];
    boot[..4].copy_from_slice(&std::process::id().to_le_bytes());
    boot[4..12].copy_from_slice(&lamp_ipc::monotonic_us().to_le_bytes());
    boot[15] = 1;
    let worker = BootId::new(boot).map_err(|error| format!("{error:?}"))?;
    let budget = |micros: u64| {
        let now = MonoTime::from_micros(lamp_ipc::monotonic_us());
        OperationBudget {
            started_at: now,
            deadline: now.checked_add(micros).unwrap_or(now),
        }
    };

    let mut kept = arguments.sight_file.clone().map(Kept::new);
    // A full look's still, in its own file.
    // Up to the larger bound: an ask may name a side of its own (#941).
    let mut still_kept = arguments
        .full_look_file
        .clone()
        .map(|path| Kept::up_to(path, lamp_eyes::full_look::LARGE_MOST_BYTES));
    // A full look (#836): the one still asked for, when it was written, and
    // where the body says how its joints are. A camera that did not open at
    // the full size is opened at the working size the next time.
    let mut wanted: Option<lamp_eyes::full_look::Wanted> = None;
    // The ask that is wanted: its id, written with its still, and its size.
    let mut wanted_ask = lamp_eyes::full_look::Ask { id: 0, side: None };
    let mut still_at: Option<Instant> = None;
    // Opens in a row that failed, and when to try the full size again
    // after falling back to the working size.
    let mut failures = 0u32;
    // Opens in a row that did not open, and the USB resets of a stuck
    // camera (#2126); apart from `failures`, which the full size's turns
    // also set.
    let mut reopen = lamp_eyes::reopen::Reopen::default();
    let mut helper_asked = None;
    // Without `--device`: why no one camera was found, said once while it
    // stays so, and the port it was last found on.
    let (mut not_found, mut found_on): (Option<String>, Option<String>) = (None, None);
    let mut upgrade = lamp_eyes::full_look::Upgrade::default();
    // A computer's fast stream (`--frames-socket`): its reader, and the
    // size and rate the camera was last opened at, to reopen it when they
    // no longer agree.
    let mut tap = match &arguments.frames_socket {
        Some(path) => Some(
            lamp_eyes::tap::Tap::bind(path)
                .map_err(|error| format!("frames socket {}: {error}", path.display()))?,
        ),
        None => None,
    };
    // The camera's size as opened, and whether for a frames reader. It is
    // always opened at its one rate, 25 fps with the fast buffers (#10152).
    let mut opened_as: Option<((u32, u32), bool)> = None;
    // The camera's private frame link for lamp-seen (`--frame-link`, #6543):
    // checked here, bound only while the camera is permitted.
    // Its boots come from a private file, never argv; no file, no link.
    let mut frame_link = match arguments.frame_link.clone() {
        Some((path, boots)) => {
            match lamp_eyes::frame_link::boots_from(&boots, &path)
                .map_err(|error| format!("frame link boots {}: {error}", boots.display()))?
            {
                Some((controller, reader)) => Some(
                    lamp_eyes::frame_link::FrameLink::new(
                        lamp_eyes::frame_link::Config {
                            path: path.clone(),
                            controller,
                            reader,
                        },
                        MAX_FRAME_BYTES,
                        lamp_ipc::monotonic_us(),
                    )
                    .map_err(|error| format!("frame link {}: {error}", path.display()))?,
                ),
                None => {
                    eprintln!(
                        "lamp-eyes: frame link: no boots file at {}, so no link is served",
                        boots.display()
                    );
                    None
                }
            }
        }
        None => None,
    };
    // The size the camera opened at, for the frame link's metadata.
    let mut opened_mode = (0u32, 0u32);
    let joints_bus = arguments
        .full_look
        .and_then(|_| lamp_bus::Bus::from_environment().ok());
    let mut joints_read_at: Option<Instant> = None;
    let mut head = Head::Absent;
    // Every frame the camera has given, and the bytes of the newest.
    let (mut frames_all, mut newest) = (0u64, 0usize);
    // The near face's size, said on eyes/near with the eyes' bus on (#10152).
    let mut presence = Presence::from_environment();
    // The faces in view, for whoever listens on the lamp's bus.
    let mut bus_out = if arguments.mouth_diagnostics {
        diagnostic_bus
    } else {
        lamp_eyes::bus_out::BusOut::from_environment(
            arguments.visits,
            arguments.seems.is_some() || arguments.seems_blendshapes.is_some(),
        )
    };
    // The camera stream for any program on the lamp (`camera/image`, #9416):
    // whenever the bus is on, the camera's own newest
    // frame in a file the group may read, said after each one. Removed with
    // the working frame at every close below.
    let mut camera_image = lamp_eyes::camera_image::CameraImage::from_environment();
    // With LAMP_EYES_NPU=shadow or on (#8964), YuNet is asked of lamp-npu's
    // `faces` too; unset (`None`), each look runs the CPU detector alone,
    // exactly as before.
    let mut npu = lamp_eyes::npu::Npu::from_environment();
    // With LAMP_EYES_SPEAKING_ASD=on (#9157): Light-ASD reads the near faces
    // while a line is heard, on a thread of its own; with any part it needs
    // missing, said once, and LAMP_EYES_SPEAKING_HEARD's reading stands.
    // With LAMP_EYES_ASD_MFCC=own too (#9157), its MFCCs are the eyes' own,
    // made from mic2/audio on the speech detector's thread, which it needs:
    // without LAMP_EYES_SPEECH_OWN in force, said once, and the voice's
    // socket as without it.
    let mfcc_own = lamp_eyes::asd::mfcc::own_for(
        std::env::var(lamp_eyes::asd::mfcc::ENVIRONMENT)
            .ok()
            .as_deref(),
    );
    let mut asd = if lamp_eyes::asd::on() {
        start_asd(
            speaking_heard,
            bus_out.is_some(),
            own_speech.as_ref().filter(|_| mfcc_own),
        )
    } else {
        None
    };
    if mfcc_own && asd.is_none() {
        eprintln!(
            "lamp-eyes: {}=own without Light-ASD's read in force: nothing changes",
            lamp_eyes::asd::mfcc::ENVIRONMENT
        );
    } else if mfcc_own && own_speech.is_none() {
        eprintln!(
            "lamp-eyes: {}=own without LAMP_EYES_SPEECH_OWN in force: the voice's MFCCs at {}, as without it",
            lamp_eyes::asd::mfcc::ENVIRONMENT,
            lamp_eyes::asd::MFCC_SOCKET
        );
    }
    if let (Some(asd), Some(bus)) = (asd.as_ref(), bus_out.as_mut()) {
        bus.set_asd(asd.verdicts.clone());
    }
    // SPAN with Light-ASD asked and none started: nothing to veto by, so
    // each look reads as without SPAN (`speaking::Mouths`), said once here.
    if span_on && lamp_eyes::asd::on() && asd.is_none() {
        eprintln!(
            "lamp-eyes: {}=on with {}=on and no Light-ASD read (above): LAMP_EYES_SPEAKING_HEARD's reading until the eyes start again",
            lamp_eyes::speaking::SPAN_ENVIRONMENT,
            lamp_eyes::asd::ENVIRONMENT
        );
    }
    // The last look's near faces, in the frame's pixels, for the read's
    // crops of every frame until the next look.
    let mut asd_faces: Vec<(u32, lamp_eyes::asd::FaceBox)> = Vec::new();
    // Whether `asd_faces` is a look's not yet offered with a frame: the read
    // moves a held box toward the next look's.
    let mut asd_fresh = false;
    // The capture time of the frame that look was made on.
    let mut asd_look_us: u64 = 0;
    // With `,asd` (#9157): the next look's due, said to lamp-npu with each
    // `faces` ask and kept here: no look begins before it.
    let next_look = npu.as_ref().and_then(|npu| npu.next_look.clone());
    if who.is_some()
        && let Some(bus) = bus_out.as_mut()
    {
        bus.activity_by_face();
    }
    // LAMP_EYES_SPEAKING_HEARD whose voice/heard could not be read: the
    // speaking read goes on as without it, never `no` for want of a line.
    if speaking_heard_lost && let Some(bus) = bus_out.as_mut() {
        bus.drop_speaking_heard();
    }
    if span_lost && let Some(bus) = bus_out.as_mut() {
        bus.drop_speaking_span();
    }
    // With LAMP_TURN_TO_ANSWERED=on, the face seen asking is the one sent
    // to the body while the voice answers (#1810), read off the bus.
    let mut answered = lamp_eyes::answered::from_environment();
    if answered.is_some() && bus_out.is_none() {
        eprintln!(
            "lamp-eyes: {} is on without the bus (LAMP_BUS=on): the lamp does not turn to the one it answers",
            lamp_eyes::answered::ENVIRONMENT
        );
        answered = None;
    }
    if answered.is_some()
        && std::env::var(lamp_eyes::speaking::ENVIRONMENT)
            .ok()
            .as_deref()
            != Some("on")
    {
        eprintln!(
            "lamp-eyes: {} is on without {}=on: no face reads speaking, so the lamp turns to nobody it answers",
            lamp_eyes::answered::ENVIRONMENT,
            lamp_eyes::speaking::ENVIRONMENT
        );
    }
    if std::env::var(lamp_eyes::speaking::OUTLIER_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on")
        && std::env::var(lamp_eyes::speaking::ENVIRONMENT)
            .ok()
            .as_deref()
            != Some("on")
    {
        eprintln!(
            "lamp-eyes: {} is on without {}=on: no mouth is read, so nothing is dropped",
            lamp_eyes::speaking::OUTLIER_ENVIRONMENT,
            lamp_eyes::speaking::ENVIRONMENT
        );
    }
    // With LAMP_EYES_SPEAKING_ALL_FACES=on, more than the largest face's
    // mouth is meshed each look (the first builder's 08:49 on Queue #3126).
    let all_faces_meshed = std::env::var(lamp_eyes::mesh::ALL_FACES_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on");
    if all_faces_meshed && mesh.is_none() {
        eprintln!(
            "lamp-eyes: {} is on without --mouth-model: no mouth is meshed",
            lamp_eyes::mesh::ALL_FACES_ENVIRONMENT
        );
    }
    let mouth_full_look = std::env::var(lamp_eyes::mesh::FULL_LOOK_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on");
    // With LAMP_EYES_SPEAKING_STEADY=on (#4558), what the body says of its
    // joints, read each look, so the mouths leave out the head's own moves.
    let steady_bus = (std::env::var(lamp_eyes::speaking::STEADY_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on"))
    .then(|| lamp_bus::Bus::from_environment().ok())
    .flatten();
    let mut joint_history = lamp_eyes::speaking::JointHistory::default();
    let voice_bus = answered
        .as_ref()
        .and_then(|_| lamp_bus::Bus::from_environment().ok());
    // Faces that never move, left out when asked.
    let mut still = arguments.leave_still.then(lamp_eyes::still::Still::default);
    let mut epoch = 0u64;
    let mut port: Option<LinuxPort> = None;
    let permit = std::sync::Arc::new(lamp_eyes::permit::Permit::listen(permits)?);
    if let Some(who) = who.as_mut().filter(|who| who.required_trial)
        && let Some((_, people_path, _)) = &arguments.who
    {
        let permission = std::sync::Arc::clone(&permit);
        who.required = Some(lamp_eyes::required_face::runtime::Runtime::start(
            people_path.clone(),
            std::sync::Arc::new(move || permission.held()),
        )?);
        if let Some(path) = &arguments.known_file {
            lamp_eyes::who::keep_required_known(path, None);
        }
    }
    // The receipt the voice asked for a close, said once the camera is shut.
    let mut receipt = lamp_eyes::permit::CloseReceipt::default();
    let mut retry_at = Instant::now();
    let mut frame = vec![0u8; MAX_FRAME_BYTES];
    // Bytes of a frame that has not been looked at yet.
    let mut latest: Option<usize> = None;
    // When that frame was captured, monotonic µs: a photo yes is looked at
    // only on a frame from after it (#2856).
    let mut latest_us = 0u64;
    let mut latest_hold = None;
    let mut looked_at = Instant::now();
    let mut face_at: Option<Instant> = None;
    // When any face was last found, even one too small to follow: with
    // `--look-on-change`, a frame like the last needs no detector only
    // once nobody has been found for a while.
    let mut any_face_at: Option<Instant> = None;
    let mut change = arguments.look_on_change.then(|| {
        let mut change = lamp_eyes::change::Change::default();
        if arguments.change_persist {
            change.persist_2();
        }
        change
    });
    // With it, the lamp's own light, read from the bus at each glance: a
    // change while the ring's light changes is the lamp's own.
    let own_bus = arguments
        .look_on_change
        .then(|| lamp_bus::Bus::from_environment().ok())
        .flatten();
    let mut own_light = lamp_eyes::change::OwnLight::default();
    // With --glance-log, each compared glance's change counts and cell mask,
    // no picture, for replaying the change bar's rules offline.
    let mut glance_log = match &arguments.glance_log {
        Some(path) => {
            if let Some(change) = change.as_mut() {
                change.keep_glances();
            }
            Some(lamp_eyes::glance_log::Log::open(path)?)
        }
        None => None,
    };
    // With --record on, each look's frame and what the eyes made of it, for
    // measuring vision offline (`lamp_eyes::record`, docs/vision-eval.md).
    let mut recorder = if arguments.record {
        let recorder = lamp_eyes::record::Recorder::open(Path::new(lamp_eyes::record::DIR))?;
        eprintln!(
            "lamp-eyes: recording each look in {}",
            recorder.folder().display()
        );
        Some(recorder)
    } else {
        None
    };
    // Whether one face has sat still long enough to look half as often.
    let mut steady = lamp_eyes::steady::Steady::default();
    let (mut frames, mut looks, mut with_face, mut unreadable) = (0u32, 0u32, 0u32, 0u32);
    let mut spent = Duration::ZERO;
    // Looks the detector ran on, and its time: with `--look-on-change` the
    // 10 s line's "ms a look" counts the glances it skipped too.
    let (mut detected, mut detecting) = (0u32, Duration::ZERO);
    // With `--look-on-change`, where a look's time goes (the sight file,
    // the decode, the grid, the detector is `detecting`, and the rest), and
    // the looks that found faces but none to follow (#1441 on lamp-4ace:
    // half a look was not the detector, and almost no glance was skipped).
    let mut stages = [Duration::ZERO; 3];
    let mut unfollowed = 0u32;
    let mut reported_at = Instant::now();
    // How the camera is, for the lamp's health.
    let mut camera = lamp_eyes::bus_out::Camera::Closed;
    // How many people's records are set aside (#1505), and when last counted.
    const SET_ASIDE_EVERY: Duration = Duration::from_secs(60);
    let mut aside = 0;
    let mut aside_counted: Option<Instant> = None;
    // LAMP_EYES_CAMERA_READ_RT (development, #9157): each camera read at
    // real-time priority, against reads held off their CPU past their budget
    // (read_rt.rs).
    let mut read_rt = lamp_eyes::read_rt::ReadRt::from_environment();
    if let Some(priority) = read_rt.priority() {
        eprintln!(
            "lamp-eyes: {}={priority}: each camera read at SCHED_FIFO {priority}, the ordinary policy again after it",
            lamp_eyes::read_rt::ENVIRONMENT
        );
    }
    eprintln!("lamp-eyes: ready; the camera stays closed until it is permitted");
    loop {
        if let Some(who) = who.as_mut().filter(|who| who.required_trial)
            && let Some(required) = who.required.as_mut()
        {
            for (id, reply) in required.poll(lamp_ipc::monotonic_us()) {
                if let Some(index) = who
                    .required_calls
                    .iter()
                    .position(|pending| pending.id == id)
                {
                    who.required_calls.swap_remove(index).finish(reply);
                }
            }
            let projected = required.project_known(lamp_ipc::monotonic_us(), epoch);
            if who.known_v2 != projected {
                who.known_v2 = projected;
                if let Some(path) = &arguments.known_file {
                    lamp_eyes::who::keep_required_known(path, who.known_v2.as_ref());
                }
            }
        }
        // A still is there for the one request it was taken for, and no
        // longer: first on every turn, before anything that skips the rest.
        if still_at
            .is_some_and(|at| at.elapsed() >= Duration::from_micros(lamp_eyes::full_look::KEPT_US))
        {
            still_at = None;
            if let Some(kept) = still_kept.as_mut() {
                kept.forget();
            }
        }
        // With LAMP_EYES_NPU, every 10 s: how the CPU and the NPU agreed,
        // or how often `on` fell back to the CPU.
        if let Some(said) = npu.as_mut().and_then(|npu| npu.report(Instant::now())) {
            eprintln!("lamp-eyes: {said}");
        }
        // With `,mesh`, every minute: how the two meshes agreed.
        if let Some(said) = npu.as_mut().and_then(|npu| npu.mesh_report(Instant::now())) {
            eprintln!("lamp-eyes: {said}");
        }
        // With `,print`, every minute: how the prints went, naming nobody.
        if let Some(said) = npu
            .as_mut()
            .and_then(|npu| npu.print_report(Instant::now()))
        {
            eprintln!("lamp-eyes: {said}");
        }
        // With LAMP_EYES_SPEAKING_ASD, every minute: what the read did.
        if let Some(said) = asd.as_mut().and_then(|asd| asd.report(Instant::now())) {
            if asd_look_waits {
                eprintln!("lamp-eyes: {said}; {asd_look_waited} turns a due look waited for it");
                asd_look_waited = 0;
            } else {
                eprintln!("lamp-eyes: {said}");
            }
        }
        // On every turn, whatever the camera is doing: that the eyes are
        // there, and how they are.
        if let Some(bus) = bus_out.as_mut() {
            let now = lamp_ipc::monotonic_us();
            bus.tick(now);
            // People's records set aside (#1505), counted once a minute: a
            // reset empties the folder, and a person may clear it by hand.
            if let Some((_, people_path, _)) = &arguments.who
                && aside_counted.is_none_or(|at| at.elapsed() >= SET_ASIDE_EVERY)
            {
                aside = lamp_eyes::who::set_aside_count(people_path);
                aside_counted = Some(Instant::now());
            }
            bus.report(camera, aside, reopen.resets(), now);
        }
        // A frame kept under a permission that has since ended or changed
        // goes at once, and a failed removal is tried again (#9426).
        if let Some(image) = camera_image.as_mut() {
            image.alive(permit.held());
        }
        // Visits counted today reach the file once a UTC day begins, whoever
        // is at the lamp (#1670), looked at once a minute.
        if let Some(who) = who.as_mut()
            && !who.required_trial
            && who.visits
            && who
                .scored_looked
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(60))
        {
            who.scored_looked = Some(Instant::now());
            let now_unix_s = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            // At 03:00 in the lamp's own zone, followed as it changes; a
            // zone that can't be read is UTC, said once.
            let offset_s = match who.zone.as_ref() {
                Some(zone) => i64::from(zone.offset_minutes_at(now_unix_s * 1_000)) * 60,
                None => 0,
            };
            if let Err(error) = who.people.score(now_unix_s, offset_s) {
                eprintln!("lamp-eyes: the day's visits were not written: {error}");
            }
        }
        // Faces from photos, once a second: one asked with no answer by the
        // end of the meeting is let go, and one never confirmed in 30 days
        // is deleted (#1968).
        if let Some(who) = who.as_mut()
            && !who.required_trial
            && who
                .photos_looked
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(1))
            && let Some(unconfirmed) = who.unconfirmed.as_mut()
        {
            who.photos_looked = Some(Instant::now());
            let now_unix_s = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            match unconfirmed.expire(now_unix_s) {
                Ok(0) => {}
                Ok(gone) => eprintln!(
                    "lamp-eyes: {gone} faces from photos were deleted: never confirmed in 30 days"
                ),
                Err(error) => eprintln!("lamp-eyes: faces from photos not expired: {error}"),
            }
            let unanswered = lamp_eyes::photo::unanswered(
                &unconfirmed.asked_names(),
                &who.photo_seen,
                lamp_ipc::monotonic_us(),
            );
            // A let-go not saved keeps the face, asked and unseen: the
            // next look tries again.
            for name in unanswered {
                match unconfirmed.let_go(&name) {
                    Ok(true) => eprintln!(
                        "lamp-eyes: a face from a photo was let go: no answer in its meeting"
                    ),
                    Ok(false) => {}
                    Err(error) => {
                        eprintln!("lamp-eyes: a face from a photo was not let go: {error}")
                    }
                }
                who.photo_seen.retain(|(seen, _)| seen != &name);
            }
        }
        // What the voice service asks: one line. Remembering is answered
        // once the prints are taken.
        if let Some(who) = who.as_mut() {
            if who.remember_speaker {
                who.speaker_anchors
                    .refresh(lamp_ipc::monotonic_us(), port.as_ref().and(permit.held()));
            }
            for _ in 0..4 {
                let Ok((mut stream, _)) = who.listener.accept() else {
                    break;
                };
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
                // One line, up to its newline or the caller's end.
                let mut line = Vec::new();
                let frame_limit = lamp_msgs::required_face::MAX_REQUEST_BYTES as u64 + 1;
                let _ = std::io::BufRead::read_until(
                    &mut std::io::BufReader::new((&mut stream).take(frame_limit)),
                    b'\n',
                    &mut line,
                );
                let request_line = line.strip_suffix(b"\n").unwrap_or(&line);
                if let Ok(request) = lamp_msgs::required_face::decode_request(request_line) {
                    use lamp_eyes::required_face::runtime::Dispatch;
                    let caller = lamp_ipc::caller::of_stream(&stream);
                    if !lamp_ipc::caller::is_unit_as(caller.as_ref(), Some(0), "lamp-voice.service")
                    {
                        answer_required(
                            &mut stream,
                            lamp_eyes::required_face::runtime::unavailable_request(
                                &request,
                                lamp_msgs::required_face::Unavailable::Authority,
                            ),
                        );
                        continue;
                    }
                    if !who.required_trial || who.required_calls.len() >= 4 {
                        answer_required(
                            &mut stream,
                            lamp_eyes::required_face::runtime::unavailable_request(
                                &request,
                                if who.required_trial {
                                    lamp_msgs::required_face::Unavailable::Busy
                                } else {
                                    lamp_msgs::required_face::Unavailable::Disabled
                                },
                            ),
                        );
                        continue;
                    }
                    if let Some(required) = who.required.as_mut() {
                        if matches!(
                            request,
                            lamp_msgs::required_face::Request::Forget { .. }
                                | lamp_msgs::required_face::Request::Cancel { .. }
                        ) {
                            who.known_v2 = None;
                            if let Some(path) = &arguments.known_file {
                                lamp_eyes::who::keep_required_known(path, None);
                            }
                        }
                        match required.dispatch(request, lamp_ipc::monotonic_us()) {
                            Dispatch::Immediate(reply) => answer_required(&mut stream, reply),
                            Dispatch::Pending(id) => who.required_calls.push(RequiredCall {
                                id,
                                stream,
                                legacy: None,
                            }),
                        }
                    }
                    continue;
                }
                // No truncated or malformed v2 frame may fall back to legacy
                // remember. Legacy frames keep their previous 1024-byte bound.
                if line.len() > 1024 {
                    answer(&mut stream, serde_json::json!({"error":"not_understood"}));
                    continue;
                }
                let ask = ask_of(line.trim_ascii());
                if who.required_trial {
                    let caller = lamp_ipc::caller::of_stream(&stream);
                    match dispatch_required_legacy(
                        true,
                        ask.as_ref(),
                        caller.as_ref(),
                        cloud_uid,
                        who.required.as_mut(),
                        who.required_calls.len(),
                    ) {
                        LegacyDispatch::Pass => {}
                        LegacyDispatch::Immediate(reply) => {
                            // Queue failure may have fenced capture; a refused
                            // caller must not revoke an otherwise valid projection.
                            let projected = who.required.as_mut().and_then(|required| {
                                required.project_known(lamp_ipc::monotonic_us(), epoch)
                            });
                            if who.known_v2 != projected {
                                who.known_v2 = projected;
                                if let Some(path) = &arguments.known_file {
                                    lamp_eyes::who::keep_required_known(
                                        path,
                                        who.known_v2.as_ref(),
                                    );
                                }
                            }
                            answer(&mut stream, reply);
                            continue;
                        }
                        LegacyDispatch::Pending(id, metadata) => {
                            who.known_v2 = None;
                            who.known = None;
                            who.held.let_go();
                            who.printed_ids.clear();
                            who.new_face = lamp_eyes::who::NewFace::default();
                            who.takeover.reset();
                            who.recent.clear();
                            who.speaker_anchors.clear();
                            if let Some(path) = &arguments.known_file {
                                lamp_eyes::who::keep_required_known(path, None);
                            }
                            who.required_calls.push(RequiredCall {
                                id,
                                stream,
                                legacy: Some(metadata),
                            });
                            continue;
                        }
                    }
                    let Some(required) = who.required.as_mut() else {
                        answer(
                            &mut stream,
                            serde_json::json!({"error":"required_face_unavailable"}),
                        );
                        continue;
                    };
                    let projected = required.project_known(lamp_ipc::monotonic_us(), epoch);
                    if who.known_v2 != projected {
                        who.known_v2 = projected;
                        if let Some(path) = &arguments.known_file {
                            lamp_eyes::who::keep_required_known(path, who.known_v2.as_ref());
                        }
                    }
                    match &ask {
                        Some(Ask::Who) => {
                            let now = lamp_ipc::monotonic_us();
                            let known = who.known_v2.as_ref().filter(|k| {
                                now >= k.capture.at_us
                                    && now - k.capture.at_us
                                        <= lamp_eyes::required_face::runtime::FRESH_FRAME_US
                            });
                            answer(
                                &mut stream,
                                serde_json::json!({"who":known.and_then(|k| k.display_name.as_ref()),"person":known.map(|k| &k.person)}),
                            );
                        }
                        Some(Ask::List | Ask::ListWaiting) => {
                            answer(&mut stream, required.people_json())
                        }
                        _ => unreachable!("legacy reads checked above"),
                    }
                    continue;
                }
                let refused = ask
                    .as_ref()
                    .and_then(|ask| speaker_refusal(ask, who.remember_speaker));
                let reply = match ask {
                    Some(Ask::Who) => match who
                        .known
                        .as_ref()
                        .filter(|known| known.2.elapsed() < KNOWN_FOR)
                    {
                        Some((name, likeness, _)) => {
                            serde_json::json!({"who": name, "likeness": likeness})
                        }
                        None => serde_json::json!({"who": null}),
                    },
                    Some(Ask::List) => serde_json::json!({"people": who.people.names()}),
                    // Only lamp-cloud's ask, for the owner's page that sent
                    // them (`face.list`, #2192): with --photo-dir, the faces
                    // from photos that wait for a yes too.
                    Some(Ask::ListWaiting) => serde_json::json!({
                        "people": who.people.names(),
                        "waiting": who
                            .unconfirmed
                            .as_ref()
                            .map(|unconfirmed| unconfirmed.names())
                            .unwrap_or_default(),
                    }),
                    Some(Ask::Forget(name)) => {
                        if who.remember_speaker {
                            who.speaker_anchors.clear();
                            if who
                                .taking
                                .as_ref()
                                .is_some_and(|(taking, _)| taking.speaker.is_some())
                                && let Some((_, mut caller)) = who.taking.take()
                            {
                                answer(&mut caller, serde_json::json!({"error": "forgotten"}));
                            }
                        }
                        // "Forget my face" takes a face from a photo too, and
                        // one let go is a face forgotten.
                        // A let-go its store couldn't write is an error, not
                        // "not known": after a restart that face would be back
                        // (the reviewer on #2199). The people's forget runs
                        // either way.
                        let let_go = match who.unconfirmed.as_mut() {
                            Some(unconfirmed) => {
                                unconfirmed.let_go(&name).map_err(|error| error.to_string())
                            }
                            None => Ok(false),
                        };
                        // Their memory id, said with the answer so the app's
                        // remove forgets their memory, kept under it since a
                        // rename (#2176): only with LAMP_MEMORY_STABLE_ID=on.
                        let id = who.people.id_of(&name);
                        let forgot = who.people.forget(&name).map_err(|error| error.to_string());
                        // Whether memory's by-name id for the name is nobody
                        // else's now: a person renamed from it keeps it, and
                        // the app's remove then leaves it (#2330).
                        let name_id_free = who.people.name_id_free(&name);
                        match let_go.and_then(|let_go| {
                            forgot.map(|forgot| lamp_eyes::who::Forgot {
                                forgot: forgot.forgot || let_go,
                                ..forgot
                            })
                        }) {
                            // Set-aside files it could not search: said, with the
                            // forget waiting for them (#1586).
                            Ok(lamp_eyes::who::Forgot { forgot, unsearched }) if unsearched > 0 => {
                                eprintln!(
                                    "lamp-eyes: asked to forget a face; forgotten: {forgot}; {unsearched} set-aside files could not be searched, and the forget waits for them"
                                );
                                who.known = None;
                                who.held.let_go();
                                let mut answer = serde_json::json!({"forgot": forgot, "unsearched": unsearched, "name_id_free": name_id_free});
                                if let Some(id) = id {
                                    answer["id"] = id.into();
                                }
                                answer
                            }
                            Ok(lamp_eyes::who::Forgot { forgot, .. }) => {
                                eprintln!("lamp-eyes: asked to forget a face; forgotten: {forgot}");
                                who.known = None;
                                who.held.let_go();
                                let mut answer = serde_json::json!({"forgot": forgot, "name_id_free": name_id_free});
                                if let Some(id) = id {
                                    answer["id"] = id.into();
                                }
                                answer
                            }
                            Err(error) => {
                                eprintln!("lamp-eyes: could not forget a face: {error}");
                                serde_json::json!({"error": "storage"})
                            }
                        }
                    }
                    // A face from a photo (`--photo-dir`): the file read once and
                    // removed, its one face printed and kept unconfirmed until its
                    // person says yes at the lamp (#1968).
                    Some(Ask::RememberPhoto { name, file }) => {
                        match (&arguments.photo_dir, plain_name(&name)) {
                            (None, _) => serde_json::json!({"error": "photos_off"}),
                            (Some(dir), None) => {
                                let _ = lamp_eyes::photo::take(dir, &file);
                                serde_json::json!({"error": "not_a_name"})
                            }
                            (Some(dir), Some(_)) if lamp_eyes::photo::ready(dir).is_err() => {
                                eprintln!(
                                    "lamp-eyes: did not add a face from a photo: the photo folder isn't ready"
                                );
                                serde_json::json!({"error": "photos_off"})
                            }
                            (Some(dir), Some(name)) => {
                                eprintln!("lamp-eyes: asked to add a face from a photo");
                                match lamp_eyes::photo::take(dir, &file).and_then(|bytes| {
                                    lamp_eyes::photo::print_of(&bytes, &detector, &who.recogniser)
                                }) {
                                    Err(why) => {
                                        eprintln!(
                                            "lamp-eyes: did not add a face from a photo: {}",
                                            why.code()
                                        );
                                        serde_json::json!({"error": why.code()})
                                    }
                                    // Someone who asked already: theirs.
                                    Ok(print) => match who.people.who(&print) {
                                        Some((known, _)) if known == name => {
                                            serde_json::json!({"remembered": known})
                                        }
                                        Some((known, _)) => {
                                            eprintln!(
                                                "lamp-eyes: did not add a face from a photo: it is known by another name"
                                            );
                                            serde_json::json!({"error": "known_as", "known_as": known})
                                        }
                                        // `LAMP_FACE_NO_ASK=on`: kept at once,
                                        // nothing asked at the lamp.
                                        None if who.photo_no_ask => {
                                            let now_unix_s = std::time::SystemTime::now()
                                                .duration_since(std::time::UNIX_EPOCH)
                                                .map_or(0, |since| since.as_secs());
                                            let kept = lamp_eyes::photo::keep_at_once(
                                                &mut who.people,
                                                &name,
                                                print,
                                                now_unix_s,
                                            );
                                            if kept.is_ok() {
                                                eprintln!(
                                                    "lamp-eyes: kept a face from a photo at once, nothing asked (LAMP_FACE_NO_ASK)"
                                                );
                                            }
                                            kept_reply(kept, who.visits, who.people.names().len())
                                        }
                                        None => {
                                            let now_unix_s = std::time::SystemTime::now()
                                                .duration_since(std::time::UNIX_EPOCH)
                                                .map_or(0, |since| since.as_secs());
                                            match who.unconfirmed.as_mut().map(|unconfirmed| {
                                                unconfirmed.add(&name, print, now_unix_s)
                                            }) {
                                                Some(Ok(())) => {
                                                    eprintln!(
                                                        "lamp-eyes: added a face from a photo, unconfirmed until its person says yes"
                                                    );
                                                    serde_json::json!({"added": name, "unconfirmed": true})
                                                }
                                                _ => serde_json::json!({"error": "full"}),
                                            }
                                        }
                                    },
                                }
                            }
                        }
                    }
                    // With whether that face was asked about: one added again
                    // under the same name is a new face, not asked yet, so the
                    // voice asks it once more (Mobile on #1968, lamp-0c89).
                    Some(Ask::PhotoHere) => match &who.unconfirmed {
                        None => serde_json::json!({"error": "photos_off"}),
                        Some(unconfirmed) => lamp_eyes::photo::here_answer(
                            unconfirmed,
                            who.photo_here
                                .as_ref()
                                .map(|(name, _, at)| (name.as_str(), at.elapsed())),
                            who.photo_here
                                .as_ref()
                                .and_then(|(_, face, _)| face.as_deref()),
                            who.photo_speaker,
                            KNOWN_FOR,
                        ),
                    },
                    // Taken only for the face at the lamp now (the reviewer on
                    // #1968, 22:28): never for a face elsewhere.
                    Some(Ask::PhotoAsked(name)) => {
                        let here = lamp_eyes::photo::is_here(
                            who.photo_here
                                .as_ref()
                                .map(|(n, _, at)| (n.as_str(), at.elapsed())),
                            &name,
                            KNOWN_FOR,
                        );
                        match who.unconfirmed.as_mut() {
                            None => serde_json::json!({"error": "photos_off"}),
                            Some(_) if !here => serde_json::json!({"error": "not_here"}),
                            Some(unconfirmed) => {
                                let asked = unconfirmed.asked(&name).unwrap_or(false);
                                if asked {
                                    // The meeting counts from the asking.
                                    who.photo_seen.retain(|(seen, _)| seen != &name);
                                    who.photo_seen.push((name, lamp_ipc::monotonic_us()));
                                }
                                serde_json::json!({"asked": asked})
                            }
                        }
                    }
                    // With the switch off, a yes naming a face, even as
                    // `null`, is not understood, as before it (#2856).
                    Some(Ask::PhotoYes { face: Some(_), .. }) if !who.photo_speaker => {
                        serde_json::json!({"error": "not_understood"})
                    }
                    // A yes only from the face here, and only once it was
                    // asked; with `LAMP_PHOTO_SPEAKER=on`, only with the id
                    // of the face that matched the photo (#2856).
                    Some(Ask::PhotoYes { name, face }) => {
                        let here = lamp_eyes::photo::is_here(
                            who.photo_here
                                .as_ref()
                                .map(|(n, _, at)| (n.as_str(), at.elapsed())),
                            &name,
                            KNOWN_FOR,
                        );
                        match who.unconfirmed.as_mut() {
                            None => serde_json::json!({"error": "photos_off"}),
                            Some(_) if !here => serde_json::json!({"error": "not_here"}),
                            Some(_)
                                if who.photo_speaker
                                    && !lamp_eyes::photo::is_that_face(
                                        who.photo_here
                                            .as_ref()
                                            .and_then(|(_, here, _)| here.as_deref()),
                                        face.as_ref().and_then(Option::as_deref),
                                    ) =>
                            {
                                serde_json::json!({"error": "not_that_face"})
                            }
                            Some(unconfirmed) if !unconfirmed.was_asked(&name) => {
                                serde_json::json!({"error": "not_asked"})
                            }
                            // With `LAMP_PHOTO_SPEAKER=on`, kept only on a look
                            // forced after it (`photo::yes_after_look`), so a
                            // face that took the photo face's passing id can't
                            // keep it (reviewer-three's P2 on #2856).
                            Some(_) if who.photo_speaker && who.photo_yes.is_some() => {
                                serde_json::json!({"error": "busy"})
                            }
                            // Pinned to this record of the name and this hold
                            // of the camera's permission (#2856).
                            Some(unconfirmed) if who.photo_speaker => {
                                match (unconfirmed.record_of(&name), permit.held()) {
                                    (None, _) => serde_json::json!({"error": "not_unconfirmed"}),
                                    (_, None) => serde_json::json!({"error": "eyes_shut"}),
                                    (Some(record), Some(hold)) => {
                                        who.photo_yes = Some(lamp_eyes::photo::PendingYes::new(
                                            name,
                                            face.flatten(),
                                            stream,
                                            record,
                                            hold,
                                            lamp_ipc::monotonic_us(),
                                        ));
                                        who.looked_for = None;
                                        continue;
                                    }
                                }
                            }
                            Some(_) => keep_photo_yes(who, &name),
                        }
                    }
                    Some(Ask::PhotoNo(name)) => match who.unconfirmed.as_mut() {
                        None => serde_json::json!({"error": "photos_off"}),
                        // A no not saved is `storage`, never a let-go: the
                        // face is kept as it was and the voice says so.
                        Some(unconfirmed) => match unconfirmed.let_go(&name) {
                            Ok(gone) => {
                                if gone {
                                    eprintln!(
                                        "lamp-eyes: a face from a photo was let go: its person said no"
                                    );
                                    who.photo_here = None;
                                    who.photo_seen.retain(|(seen, _)| seen != &name);
                                }
                                serde_json::json!({"let_go": gone})
                            }
                            Err(error) => {
                                eprintln!("lamp-eyes: a face from a photo was not let go: {error}");
                                serde_json::json!({"error": "storage"})
                            }
                        },
                    },
                    Some(_) if refused.is_some() => serde_json::json!({"error": refused}),
                    Some(Ask::RememberSpeaker(_)) if who.taking.is_some() => {
                        serde_json::json!({"error": "busy"})
                    }
                    Some(Ask::RememberSpeaker(_)) if port.is_none() => {
                        serde_json::json!({"error": "eyes_shut"})
                    }
                    Some(Ask::RememberSpeaker(request)) => match plain_name(&request.name) {
                        None => serde_json::json!({"error": "not_a_name"}),
                        Some(name) => {
                            let now = lamp_ipc::monotonic_us();
                            match who.speaker_anchors.begin(&request, now, permit.held()) {
                                Err(error) => serde_json::json!({"error": error}),
                                Ok(guard) => {
                                    let mut taking = Taking::new(name, now);
                                    taking.one_face = Some(request.replace);
                                    taking.apart = request.apart;
                                    taking.speaker = Some(guard);
                                    who.taking = Some((taking, stream));
                                    continue;
                                }
                            }
                        }
                    },
                    Some(Ask::Remember(_) | Ask::RememberOne { .. }) if who.taking.is_some() => {
                        serde_json::json!({"error": "busy"})
                    }
                    Some(Ask::Remember(_) | Ask::RememberOne { .. }) if port.is_none() => {
                        serde_json::json!({"error": "eyes_shut"})
                    }
                    Some(Ask::Remember(name)) => match plain_name(&name) {
                        Some(name) => {
                            eprintln!("lamp-eyes: asked to remember a face");
                            who.taking =
                                Some((Taking::new(name, lamp_ipc::monotonic_us()), stream));
                            continue;
                        }
                        None => serde_json::json!({"error": "not_a_name"}),
                    },
                    Some(Ask::RememberOne {
                        name,
                        replace,
                        apart,
                        known_only,
                    }) => match plain_name(&name) {
                        Some(name) => {
                            eprintln!(
                                "lamp-eyes: asked to remember a face, one name for it{}",
                                if replace { ", in place of another" } else { "" }
                            );
                            let mut taking = Taking::new(name, lamp_ipc::monotonic_us());
                            taking.one_face = Some(replace);
                            taking.apart = apart;
                            taking.known_only = known_only;
                            who.taking = Some((taking, stream));
                            continue;
                        }
                        None => serde_json::json!({"error": "not_a_name"}),
                    },
                    // Who was here's names (#1997): a yes only from the known
                    // face at the lamp now, so nothing elsewhere can say yes for
                    // someone; a no at any time, since it only narrows.
                    Some(Ask::VisitsYes(_) | Ask::VisitsNo(_))
                        if arguments.known_file.is_none() =>
                    {
                        serde_json::json!({"error": "tellable_off"})
                    }
                    Some(Ask::VisitsYes(name))
                        if !lamp_eyes::photo::is_here(
                            who.known
                                .as_ref()
                                .map(|known| (known.0.as_str(), known.2.elapsed())),
                            &name,
                            KNOWN_FOR,
                        ) =>
                    {
                        serde_json::json!({"error": "not_here"})
                    }
                    Some(Ask::VisitsYes(name)) => visits_reply(&mut who.people, &name, true),
                    Some(Ask::VisitsNo(name)) => visits_reply(&mut who.people, &name, false),
                    None => serde_json::json!({"error": "not_understood"}),
                };
                answer(&mut stream, reply);
                // After a yes, a no, a forget or a rename: the names as they are.
                if let Some(known) = &arguments.known_file {
                    lamp_eyes::who::keep_tellable(
                        &lamp_eyes::who::tellable_of(known),
                        &who.people.tellable(),
                    );
                }
            }
            // Remembering ends with enough prints, or without them in time.
            if let Some((mut taking, mut stream)) = who.taking.take() {
                let refused = taking.speaker.as_ref().and_then(|guard| {
                    guard
                        .checked(
                            lamp_ipc::monotonic_us(),
                            port.as_ref().and(permit.held()),
                            lamp_eyes::photo::Caller::closed(&stream),
                        )
                        .err()
                });
                if let Some(error) = refused {
                    answer(&mut stream, serde_json::json!({"error": error}));
                } else if let Some(prints) = taking.taken() {
                    let now_unix_s = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |since| since.as_secs());
                    // The final fence is separate from the per-loop check:
                    // a closed caller or changed permission cannot write a
                    // completed capture while the loop was otherwise busy.
                    if let Some(error) = taking.speaker.as_ref().and_then(|guard| {
                        guard
                            .checked(
                                lamp_ipc::monotonic_us(),
                                port.as_ref().and(permit.held()),
                                lamp_eyes::photo::Caller::closed(&stream),
                            )
                            .err()
                    }) {
                        answer(&mut stream, serde_json::json!({"error": error}));
                        continue;
                    }
                    let kept = match taking.one_face {
                        None => who
                            .people
                            .remember(&taking.name, prints, now_unix_s)
                            .map(who::Remembered::plain)
                            .map_err(|error| who::Refused::Store(error.to_string())),
                        Some(replace) if taking.known_only => who.people.remember_one_known_only(
                            &taking.name,
                            prints,
                            now_unix_s,
                            replace,
                            taking.apart,
                        ),
                        Some(replace) => who.people.remember_one_replacing(
                            &taking.name,
                            prints,
                            now_unix_s,
                            replace,
                            taking.apart,
                        ),
                    };
                    lamp_eyes::who::after_remembering(&mut who.looked_for, kept.is_ok());
                    let reply = kept_reply(kept, who.visits, who.people.names().len());
                    answer(&mut stream, reply);
                    if let Some(known) = &arguments.known_file {
                        lamp_eyes::who::keep_tellable(
                            &lamp_eyes::who::tellable_of(known),
                            &who.people.tellable(),
                        );
                    }
                } else if let Some(why) = taking.given_up(lamp_ipc::monotonic_us()) {
                    eprintln!("lamp-eyes: did not remember a face: {}", why.code());
                    answer(&mut stream, serde_json::json!({"error": why.code()}));
                } else if port.is_none() {
                    answer(&mut stream, serde_json::json!({"error": "eyes_shut"}));
                } else {
                    who.taking = Some((taking, stream));
                }
            }
            // A photo yes whose forced look did not come in time, or whose
            // camera was shut meanwhile, before the closed camera's turn
            // below: not kept, for good (#2856).
            if let Some(pending) = who.photo_yes.take() {
                match pending.checked(lamp_ipc::monotonic_us(), permit.held()) {
                    Ok(ended) => photo_yes_ended(who, ended, arguments.known_file.as_deref()),
                    Err(pending) => who.photo_yes = Some(pending),
                }
            }
        }
        for datagram in permit.heard() {
            if let Some(close) = lamp_eyes::permit::receipt_asked(&datagram) {
                receipt.asked(close);
                continue;
            }
            if arguments.full_look.is_some()
                && let Some(ask) = lamp_eyes::full_look::asked(&datagram)
            {
                if port.is_some() {
                    wanted = Some(lamp_eyes::full_look::Wanted::new(lamp_ipc::monotonic_us()));
                    wanted_ask = ask;
                    (head, joints_read_at) = (Head::Absent, None);
                } else {
                    eprintln!("lamp-eyes: a full look asked for with the camera shut");
                }
            }
        }
        // The frame link follows the permission's hold, first: closed, with
        // its reader, the turn the hold ends or changes.
        if let Some(link) = frame_link.as_mut() {
            if let Err(error) = link.turn(permit.held(), lamp_ipc::monotonic_us()) {
                eprintln!("lamp-eyes: frame link not bound: {error}");
            }
            while let Some(event) = link.event() {
                eprintln!("lamp-eyes: {}", lamp_eyes::frame_link::said(&event));
            }
        }
        if !permit.holds() {
            // Nothing is seen now: the frames reader is let go too, so it
            // knows at once.
            if let Some(tap) = tap.as_mut()
                && tap.size().is_some()
            {
                tap.end();
                eprintln!("lamp-eyes: the frames reader let go: the camera is not permitted");
            }
            if let Some(mut open) = port.take() {
                receipt.stopped(open.stop(budget(STOP)));
                eprintln!("lamp-eyes: camera closed: not permitted");
                tell(Seen { face: None });
            }
            // With the hold on (`LAMP_FACE_FULL_CROP` or `LAMP_FACE_KNOWN_HOLD`),
            // the camera closed lets the one known go at once: nothing is
            // held while it cannot see.
            if let Some(who) = who.as_mut().filter(|who| who.held.on())
                && who.known.take().is_some()
            {
                who.held.let_go();
                if let Some(path) = &arguments.known_file {
                    lamp_eyes::who::keep_known(path, None, None, None);
                }
            }
            camera = lamp_eyes::bus_out::Camera::Closed;
            // Light-ASD's read keeps nothing of a closed camera.
            if let Some(asd) = asd.as_ref() {
                asd.clear();
            }
            asd_faces.clear();
            asd_fresh = false;
            // After the stop has returned, never before (#1802).
            if let Some(closed) = receipt.due(port.is_none()) {
                eprintln!(
                    "lamp-eyes: camera closed for the voice's asked close; released: {}",
                    closed.released
                );
                if let Some(bus) = bus_out.as_mut() {
                    bus.camera_closed(closed, lamp_ipc::monotonic_us());
                }
            }
            lamp_eyes::kept::forget_all(&mut kept, &mut still_kept);
            if let Some(image) = camera_image.as_mut() {
                image.closed();
            }
            if let Some(bus) = bus_out.as_mut() {
                bus.activity_forget_prints();
            }
            still_at = None;
            wanted = None;
            if let Some(presence) = presence.as_mut() {
                presence.gone();
            }
            latest = None;
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        if port.is_none() {
            if Instant::now() < retry_at {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            // The node and port: as given, or the one camera with the ids,
            // at --usb's port when it names one (#3504) or else on any port,
            // found now, since a reset or a replug may move it (#2190).
            let (device, usb_port) = match &arguments.device {
                Some(device) => (device.clone(), arguments.usb.topology.clone()),
                None => match lamp_camera::linux::find_camera(
                    arguments.usb.vendor,
                    arguments.usb.product,
                    &arguments.usb.topology,
                ) {
                    Ok(Ok(found)) => found,
                    other => {
                        let why = match &other {
                            Ok(Err(lamp_camera::linux::NotFound::None))
                                if arguments.usb.topology.is_empty() =>
                            {
                                "no camera with those ids".to_owned()
                            }
                            Ok(Err(lamp_camera::linux::NotFound::None)) => format!(
                                "no camera with those ids at port {}",
                                arguments.usb.topology
                            ),
                            Ok(Err(lamp_camera::linux::NotFound::Several(ports)))
                                if !arguments.usb.topology.is_empty() =>
                            {
                                format!(
                                    "{} capture nodes with those ids at port {}",
                                    ports.len(),
                                    arguments.usb.topology
                                )
                            }
                            Ok(Err(lamp_camera::linux::NotFound::Several(ports))) => format!(
                                "{} cameras with those ids, on {}: name one's port in --usb",
                                ports.len(),
                                ports.join(", ")
                            ),
                            Err(error) => format!("the cameras could not be listed: {error:?}"),
                            Ok(Ok(_)) => unreachable!(),
                        };
                        if not_found.as_deref() != Some(why.as_str()) {
                            eprintln!(
                                "lamp-eyes: camera {:04x}:{:04x} not opened: {why}",
                                arguments.usb.vendor, arguments.usb.product
                            );
                            not_found = Some(why);
                        }
                        camera = lamp_eyes::bus_out::Camera::NotOpening;
                        retry_at = Instant::now() + RETRY;
                        // Gone from its port's capture nodes but found
                        // there before (a probe that failed after a reset):
                        // a failed open at that port, so a stuck camera
                        // without a node is reset too (the reviewer's P3 on
                        // #2215). `reset_usb` checks the ids there.
                        if let (Ok(Err(lamp_camera::linux::NotFound::None)), Some(at)) =
                            (&other, found_on.as_deref())
                        {
                            let failed = reopen.failed(permit.holds());
                            if failed.reset {
                                reset_camera(&arguments.usb, at, &mut reopen);
                            }
                            if permit.holds() {
                                ask_helper(
                                    arguments.camera_helper.as_deref(),
                                    failed.failed,
                                    &mut helper_asked,
                                );
                            }
                            retry_at = Instant::now() + failed.retry_after;
                        }
                        continue;
                    }
                },
            };
            if not_found.take().is_some() || found_on.as_deref() != Some(usb_port.as_str()) {
                if arguments.device.is_none() {
                    eprintln!(
                        "lamp-eyes: camera found at {} on port {usb_port}",
                        device.display()
                    );
                }
                found_on = Some(usb_port.clone());
            }
            epoch += 1;
            let config = LinuxConfig::new(
                device,
                arguments.lock_directory.clone(),
                source,
                UsbIdentity {
                    vendor: arguments.usb.vendor,
                    product: arguments.usb.product,
                    topology: usb_port.clone(),
                    serial: None,
                    interface_number: 0,
                    capture_index: 0,
                },
            )
            .map_err(|error| format!("camera configuration: {error:?}"))?;
            let mut opening = LinuxPort::new(config);
            // A reader at its size, 25 fps; else the eyes' own.
            let fast = tap.as_ref().and_then(lamp_eyes::tap::Tap::size);
            let (width, height) = fast.unwrap_or_else(|| opened_at(arguments.full_look, failures));
            let started = opening.start(
                CaptureConfig {
                    source,
                    width,
                    height,
                    // One rate whoever reads it (#10152, c7630024261 point
                    // 2): camera/image says every frame, Light-ASD crops
                    // every frame of a line heard, and a frames reader gets
                    // every frame, all at 25 a second. It was 10 unless a
                    // reader or Light-ASD asked for 25, which capped the
                    // topic at 10 in the product.
                    interval: Some(
                        FrameInterval::new(1, lamp_eyes::tap::FAST_FPS)
                            .map_err(|error| format!("{error:?}"))?,
                    ),
                    max_frame_bytes: MAX_FRAME_BYTES,
                    buffers: lamp_eyes::tap::FAST_BUFFERS,
                },
                CaptureId {
                    worker,
                    epoch: NonZeroU64::new(epoch).ok_or("no epoch")?,
                },
                // A camera closed a moment ago is slow to start (#911). The
                // permission is heard all the while, on a thread of its own,
                // and checked again as soon as the start returns.
                budget(OPEN_BUDGET_US),
            );
            let took_ms = opening.diagnostics().start.map_or(0, |timing| {
                timing
                    .completed_at
                    .as_micros()
                    .saturating_sub(timing.started_at.as_micros())
                    / 1_000
            });
            match started {
                Ok(mode) => {
                    // The open may outlast the permission, or it may be taken
                    // back meanwhile: then no frame is read and it closes now.
                    let Some(opening) = permit.opened(opening, |mut opening| {
                        receipt.stopped(opening.stop(budget(STOP)));
                    }) else {
                        eprintln!(
                            "lamp-eyes: camera closed: not permitted after opening in {took_ms} ms"
                        );
                        continue;
                    };
                    eprintln!(
                        "lamp-eyes: camera open, {} by {}, in {took_ms} ms",
                        mode.width, mode.height
                    );
                    failures = 0;
                    if let Some(failed) = reopen.opened() {
                        eprintln!(
                            "lamp-eyes: camera open again after {failed} opens in a row that did not"
                        );
                    }
                    if let Some(full) = arguments.full_look {
                        upgrade.opened((mode.width, mode.height) == full, lamp_ipc::monotonic_us());
                    }
                    opened_as = Some(((width, height), fast.is_some()));
                    opened_mode = (mode.width, mode.height);
                    port = Some(opening);
                    camera = lamp_eyes::bus_out::Camera::Open;
                    // Open with seeing permitted: with LAMP_EYES_ASD_MFCC=own
                    // the read's ring takes the eyes' own MFCCs again, until
                    // the next close clears it.
                    if let Some(asd) = asd.as_ref() {
                        asd.seeing();
                    }
                    reported_at = Instant::now();
                }
                Err(error) => {
                    eprintln!(
                        "lamp-eyes: camera did not open: {error:?} {:?} after {took_ms} ms",
                        opening.diagnostics().fault
                    );
                    receipt.stopped(opening.stop(budget(STOP)));
                    camera = lamp_eyes::bus_out::Camera::NotOpening;
                    // The full size first, then the two in turn.
                    failures = failures.saturating_add(1);
                    let failed = reopen.failed(permit.holds());
                    if failed.stuck {
                        eprintln!(
                            "lamp-eyes: camera did not open {} times in a row, the last {error:?}: the device seems stuck (minutes, or until a reboot); tried again every {} s now",
                            failed.failed,
                            lamp_eyes::reopen::RETRY_STUCK.as_secs()
                        );
                    }
                    if failed.reset {
                        // Closed above; nothing of ours holds the device.
                        reset_camera(&arguments.usb, &usb_port, &mut reopen);
                    }
                    // Only while seeing is permitted, as the reset (the
                    // reviewer's P3 on #2129).
                    if permit.holds() {
                        ask_helper(
                            arguments.camera_helper.as_deref(),
                            failed.failed,
                            &mut helper_asked,
                        );
                    }
                    retry_at = Instant::now() + failed.retry_after;
                    continue;
                }
            }
        }
        // Everything the camera has: only the newest frame is of interest.
        let mut failed = None;
        // The newest frame read this turn, for the frame link.
        let mut link_read = None;
        if let Some(open) = port.as_mut() {
            loop {
                let asked_us = lamp_ipc::monotonic_us();
                let dequeue_hold = who
                    .as_ref()
                    .filter(|who| who.required_trial)
                    .and_then(|_| permit.held());
                let image_before = camera_image.as_ref().and_then(|_| permit.held());
                // With LAMP_EYES_CAMERA_READ_RT: raised before the read's
                // budget begins, back to the ordinary policy as it returns
                // or unwinds (read_rt::Raised).
                let read = read_rt.around(|| open.try_frame(&mut frame, budget(READ_BUDGET_US)));
                match read {
                    Ok(Some(got)) => {
                        let retained_hold = dequeue_hold
                            .and_then(|hold| frame_dequeue_hold(Some(hold), permit.held()));
                        // For the camera stream: the permission's hold this
                        // frame was read under, the same on both sides of its
                        // dequeue; none without the stream, or across a change.
                        let image_hold = frame_dequeue_hold(image_before, permit.held());
                        frames += 1;
                        frames_all += 1;
                        newest = got.bytes_used.min(frame.len());
                        if frame_link.is_some() {
                            link_read = Some(lamp_eyes::frame_link::Read {
                                worker,
                                epoch,
                                sequence: frames_all,
                                width: opened_mode.0,
                                height: opened_mode.1,
                                driver_sequence: got.driver_sequence,
                                driver_timestamp: got.timestamp,
                                dequeue_started_us: asked_us,
                                dequeue_completed_us: lamp_ipc::monotonic_us(),
                            });
                        }
                        if let Some(tap) = tap.as_mut()
                            && let Some(said) = tap.send(&frame[..newest])
                        {
                            eprintln!("lamp-eyes: {said}");
                        }
                        latest = Some(newest);
                        latest_us = lamp_eyes::photo::frame_us(got.timestamp);
                        latest_hold = retained_hold;
                        // The camera stream (`camera/image`, #9416): EVERY
                        // frame as it is read, not only a turn's newest, so a
                        // turn that drains two frames (a look longer than a
                        // frame's interval) still says both: a 10 fps camera
                        // gave the topic about 6.9 a second with a turn's
                        // newest alone (lamp-dbda, 11 Dec, #10152). As the
                        // camera made it, never decoded or encoded for this,
                        // every frame at the camera's one rate, only under
                        // the hold it was read under, checked again before
                        // its write, its rename and its message (#9426).
                        if let Some(hold) = image_hold
                            && newest > 0
                            && let Some(image) = camera_image.as_mut()
                        {
                            image.frame(&frame[..newest], latest_us, hold, &|| permit.held());
                        }
                        // LAMP_EYES_SPEAKING_ASD: every frame while a line
                        // is heard, with one or two near faces, to the read;
                        // never a wait (a frame it has no room for is dropped).
                        if let Some(asd) = asd.as_ref()
                            && !asd_faces.is_empty()
                            && asd_faces.len() <= lamp_eyes::asd::MOST_FACES
                        {
                            let at_us = if latest_us > 0 {
                                latest_us
                            } else {
                                lamp_ipc::monotonic_us()
                            };
                            // With SPAN, every frame of a near face, so a line's
                            // first second has crops before it and the veto can
                            // read it at once (a read without the voice's sound
                            // asks lamp-npu nothing).
                            if span_on || heard.hears(at_us) {
                                let fresh = std::mem::take(&mut asd_fresh);
                                let offered = asd.offer(lamp_eyes::asd::Job {
                                    at_us,
                                    jpeg: frame[..newest].to_vec(),
                                    faces: asd_faces.clone(),
                                    look: fresh,
                                    look_us: asd_look_us,
                                    generation: asd.generation(),
                                });
                                // A dropped frame's look goes with the next one.
                                if !offered {
                                    asd_fresh = fresh;
                                }
                            }
                        }
                    }
                    Ok(None) => break,
                    Err(error) => {
                        // How long the failing read took, from its ask, for
                        // its journal line.
                        failed = Some((error, lamp_ipc::monotonic_us().saturating_sub(asked_us)));
                        break;
                    }
                }
            }
        }
        if let Some((error, took_us)) = failed {
            eprintln!(
                "lamp-eyes: camera failed: {error:?}; closing it (diagnostic: {:?}, the read {took_us} us)",
                port.as_ref().map(|open| open.diagnostics().fault)
            );
            camera = lamp_eyes::bus_out::Camera::Failed;
            if let Some(mut open) = port.take() {
                receipt.stopped(open.stop(budget(STOP)));
            }
            // Light-ASD's read keeps nothing of a closed camera.
            if let Some(asd) = asd.as_ref() {
                asd.clear();
            }
            asd_faces.clear();
            asd_fresh = false;
            tell(Seen { face: None });
            lamp_eyes::kept::forget_all(&mut kept, &mut still_kept);
            if let Some(image) = camera_image.as_mut() {
                image.closed();
            }
            if let Some(bus) = bus_out.as_mut() {
                bus.activity_forget_prints();
            }
            still_at = None;
            if let Some(presence) = presence.as_mut() {
                presence.gone();
            }
            latest = None;
            wanted = None;
            retry_at = Instant::now() + RETRY;
            continue;
        }
        // One copy of the newest frame, only for a reader that asked, under
        // the hold it was read in; never a wait on the reader.
        if let (Some(link), Some(read)) = (frame_link.as_mut(), link_read)
            && newest > 0
            && let Err(error) = link.offer(
                permit.held(),
                &read,
                &frame[..newest],
                lamp_ipc::monotonic_us(),
            )
        {
            eprintln!("lamp-eyes: frame link: a frame not offered: {error}");
        }
        // With LAMP_EYES_SPEAKING_STEADY, the body's newest joint reading,
        // read at most every 40 ms (half its period, not each ~5 ms pass), so
        // a look finds the one nearest its frame's capture.
        if let Some(bus) = steady_bus.as_ref()
            && joint_history.read_due(lamp_ipc::monotonic_us())
            && let Some(message) = bus.latest(lamp_msgs::JointState::TOPIC).ok().flatten()
            && let Ok(joints) = message.parse::<lamp_msgs::JointState>()
        {
            joint_history.push(&joints, message.header.at_unix_ms, message.expired);
        }
        if let Some(asked) = wanted.as_mut() {
            let now_us = lamp_ipc::monotonic_us();
            // What the body says of the head, read twenty times a second
            // while the still waits for it.
            if let Some(bus) = joints_bus.as_ref()
                && joints_read_at.is_none_or(|at| at.elapsed() >= Duration::from_millis(50))
            {
                joints_read_at = Some(Instant::now());
                head = bus
                    .latest(lamp_msgs::JointState::TOPIC)
                    .ok()
                    .flatten()
                    .filter(|message| !message.expired)
                    .and_then(|message| {
                        let joints = message.parse::<lamp_msgs::JointState>().ok()?;
                        Some(lamp_eyes::full_look::head_of(
                            &joints,
                            message.header.at_unix_ms,
                            lamp_eyes::full_look::unix_ms(),
                            arguments.full_look_movement,
                        ))
                    })
                    .unwrap_or(Head::Absent);
            }
            asked.body(head, now_us, frames_all);
            if asked.take(frames_all) && newest > 0 {
                let made = Instant::now();
                let waited_ms = asked.waited_us().unwrap_or(0) / 1_000;
                match lamp_eyes::full_look::fit_for(&frame[..newest], wanted_ask) {
                    Ok((still, size)) => {
                        // The ask's id goes with the picture, so that a
                        // late still is never taken for a later ask.
                        let still = lamp_eyes::full_look::tagged(&still, wanted_ask.id);
                        let written = still_kept.as_mut().map(|kept| kept.keep(&still));
                        eprintln!(
                            "lamp-eyes: a full look: {} by {}, {} bytes, the head waited for {waited_ms} ms, made in {} ms{}",
                            size.0,
                            size.1,
                            still.len(),
                            made.elapsed().as_millis(),
                            match written {
                                Some(Ok(())) => String::new(),
                                _ => ", not written".to_owned(),
                            }
                        );
                        still_at = Some(Instant::now());
                    }
                    Err(error) => eprintln!("lamp-eyes: no full look: {error}"),
                }
                wanted = None;
            } else if asked.given_up(now_us) {
                eprintln!("lamp-eyes: no full look: no frame in time");
                wanted = None;
            }
        }
        // Streaming at the working size for want of the full one: try the
        // full size again once nobody is in view and no look is asked for.
        if arguments.full_look.is_some()
            && upgrade.due(
                lamp_ipc::monotonic_us(),
                face_at.is_some_and(|at| at.elapsed() < FOLLOW_FOR),
                wanted.is_some(),
            )
            && let Some(mut open) = port.take()
        {
            let tries = upgrade.tried();
            eprintln!(
                "lamp-eyes: closing the camera to try the full size again (try {tries}); at the working size if it does not open"
            );
            // Stopped with the STOP budget, as every close is (#921): the
            // budget is checked around the driver's blocking calls, so a
            // stuck ioctl or a failed STREAMOFF can still hold the buffers
            // (docs/camera-runtime.md). The reopen at the full size comes
            // next, through the same `permit.opened` as any open.
            receipt.stopped(open.stop(budget(STOP)));
            camera = lamp_eyes::bus_out::Camera::Closed;
            // Light-ASD's read keeps nothing of a closed camera.
            if let Some(asd) = asd.as_ref() {
                asd.clear();
            }
            asd_faces.clear();
            asd_fresh = false;
            lamp_eyes::kept::forget_all(&mut kept, &mut still_kept);
            if let Some(image) = camera_image.as_mut() {
                image.closed();
            }
            if let Some(bus) = bus_out.as_mut() {
                bus.activity_forget_prints();
            }
            still_at = None;
            wanted = None;
            latest = None;
            // One try at the full size, then the two in turn.
            failures = lamp_eyes::full_look::FULL_FIRST - 1;
            retry_at = Instant::now();
            continue;
        }
        // A reader of the frames come or gone: the camera reopened at the
        // reader's size, or at its own again (25 fps either way).
        if let Some(tap) = tap.as_mut()
            && let Some(said) = tap.accept()
        {
            eprintln!("lamp-eyes: {said}");
        }
        let fast_wanted = tap.as_ref().and_then(lamp_eyes::tap::Tap::size);
        // Reopened only for a size the camera isn't at (it runs at one rate,
        // 25 fps): a reader asking the size it already runs at leaves it as
        // it is, and so does that reader going when its size is the eyes'
        // own: a reopen blinds the eyes for about a second, clears
        // Light-ASD's read and loses a full look under way.
        if reopen_for_reader(
            opened_as,
            fast_wanted,
            opened_at(arguments.full_look, failures),
        ) && let Some(mut open) = port.take()
        {
            eprintln!(
                "lamp-eyes: closing the camera to reopen it {}",
                match fast_wanted {
                    Some((width, height)) =>
                        format!("at {width} by {height}, 25 fps, for a frames reader"),
                    None => "at its own size, the frames reader gone".to_owned(),
                }
            );
            // As the full size's retry closes it: stopped with the STOP
            // budget, and reopened next through the same `permit.opened`.
            receipt.stopped(open.stop(budget(STOP)));
            camera = lamp_eyes::bus_out::Camera::Closed;
            // Light-ASD's read keeps nothing of a closed camera.
            if let Some(asd) = asd.as_ref() {
                asd.clear();
            }
            asd_faces.clear();
            asd_fresh = false;
            lamp_eyes::kept::forget_all(&mut kept, &mut still_kept);
            if let Some(image) = camera_image.as_mut() {
                image.closed();
            }
            if let Some(bus) = bus_out.as_mut() {
                bus.activity_forget_prints();
            }
            still_at = None;
            wanted = None;
            latest = None;
            opened_as = None;
            retry_at = Instant::now();
            continue;
        }
        // A full look or remember under way wants every look it can have.
        let halved = arguments.steady_rate
            && steady.halved(
                wanted.is_some()
                    || who.as_ref().is_some_and(|who| {
                        who.taking.is_some() || who.required.as_ref().is_some_and(|r| r.active())
                    }),
                lamp_ipc::monotonic_us(),
            );
        let every = if halved {
            STEADY_EVERY
        } else if face_at.is_some_and(|at| at.elapsed() < FOLLOW_FOR) {
            LOOK_EVERY
        } else {
            GLANCE_EVERY
        };
        // LAMP_EYES_ASD_LOOK_WAITS: while lamp-npu reads for Light-ASD, a due
        // look waits (frames keep being read), up to ASD_LOOK_WAIT past due.
        let look_waits_now = lamp_eyes::npu::asd_look_waits(asd_look_waits, next_look.as_ref());
        if asd_look_waits && !look_waits_now && !asd_look_waits_aside_said {
            asd_look_waits_aside_said = true;
            eprintln!(
                "lamp-eyes: LAMP_EYES_ASD_LOOK_WAITS=on while lamp-npu runs looks first: a due look no longer waits for Light-ASD's read, as lamp-npu holds that read for the look"
            );
        }
        let look_waits = look_waits_now
            && latest.is_some()
            && looked_at.elapsed() >= every
            && looked_at.elapsed() < every + ASD_LOOK_WAIT
            && asd.as_ref().is_some_and(|asd| asd.asking());
        if look_waits {
            asd_look_waited += 1;
        }
        if let Some(used) = latest
            && looked_at.elapsed() >= every
            && !look_waits
            && lamp_eyes::npu::may_look(next_look.as_ref(), Instant::now())
        {
            latest = None;
            let frame_us = latest_us;
            // With --record on, this look's frame as the camera made it, and
            // a line of what this look made of it, finished after the look.
            let mut look_record = recorder.as_mut().and_then(|recorder| {
                recorder.begin(frame_us, lamp_eyes::full_look::unix_ms(), &frame[..used])
            });
            let required_frame_hold = latest_hold.take();
            // Existing readers keep their original processing-time check.
            // Only required-face setup uses the retained acquisition hold.
            let frame_hold = permit.held();
            // With LAMP_EYES_SPEAKING_STEADY, whether the head moved at this
            // frame, judged before the look's slow work from the joint
            // reading nearest the frame's capture (on the bus's wall clock),
            // not the judging: none within FRESH_MS of it is unknown. With
            // the frame's age at the look, for the mouth diagnostic.
            let head_at_frame = steady_bus.as_ref().map(|_| {
                let now_us = lamp_ipc::monotonic_us();
                let captured_us = if frame_us > 0 { frame_us } else { now_us };
                let age_ms = now_us.saturating_sub(captured_us) / 1_000;
                let frame_unix_ms = lamp_eyes::full_look::unix_ms().saturating_sub(age_ms);
                (joint_history.head_moved_at(frame_unix_ms), age_ms)
            });
            looked_at = Instant::now();
            let mut stage_at = looked_at;
            let stage = |at: &mut Instant, into: &mut Duration| {
                let now = Instant::now();
                *into += now.saturating_duration_since(*at);
                *at = now;
            };
            // What the lamp sees now, for the voice service; a frame that is
            // not whole leaves the one before it.
            // With a full look the frame is larger: it is kept shrunk to
            // 320 across, and a still asked for goes to its own file.
            // With `--sight-from-look` it is made from the look's own
            // picture, once decoded, below.
            if let Some(kept) = kept.as_mut() {
                if arguments.full_look.is_none() {
                    let _ = kept.keep(&frame[..used]);
                } else if !arguments.sight_from_look
                    && let Ok(working) = lamp_eyes::full_look::working(&frame[..used])
                {
                    let _ = kept.keep(&working);
                }
            }
            stage(&mut stage_at, &mut stages[0]);
            let busy = lamp_eyes::change::busy(
                wanted.is_some(),
                who.as_ref().is_some_and(|who| {
                    who.taking.is_some()
                        || who.photo_yes.is_some()
                        || who.required.as_ref().is_some_and(|r| r.active())
                }),
                any_face_at.map(|at| at.elapsed().as_micros() as u64),
            );
            if let Some(change) = change.as_mut() {
                let fresh = |topic: &str| {
                    own_bus
                        .as_ref()
                        .and_then(|bus| bus.latest(topic).ok().flatten())
                        .filter(|message| !message.expired)
                };
                let light = fresh("light/state").and_then(|message| message.parse().ok());
                change.set_lit(own_light.lit(light));
            }
            // With `LAMP_FACE_FULL_CROP=on`, the decoded frame is kept for
            // this look, for the near face's print (`who::align_full`), and
            // with `LAMP_EYES_MOUTH_FULL_LOOK=on`, `--full-look` and
            // `--mouth-model`, for the mouths' mesh
            // (`mesh::crop_full`): a seated face's eyes are about 20 of the
            // picture's pixels apart, too few for the mesh to be judged on.
            // The picture is shrunk from that same decode, so keeping it
            // costs no second decode.
            let full_crop = who
                .as_ref()
                .is_some_and(|who| who.held.on() || who.required_trial);
            let full_mouth = mouth_full_look && arguments.full_look.is_some() && mesh.is_some();
            let (decoded, full_frame) = if full_crop || full_mouth {
                match Picture::from_jpeg_full(&frame[..used]) {
                    Ok((picture, full)) => (Ok(picture), Some(full)),
                    Err(error) => (Err(error), None),
                }
            } else {
                (Picture::from_jpeg(&frame[..used]), None)
            };
            stage(&mut stage_at, &mut stages[1]);
            if arguments.sight_from_look
                && let (Some(kept), Ok(picture)) = (kept.as_mut(), &decoded)
                && let Ok(working) = lamp_eyes::full_look::working_from_picture(picture)
            {
                let _ = kept.keep(&working);
            }
            stage(&mut stage_at, &mut stages[0]);
            // Set when this look sends nothing (an answer's held face is gone).
            let mut quiet = false;
            let found = decoded.and_then(|picture| {
                let detect = lamp_eyes::change::detect(
                    change.as_mut(),
                    &picture,
                    busy,
                    lamp_ipc::monotonic_us(),
                );
                stage(&mut stage_at, &mut stages[2]);
                // A frame like the last one the detector ran on, with
                // nobody in it then: nobody in it now either.
                let faces = if detect {
                    let began = Instant::now();
                    // With `,asd`: the next look due at this cadence, or at
                    // four a second if slower (nobody followed: someone
                    // arriving is looked at as soon as before). A quicker
                    // one decided after this look begins from the next.
                    if let Some(next) = next_look.as_ref() {
                        next.looking(
                            looked_at,
                            lamp_eyes::npu::next_due_in(every, halved, LOOK_EVERY),
                        );
                    }
                    let faces = match npu.as_mut() {
                        None => detector.find(&picture),
                        Some(npu) => npu.find(&picture, |picture| detector.find(picture)),
                    };
                    (detected, detecting) = (detected + 1, detecting + began.elapsed());
                    faces
                } else {
                    Ok(Vec::new())
                };
                faces
                    .map(|mut faces| {
                        if let Some(who) = who.as_mut().filter(|who| who.required_trial)
                            && let Some(required) = who.required.as_mut()
                        {
                            // Before stationary-face suppression: a second raw
                            // face must not disappear from the trial's gate.
                            who.known_v2 = required.frame(&faces, &picture, full_frame.as_ref(), epoch,
                                lamp_msgs::required_face::Capture { sequence: frames_all, at_us: frame_us },
                                required_frame_hold, &who.recogniser);
                            if let Some(path) = &arguments.known_file {
                                lamp_eyes::who::keep_required_known(path, who.known_v2.as_ref());
                            }
                        }
                        if let Some(still) = still.as_mut() {
                            let now_us = lamp_ipc::monotonic_us();
                            faces.retain(|face| {
                                !still.leave_out(
                                    lamp_eyes::bus_out::edges(face, picture.filled),
                                    face.score,
                                    now_us,
                                )
                            });
                        }
                        if !faces.is_empty() {
                            any_face_at = Some(Instant::now());
                        }
                        if let (Some(log), Some(glance)) = (
                            glance_log.as_mut(),
                            change.as_mut().and_then(|change| change.take_glance()),
                        ) && let Some(said) = log.write(&glance, faces.len())
                        {
                            eprintln!("lamp-eyes: {said}");
                        }
                        // How open the largest face's mouth is (#720), how far apart
                        // its eyes, and how long the mesh took, for the journal and,
                        // with LAMP_EYES_SPEAKING=on, for that face's `speaking`.
                        let now_us = lamp_ipc::monotonic_us();
                        if let Some(lines) = heard_lines.as_mut() {
                            while let Ok(Some(message)) = lines.recv(Duration::ZERO) {
                                // A voice that restarted lost its line's end.
                                if message.publisher_restarted {
                                    heard.clear();
                                }
                                // When the words were heard, by the voice's monotonic
                                // clock, never later than now: lines that waited while
                                // the camera was closed are as old as they are.
                                if let Ok(line) = message.parse::<lamp_msgs::Speech>() {
                                    heard.words(
                                        line.finished,
                                        line.request,
                                        message.header.at_us.min(now_us),
                                    );
                                }
                            }
                            // No voice to finish the line.
                            if lines.source_gone() {
                                heard.clear();
                            }
                        }
                        if let Some(activity) = activity_lines.as_mut() {
                            while let Ok(Some(message)) = activity.recv(Duration::ZERO) {
                                // A voice that restarted counts its requests from 0 again.
                                if message.publisher_restarted {
                                    heard.clear();
                                }
                                if let Ok(mark) = message.parse::<lamp_msgs::PersonActivity>() {
                                    heard.activity(
                                        mark.speaking,
                                        mark.request,
                                        message.header.at_us.min(now_us),
                                    );
                                }
                            }
                        }
                        // With LAMP_EYES_SPEECH_OWN, the eyes' own spans at the
                        // look's frame are the line; off, nothing changes.
                        lamp_eyes::own_speech::feed_heard(
                            own_speech.as_ref(),
                            &mut heard,
                            if frame_us > 0 { frame_us } else { now_us },
                            now_us,
                        );
                        let mut opens = vec![None; faces.len()];
                        let mouth_wanted = !arguments.mouth_on_heard || heard.hears(now_us);
                        // The largest face, and with LAMP_EYES_SPEAKING_ALL_FACES=on
                        // up to two more within the look's mesh budget.
                        let heights: Vec<f32> = faces.iter().map(|face| face.height).collect();
                        // Each meshed face's points this look, for a
                        // Blendshape V2 read due on it below.
                        let mut meshed: Vec<(usize, Vec<f32>)> = Vec::new();
                        // The frame at its own size the mouths are cut
                        // from, with `--full-look`, and how many of its
                        // pixels a detector pixel is.
                        let mouth_frame = full_frame.as_ref().filter(|_| full_mouth);
                        let mesh_scale = mouth_frame.map_or(1.0, |frame| 1.0 / frame.scale);
                        if let Some(mesh) = mesh.as_mut()
                            && mouth_wanted
                        {
                            let began = Instant::now();
                            let mut last = Duration::ZERO;
                            for (nth, index) in lamp_eyes::mesh::meshed_order(&heights, all_faces_meshed)
                                .into_iter()
                                .enumerate()
                            {
                                if nth > 0 && !lamp_eyes::mesh::more_faces(began.elapsed(), last) {
                                    break;
                                }
                                let face = &faces[index];
                                // With LAMP_EYES_MESH_SMALL_SKIP and the NPU's
                                // mesh: a face under MESH_LEAST_EYES_PX is not
                                // meshed at all (counted), instead of on the CPU.
                                if npu
                                    .as_mut()
                                    .is_some_and(|npu| npu.skips_mesh(lamp_eyes::npu::eye_distance(face), mesh_scale))
                                {
                                    continue;
                                }
                                let one = Instant::now();
                                let open = lamp_eyes::mesh::crop_of(&picture, mouth_frame, face)
                                    .map(|input| match npu.as_mut() {
                                        // With LAMP_EYES_NPU's `,mesh` (#8964): faces
                                        // from MESH_LEAST_EYES_PX on the NPU.
                                        Some(npu) if npu.meshes() => npu.mesh_landmarks(
                                            lamp_eyes::npu::eye_distance(face),
                                            input,
                                            |input| mesh.landmarks_of(input),
                                        ),
                                        _ => mesh.landmarks_of(input),
                                    })
                                    .transpose()
                                    .map(|landmarks| {
                                        landmarks.and_then(|landmarks| {
                                            let open = lamp_eyes::mesh::mouth_open(&landmarks);
                                            meshed.push((index, landmarks));
                                            open
                                        })
                                    });
                                last = one.elapsed();
                                let eyes = lamp_eyes::speaking::shape(&face.marks)
                                    .map_or(0.0, |shape| shape.1);
                                match open {
                                    Ok(Some(open)) => {
                                        opens[index] = Some(open);
                                        // Up to four a second a face: only when
                                        // asked for, never in the product's journal.
                                        if arguments.mouth_diagnostics {
                                            eprintln!(
                                                "lamp-eyes: mouth open {open:.4} eyes {eyes:.0} px ({:.0} px meshed) mesh {} ms",
                                                eyes * mesh_scale,
                                                last.as_millis()
                                            );
                                        }
                                    }
                                    Ok(None) => {}
                                    Err(error) => eprintln!("lamp-eyes: mouth not read: {error}"),
                                }
                            }
                        }
                        // The largest face's mouth, offered for a yawn with
                        // its points while open wide, only while the yes is
                        // kept; without it the sitting's count is forgotten.
                        let mut yawns_yes = None;
                        let mut yawned = 0;
                        if let Some((offer, done, asked, yes_epoch)) = yawning.as_mut() {
                            let yes = match *asked {
                                Some((at, yes)) if at.elapsed() < Duration::from_secs(2) => yes,
                                _ => {
                                    let yes = lamp_eyes::seems::face_expressions_yes(
                                        std::path::Path::new(lamp_eyes::seems::FACE_EXPRESSIONS_FILE),
                                    );
                                    *asked = Some((Instant::now(), yes));
                                    yes
                                }
                            };
                            yawns_yes = Some(yes);
                            // Without the yes, nothing begun before it counts after.
                            if !yes {
                                *yes_epoch += 1;
                            }
                            if yes && let Some(hold) = frame_hold {
                                let largest = heights
                                    .iter()
                                    .enumerate()
                                    .max_by(|a, b| a.1.total_cmp(b.1))
                                    .map(|(index, _)| index);
                                let face = meshed
                                    .iter()
                                    .find(|(index, _)| Some(*index) == largest)
                                    .and_then(|(index, landmarks)| {
                                        let open = lamp_eyes::mesh::mouth_open(landmarks)?;
                                        let points = lamp_eyes::yawn::wants_scores(open)
                                            .then(|| {
                                                lamp_eyes::mesh::eye_line(&faces[*index]).and_then(
                                                    |eye_line| {
                                                        lamp_eyes::blendshapes::points(landmarks, eye_line)
                                                    },
                                                )
                                            })
                                            .flatten();
                                        Some((open, points))
                                    });
                                let grant = lamp_eyes::yawn::Grant { hold, yes: *yes_epoch };
                                // A camera whose timestamps aren't the host's clock
                                // gives 0: the look's own time stands in for it.
                                let captured_us = if frame_us > 0 { frame_us } else { lamp_ipc::monotonic_us() };
                                offer.offer((grant, captured_us, face));
                            }
                            // Only under the hold and the yes the look has now, from a
                            // frame not too old: one finished across a close is dropped.
                            let now = permit.held().map(|hold| lamp_eyes::yawn::Grant { hold, yes: *yes_epoch });
                            yawned = lamp_eyes::yawn::current_counts(done.try_iter(), now, lamp_ipc::monotonic_us());
                        }
                        if let Some(bus) = bus_out.as_mut() {
                            let now = lamp_ipc::monotonic_us();
                            bus.set_mesh_scale(mesh_scale);
                            bus.set_line_heard(heard.speech(now_us));
                            bus.set_span(heard.span(now_us));
                            if let Some((moved, age_ms)) = head_at_frame {
                                bus.set_head_moved(moved, age_ms);
                            }
                            bus.saw(&faces, &opens, picture.filled, now);
                            if asd.is_some() {
                                // As shares of the frame: the read scales them
                                // by the size each frame decodes at.
                                asd_fresh = true;
                                asd_look_us = if latest_us > 0 { latest_us } else { now_us };
                                asd_faces = bus
                                    .near_faces()
                                    .into_iter()
                                    .map(|(id, edges)| {
                                        (
                                            id,
                                            lamp_eyes::asd::FaceBox {
                                                x1: edges[0],
                                                y1: edges[1],
                                                x2: edges[2],
                                                y2: edges[3],
                                            },
                                        )
                                    })
                                    .collect();
                            }
                            // An unprinted check holds the known one only
                            // while their passing id stays in every look,
                            // but for a short run of looks with no face
                            // (`who::Held::looked`, the HOLD on #5546).
                            // Only a near face counts as someone there: a
                            // far or flicker face never ends it (#5546).
                            if let Some(who) = who.as_mut() {
                                let anyone =
                                    lamp_eyes::who::any_near(&faces, picture.filled.1.max(1) as f32);
                                who.held.looked(|id| bus.in_view(id), anyone);
                            }
                            if let Some(yes) = yawns_yes {
                                bus.activity_yawns_allowed(yes);
                            }
                            for _ in 0..yawned {
                                bus.activity_yawned(now);
                            }
                            if let Some(answered) = answered.as_mut() {
                                answered.looked(now, bus.talking());
                            }
                            // The sitter told from others by face (#1678's
                            // (d)): a print held in memory only.
                            if let Some(who) = who.as_ref()
                                && let Some(index) = bus.activity_wants_print(now)
                            {
                                let print = faces
                                    .get(index)
                                    .and_then(|face| align(&picture, &face.marks))
                                    .and_then(|aligned| who.recogniser.print(&aligned).ok());
                                bus.activity_printed(now, print.as_deref());
                            }
                        }
                        // Whose the near face is, when it is time to ask or
                        // someone is being remembered.
                        let tall = picture.filled.1.max(1) as f32;
                        let heights: Vec<f32> =
                            faces.iter().map(|face| face.height / tall).collect();
                        let near = faces
                            .iter()
                            .zip(&heights)
                            .enumerate()
                            .filter(|(_, (_, height))| **height >= NEAR_ENOUGH)
                            .max_by(|a, b| a.1.1.total_cmp(b.1.1));
                        if let Some(record) = look_record.as_mut() {
                            record.saw(&faces, picture.filled, near.map(|(index, _)| index));
                        }
                        // That face's passing id, while speaking is
                        // judged: whose mouth the known name goes with.
                        let near_id = near.and_then(|(index, _)| {
                            bus_out.as_ref().and_then(|bus| bus.speaking_id(index))
                        });
                        // A newly seen near face while a name is held
                        // under LAMP_FACE_STICKY: one print at once, outside
                        // the 2 s cadence (`who::NewFace`).
                        if let Some(who) = who.as_mut() {
                            let holding =
                                who.held.is_sticky() && who.held.holding() && who.known.is_some();
                            who.new_face.looked(
                                near.map(|(_, (face, _))| (near_id.as_deref(), face.x + face.width / 2.0, face.width)),
                                holding,
                            );
                            // The held face's last box, on its own or
                            // followed id, and when this look saw it
                            // (`who::Held::saw_near_at`,
                            // LAMP_FACE_FOLLOW_NEAR_NEW_ID, LAMP_SESSION_PERSON).
                            if let Some((_, (face, _))) = near {
                                who.held.saw_near_at(
                                    Instant::now(),
                                    near_id.as_deref(),
                                    face.x + face.width / 2.0,
                                    face.width,
                                );
                            }
                        }
                        if let Some(who) = who.as_mut()
                            && !who.required_trial
                            && (who.new_face.due(who.looked_for, Instant::now())
                                || lamp_eyes::who::recognise_due_near(
                                who.looked_for,
                                who.taking.is_some(),
                                Instant::now(),
                                who.refound,
                                near_id.as_deref(),
                                &who.printed_ids,
                            ) || lamp_eyes::who::recognise_due_unsure(
                                who.looked_for,
                                who.held.unsure(),
                                near.is_some(),
                                Instant::now(),
                            ))
                        {
                            // The look's own time: a match is stamped with
                            // it, not after the print's ~152 ms, so the hold's
                            // 4 s bound counts from the same clock as the
                            // checks (the Reviewer-lead's P2 on #5546).
                            let checked = Instant::now();
                            who.looked_for = Some(checked);
                            who.new_face.checked();
                            // A new near id that follows the held one's
                            // may carry the hold, once a print of it passes
                            // (both `LAMP_FACE_KNOWN_HOLD` and
                            // `LAMP_FACE_REFOUND` on, `who::Held::follow`,
                            // #4885); unprinted, it lets go as any new id.
                            let followed = near_id.as_deref().and_then(|id| {
                                bus_out.as_ref().and_then(|bus| bus.followed_id(id))
                            });
                            if who.known.is_some() {
                                let near_faces = heights.iter().filter(|h| **h >= NEAR_ENOUGH).count();
                                let follows = who.held.follow(
                                    checked,
                                    near_id.as_deref(),
                                    followed.as_deref(),
                                    near_faces,
                                );
                                // With LAMP_FACE_FOLLOW_NEAR_NEW_ID: a new id
                                // in the held face's place, the sitter not
                                // standing up (`who::Held::follow_near`).
                                if !follows
                                    && who.held.follow_near(
                                        checked,
                                        near.zip(near_id.as_deref()).map(|((_, (face, _)), id)| {
                                            (id, face.x + face.width / 2.0, face.width)
                                        }),
                                        near_faces,
                                        bus_out.as_ref().is_some_and(|bus| bus.activity_not_standing_up()),
                                    )
                                {
                                    eprintln!(
                                        "lamp-eyes: a new id in the held face's place, the sitter not standing up: followed (LAMP_FACE_FOLLOW_NEAR_NEW_ID)"
                                    );
                                }
                            }
                            let print_began = Instant::now();
                            let npu_prints = npu
                                .as_mut()
                                .and_then(|npu| npu.print.as_mut())
                                .filter(|_| {
                                    lamp_eyes::npu::print::may_ask(
                                        who.taking.is_some(),
                                        who.remember_speaker,
                                        who.unconfirmed
                                            .as_ref()
                                            .is_some_and(|unconfirmed| !unconfirmed.is_empty()),
                                    )
                                });
                            let print = near
                                .and_then(|(_, (face, _))| match full_frame.as_ref().filter(|_| full_crop) {
                                    Some(full) => lamp_eyes::who::align_full(full, &face.marks),
                                    None => align(&picture, &face.marks),
                                })
                                .and_then(|aligned| match npu_prints {
                                    // With LAMP_EYES_NPU's `,print` (#8964): the
                                    // NPU's print for a recognition check, the
                                    // CPU's when any likeness it decides by is
                                    // at a bar, or when it fails.
                                    Some(prints) => prints
                                        .print(
                                            &aligned,
                                            |print| {
                                                lamp_eyes::who::decision_likenesses(
                                                    &who.people,
                                                    &who.held,
                                                    print,
                                                )
                                            },
                                            || who.recogniser.print(&aligned),
                                        )
                                        .ok(),
                                    None => who.recogniser.print(&aligned).ok(),
                                });
                            let print_ms = print.as_ref().map(|_| print_began.elapsed().as_millis());
                            // With --record on: the print's likeness to each
                            // known person, for reading the score bands.
                            if let Some(record) = look_record.as_mut() {
                                let likeness = print.as_deref().map_or_else(Vec::new, |print| {
                                    who.people
                                        .names()
                                        .into_iter()
                                        .filter_map(|name| {
                                            who.people.likeness_to(&name, print).map(|how| (name, how))
                                        })
                                        .collect()
                                });
                                record.checked(likeness, print_ms);
                            }
                            // The ids a print was read for: an id not among
                            // them is due at once (`LAMP_FACE_REFOUND`, #4486).
                            if print.is_some()
                                && let Some(id) = near_id.as_deref()
                            {
                                lamp_eyes::who::note_printed(&mut who.printed_ids, id);
                            }
                            // Each check with a face in view, at most every
                            // two seconds (with LAMP_FACE_REFOUND also once for
                            // an id not yet printed, retried at most every half
                            // second): the best likeness and its prints'
                            // age, the largest face's height, width, turn
                            // and place across, never a name. The largest
                            // face is the near one the print was read
                            // from whenever there is a likeness.
                            let mut told = None;
                            if who.taking.is_none()
                                && let Some(tallest) =
                                    faces.iter().max_by(|a, b| a.height.total_cmp(&b.height))
                            {
                                let best = print
                                    .as_ref()
                                    .and_then(|print| who.people.best_likeness(print));
                                let now_unix_s = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map_or(0, |since| since.as_secs());
                                eprintln!(
                                    "lamp-eyes: {}",
                                    lamp_eyes::who::recognition_line(
                                        best,
                                        tallest,
                                        picture.filled,
                                        now_unix_s,
                                    )
                                );
                                // T0 of the sticky identity plan: the near face's
                                // eye distance, turn, detector score, the second
                                // person's likeness and the print's time, beside
                                // the best likeness. Numbers only.
                                let near_face = near.map(|(_, (face, _))| face);
                                let measures = lamp_eyes::who::RecognitionMeasures {
                                    best: best.map(|(how, _)| how),
                                    second: print.as_ref().and_then(|print| who.people.second_likeness(print)),
                                    tallest: tallest.height / tall,
                                    eyes_px: near_face.map(|face| {
                                        let ((ax, ay), (bx, by)) = (face.marks[0], face.marks[1]);
                                        ((ax - bx).powi(2) + (ay - by).powi(2)).sqrt()
                                    }),
                                    turned_deg: near_face.and_then(|face| lamp_eyes::facing::yaw_deg(&face.marks)),
                                    score: near_face.map(|face| face.score),
                                    print_ms,
                                    path: None,
                                };
                                // Said once the check has decided, with its path.
                                told = Some(measures);
                            }
                            let near_face = near_id
                                .as_ref()
                                .zip(bus_out.as_ref())
                                .map(|(id, bus)| format!("{}/{id}", bus.faces_boot()));
                            // Reuse this recognition print only: no extra
                            // inference or disk write for enrollment evidence.
                            // The passing id alone does not mean it spoke.
                            if who.remember_speaker
                                && let (Some(face), Some(print), Some(bus)) =
                                    (near_face.as_deref(), print.as_deref(), bus_out.as_ref())
                                && anchors_the_speaker(&heights, near_id.as_deref(), bus.talking())
                            {
                                who.speaker_anchors.observe(face, print, frame_us,
                                    lamp_ipc::monotonic_us(), frame_hold, permit.held());
                            }
                            // The face from a photo the near print matched.
                            let mut matched = None;
                            if let Some((taking, _)) = who.taking.as_mut() {
                                lamp_eyes::record::took(&mut look_record, "taking");
                                taking.look_seen(&heights, print, near_face.as_deref(),
                                    frame_us, lamp_ipc::monotonic_us(), permit.held());
                            } else {
                                // Who is held after this check: one library
                                // function a replay runs too (`identity::check`);
                                // its side effects are made here.
                                let decision = lamp_eyes::identity::check(
                                    &mut lamp_eyes::identity::State {
                                        people: &who.people,
                                        recent: &mut who.recent,
                                        held: &mut who.held,
                                        takeover: &mut who.takeover,
                                        known: &mut who.known,
                                        mismatch: &mut who.mismatch,
                                    },
                                    lamp_eyes::identity::Check {
                                        print: print.as_deref(),
                                        near: near.map(|(_, (face, _))| {
                                            lamp_eyes::identity::near(
                                                face,
                                                picture.filled,
                                                near_id.as_deref(),
                                            )
                                        }),
                                        now: checked,
                                        takeover_score: lamp_eyes::who::takeover_score_on(),
                                        bars: who.bars,
                                    },
                                    |print| {
                                        who.unconfirmed
                                            .as_ref()
                                            .and_then(|unconfirmed| unconfirmed.here(print))
                                    },
                                );
                                lamp_eyes::record::took(&mut look_record, decision.path().as_str());
                                // The recognition line, with the way the check
                                // went: numbers and the path, never a name.
                                if let Some(mut measures) = told.take() {
                                    measures.path = Some(decision.path().as_str());
                                    eprintln!("{}", lamp_eyes::who::recognition_told(&measures));
                                }
                                match decision {
                                    lamp_eyes::identity::Decision::Printed(printed) => {
                                        if let Some(path) = &arguments.known_file {
                                            if printed.path == lamp_eyes::identity::Path::Away {
                                                keep_held(path, who, false, near_id.as_deref());
                                            } else if printed.held {
                                                keep_held(path, who, printed.carried, near_id.as_deref());
                                            }
                                        }
                                        if let Some(gap) = &printed.gap {
                                            eprintln!("{gap}");
                                        }
                                        matched = printed.matched;
                                        // A print not the photo's: no longer here
                                        // (`photo::print_is_photos`, #2856).
                                        if who.photo_speaker
                                            && who.photo_here.as_ref().is_some_and(|(here, ..)| {
                                                !lamp_eyes::photo::print_is_photos(here, matched.as_deref())
                                            })
                                        {
                                            who.photo_here = None;
                                        }
                                        if let Some(name) = matched.clone()
                                            && let Some(unconfirmed) = who.unconfirmed.as_mut()
                                            && let Some(print) = print.as_ref()
                                        {
                                            // As the lamp sees them, kept beside the
                                            // photo's on their yes (#2854).
                                            unconfirmed.saw(&name, print.clone());
                                            who.photo_seen.retain(|(seen, _)| seen != &name);
                                            who.photo_seen.push((name.clone(), lamp_ipc::monotonic_us()));
                                            who.photo_here = Some((name, near_face.clone(), Instant::now()));
                                        }
                                        if who.visits && !printed.held && !printed.rematched {
                                            let level = familiar(&mut who.people, who.known.as_ref());
                                            if let Some(bus) = bus_out.as_mut() {
                                                bus.familiar(level, lamp_ipc::monotonic_us());
                                            }
                                        }
                                        if let Some(path) = arguments.known_file.as_ref().filter(|_| !printed.held) {
                                            let name = who.known.as_ref().map(|known| known.0.as_str());
                                            let id = name.and_then(|name| who.people.id_of(name));
                                            lamp_eyes::who::keep_found(
                                                path,
                                                name,
                                                id.as_deref(),
                                                near_id.as_deref(),
                                                printed.rematched,
                                            );
                                        }
                                    }
                                    lamp_eyes::identity::Decision::Unprinted(unprinted) => {
                                        if let Some(path) = &arguments.known_file {
                                            // Unsure: the known file moved aside, so
                                            // no reader of it sees the name held
                                            // (`who::hold_unsure`, the Reviewer-lead's
                                            // P2 on #5743).
                                            match unprinted {
                                                lamp_eyes::who::Unprinted::Unsure => {
                                                    lamp_eyes::who::hold_unsure(path)
                                                }
                                                _ => {
                                                    // Held, not matched: the mark first
                                                    // (`LAMP_FACE_STICKY`).
                                                    if who.held.is_sticky() {
                                                        lamp_eyes::who::mark_held(path);
                                                    }
                                                    lamp_eyes::who::renew_known(path)
                                                }
                                            }
                                        }
                                    }
                                    lamp_eyes::identity::Decision::Cleared => {
                                        if let Some(path) = &arguments.known_file {
                                            lamp_eyes::who::keep_known(path, None, None, None);
                                        }
                                        if who.visits
                                            && let Some(bus) = bus_out.as_mut()
                                        {
                                            bus.familiar(None, lamp_ipc::monotonic_us());
                                        }
                                    }
                                }
                            }
                            // The look forced by a photo yes, on a frame
                            // captured after it: its deadline, the camera's
                            // hold and the name's record checked here, as it
                            // is kept (`photo::PendingYes::looked`, #2856).
                            if let Some(pending) = who.photo_yes.take() {
                                let look = lamp_eyes::photo::YesLook {
                                    frame_us,
                                    now_us: lamp_ipc::monotonic_us(),
                                    hold: permit.held(),
                                    record: who.unconfirmed.as_ref().and_then(|unconfirmed| {
                                        unconfirmed.record_of(pending.name())
                                    }),
                                    matched: matched.as_deref(),
                                    face: near_face.as_deref(),
                                };
                                match pending.looked(&look) {
                                    Ok(ended) => photo_yes_ended(
                                        who,
                                        ended,
                                        arguments.known_file.as_deref(),
                                    ),
                                    // A frame from before it: the next look.
                                    Err(pending) => {
                                        who.photo_yes = Some(pending);
                                        who.looked_for = None;
                                    }
                                }
                            }
                        }
                        // How the near face seems, at most every 2 s and
                        // only with the lamp's kept yes, for everyone it sees
                        // (privacy-switch.md):
                        // a kind and a confidence on the bus, nothing kept.
                        // One reader a look, so two readers' times never
                        // add up in one look's delay (the reviewer on
                        // #2132): the other's turn comes on the next.
                        // Blendshape V2 adds none: its read is offered to
                        // its worker and taken here once done.
                        let mut read_this_look = false;
                        // The face the seems worker reads for how it seems.
                        let mut seems_face = None;
                        // Whether that read is gaze-only (#7442).
                        let mut gaze_only = false;
                        // What the journal says once the yes is missing:
                        // with the gaze switch, where the near face looks is
                        // still read (#7442).
                        let no_yes_said = if arguments.seems_blendshapes.is_some()
                            && bus_out.as_ref().is_some_and(|bus| bus.pitch_gaze())
                        {
                            "no face is read for how it seems; with LAMP_EYES_PITCH_GAZE=on, only where the near face looks, for looking, nothing kept or said of it"
                        } else {
                            "no face is read"
                        };
                        for seems in seems.iter_mut() {
                            // A far face, its eyes too close together to
                            // read, gets no read rather than `unsure`.
                            let near = lamp_eyes::seems::near_face(
                                &faces,
                                picture.filled.1.max(1) as f32,
                            );
                            // With LAMP_EYES_PITCH_GAZE=on and no yes, a
                            // Blendshape V2 read due still runs on the same
                            // timing, for where the face looks only (#7442).
                            let gaze = matches!(seems.reader, Reader::Blendshapes { .. })
                                && bus_out.as_ref().is_some_and(|bus| bus.pitch_gaze());
                            let mut this_gaze_only = false;
                            let due = !read_this_look
                                && near.is_some()
                                && match lamp_eyes::seems::due_gaze(
                                    seems.read_at,
                                    std::path::Path::new(lamp_eyes::seems::FACE_EXPRESSIONS_FILE),
                                    gaze,
                                ) {
                                    lamp_eyes::seems::Due::NotYet => false,
                                    lamp_eyes::seems::Due::NoYes => {
                                        // Asked again in 2 s, not every look.
                                        seems.read_at = Some(Instant::now());
                                        if face_yes_told != Some(false) {
                                            eprintln!(
                                                "lamp-eyes: no yes to face reads in {}: {no_yes_said}",
                                                lamp_eyes::seems::FACE_EXPRESSIONS_FILE
                                            );
                                            face_yes_told = Some(false);
                                        }
                                        false
                                    }
                                    lamp_eyes::seems::Due::GazeOnly => {
                                        if face_yes_told != Some(false) {
                                            eprintln!(
                                                "lamp-eyes: no yes to face reads in {}: {no_yes_said}",
                                                lamp_eyes::seems::FACE_EXPRESSIONS_FILE
                                            );
                                            face_yes_told = Some(false);
                                        }
                                        this_gaze_only = true;
                                        true
                                    }
                                    lamp_eyes::seems::Due::Now => {
                                        if face_yes_told != Some(true) {
                                            eprintln!(
                                                "lamp-eyes: a yes to face reads in {}: the near face is read",
                                                lamp_eyes::seems::FACE_EXPRESSIONS_FILE
                                            );
                                            face_yes_told = Some(true);
                                        }
                                        true
                                    }
                                };
                            // FER+ reads the face cut out upright, once its
                            // read is due; a face that can't be is not read,
                            // and the next look tries again, as before
                            // Blendshape V2 (the reviewer on #2132).
                            let aligned = match (&seems.reader, near) {
                                (Reader::FerPlus(_), Some((_, face))) if due => {
                                    align(&picture, &face.marks)
                                }
                                _ => None,
                            };
                            let mut reads: Vec<SeemsRead> = Vec::new();
                            if let Some((index, face)) = near
                                && due
                                && (aligned.is_some()
                                    || !matches!(seems.reader, Reader::FerPlus(_)))
                            {
                                let began = Instant::now();
                                seems.read_at = Some(began);
                                read_this_look = true;
                                let at_us = lamp_ipc::monotonic_us();
                                match &seems.reader {
                                    Reader::FerPlus(reader) => {
                                        let read = aligned
                                            .map(|aligned| reader.read(&aligned))
                                            .unwrap_or_else(|| Err("no face to read".into()))
                                            .map(Some)
                                            .map_err(|error| error.to_string());
                                        reads.push((read, began.elapsed(), at_us, None));
                                    }
                                    // Offered below.
                                    Reader::Blendshapes { .. } => {
                                        seems_face = Some((index, face));
                                        gaze_only = this_gaze_only;
                                    }
                                }
                            }
                            if let Reader::Blendshapes { done, .. } = &seems.reader {
                                reads.extend(done.try_iter());
                            }
                            for (read, took, at_us, gaze) in reads {
                                // The read face's gaze, said as its
                                // `looking` with LAMP_EYES_PITCH_GAZE (#7442).
                                if read.is_ok()
                                    && let Some((id, looking)) = gaze
                                    && let Some(bus) = bus_out.as_mut()
                                {
                                    bus.gazed(id, looking, at_us);
                                }
                                match read {
                                    // Gaze-only (#7442): `looking` above and
                                    // nothing else, never said, logged or
                                    // counted.
                                    Ok(None) => {}
                                    Ok(Some(read)) => {
                                        seems.reads += 1;
                                        seems.spent += took;
                                        seems.longest = seems.longest.max(took);
                                        if let Some(log) = seems_log.as_mut() {
                                            let unix_s = std::time::SystemTime::now()
                                                .duration_since(std::time::UNIX_EPOCH)
                                                .map_or(0, |since| since.as_secs());
                                            if let Some(said) = log.write(&read, unix_s) {
                                                eprintln!("lamp-eyes: {said}");
                                            }
                                        }
                                        // As of when the face was seen, so a
                                        // read done off the look lasts no
                                        // longer for it (`HumanSeems::LASTS`).
                                        if let Some(bus) = bus_out.as_mut() {
                                            bus.seems(read, at_us);
                                        }
                                    }
                                    Err(error) => {
                                        eprintln!("lamp-eyes: the face was not read: {error}");
                                    }
                                }
                            }
                            if seems.told_at.elapsed() >= Duration::from_secs(60) {
                                if seems.reads > 0 {
                                    eprintln!(
                                        "lamp-eyes: {} face reads by {} in the last minute, {} ms each, the longest {} ms ({})",
                                        seems.reads,
                                        match seems.reader {
                                            Reader::FerPlus(_) => "FER+",
                                            Reader::Blendshapes { .. } => "Blendshape V2",
                                        },
                                        seems.spent.as_millis() / u128::from(seems.reads),
                                        seems.longest.as_millis(),
                                        match seems.reader {
                                            Reader::FerPlus(_) => "that look's delay",
                                            Reader::Blendshapes { .. } => "off the look, on its own thread",
                                        },
                                    );
                                }
                                seems.told_at = Instant::now();
                                seems.reads = 0;
                                seems.spent = Duration::ZERO;
                                seems.longest = Duration::ZERO;
                            }
                        }
                        // A Blendshape V2 read due: the points this look's
                        // mouth pass meshed for that face, or else its crop,
                        // offered to the seems worker; an older one not yet
                        // taken is dropped for it.
                        if let Some(latest) = seems.iter().find_map(|seems| match &seems.reader {
                            Reader::Blendshapes { latest, .. } => Some(latest),
                            Reader::FerPlus(_) => None,
                        }) && let Some((index, face)) = seems_face
                        {
                            let points = meshed
                                .iter()
                                .position(|(at, _)| *at == index)
                                .map(|at| meshed.swap_remove(at));
                            match lamp_eyes::blendshapes::input(points, index, || {
                                lamp_eyes::mesh::crop_of(&picture, mouth_frame, face)
                            })
                            .zip(lamp_eyes::mesh::eye_line(face))
                            {
                                Some((input, eye_line)) => {
                                    let id = bus_out.as_ref().and_then(|bus| bus.id_at(index));
                                    latest.offer((input, eye_line, lamp_ipc::monotonic_us(), id, gaze_only));
                                }
                                None => {
                                    eprintln!("lamp-eyes: the face was not read: no face to read");
                                }
                            }
                        }
                        let mut sight = choose(&faces, picture.filled);
                        // While the voice answers, the face seen asking, if
                        // one was picked as the answer began and is in view.
                        if let Some(answered) = answered.as_mut() {
                            let now_us = lamp_ipc::monotonic_us();
                            let state = voice_bus
                                .as_ref()
                                .and_then(|bus| bus.latest(lamp_msgs::VoiceState::TOPIC).ok().flatten())
                                .filter(|message| {
                                    now_us.saturating_sub(message.header.at_us) < lamp_eyes::answered::VOICE_FRESH_US
                                })
                                .and_then(|message| message.parse::<lamp_msgs::VoiceState>().ok())
                                .map(|state| state.state);
                            if let Some(id) = answered.voice(state, now_us) {
                                eprintln!("lamp-eyes: the answer turns to f{id}, the face seen asking");
                            }
                            let index = answered
                                .held()
                                .and_then(|id| bus_out.as_ref()?.index_of(id));
                            match answered.sight(&faces, index, picture.filled, sight) {
                                Some(answer) => sight = answer,
                                // The asker's passing id is gone: nothing
                                // is sent, so the body keeps its last aim.
                                None => quiet = true,
                            }
                        }
                        unfollowed += u32::from(!faces.is_empty() && sight.is_none());
                        let tall = picture.filled.1.max(1) as f32;
                        steady.look(
                            faces
                                .iter()
                                .filter(|face| face.height / tall >= lamp_eyes::sight::LEAST_SIZE)
                                .count(),
                            sight,
                            who.is_some(),
                            who.as_ref()
                                .and_then(|who| who.known.as_ref())
                                .filter(|known| known.2.elapsed() < KNOWN_FOR)
                                .map(|known| known.0.as_str()),
                            lamp_ipc::monotonic_us(),
                        );
                        sight
                    })
                    .map_err(|error| error.to_string())
            });
            spent += looked_at.elapsed();
            // With --record on: the name held after this look, then its line.
            if let (Some(recorder), Some(mut record)) = (recorder.as_mut(), look_record.take()) {
                record.known = who
                    .as_ref()
                    .and_then(|who| who.known.as_ref().map(|known| known.0.clone()));
                record.taking = who.as_ref().is_some_and(|who| who.taking.is_some());
                recorder.finish(record);
            }
            match found {
                Ok(face) => {
                    looks += 1;
                    with_face += u32::from(face.is_some());
                    if let Some(face) = face.as_ref() {
                        face_at = Some(Instant::now());
                        if let Some(presence) = presence.as_mut() {
                            let _ = presence.there(face.size);
                        }
                    }
                    if !quiet {
                        tell(Seen { face });
                    }
                }
                Err(_) => {
                    unreadable += 1;
                    if let Some((taking, _)) = who.as_mut().and_then(|who| who.taking.as_mut())
                        && taking.speaker.is_some()
                    {
                        taking.look_seen(
                            &[],
                            None,
                            None,
                            frame_us,
                            lamp_ipc::monotonic_us(),
                            permit.held(),
                        );
                    }
                }
            }
        }
        if reported_at.elapsed() >= REPORT_EVERY {
            eprintln!(
                "lamp-eyes: {frames} frames, looked at {looks}, a face in {with_face}, {unreadable} unreadable, {:.0} ms a look{}{}{}",
                spent.as_secs_f32() * 1e3 / (looks + unreadable).max(1) as f32,
                if halved { ", steady" } else { "" },
                change.as_mut().map_or(String::new(), |change| {
                    let each = |spent: Duration| {
                        spent.as_secs_f32() * 1e3 / (looks + unreadable).max(1) as f32
                    };
                    let rest = spent
                        .saturating_sub(stages.iter().sum::<Duration>())
                        .saturating_sub(detecting);
                    format!(
                        ", {} of them unchanged and not detected, {:.0} ms a detected look{}; ms a look: sight file {:.1}, decode {:.1}, grid {:.1}, detector {:.1}, the rest {:.1}{}; {unfollowed} found faces but none to follow",
                        change.skipped(),
                        detecting.as_secs_f32() * 1e3 / detected.max(1) as f32,
                        change.take_why().line(),
                        each(stages[0]),
                        each(stages[1]),
                        each(stages[2]),
                        each(detecting),
                        each(rest),
                        kept.as_mut()
                            .map_or(String::new(), |kept| std::mem::take(&mut kept.cost).line()),
                    )
                }),
                still.as_ref().map_or(String::new(), |still| format!(
                    ", {} still faces left out so far",
                    still.left_out
                ))
            );
            (frames, looks, with_face, unreadable) = (0, 0, 0, 0);
            spent = Duration::ZERO;
            (detected, detecting) = (0, Duration::ZERO);
            (stages, unfollowed) = ([Duration::ZERO; 3], 0);
            reported_at = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_reader_reopens_the_camera_only_for_a_mode_it_is_not_in() {
        use super::reopen_for_reader as reopen;
        const FULL: (u32, u32) = (1_280, 960);
        const SMALL: (u32, u32) = (640, 480);
        // The camera at the product's size (always 25 fps): a reader at
        // that size comes and goes with no reopen.
        assert!(!reopen(Some((FULL, false)), Some(FULL), FULL));
        assert!(!reopen(Some((FULL, true)), None, FULL));
        // Another size: reopened for the reader.
        assert!(reopen(Some((FULL, false)), Some(SMALL), FULL));
        // The reader gone: back to the eyes' own size when it differs.
        assert!(reopen(Some((SMALL, true)), None, FULL));
        // No reader ever: never reopened here, also at the working size for
        // want of the full one (the full size's own retry does that).
        assert!(!reopen(Some((SMALL, false)), None, FULL));
        // A closed camera: nothing to reopen.
        assert!(!reopen(None, Some(FULL), FULL));
    }

    use super::*;

    fn app_runtime(
        label: &str,
    ) -> (
        lamp_eyes::required_face::runtime::Runtime,
        std::path::PathBuf,
    ) {
        use std::io::Write;
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("app-forget-{}-{label}-{nonce}", std::process::id()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let root = root.canonicalize().unwrap();
        let path = root.join("people.json");
        let mut print = vec![0.0f32; 128];
        print[0] = 1.0;
        let data = serde_json::json!({"version":1,"people":[{
            "name":"Generated Person", "id":"p-0123456789abcdef", "prints":[print], "added_unix_s":1
        }]});
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .unwrap();
        write!(file, "{data}").unwrap();
        drop(file);
        let mut runtime =
            lamp_eyes::required_face::runtime::Runtime::start(path, std::sync::Arc::new(|| None))
                .unwrap();
        let start = std::time::Instant::now();
        loop {
            runtime.poll(lamp_ipc::monotonic_us());
            if runtime.person_for_forget("Generated Person").is_some() {
                break;
            }
            assert!(
                start.elapsed() < std::time::Duration::from_secs(2),
                "runtime startup: {}",
                runtime.people_json()
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        (runtime, root)
    }

    #[test]
    fn app_forget_trial_socket_regression() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::net::{UnixListener, UnixStream};
        use std::time::{Duration, Instant};
        let (mut runtime, root) = app_runtime("socket");
        let socket = root.join("who.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let start = Instant::now();
        let app = std::thread::spawn(move || {
            let mut stream = UnixStream::connect(socket).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            writeln!(
                stream,
                "{}",
                serde_json::json!({"forget":"Generated Person"})
            )
            .unwrap();
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line).unwrap();
            serde_json::from_str::<serde_json::Value>(&line).unwrap()
        });
        let (stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        let ask = lamp_eyes::who::ask_of(line.trim().as_bytes());
        // Host tests supply the systemd identity; the production caller is
        // always obtained from of_stream (macOS has no systemd cgroups).
        let caller = lamp_ipc::caller::Caller {
            pid: 7,
            uid: 990,
            unit: Some("lamp-cloud.service".into()),
        };
        let admission = Instant::now();
        let dispatch = dispatch_required_legacy(
            true,
            ask.as_ref(),
            Some(&caller),
            Some(990),
            Some(&mut runtime),
            0,
        );
        let admission_us = admission.elapsed().as_micros();
        let LegacyDispatch::Pending(id, metadata) = dispatch else {
            panic!("app forget refused under trial")
        };
        let call = RequiredCall {
            id,
            stream,
            legacy: Some(metadata),
        };
        assert_eq!(call.id, id);
        loop {
            if let Some((_, reply)) = runtime
                .poll(lamp_ipc::monotonic_us())
                .into_iter()
                .find(|(pending, _)| *pending == id)
            {
                call.finish(reply);
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(1));
            std::thread::sleep(Duration::from_millis(1));
        }
        let reply = app.join().unwrap();
        eprintln!(
            "app face.remove trial response: {reply}; admission_us={admission_us}; durable_reply_us={}",
            start.elapsed().as_micros()
        );
        assert_eq!(
            reply,
            serde_json::json!({"forgot":true,"id":"p-0123456789abcdef","name_id_free":true})
        );
        assert!(runtime.person_for_forget("Generated Person").is_none());
        let canonical: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("people.json")).unwrap()).unwrap();
        assert_eq!(canonical["people"], serde_json::json!([]));
        // A restart with the trial off must not resurrect the erased face.
        assert!(
            lamp_eyes::who::People::open(root.join("people.json"))
                .unwrap()
                .names()
                .is_empty()
        );
        drop(runtime);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn app_forget_socket_authority_capacity_and_default_off() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::net::UnixStream;
        let cloud = lamp_ipc::caller::Caller {
            pid: 7,
            uid: 990,
            unit: Some("lamp-cloud.service".into()),
        };
        let voice = lamp_ipc::caller::Caller {
            pid: 8,
            uid: 0,
            unit: Some("lamp-voice.service".into()),
        };
        let wrong_uid = lamp_ipc::caller::Caller {
            uid: 991,
            ..cloud.clone()
        };
        let wrong_unit = lamp_ipc::caller::Caller {
            unit: Some("lamp-skills.service".into()),
            ..cloud.clone()
        };
        for (trial, caller, uid, pending, request, error) in [
            (
                true,
                None,
                Some(990),
                0,
                serde_json::json!({"forget":"Generated Person"}),
                Some("authority"),
            ),
            (
                true,
                Some(&voice),
                Some(990),
                0,
                serde_json::json!({"forget":"Generated Person"}),
                Some("authority"),
            ),
            (
                true,
                Some(&wrong_uid),
                Some(990),
                0,
                serde_json::json!({"forget":"Generated Person"}),
                Some("authority"),
            ),
            (
                true,
                Some(&wrong_unit),
                Some(990),
                0,
                serde_json::json!({"forget":"Generated Person"}),
                Some("authority"),
            ),
            (
                true,
                Some(&cloud),
                None,
                0,
                serde_json::json!({"forget":"Generated Person"}),
                Some("authority"),
            ),
            (
                true,
                Some(&cloud),
                Some(990),
                4,
                serde_json::json!({"forget":"Generated Person"}),
                Some("busy"),
            ),
            (
                true,
                Some(&cloud),
                Some(990),
                0,
                serde_json::json!({"forget":"Generated Person"}),
                Some("required_face_unavailable"),
            ),
            (
                true,
                Some(&cloud),
                Some(990),
                0,
                serde_json::json!({"remember":"Generated Person"}),
                Some("required_face_legacy_mutation_unavailable"),
            ),
            (
                false,
                None,
                None,
                0,
                serde_json::json!({"forget":"Generated Person"}),
                None,
            ),
            (
                false,
                None,
                None,
                0,
                serde_json::json!({"remember":"Generated Person"}),
                None,
            ),
            (true, None, None, 0, serde_json::json!({"list":true}), None),
        ] {
            let (mut app, mut eyes) = UnixStream::pair().unwrap();
            writeln!(app, "{request}").unwrap();
            let mut line = String::new();
            BufReader::new(&eyes).read_line(&mut line).unwrap();
            let ask = lamp_eyes::who::ask_of(line.trim().as_bytes());
            let result = dispatch_required_legacy(trial, ask.as_ref(), caller, uid, None, pending);
            let reply = match result {
                LegacyDispatch::Immediate(reply) => reply,
                LegacyDispatch::Pass => serde_json::json!({"legacy":true}),
                LegacyDispatch::Pending(..) => panic!("unauthorized/unavailable request queued"),
            };
            writeln!(eyes, "{reply}").unwrap();
            line.clear();
            BufReader::new(&app).read_line(&mut line).unwrap();
            let reply: serde_json::Value = serde_json::from_str(&line).unwrap();
            if let Some(error) = error {
                assert_eq!(reply["error"], error);
            } else {
                assert_eq!(reply["legacy"], true);
            }
        }
        // The host's real socket peer cannot manufacture Cloud's service identity.
        let (one, _) = UnixStream::pair().unwrap();
        let caller = lamp_ipc::caller::of_stream(&one);
        let ask = lamp_eyes::who::Ask::Forget("Generated Person".into());
        assert!(
            matches!(dispatch_required_legacy(true, Some(&ask), caller.as_ref(), Some(990), None, 0),
            LegacyDispatch::Immediate(reply) if reply["error"] == "authority")
        );
    }

    #[test]
    fn retained_frame_never_acquires_a_regranted_permission() {
        assert_eq!(frame_dequeue_hold(Some(5), Some(5)), Some(5));
        assert_eq!(frame_dequeue_hold(Some(5), Some(6)), None);
        assert_eq!(frame_dequeue_hold(Some(5), None), None);
        assert_eq!(frame_dequeue_hold(None, Some(6)), None);
        assert_eq!(frame_dequeue_hold(None, None), None);
    }

    #[test]
    fn required_face_v2_legacy_ingress_is_read_only() {
        use lamp_eyes::who::ask_of;
        for bytes in [
            &br#"{"who":true}"#[..],
            &br#"{"list":true}"#[..],
            &br#"{"list":true,"waiting":true}"#[..],
        ] {
            assert!(required_face_legacy_read_only(&ask_of(bytes).unwrap()));
        }
        for bytes in [
            &br#"{"forget":"Generated Person"}"#[..],
            &br#"{"forget":"p-0123456789abcdef"}"#[..],
            &br#"{"remember":"Generated Person"}"#[..],
            &br#"{"remember":"Generated Person","one_face":true}"#[..],
        ] {
            let ask = ask_of(bytes).expect("valid legacy mutation");
            assert!(!required_face_legacy_read_only(&ask));
        }
    }

    /// Heron's P3 on #7622: the eyes' own refusal of a remember not bound to
    /// its speaker, and of a speaker-bound one with the switch off.
    #[test]
    fn a_plain_remember_is_speaker_required_with_the_switch_on() {
        use lamp_eyes::who::{Ask, ask_of};
        let plain = Ask::Remember("Kesh".into());
        let one = Ask::RememberOne {
            name: "Kesh".into(),
            replace: false,
            apart: false,
            known_only: false,
        };
        for ask in [&plain, &one] {
            assert_eq!(speaker_refusal(ask, true), Some("speaker_required"));
            assert_eq!(speaker_refusal(ask, false), None);
        }
        let speaker = ask_of(
            br#"{"remember_speaker":{"name":"Kesh","face":"b/f1","began_us":1,"ended_us":2,"replace":false,"apart":false}}"#,
        )
        .expect("a speaker-bound remember");
        assert!(matches!(speaker, Ask::RememberSpeaker(_)));
        assert_eq!(speaker_refusal(&speaker, true), None);
        assert_eq!(speaker_refusal(&speaker, false), Some("not_understood"));
        assert_eq!(speaker_refusal(&Ask::List, true), None);
    }

    /// Heron's P3 on #7622: an anchor is stored only when exactly one face
    /// is near and it is the one talking.
    #[test]
    fn only_the_one_near_face_talking_anchors_the_speaker() {
        use lamp_eyes::who::NEAR_ENOUGH;
        let near = NEAR_ENOUGH + 0.05;
        let far = NEAR_ENOUGH / 2.0;
        assert!(anchors_the_speaker(&[near], Some("f3"), &[3]));
        assert!(anchors_the_speaker(&[near, far], Some("f3"), &[3, 4]));
        // A second near face, even both talking.
        assert!(!anchors_the_speaker(&[near, near], Some("f3"), &[3]));
        assert!(!anchors_the_speaker(&[near, near], Some("f3"), &[3, 4]));
        // The near face is not the one talking.
        assert!(!anchors_the_speaker(&[near], Some("f3"), &[4]));
        assert!(!anchors_the_speaker(&[near], Some("f3"), &[]));
        assert!(!anchors_the_speaker(&[near], None, &[3]));
        // No near face at all.
        assert!(!anchors_the_speaker(&[far], Some("f3"), &[3]));
        // An id that only starts the same is another face.
        assert!(!anchors_the_speaker(&[near], Some("f31"), &[3]));
    }

    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    const FULL: [&str; 12] = [
        "--device",
        "/dev/video0",
        "--lock-directory",
        "/home/test/private-camera-locks",
        "--usb",
        "01da:5875@3-1.1.4",
        "--model",
        "/opt/lampOS/eyes/face_detection_yunet_2023mar.onnx",
        "--permit-socket",
        "/run/lampos-eyes/permit.sock",
        "--body-socket",
        "/run/lampos-body/gaze.sock",
    ];

    #[test]
    fn the_frame_link_takes_its_boots_from_a_file_never_argv() {
        assert_eq!(parse(args(&FULL)).unwrap().unwrap().frame_link, None);
        let given = [
            &FULL[..],
            &[
                "--frame-link",
                "/run/lampos-eyes-frames/camera.frames",
                "--frame-link-boots",
                "/run/lampos-seen/frame-link.env",
            ],
        ]
        .concat();
        assert_eq!(
            parse(args(&given)).unwrap().unwrap().frame_link,
            Some((
                PathBuf::from("/run/lampos-eyes-frames/camera.frames"),
                PathBuf::from("/run/lampos-seen/frame-link.env")
            ))
        );
        let hex = "0123456789abcdef0123456789abcdef";
        for flag in ["--frame-link-controller", "--frame-link-reader"] {
            let error = parse(args(&[&given[..], &[flag, hex]].concat())).unwrap_err();
            assert!(error.contains("never given on the command line"), "{error}");
        }
        for alone in [
            &["--frame-link", "/run/lampos-eyes-frames/camera.frames"][..],
            &["--frame-link-boots", "/run/lampos-seen/frame-link.env"][..],
            &[
                "--frame-link",
                "/x/camera.frames",
                "--frame-link-boots",
                "relative.env",
            ][..],
        ] {
            assert!(parse(args(&[&FULL[..], alone].concat())).is_err());
        }
    }

    #[test]
    fn mouth_diagnostics_is_explicit_default_off_and_accepts_only_on_or_off() {
        assert!(!parse(args(&FULL)).unwrap().unwrap().mouth_diagnostics);
        for bus in [false, true] {
            for speaking in [false, true] {
                assert!(diagnostic_requirements(false, bus, speaking).is_ok());
                assert_eq!(
                    diagnostic_requirements(true, bus, speaking).is_ok(),
                    bus && speaking
                );
            }
        }
        for (word, enabled) in [("on", true), ("off", false)] {
            let given = [&FULL[..], &["--mouth-diagnostics", word]].concat();
            assert_eq!(
                parse(args(&given)).unwrap().unwrap().mouth_diagnostics,
                enabled
            );
        }
        for extra in [
            &["--mouth-diagnostics", "yes"][..],
            &["--mouth-diagnostics"][..],
            &["--mouth-diagnostics", "on", "--mouth-diagnostics", "off"][..],
            &["--mouth-diagnostics", "on", "--help"][..],
        ] {
            assert!(parse(args(&[&FULL[..], extra].concat())).is_err());
        }
    }

    #[test]
    fn the_mouth_model_is_none_unless_given_and_an_absolute_path() {
        assert_eq!(parse(args(&FULL)).unwrap().unwrap().mouth_model, None);
        let given = [
            &FULL[..],
            &["--mouth-model", "/opt/lampOS/eyes/models/face_mesh_v2.onnx"],
        ]
        .concat();
        assert_eq!(
            parse(args(&given)).unwrap().unwrap().mouth_model,
            Some(PathBuf::from("/opt/lampOS/eyes/models/face_mesh_v2.onnx"))
        );
        assert!(
            parse(args(
                &[&FULL[..], &["--mouth-model", "face_mesh_v2.onnx"]].concat()
            ))
            .is_err()
        );
        let twice = [&given[..], &["--mouth-model", "/tmp/other.onnx"]].concat();
        assert!(parse(args(&twice)).is_err());
        let heard = [&given[..], &["--mouth-on-heard", "on"]].concat();
        assert!(parse(args(&heard)).unwrap().unwrap().mouth_on_heard);
        assert!(!parse(args(&given)).unwrap().unwrap().mouth_on_heard);
        assert!(parse(args(&[&FULL[..], &["--mouth-on-heard", "on"]].concat())).is_err());
        assert!(parse(args(&[&given[..], &["--mouth-on-heard", "yes"]].concat())).is_err());
        let runtime = [
            "--mouth-runtime",
            "/opt/lampOS/voice/current/libonnxruntime.so.1.30.0",
        ];
        assert!(
            parse(args(&[&given[..], &runtime[..]].concat()))
                .unwrap()
                .unwrap()
                .mouth_runtime
                .is_some()
        );
        assert!(parse(args(&[&FULL[..], &runtime[..]].concat())).is_err());
    }

    #[test]
    fn faces_are_remembered_only_with_all_three_paths_and_the_known_file_needs_them() {
        let who = [
            "--recogniser",
            "/opt/lampOS/eyes/face_recognition_sface_2021dec.onnx",
            "--people",
            "/var/lib/lampos-eyes/people.json",
            "--who-socket",
            "/run/lampos-eyes/who.sock",
        ];
        assert_eq!(parse(args(&FULL)).unwrap().unwrap().who, None);
        let value = parse(args(&[&FULL[..], &who[..]].concat()))
            .unwrap()
            .unwrap();
        assert_eq!(
            value.who,
            Some((
                PathBuf::from(who[1]),
                PathBuf::from(who[3]),
                PathBuf::from(who[5])
            ))
        );
        assert_eq!(value.known_file, None);
        let known = ["--known-file", "/run/lampos-eyes/known"];
        assert_eq!(
            parse(args(&[&FULL[..], &who[..], &known[..]].concat()))
                .unwrap()
                .unwrap()
                .known_file,
            Some(PathBuf::from(known[1]))
        );
        assert!(parse(args(&[&FULL[..], &known[..]].concat())).is_err());
        for missing in 0..3 {
            let mut some = who.to_vec();
            some.drain(missing * 2..missing * 2 + 2);
            assert!(parse(args(&[&FULL[..], &some[..]].concat())).is_err());
        }
        assert!(
            parse(args(
                &[&FULL[..], &who[..4], &["--who-socket", "who.sock"]].concat()
            ))
            .is_err()
        );
    }

    #[test]
    fn every_path_and_the_camera_are_named_and_nothing_else_is_accepted() {
        let value = parse(args(&FULL)).unwrap().unwrap();
        assert_eq!(
            value.usb,
            Usb {
                vendor: 0x01da,
                product: 0x5875,
                topology: "3-1.1.4".into()
            }
        );
        assert_eq!(
            value.body_socket,
            PathBuf::from("/run/lampos-body/gaze.sock")
        );
        assert!(parse(args(&["--help"])).unwrap().is_none());
        // A face that never moves is kept unless asked otherwise.
        assert!(!value.leave_still);
        let leaving = [&FULL[..], &["--leave-still-faces", "on"]].concat();
        assert!(parse(args(&leaving)).unwrap().unwrap().leave_still);
        let keeping = [&FULL[..], &["--leave-still-faces", "off"]].concat();
        assert!(!parse(args(&keeping)).unwrap().unwrap().leave_still);
        assert!(parse(args(&[&FULL[..], &["--leave-still-faces", "yes"]].concat())).is_err());
        // Four looks a second stay unless the steady rate is asked for.
        assert!(!value.steady_rate);
        let halving = [&FULL[..], &["--steady-rate", "on"]].concat();
        assert!(parse(args(&halving)).unwrap().unwrap().steady_rate);
        let keeping = [&FULL[..], &["--steady-rate", "off"]].concat();
        assert!(!parse(args(&keeping)).unwrap().unwrap().steady_rate);
        assert!(parse(args(&[&FULL[..], &["--steady-rate", "yes"]].concat())).is_err());
        // #1670: visits are counted only when asked for, and only where
        // faces are recognised.
        assert!(!value.visits);
        let counting = [&FULL[..], &["--visits", "on"]].concat();
        match parse(args(&counting)) {
            Ok(Some(counted)) => assert!(counted.visits && counted.who.is_some()),
            Ok(None) => panic!("not help"),
            Err(error) => assert_eq!(
                error,
                "--visits needs --recogniser, --people and --who-socket"
            ),
        }
        assert!(parse(args(&[&FULL[..], &["--visits", "yes"]].concat())).is_err());
        // #1671: no face is read without the model, which is a short
        // absolute path, given once.
        assert!(value.seems.is_none());
        let reading = [
            &FULL[..],
            &["--seems", "/opt/lampOS/eyes/models/emotion-ferplus-8.onnx"],
        ]
        .concat();
        assert!(parse(args(&reading)).unwrap().unwrap().seems.is_some());
        assert!(parse(args(&[&FULL[..], &["--seems", "emotion.onnx"]].concat())).is_err());
        assert!(parse(args(&[&reading[..], &["--seems", "/x.onnx"]].concat())).is_err());
        // The product's reader (#1671, the lead's 08:16): off unless given,
        // only with the mesh it reads from; beside FER+ for the measure.
        assert!(value.seems_blendshapes.is_none());
        let blendshapes = [
            "--seems-blendshapes",
            "/opt/lampOS/eyes/models/face_blendshapes.onnx",
        ];
        let mesh = ["--mouth-model", "/opt/lampOS/eyes/models/face_mesh_v2.onnx"];
        let meshed = [&FULL[..], &mesh, &blendshapes].concat();
        assert!(
            parse(args(&meshed))
                .unwrap()
                .unwrap()
                .seems_blendshapes
                .is_some()
        );
        assert_eq!(
            parse(args(&[&FULL[..], &blendshapes].concat())).err(),
            Some("--seems-blendshapes needs --mouth-model")
        );
        let both = parse(args(&[&reading[..], &mesh, &blendshapes].concat()))
            .unwrap()
            .unwrap();
        assert!(both.seems.is_some() && both.seems_blendshapes.is_some());
        let relative = [
            &FULL[..],
            &mesh,
            &["--seems-blendshapes", "face_blendshapes.onnx"],
        ];
        assert!(parse(args(&relative.concat())).is_err());
        assert!(parse(args(&[&meshed[..], &blendshapes].concat())).is_err());
        // #1671's measure log: off unless given, only beside a reader, a short
        // absolute path given once.
        assert!(value.seems_log.is_none());
        let log = ["--seems-log", "/var/lib/lampos-eyes/seems.log"];
        assert!(
            parse(args(&[&reading[..], &log].concat()))
                .unwrap()
                .unwrap()
                .seems_log
                .is_some()
        );
        assert!(
            parse(args(&[&meshed[..], &log].concat()))
                .unwrap()
                .unwrap()
                .seems_log
                .is_some()
        );
        assert_eq!(
            parse(args(&[&FULL[..], &log].concat())).err(),
            Some("--seems-log needs --seems or --seems-blendshapes")
        );
        assert!(
            parse(args(
                &[&reading[..], &["--seems-log", "seems.log"]].concat()
            ))
            .is_err()
        );
        assert!(parse(args(&[&reading[..], &log, &log].concat())).is_err());
        // Anywhere else, a reset wouldn't wipe it: refused.
        assert_eq!(
            parse(args(
                &[
                    &reading[..],
                    &["--seems-log", "/var/lib/lampos-eyes/other.log"]
                ]
                .concat()
            ))
            .err(),
            Some("--seems-log is /var/lib/lampos-eyes/seems.log, the one place a reset wipes")
        );
        assert_eq!(log[1], lamp_eyes::seems_log::PATH);
        // Faces from a photo: off unless given, and only with the recogniser.
        assert!(value.photo_dir.is_none());
        let photos = [&FULL[..], &["--photo-dir", "/var/lib/lampos-eyes/photos"]].concat();
        match parse(args(&photos)) {
            Ok(Some(given)) => assert!(given.photo_dir.is_some() && given.who.is_some()),
            Ok(None) => panic!("not help"),
            Err(error) => assert_eq!(
                error,
                "--photo-dir needs --recogniser, --people and --who-socket"
            ),
        }
        assert!(parse(args(&[&FULL[..], &["--photo-dir", "photos"]].concat())).is_err());
        // The camera's helper (#2892): off unless given, an absolute path, once.
        assert!(value.camera_helper.is_none());
        let helper = [
            &FULL[..],
            &["--camera-helper", "/run/lampos-eyes-camera/camera.sock"],
        ]
        .concat();
        assert_eq!(
            parse(args(&helper))
                .unwrap()
                .unwrap()
                .camera_helper
                .as_deref(),
            Some(Path::new("/run/lampos-eyes-camera/camera.sock"))
        );
        assert!(
            parse(args(
                &[&FULL[..], &["--camera-helper", "camera.sock"]].concat()
            ))
            .is_err()
        );
        let twice = [&helper[..], &["--camera-helper", "/run/x.sock"]].concat();
        assert!(parse(args(&twice)).is_err());
        // Every glance is detected unless looking on change is asked for.
        assert!(!value.look_on_change);
        let on = [&FULL[..], &["--look-on-change", "on"]].concat();
        assert!(parse(args(&on)).unwrap().unwrap().look_on_change);
        let off = [&FULL[..], &["--look-on-change", "off"]].concat();
        assert!(!parse(args(&off)).unwrap().unwrap().look_on_change);
        assert!(parse(args(&[&FULL[..], &["--look-on-change", "yes"]].concat())).is_err());
        let twice = [&on[..], &["--look-on-change", "on"]].concat();
        assert!(parse(args(&twice)).is_err());
        // Persist-2 only with looking on change, off unless given.
        assert!(!value.change_persist);
        let persist = [&on[..], &["--change-persist", "on"]].concat();
        assert!(parse(args(&persist)).unwrap().unwrap().change_persist);
        let persist_off = [&on[..], &["--change-persist", "off"]].concat();
        assert!(!parse(args(&persist_off)).unwrap().unwrap().change_persist);
        assert!(parse(args(&[&on[..], &["--change-persist", "yes"]].concat())).is_err());
        assert!(parse(args(&[&persist[..], &["--change-persist", "on"]].concat())).is_err());
        assert_eq!(
            parse(args(&[&FULL[..], &["--change-persist", "on"]].concat())).err(),
            Some("--change-persist needs --look-on-change on")
        );
        // The glance log only with looking on change, at the one path a
        // reset wipes.
        assert_eq!(value.glance_log, None);
        let logged = [
            &on[..],
            &["--glance-log", "/var/lib/lampos-eyes/glance.log"],
        ]
        .concat();
        assert_eq!(
            parse(args(&logged)).unwrap().unwrap().glance_log,
            Some(PathBuf::from("/var/lib/lampos-eyes/glance.log"))
        );
        assert_eq!(
            parse(args(
                &[
                    &FULL[..],
                    &["--glance-log", "/var/lib/lampos-eyes/glance.log"]
                ]
                .concat()
            ))
            .err(),
            Some("--glance-log needs --look-on-change on")
        );
        assert!(parse(args(&[&on[..], &["--glance-log", "glance.log"]].concat())).is_err());
        assert_eq!(
            parse(args(
                &[&on[..], &["--glance-log", "/var/lib/lampos-eyes/other.log"]].concat()
            ))
            .err(),
            Some("--glance-log is /var/lib/lampos-eyes/glance.log, the one place a reset wipes")
        );
        assert_eq!(logged[logged.len() - 1], lamp_eyes::glance_log::PATH);
        // The recording mode is off unless given, on or off only, once.
        assert!(!value.record);
        let recording = [&FULL[..], &["--record", "on"]].concat();
        assert!(parse(args(&recording)).unwrap().unwrap().record);
        assert!(
            !parse(args(&[&FULL[..], &["--record", "off"]].concat()))
                .unwrap()
                .unwrap()
                .record
        );
        assert_eq!(
            parse(args(&[&FULL[..], &["--record", "yes"]].concat())).err(),
            Some("--record is on or off")
        );
        assert!(parse(args(&[&recording[..], &["--record", "on"]].concat())).is_err());
        // The newest frame is kept for the voice service only when asked.
        assert_eq!(value.sight_file, None);
        let seeing = [&FULL[..], &["--sight-file", "/run/lampos-eyes/sight.jpg"]].concat();
        assert_eq!(
            parse(args(&seeing)).unwrap().unwrap().sight_file,
            Some(PathBuf::from("/run/lampos-eyes/sight.jpg"))
        );
        assert!(parse(args(&[&FULL[..], &["--sight-file", "sight.jpg"]].concat())).is_err());
        assert!(
            parse(args(
                &[&seeing[..], &["--sight-file", "/run/x.jpg"]].concat()
            ))
            .is_err()
        );
        // The near face's size is said on eyes/near now (#10152): a unit from before it still passes
        // --presence-file, so it is taken once and ignored; twice is refused, as any option is.
        assert!(parse(args(&[&FULL[..], &["--presence-file", "/run/x"]].concat())).is_ok());
        assert!(
            parse(args(
                &[
                    &FULL[..],
                    &["--presence-file", "/run/x", "--presence-file", "/run/y"]
                ]
                .concat()
            ))
            .is_err()
        );
        // Each but `--device`, which a named port may go without (#3504).
        for missing in 1..6 {
            let mut some = FULL.to_vec();
            some.drain(missing * 2..missing * 2 + 2);
            assert!(parse(args(&some)).is_err());
        }
        assert!(parse(args(&[&FULL[..], &["--save-frames", "/tmp"]].concat())).is_err());
        assert!(
            parse(args(
                &[&FULL[..10], &["--body-socket", "gaze.sock"]].concat()
            ))
            .is_err()
        );
        assert!(
            parse(args(
                &[&FULL[..10], &["--body-socket", "/run/../etc/x"]].concat()
            ))
            .is_err()
        );
        for refused in [
            "1da:5875@3-1",
            "0000:5875@3-1",
            "01da:5875@",
            "01da:5875@3-1;x",
            "zzzz:5875@3-1",
        ] {
            assert_eq!(usb_of(refused), None, "{refused}");
        }
    }

    /// #2190: `--usb VENDOR:PRODUCT` alone takes the one camera with those
    /// ids on any port, found at each open, so no `--device` goes with it;
    /// with a port, `--device` may be given, or left out to find the camera
    /// at that port only (#3504).
    #[test]
    fn the_camera_by_its_ids_alone_is_on_any_port_and_needs_no_device() {
        assert_eq!(
            usb_of("01da:5875"),
            Some(Usb {
                vendor: 0x01da,
                product: 0x5875,
                topology: String::new()
            })
        );
        let any = [&FULL[2..4], &["--usb", "01da:5875"], &FULL[6..]].concat();
        let value = parse(args(&any)).unwrap().unwrap();
        assert_eq!((value.device, value.usb.topology.as_str()), (None, ""));
        // A device beside ids alone is refused: the port it is on would be
        // chosen by the device and not checked.
        let both = [&FULL[..4], &["--usb", "01da:5875"], &FULL[6..]].concat();
        assert!(parse(args(&both)).is_err());
        // With a port and no device: found at that port (#3504).
        let at_port = parse(args(&FULL[2..])).unwrap().unwrap();
        assert_eq!(
            (at_port.device, at_port.usb.topology.as_str()),
            (None, "3-1.1.4")
        );
        assert_eq!(
            parse(args(&FULL)).unwrap().unwrap().device,
            Some(PathBuf::from("/dev/video0"))
        );
    }

    #[test]
    fn a_full_look_is_off_unless_given_a_size_and_its_own_file() {
        // Without it the camera is opened at 320 by 240 as before.
        let without = parse(args(&FULL)).unwrap().unwrap();
        assert_eq!((without.full_look, without.full_look_file), (None, None));
        let sight = [
            "--sight-file",
            "/run/lampos-eyes/sight.jpg",
            "--full-look-file",
            "/run/lampos-eyes/full-look.jpg",
        ];
        let full = [&FULL[..], &sight[..], &["--full-look", "1280x960"]].concat();
        let with = parse(args(&full)).unwrap().unwrap();
        assert_eq!(with.full_look, Some((1_280, 960)));
        // Its head settles on movement only when asked (#842).
        assert!(!with.full_look_movement);
        let moving = [&full[..], &["--full-look-movement", "on"]].concat();
        assert!(parse(args(&moving)).unwrap().unwrap().full_look_movement);
        let bad = [&full[..], &["--full-look-movement", "yes"]].concat();
        assert!(parse(args(&bad)).is_err());
        // The working frame from the look's own picture: off unless given,
        // and only with a full look and a sight file.
        assert!(!with.sight_from_look);
        let from_look = [&full[..], &["--sight-from-look", "on"]].concat();
        assert!(parse(args(&from_look)).unwrap().unwrap().sight_from_look);
        let bad = [&full[..], &["--sight-from-look", "yes"]].concat();
        assert!(parse(args(&bad)).is_err());
        let alone = [
            &FULL[..],
            &[
                "--sight-file",
                "/run/lampos-eyes/sight.jpg",
                "--sight-from-look",
                "on",
            ],
        ]
        .concat();
        assert_eq!(
            parse(args(&alone)).err(),
            Some("--sight-from-look needs --full-look and --sight-file")
        );
        // The still has its own file: the working frame stays in the
        // sight file for whoever reads it at any time (#873).
        assert_eq!(
            with.full_look_file,
            Some(PathBuf::from("/run/lampos-eyes/full-look.jpg"))
        );
        assert_eq!(
            with.sight_file,
            Some(PathBuf::from("/run/lampos-eyes/sight.jpg"))
        );
        // One without the other, or the still in the sight file: refused.
        assert!(parse(args(&[&FULL[..], &["--full-look", "1280x960"]].concat())).is_err());
        assert!(parse(args(&[&FULL[..], &sight[..]].concat())).is_err());
        let same = [
            "--sight-file",
            "/run/lampos-eyes/sight.jpg",
            "--full-look-file",
            "/run/lampos-eyes/sight.jpg",
            "--full-look",
            "1280x960",
        ];
        assert!(parse(args(&[&FULL[..], &same[..]].concat())).is_err());
        // Without a sight file the full look is still taken; no working
        // frame is kept, as without the full look.
        let alone = [
            "--full-look-file",
            "/run/lampos-eyes/full-look.jpg",
            "--full-look",
            "1280x960",
        ];
        assert!(parse(args(&[&FULL[..], &alone[..]].concat())).is_ok());
        for refused in [
            "1280",
            "1280x",
            "x960",
            "160x120",
            "8192x6144",
            "1281x960",
            "3266x2448",
            "3264x2450",
            "big",
        ] {
            assert!(
                parse(args(
                    &[&FULL[..], &sight[..], &["--full-look", refused]].concat()
                ))
                .is_err(),
                "{refused}"
            );
        }
        assert!(parse(args(&[&full[..], &["--full-look", "640x480"]].concat())).is_err());
        // Its ask is not a permission, and says nothing to the camera.
        assert_eq!(lamp_eyes::permit::of(br#"{"look_full":7}"#), None);
    }

    /// The largest full look is the largest size the camera opens (#836: at
    /// 1280x960 against a bound of 720 it never opened on lamp-52e6).
    #[cfg(target_os = "linux")]
    #[test]
    fn the_largest_full_look_is_the_camera_s_largest_size() {
        let (width, height) = (lamp_camera::MAX_WIDTH, lamp_camera::MAX_HEIGHT);
        assert_eq!(size_of(&format!("{width}x{height}")), Some((width, height)));
        assert_eq!(size_of(&format!("{}x{height}", width + 2)), None);
        assert_eq!(size_of(&format!("{width}x{}", height + 2)), None);
    }

    #[test]
    fn without_a_full_look_the_camera_opens_as_before() {
        let without = parse(args(&FULL)).unwrap().unwrap().full_look;
        // Whatever the last open did.
        assert_eq!(opened_at(without, 0), (320, 240));
        assert_eq!(opened_at(without, 7), (320, 240));
        let with = Some((1_280, 960));
        assert_eq!(opened_at(with, 0), (1_280, 960));
        // After failing at the full size, the working size once.
        assert_eq!(
            opened_at(with, lamp_eyes::full_look::FULL_FIRST),
            (320, 240)
        );
    }

    /// No file lampOS deploys (units, their drop-ins, env files and the
    /// scripts that write them) passes the test flag `--glance-log`.
    #[test]
    fn nothing_deployed_passes_glance_log() {
        let deploy = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy");
        let (mut folders, mut units) = (vec![deploy.clone()], 0);
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                units += usize::from(path.extension().is_some_and(|ext| ext == "service"));
                // Text only: a binary file says nothing a unit passes.
                if let Ok(text) = std::fs::read_to_string(&path) {
                    assert!(
                        !text.contains("--glance-log"),
                        "{} passes --glance-log",
                        path.display()
                    );
                }
            }
        }
        assert!(units > 0, "no unit found under deploy/");
        for unit in ["units/lamp-eyes.service", "product/lamp-eyes.service"] {
            assert!(deploy.join(unit).is_file(), "{unit} moved: look for it");
        }
    }

    /// No file lampOS deploys passes the test flag `--record`: a lamp in use
    /// never keeps its frames (`lamp_eyes::record`, docs/vision-eval.md).
    #[test]
    fn nothing_deployed_passes_record() {
        let deploy = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy");
        let (mut folders, mut read) = (vec![deploy.clone()], 0);
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                // Text only, word by word: `--records` is someone else's.
                if let Ok(text) = std::fs::read_to_string(&path) {
                    read += 1;
                    assert!(
                        !text.split_whitespace().any(|word| word == "--record"),
                        "{} passes --record",
                        path.display()
                    );
                }
            }
        }
        assert!(read > 0, "nothing read under deploy/");
        assert!(
            deploy.join("product/lamp-eyes.service").is_file(),
            "the eyes' unit moved"
        );
    }

    /// `LAMP_EYES_FAST_STREAM=on` serves the frames at lamp-control's
    /// default path; off or unset, none; a `--frames-socket` given wins.
    #[test]
    fn the_fast_stream_switch_serves_lamp_controls_default_path() {
        let given = Some(PathBuf::from("/run/elsewhere/frames.sock"));
        assert_eq!(
            frames_socket_of(None, Some("on")),
            Some(PathBuf::from(FAST_STREAM_SOCKET))
        );
        for off in [None, Some("off"), Some(""), Some("ON"), Some("1")] {
            assert_eq!(frames_socket_of(None, off), None, "{off:?}");
        }
        assert_eq!(frames_socket_of(given.clone(), Some("on")), given);
        assert_eq!(frames_socket_of(given.clone(), None), given);
    }
}
