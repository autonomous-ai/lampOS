//! The lamp's eyes: one process that owns the camera, finds a face in what
//! it sees and tells the body where it is. It opens the camera only while
//! the voice service keeps saying it may, and sends nothing but the face's
//! place in the picture. It keeps no file of its own for any other program
//! (#10152): take a look's picture is a `camera/image` frame, which the
//! voice keeps itself, and every other reader of the camera takes its
//! frame from that topic too; the sight file it once kept is gone.
//! With the bus on it keeps the camera's newest frame for any program on
//! the lamp, and says where on `camera/image` (#9416), always: the switch it
//! had is gone.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

const USAGE: &str = "pai-eyes [--usb VENDOR:PRODUCT@TOPOLOGY [--device ABSOLUTE_PATH] | --usb VENDOR:PRODUCT] --lock-directory PRIVATE_ABSOLUTE_DIRECTORY --model ABSOLUTE_PATH --body-socket ABSOLUTE_PATH [--recogniser ABSOLUTE_PATH --people ABSOLUTE_PATH --who-socket ABSOLUTE_PATH [--visits on|off|environment]] [--full-look WIDTHxHEIGHT] [--mouth-model ABSOLUTE_PATH] [--seems ABSOLUTE_PATH] [--seems-blendshapes ABSOLUTE_PATH] [--photo-dir ABSOLUTE_PATH] [--mouth-diagnostics on|off] [--camera-helper ABSOLUTE_PATH] [--record on|off]\n\nOwns the camera at --device (checked against the USB identity given, hex vendor and\nproduct and the port topology, for example 01da:5875@3-1.1.4; without --device, the one\ncamera with those ids at that port, found at each open, never one on another port; with\nVENDOR:PRODUCT alone, the one camera with those ids on any port; none or two refused\nwith a reason) and looks for a face in\nits frames four times a second while there is one and less than twice a second when\nthere is none, with the pinned YuNet model at --model. With --record on, each look's frame is kept as the camera made it,
under /var/lib/pai-eyes/record/START_UNIX_MS/frames (that place only, the one a reset
wipes; owner-only folders, 0600 files), with one JSON line per look in looks.jsonl: the
faces' boxes and scores, the near face, a recognition check's likeness to each known
person, the path it took and the name held after the look; a writer thread does the disk
work and a frame it cannot take is dropped and counted, never waited for; it stops after
90 minutes or 8 GB. For measuring vision (docs/vision-eval.md); a test flag: no unit
lampOS deploys passes it (off unless given).
The camera needs --usb unless robot.toml supplies [eyes] usb or driver = \"rpicam\".
The latter runs rpicam-vid at 1280x720 without USB discovery or reset. Each look\nsends one datagram to --body-socket: {\"face\":{\"x\":..,\"y\":..,\"size\":..,\"turned\":..}} or\n{\"face\":null}. The camera is open only while the voice's yes keeps arriving on the bus's\nvoice/camera_permit (pai_msgs::CameraPermit, allowed), at least every 1.5 s; its no closes it at\nonce; a no with close_receipt N asks for N on eyes/camera_closed (PAI_BUS=on) once the\ncamera is shut, with whether its last stop released the device. Each is taken only from\npai-voice.service run as root, as the kernel names the sender (SCM_CREDENTIALS and its\ncgroup), never from the topic's kept file: any other sender's message is dropped, counted,\nand said once by its unit and uid. --permit-socket, which units from before #10152 pass, is\ntaken once and ignored: the eyes' permit socket is gone. Without\nPAI_BUS=on (camera/image, below) and PAI_EYES_NPU (below) no frame is written anywhere and none\nleaves this process. --sight-file and --sight-from-look, which units from before #10152 pass, are each taken once and ignored:\nthe eyes keep no sight file, and every reader takes the camera's frame from camera/image. With\nPAI_BUS=on the near face's height as a share of the picture's is said on eyes/near after\neach look that finds a face: no picture, only that number. With PAI_BUS=on the mean luma of each\nlook's picture is said on eyes/light, once a second while the camera is open and at once when it changes\nmuch: no picture, only that number. After a look that finds no face in a dark picture (mean luma under\n70), the next look is made from its picture lifted (to 110, at most 8 times), and so on while that finds\na face; one that finds none goes back to the plain picture. Still one detector run a look; a plain look's\nface always keeps the plain picture, and the journal says once a minute what the dark pictures came to. With\n--recogniser (the pinned SFace model), --people and --who-socket, the eyes remember\na face when the voice service asks ({\"remember\":\"NAME\"} on the socket), forget it\n({\"forget\":\"NAME\"}), list the names ({\"list\":true}) and say whose face is at the\nlamp ({\"who\":true}). Each request there is taken only from the part that asks it, as the\nkernel names the caller (pai-voice.service as root; pai-cloud.service, pai-skills.service,\nand while Connect SDK is on pai-bridge.service, as pai; root in a login session), any other\nanswered {\"error\":\"authority\"}. Only the prints of people who asked are kept, in --people\n(mode 0600); no picture. The one known at the lamp, while they are there, is kept in this\nprocess's memory alone and answered to {\"known\":true} with its age (the voice's in full, the\nskills' the name and its id alone; {\"known_subscribe\":true} keeps the connection and sends it\nagain at once on each change, and at least every second), and {\"tellable_check\":[IDS]} answers only whether each is\nsomeone who said yes to being named in Who was here ({\"visits_yes\":\"NAME\"} on the socket,\ntaken only from the face at the lamp now; {\"visits_no\":\"NAME\"} takes it back); nothing of\nthem is written to a file. --known-file, from older units, is taken once and ignored. With --visits on, each remembered person\nhas one familiarity number, rising once a day they are seen and halving every 14 days,\nwith no date or time of a visit kept, and with PAI_BUS=on the level of the one at the\nlamp is said on humans/familiar, with no name (off unless given). With --full-look the camera runs at that\nsize (camera/image's frame, take a look's picture; off unless given). No still is made for a look\n(#10152): --full-look-file and --full-look-movement, which units from before it pass,\nare taken once and ignored.\nWith --mouth-model (the pinned Face Mesh V2), the largest face's mouth is read each look\n(with --mouth-diagnostics on, the journal says how open, each look), and with PAI_EYES_SPEAKING=on that face's speaking reads it\n(off unless given).\nWith PAI_EYES_SPEAKING_HEARD=on (with PAI_BUS=on and PAI_EYES_SPEAKING=on), a face is read\nspeaking only while the voice hears a line, by the look-to-look score or the lips opening and\nshutting; with none heard a `yes` is `no` (off unless set; #9157).\nWith PAI_EYES_SPEECH_OWN=on too, the line is the eyes' own speech spans (Silero VAD on mic2/audio, the pinned\nmodel at /opt/pai/eyes/models/silero_vad_16k_op15.onnx or PAI_EYES_SPEECH_OWN_MODEL) or the voice's own\nspeech parts (voice/activity, each held 0.5 s), in place of voice/heard; without voice/activity, the spans\nalone; the sound is in memory only, at most 160 ms at a time (off unless set; #9157).\nWith PAI_EYES_SPEAKING_ASD=on too (with PAI_EYES_NPU's ,asd and PAI_EYES_SPEECH_OWN in force), while a line is heard each\nnear face's lips are read against the sound by Light-ASD a second at a time (the camera at 25 fps while it is on): its crops,\nkept in memory 2 s at most and none once the camera closes, to pai-npu's asd_visual, the sound's MFCCs to asd_audio, its head here (PAI_EYES_ASD_HEAD);\na face with half its frames over the bar reads speaking, else not; with no verdict, as without it (off unless set; #9157).\nThose MFCCs are the eyes' own, made from mic2/audio on the speech detector's thread while the camera is open and looks\nare made, in memory only.\nWith --seems (the pinned FER+ expression model), how the near face seems is read at\nmost every 2 s, as positive, negative or unsure with a confidence, and with PAI_BUS=on\nsaid on humans/seems, with no name and no picture, and only while the lamp's yes (for everyone it sees) is kept\nin /var/lib/pai/consent/face-expressions.json ({\"face_expressions\":\"yes\"}; none, no\nread: the eyes still look); the journal says only how many reads\nthere were, how long one took and the longest, once a minute (off unless given; #1671).\nWith --seems-blendshapes (the pinned Blendshape V2 model, with --mouth-model), the same is\nread from the mesh's points: the smiles, frowns and sneers of the near face, said and\njournaled the same way and with the same yes, each read naming its reader, so both may run\nside by side (off unless given; #1671). This read then runs on its own thread, from the\npoints of the look's own mesh of that face (or of that thread's mesh of its crop, for another\nface), and no look waits on it.\nWith PAI_FACE_KNOWN_HOLD=on (with --recogniser), faces are remembered and recognised from the\nframe at its own size, and the one known is held through a miss for 4 s after their last\nmatch, unless an unknown face is near; the camera closed lets them go at once (off unless set; #4493). While held, the one known is kept as they were, renewed.\nWith PAI_FACE_KNOWN_ON_ID=on (with the hold), a print under 0.30 on the held face's own passing id,\nin every look since their match, holds them too, as no print would (off unless set; #7424).\nWith PAI_FACE_REFOUND=on (with --recogniser and PAI_EYES_SPEAKING), a near face whose passing id\nhas no print read for it yet is recognised at once, and again at most every 0.5 s while\nits alignment or print fails (off unless set; #4486). With both it and PAI_FACE_KNOWN_HOLD on, a new\npassing id that follows the held face's (the one lost id beside it) carries the hold once a\nprint of it passes 0.30 (unprinted, it lets go as any new id), and humans/faces/tracked says\nwhich id it follows (#4885).\nWith PAI_EYES_MOUTH_FULL_LOOK=on (with --full-look and --mouth-model), the mouths are cut\nfrom the frame at its own size and their eye distance counted in its pixels (off unless set; #1711).\nWith --photo-dir (the eyes' own folder, with --recogniser), {\"remember\":\"NAME\",\"photo\":\"FILE\"}\non the who socket takes the one face in that JPEG in the folder and removes the file once\nread (no picture is kept); the face is kept unconfirmed until its person says yes at the\nlamp, and deleted if not (off unless given).\nWith PAI_BUS=on and PAI_EYES_SPEAKING=on, as the voice\nbegins an answer (voice/state on the bus), the one face seen speaking just before is the\none sent to --body-socket until the answer ends; while it is out of view nothing is sent (#1810).\nWith --mouth-diagnostics on (off by default), one numeric journal record per look explains\nthe largest detection's speaking decision. Requires PAI_BUS=on and PAI_EYES_SPEAKING=on;\nnever enables inference and records no IDs, landmarks, images, sound or words.\nWith --camera-helper (the camera's helper's socket, #2892), after three opens in a row that did\nnot open, while seeing is permitted, the helper is asked, on a thread of its own, to re-authorize\nthe camera's USB device, then at most once a minute while they go on failing, and its answer\nis said in the journal (off unless given).\nWith PAI_EYES_CAMERA_IMAGE=on and PAI_BUS=on, while the camera is open its newest frame, as the camera made\nit (never decoded or encoded for this), replaces /run/pai-eyes-image/camera.jpg (0640: the group may read it)\nat most four times a second, written beside it and renamed over it, and each is said on camera/image\n(pai_msgs::ImageRef: the file's path, the frame's width and height, jpeg, and when it was captured);\nthe file is removed when the camera closes (off unless set; #9416).\nWith PAI_EYES_NPU=shadow, each look also sends its 320x256 picture to pai-npu's faces socket\n(/run/pai-npu/faces.sock) for YuNet on the NPU and keeps the CPU's faces, the journal saying\nevery 10 s how the two agreed; with PAI_EYES_NPU=on the NPU's faces are the look's, and the\nCPU's for any look the NPU fails, counted. With ,mesh after either (shadow,mesh or on,mesh), each\nmeshed face whose eyes are 12 px or more apart in the picture is meshed by pai-npu's mesh on\nthe same socket too: compared every minute with the CPU's mesh in shadow, used in on with the\nCPU's for a face it fails; a face under that stays on the CPU. With ,print too (or ,print=shadow,\nits own mode), each recognition check's aligned face is printed by pai-npu's print (SFace) on the\nsame socket: in shadow the CPU's print decides and every minute the journal says how the two\nagreed, naming nobody; in on the NPU's decides, the CPU's when it fails or a likeness it decides by\nis within 0.005 of a bar; a print that may be kept (remembering, or any while a face from a photo\nwaits for its yes) is always the CPU's (off unless set; #8964). With ,asd too (shadow or on\nfirst), pai-npu's socket also answers Light-ASD's two encoders: the looks, meshes and prints are as\nwithout it, a look's op answered busy while an encoder runs made on the CPU, and only\nPAI_EYES_SPEAKING_ASD=on (above) asks the encoders (off unless set; #9157). With ,gaze too (it needs on and ,mesh;\nwithout ,gaze nothing of this runs), after each look has said its faces and told the body, a thread of its own\nhas the largest face meshed again by pai-npu's gaze_mesh (the mesh's model on its own budget), cut from the\nframe at its own size, and its patch read by pai-npu's gaze model: its gaze, voted over its last second, is its\nlooking on humans/faces/tracked from the next look (true at 16 degrees from the camera or less, false above; the\nangle 0.4 of the fused reader's and 0.6 of the mesh's); with no answer from the model, from the mesh alone; no mesh from the NPU, no gaze, never the CPU (#10529). With ,activity too (shadow or on\nfirst, with PAI_BUS=on), while a face is in view and the owner's seen-activity yes is kept\n(/var/lib/pai/consent/seen-activity.json), the square 7 face heights wide around the tallest face in the look's picture\n(the middle square with none, or a face near enough to fill it) goes at most every 5.25 s, on a thread of its own, to pai-npu's activity op\n(Perception Encoder Core B16); the mean of the last 4 embeddings, through a linear head, names what the\nperson at the desk is doing on humans/doing_now, or on_a_call while the one face in view reads speaking for 10 s of\nthe last 20 s and the voice says nothing; no answer, no read. Only those 4 embeddings are kept, in memory, dropped\nafter 30 s with no face or with the yes gone; the journal says only how many reads there were (off unless set;\n#10529). With PAI_EYES_MESH_SMALL_SKIP=on (with\nPAI_EYES_NPU's ,mesh), a face under 12 px between the eyes is not meshed on the look at all\ninstead of on the CPU, counted in the mesh's minute line: the speaking read judges meshed faces\nfrom 16 px, and a Blendshape V2 seems read due on one meshes its crop on its own thread, as for\nany face the look did not mesh (off unless set).\nWith PAI_EYES_NPU on or shadow, while a look finds a near face (or a computer wants a hand followed, humans/hands/wanted),\na 192 square around the face and up to two hands' 224 crops, cut from the look's frame, go to pai-npu's palm and hand on the\nsame socket (kept by neither side past the ask; no CPU path), and a raised hand is said on humans/gestures, and while a hand is\nwanted the hand on humans/hands/tracked: numbers only, never the picture.\n\npai-eyes reauthorize-camera --usb VENDOR:PRODUCT[@TOPOLOGY] is that helper, run as root by its\nsocket for each connection: it checks the device at that port is that camera, or with no port\nfinds the one USB device with those ids on any port (none or two: refused), writes its\nauthorized 0 then 1, as an unplug and a plug would, at most once a minute, answers one line,\nand reads nothing from whoever connected.\n";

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
    /// None only for an explicitly declared CSI camera.
    usb: Option<Usb>,
    model: PathBuf,
    body_socket: PathBuf,
    /// The recogniser, the people's file and the request socket: all three
    /// or none.
    who: Option<(PathBuf, PathBuf, PathBuf)>,
    /// How often each remembered person comes by is counted, and the level
    /// of the one at the lamp said (`--visits on`, #1670). Off unless set.
    visits: bool,
    /// Keep each look's frame and what the eyes made of it, for measuring
    /// vision (`pai_eyes::record`). A test flag: nothing deployed passes it.
    record: bool,
    /// The camera's size for a full look (#836): `camera/image`'s frame.
    full_look: Option<(u32, u32)>,
    /// Face Mesh V2, to measure how open the largest face's mouth is a
    /// look (#720). Nothing without it.
    mouth_model: Option<PathBuf>,
    /// The eyes' photo folder: a face is remembered from a photo put there
    /// (`{"remember":NAME,"photo":FILE}`), the file removed once read
    /// (#1722, faces from a photo). Nothing without it.
    photo_dir: Option<PathBuf>,
    /// The pinned FER+ model: how the near face seems is read at most every
    /// 2 s and, with PAI_BUS=on, said on `humans/seems` (#1671). Nothing
    /// without it.
    seems: Option<PathBuf>,
    /// The pinned Blendshape V2 model, the product's reader for the same
    /// `humans/seems`, from the mesh's points (#1671, the lead's 20 Oct
    /// 08:16). Needs `--mouth-model`; beside `--seems` for the measure.
    seems_blendshapes: Option<PathBuf>,
    /// Numeric explanations of the speaking judge, never another inference.
    mouth_diagnostics: bool,
    /// The camera's helper's socket (#2892): asked to re-authorize the
    /// camera's USB device after opens that did not open. Nothing without it.
    camera_helper: Option<PathBuf>,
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
fn reset_camera(usb: &Usb, port: &str, reopen: &mut pai_eyes::reopen::Reopen) {
    let identity = pai_camera::linux::UsbIdentity {
        vendor: usb.vendor,
        product: usb.product,
        topology: port.to_owned(),
        serial: None,
        interface_number: 0,
        capture_index: 0,
    };
    match pai_camera::linux::reset_usb(&identity) {
        Ok(node) => {
            reopen.reset();
            eprintln!(
                "pai-eyes: camera's USB device {port} reset ({}), as an unplug would; tried again in {} s",
                node.display(),
                pai_eyes::reopen::RETRY_STUCK.as_secs()
            );
        }
        Err(error) => eprintln!("pai-eyes: camera's USB device {port} not reset: {error:?}"),
    }
}

/// The camera's working size, the only one without `--full-look`.
const WORKING: (u32, u32) = (320, 240);

/// The size the camera is opened at: the working size without a full look,
/// and with one after it last failed to open at the full size.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn opened_at(full_look: Option<(u32, u32)>, failures: u32) -> (u32, u32) {
    full_look
        .filter(|_| pai_eyes::full_look::full_next(failures))
        .unwrap_or(WORKING)
}

/// `WIDTHxHEIGHT`, each even, from 320 by 240 to 3264 by 2448: the camera's
/// bounds (`pai_camera::MAX_WIDTH`, `MAX_HEIGHT`), so that a size it would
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

#[cfg(test)]
fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Option<Arguments>, &'static str> {
    parse_for(args, None)
}

// The visits file historically contained a pair of command-line words.
// Accept only that pair. Never turn arbitrary environment text into arguments.
fn visits_from_file(value: Option<&std::ffi::OsStr>) -> Result<bool, &'static str> {
    match value.map(std::ffi::OsStr::to_str) {
        None | Some(Some("" | "--visits off")) => Ok(false),
        Some(Some("--visits on")) => Ok(true),
        _ => Err("invalid visits setting"),
    }
}

fn parse_for(
    args: impl IntoIterator<Item = OsString>,
    robot: Option<&pai_robot_file::RobotFile>,
) -> Result<Option<Arguments>, &'static str> {
    let mut args = args.into_iter();
    let (mut device, mut lock_directory, mut usb) = (None, None, None);
    let (mut model, mut body_socket) = (None, None);
    // `--permit-socket`, which units from before #10152's `voice/camera_permit`
    // still pass: taken once and ignored.
    let mut permit_given = false;
    // `--presence-file`, which units from before #10152 still pass: taken once and ignored.
    let mut presence_given = false;
    // `--sight-file` and `--sight-from-look`, which units from before the
    // sight file was retired (#10152) still pass: each taken once and ignored.
    let (mut sight_file_given, mut sight_from_look_given) = (false, false);
    // `--known-file`, which units from before the known ask still pass (#10152): taken once and ignored.
    let mut known_given = false;
    let (mut recogniser, mut people, mut who_socket) = (None, None, None);
    // `--full-look-file` and `--full-look-movement`, which units from before
    // #10152's look from `camera/image` still pass: each taken once and ignored.
    let (mut still_file_given, mut still_movement_given) = (false, false);
    let mut full_look = None;
    let mut visits = None;
    let mut record = None;
    let mut mouth_model = None;
    let (mut seems, mut seems_blendshapes) = (None, None);
    let mut photo_dir = None;
    let mut mouth_diagnostics = None;
    let mut camera_helper = None;
    while let Some(key) = args.next() {
        if key == "--help" {
            let alone = device.is_none()
                && lock_directory.is_none()
                && usb.is_none()
                && model.is_none()
                && !permit_given
                && body_socket.is_none()
                && !sight_file_given
                && recogniser.is_none()
                && people.is_none()
                && who_socket.is_none()
                && !known_given
                && visits.is_none()
                && record.is_none()
                && !still_file_given
                && !still_movement_given
                && !sight_from_look_given
                && full_look.is_none()
                && mouth_model.is_none()
                && seems.is_none()
                && seems_blendshapes.is_none()
                && photo_dir.is_none()
                && mouth_diagnostics.is_none()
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
            Some("--permit-socket") if !permit_given => {
                // Units from before #10152 still pass it: the eyes must start
                // under them, and bind nothing there.
                permit_given = true;
                eprintln!(
                    "pai-eyes: --permit-socket is no longer used: the camera's grant is taken from voice/camera_permit (#10152)"
                );
            }
            Some("--body-socket") if body_socket.is_none() => {
                body_socket = Some(PathBuf::from(value));
            }
            Some("--presence-file") if !presence_given => {
                // Units from before #10152 still pass it: the eyes must start under them.
                presence_given = true;
                eprintln!(
                    "pai-eyes: --presence-file is no longer used: the near face's size is said on eyes/near (#10152)"
                );
            }
            Some("--sight-file") if !sight_file_given => {
                // Units from before the sight file was retired still pass it:
                // the eyes must start under them, and write nothing there.
                sight_file_given = true;
                eprintln!(
                    "pai-eyes: --sight-file is no longer used: the eyes keep no sight file, and every reader takes the camera's frame from camera/image (#10152)"
                );
            }
            Some("--recogniser") if recogniser.is_none() => recogniser = Some(PathBuf::from(value)),
            Some("--people") if people.is_none() => people = Some(PathBuf::from(value)),
            Some("--who-socket") if who_socket.is_none() => who_socket = Some(PathBuf::from(value)),
            Some("--known-file") if !known_given => {
                // Units from before the known ask still pass it: the eyes must start under them.
                known_given = true;
                eprintln!(
                    "pai-eyes: --known-file is no longer used: who is known at the lamp is asked on the who socket ({{\"known\":true}}, #10152)"
                );
            }
            Some("--visits") if visits.is_none() => {
                visits = Some(match value.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    Some("environment") => {
                        visits_from_file(pai_env::var_os("PAI_EYES_VISITS").as_deref())?
                    }
                    _ => return Err("--visits is on, off or environment"),
                });
            }
            Some("--sight-from-look") if !sight_from_look_given => {
                // As `--sight-file`: units from before #10152 may pass it.
                sight_from_look_given = true;
                eprintln!(
                    "pai-eyes: --sight-from-look is no longer used: the eyes keep no sight file (#10152)"
                );
            }
            Some("--full-look-movement") if !still_movement_given => {
                // Units from before #10152's look from camera/image may pass it.
                still_movement_given = true;
                eprintln!(
                    "pai-eyes: --full-look-movement is no longer used: the eyes make no still for a look (#10152)"
                );
            }
            Some("--full-look-file") if !still_file_given => {
                // Units from before #10152's look from camera/image still pass
                // it: the eyes must start under them, and write nothing there.
                still_file_given = true;
                eprintln!(
                    "pai-eyes: --full-look-file is no longer used: the eyes make no still for a look, whose picture is a camera/image frame (#10152)"
                );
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
            Some("--seems") if seems.is_none() => seems = Some(PathBuf::from(value)),
            Some("--seems-blendshapes") if seems_blendshapes.is_none() => {
                seems_blendshapes = Some(PathBuf::from(value));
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
    // Existing units pass the lamp's USB defaults on every robot. A CSI
    // declaration supersedes those defaults and never uses USB recovery.
    let eyes = robot
        .map(|file| file.eyes.as_ref().ok_or("robot has no [eyes]"))
        .transpose()?;
    let usb = match eyes.and_then(|e| e.driver.as_deref()) {
        Some("rpicam") => {
            if device.is_some() || eyes.is_some_and(|e| e.usb.is_some()) {
                return Err("rpicam cannot select a USB device");
            }
            camera_helper = None;
            full_look = Some((1280, 720));
            None
        }
        None | Some("uvc") => Some(match eyes.and_then(|e| e.usb.as_deref()) {
            Some(id) => {
                let configured = usb_of(id).ok_or("invalid [eyes] usb")?;
                match usb {
                    Some(explicit) if !explicit.topology.is_empty() => {
                        if explicit.vendor != configured.vendor
                            || explicit.product != configured.product
                            || (!configured.topology.is_empty()
                                && configured.topology != explicit.topology)
                        {
                            return Err("explicit USB port conflicts with [eyes] usb");
                        }
                        explicit
                    }
                    _ => configured,
                }
            }
            None => usb.ok_or("--usb is required")?,
        }),
        _ => return Err("unknown [eyes] driver"),
    };
    let result = Arguments {
        device,
        lock_directory: lock_directory.ok_or("--lock-directory is required")?,
        usb,
        model: model.ok_or("--model is required")?,
        body_socket: body_socket.ok_or("--body-socket is required")?,
        who: match (recogniser, people, who_socket) {
            (Some(model), Some(people), Some(socket)) => Some((model, people, socket)),
            (None, None, None) => None,
            _ => return Err("--recogniser, --people and --who-socket go together"),
        },
        visits: visits.unwrap_or(false),
        record: record.unwrap_or(false),
        full_look,
        mouth_model,
        seems,
        seems_blendshapes,
        photo_dir,
        mouth_diagnostics: mouth_diagnostics.unwrap_or(false),
        camera_helper,
    };
    // Without --device the camera is found by --usb, at its port when it
    // names one (#3504): a second camera that enumerated first as video0 is
    // not taken in its place.
    if result.device.is_some()
        && result
            .usb
            .as_ref()
            .is_none_or(|usb| usb.topology.is_empty())
    {
        return Err(
            "--usb VENDOR:PRODUCT finds the camera on any port; leave out --device, or name the port",
        );
    }
    if result.visits && result.who.is_none() {
        return Err("--visits needs --recogniser, --people and --who-socket");
    }
    if result.photo_dir.is_some() && result.who.is_none() {
        return Err("--photo-dir needs --recogniser, --people and --who-socket");
    }
    if result.seems_blendshapes.is_some() && result.mouth_model.is_none() {
        return Err("--seems-blendshapes needs --mouth-model");
    }
    for path in [&result.lock_directory, &result.model, &result.body_socket]
        .into_iter()
        .chain(&result.device)
        .chain(
            result
                .who
                .iter()
                .flat_map(|(model, people, socket)| [model, people, socket]),
        )
        .chain(&result.mouth_model)
        .chain(&result.seems)
        .chain(&result.seems_blendshapes)
        .chain(&result.photo_dir)
        .chain(&result.camera_helper)
    {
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
        return Err("--mouth-diagnostics needs PAI_BUS=on and PAI_EYES_SPEAKING=on");
    }
    Ok(())
}

/// `PAI_EYES_SPEAKING_ASD=on`: Light-ASD's read, when every part it
/// needs is there (`pai_eyes::asd`); else said once, and `None`. Its MFCCs
/// are made on the eyes' own speech detector's thread from mic2/audio
/// (`pai_eyes::asd::mfcc`), so it needs that detector in force (`own_sound`).
#[cfg(target_os = "linux")]
fn start_asd(
    speaking_heard: bool,
    bus: bool,
    own_sound: Option<&pai_eyes::own_speech::Shared>,
) -> Option<pai_eyes::asd::Asd> {
    use pai_eyes::{asd, npu};
    let npu_asd = npu::Switch::parse(pai_env::var(npu::ENVIRONMENT).ok().as_deref())
        .is_ok_and(|switch| switch.asd && switch.mode != npu::Mode::Off);
    let missing: Vec<&str> = [
        (speaking_heard, "PAI_EYES_SPEAKING_HEARD=on"),
        (bus, "the bus (PAI_BUS=on)"),
        (npu_asd, "PAI_EYES_NPU's ,asd"),
        (
            own_sound.is_some(),
            "the eyes' own speech detector (PAI_EYES_SPEECH_OWN) in force, whose thread makes its MFCCs",
        ),
    ]
    .into_iter()
    .filter(|(there, _)| !there)
    .map(|(_, what)| what)
    .collect();
    if !missing.is_empty() {
        eprintln!(
            "pai-eyes: {}=on without {}: PAI_EYES_SPEAKING_HEARD's reading",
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
                "pai-eyes: {}=on without its head ({why}): PAI_EYES_SPEAKING_HEARD's reading",
                asd::ENVIRONMENT
            );
            return None;
        }
    };
    let own_sound = own_sound?;
    match asd::Asd::start(head, std::path::PathBuf::from(npu::SOCKET)) {
        Ok(read) => {
            eprintln!(
                "pai-eyes: {}=on: while a line is heard, each near face's crops (the camera at 25 a second) and the eyes' own MFCCs go to Light-ASD a second at a time (pai-npu's asd_visual and asd_audio, the head here); a face with half its frames over {} reads speaking, its verdict standing {} ms; kept in memory only, {} ms at most, none once the camera closes",
                asd::ENVIRONMENT,
                asd::ASD_BAR,
                asd::FRESH_US / 1000,
                asd::RING_US / 1000
            );
            own_sound.send_mfcc_to(read.mfcc_target());
            eprintln!(
                "pai-eyes: {}=on: Light-ASD's MFCCs are made from {} on the eyes' own speech detector's thread while the camera is open and looks are made, by a real-input FFT",
                asd::ENVIRONMENT,
                pai_eyes::own_speech::TOPIC
            );
            Some(read)
        }
        Err(error) => {
            eprintln!(
                "pai-eyes: {}=on, its thread not started ({error}): PAI_EYES_SPEAKING_HEARD's reading",
                asd::ENVIRONMENT
            );
            None
        }
    }
}

fn main() -> std::process::ExitCode {
    // Its log lines never block it or end it, and its last ones reach the
    // journal (`pai_ipc::log_relay`).
    let _log = pai_ipc::log_relay::guard();
    // The camera's helper (#2892): root's, started by its socket, the one
    // thing it does.
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(REAUTHORIZE)) {
        return reauthorize_camera(std::env::args_os().skip(2));
    }
    let robot = match pai_robot_file::RobotFile::installed() {
        Ok(robot) => robot,
        Err(error) => {
            eprintln!("pai-eyes: cannot read robot.toml: {error}");
            return std::process::ExitCode::from(2);
        }
    };
    let arguments = match parse_for(std::env::args_os().skip(1), robot.as_ref()) {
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
    if let Err(error) = diagnostic_requirements(
        arguments.mouth_diagnostics,
        pai_env::var("PAI_BUS").ok().as_deref() == Some("on"),
        pai_env::var("PAI_EYES_SPEAKING").ok().as_deref() == Some("on"),
    ) {
        eprintln!("{error}");
        return std::process::ExitCode::from(2);
    }
    match run(arguments) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pai-eyes failed: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// The helper's command: `pai-eyes reauthorize-camera --usb
/// VENDOR:PRODUCT[@TOPOLOGY]` (#2892; any port without one, #4074).
const REAUTHORIZE: &str = "reauthorize-camera";
/// Where the helper keeps when it last re-authorized: its socket's folder,
/// root's.
const REAUTHORIZED_AT: &str = "/run/pai-eyes-camera/last";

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
        eprintln!("pai-eyes {REAUTHORIZE}: --usb VENDOR:PRODUCT[@TOPOLOGY]");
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
        pai_eyes::camera_helper::reauthorize_any(devices, usb.vendor, usb.product, stamp, now_s)
    } else {
        pai_eyes::camera_helper::reauthorize_at(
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
                "pai-eyes {REAUTHORIZE}: camera {:04x}:{:04x} at {}: {}",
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
            if outcome == pai_eyes::camera_helper::Outcome::Reauthorized {
                std::process::ExitCode::SUCCESS
            } else {
                std::process::ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("pai-eyes {REAUTHORIZE}: not re-authorized: {error}");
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
    let now_s = pai_ipc::monotonic_us() / 1_000_000;
    if !pai_eyes::camera_helper::ask_now(failed, *asked, now_s) {
        return;
    }
    *asked = Some(now_s);
    let helper = helper.to_path_buf();
    std::thread::spawn(move || match pai_eyes::camera_helper::ask(&helper) {
        Ok(answer) => eprintln!(
            "pai-eyes: camera did not open {failed} times in a row: its helper asked to re-authorize its USB device: {answer}"
        ),
        Err(error) => eprintln!(
            "pai-eyes: camera did not open {failed} times in a row: its helper could not be asked: {error}"
        ),
    });
}

/// A legacy request on the who socket from a caller that may not ask it
/// (`pai_eyes::who_callers`, the kernel's naming of the caller, never the
/// line's word): the v2 check's `{"error":"authority"}`, counted, its
/// caller's first refusal said in the journal by unit and numbers only.
/// `None`: taken. `in_session`: root in no unit with a login session's
/// cgroup, read when it connected. `kit_on` is read only for the developer
/// kit's bridge.
#[cfg(any(target_os = "linux", test))]
fn legacy_caller_refusal(
    ask: Option<&pai_eyes::who::Ask>,
    caller: Option<&pai_ipc::caller::Caller>,
    in_session: bool,
    pai_uid: Option<u32>,
    kit_on: impl FnOnce() -> bool,
    refusals: &mut pai_eyes::who_callers::Refusals,
) -> Option<serde_json::Value> {
    use pai_eyes::who_callers::{asker_of, takes};
    if takes(asker_of(caller, pai_uid, in_session, kit_on), ask) {
        return None;
    }
    if let Some(said) = refusals.refused(caller, ask) {
        eprintln!("{said}");
    }
    Some(serde_json::json!({"error":"authority"}))
}

/// A who socket's connector as the kernel names it, read at once when it
/// connects, while it is surely there (`pai_ipc::caller`'s best effort).
#[cfg(any(target_os = "linux", test))]
struct WhoConnector {
    caller: Option<pai_ipc::caller::Caller>,
    /// Root in no unit whose cgroup was read and is a login session's
    /// (`who_callers::in_login_session`): the evidence root by hand needs.
    in_session: bool,
}

/// [`WhoConnector`] of a connection, from the kernel.
#[cfg(any(target_os = "linux", test))]
fn who_connector_of(stream: &std::os::unix::net::UnixStream) -> WhoConnector {
    let caller = pai_ipc::caller::of_stream(stream);
    let in_session = caller
        .as_ref()
        .is_some_and(pai_eyes::who_callers::in_login_session);
    WhoConnector { caller, in_session }
}

/// What one connection on the who socket asked ([`accept_who`]).
#[cfg_attr(test, derive(Debug))]
#[cfg(any(target_os = "linux", test))]
enum WhoAsked {
    /// A v2 frame (`pai_msgs::required_face`), for the v2 path and its own
    /// caller check, unchanged.
    V2(pai_msgs::required_face::Request),
    /// A legacy line its caller may send: its request, or `None` for a
    /// line that is no request (to be answered `not_understood`); and its
    /// caller as the check named it, for whether `{"known":true}` is
    /// answered to it in full (`who_callers::known_in_full`: the voice, root
    /// by hand) and whose share a subscription takes
    /// (`known_now::Of`).
    Legacy(
        Option<pai_eyes::who::Ask>,
        Option<pai_eyes::who_callers::Asker>,
    ),
    /// Answered here: a line too long for a legacy request
    /// (`not_understood`), or a legacy line refused for its caller
    /// (`authority`).
    Answered,
}

/// One connection taken from the who socket's `listener`, if one waits:
/// its connector named by `named` at once, its one line read (up to its
/// newline, within 200 ms), and a legacy line checked against its caller
/// ([`legacy_caller_refusal`]) before it is handed on. The only way the
/// socket's loop takes a request, so no legacy request reaches it
/// unchecked. With the connection, the caller, for the trial's own check.
#[cfg(any(target_os = "linux", test))]
fn accept_who(
    listener: &std::os::unix::net::UnixListener,
    named: impl Fn(&std::os::unix::net::UnixStream) -> WhoConnector,
    pai_uid: Option<u32>,
    kit_on: impl FnOnce() -> bool,
    refusals: &mut pai_eyes::who_callers::Refusals,
) -> Option<(
    std::os::unix::net::UnixStream,
    Option<pai_ipc::caller::Caller>,
    WhoAsked,
)> {
    use std::io::{Read, Write};
    let (mut stream, _) = listener.accept().ok()?;
    let WhoConnector { caller, in_session } = named(&stream);
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(200)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(200)));
    // One line, up to its newline or the caller's end.
    let mut line = Vec::new();
    let frame_limit = pai_msgs::required_face::MAX_REQUEST_BYTES as u64 + 1;
    let _ = std::io::BufRead::read_until(
        &mut std::io::BufReader::new((&mut stream).take(frame_limit)),
        b'\n',
        &mut line,
    );
    let request_line = line.strip_suffix(b"\n").unwrap_or(&line);
    if let Ok(request) = pai_msgs::required_face::decode_request(request_line) {
        return Some((stream, caller, WhoAsked::V2(request)));
    }
    // No truncated or malformed v2 frame may fall back to legacy
    // remember. Legacy frames keep their previous 1024-byte bound.
    if line.len() > 1024 {
        // A caller that is gone or slow changes nothing here.
        let _ = writeln!(stream, "{}", serde_json::json!({"error":"not_understood"}));
        return Some((stream, caller, WhoAsked::Answered));
    }
    let ask = pai_eyes::who::ask_of(line.trim_ascii());
    // Who asks, for how much they are told and whose share a subscription
    // takes: the kit's switch is not read for it (the kit subscribes to
    // nothing and is never told who is known).
    let asker = pai_eyes::who_callers::asker_of(caller.as_ref(), pai_uid, in_session, || false);
    // Each legacy request only from the part that asks it, as the kernel
    // names the caller (`who_callers`), before anything is done with it.
    if let Some(refused) = legacy_caller_refusal(
        ask.as_ref(),
        caller.as_ref(),
        in_session,
        pai_uid,
        kit_on,
        refusals,
    ) {
        let _ = writeln!(stream, "{refused}");
        return Some((stream, caller, WhoAsked::Answered));
    }
    Some((stream, caller, WhoAsked::Legacy(ask, asker)))
}

/// [`accept_who`] as the lamp runs it: the kernel's naming at accept, and
/// the lamp's own Connect SDK setting (`pai_msgs::kit::on`, read at each
/// of the bridge's requests).
#[cfg(any(target_os = "linux", test))]
fn accept_who_on_lamp(
    listener: &std::os::unix::net::UnixListener,
    pai_uid: Option<u32>,
    refusals: &mut pai_eyes::who_callers::Refusals,
) -> Option<(
    std::os::unix::net::UnixStream,
    Option<pai_ipc::caller::Caller>,
    WhoAsked,
)> {
    accept_who(
        listener,
        who_connector_of,
        pai_uid,
        pai_msgs::kit::on,
        refusals,
    )
}

/// A retained frame keeps the same permission hold observed on both sides of
/// its dequeue. Processing it later must not assign a newly granted hold.
#[cfg(any(target_os = "linux", test))]
fn frame_dequeue_hold(before: Option<u64>, after: Option<u64>) -> Option<u64> {
    before.filter(|hold| after == Some(*hold))
}

#[cfg(target_os = "linux")]
trait CameraPort: pai_camera::PortIo {
    fn fault(&self) -> Option<&pai_camera::linux::BackendFault> {
        None
    }
}

#[cfg(target_os = "linux")]
impl CameraPort for pai_camera::linux::LinuxPort {
    fn fault(&self) -> Option<&pai_camera::linux::BackendFault> {
        self.diagnostics().fault.as_ref()
    }
}

#[cfg(target_os = "linux")]
impl CameraPort for pai_camera::rpicam::RpicamPort {}

#[cfg(not(target_os = "linux"))]
fn run(arguments: Arguments) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let _ = arguments;
    Err("the eyes require Linux; no camera was opened".into())
}

#[cfg(target_os = "linux")]
fn run(arguments: Arguments) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // With PAI_EYES_NPU's `,activity` (#10529): what the person at the
    // desk is doing, read from the look's picture by pai-npu's activity
    // model and said on humans/doing_now (PAI_BUS=on).
    let activity_npu =
        pai_eyes::npu::Switch::parse(pai_env::var(pai_eyes::npu::ENVIRONMENT).ok().as_deref())
            .is_ok_and(|switch| switch.mode != pai_eyes::npu::Mode::Off && switch.activity);
    // An explicitly requested diagnostic must have a usable judge and bus
    // before loading models or opening sockets/camera. Off keeps the old order.
    let diagnostic_bus = if arguments.mouth_diagnostics {
        let mut bus = pai_eyes::bus_out::BusOut::from_environment(
            arguments.visits,
            arguments.seems.is_some() || arguments.seems_blendshapes.is_some(),
            activity_npu,
        )
        .ok_or("--mouth-diagnostics needs PAI_BUS=on and a usable bus")?;
        bus.enable_mouth_diagnostics()?;
        Some(bus)
    } else {
        None
    };
    use pai_camera::{
        CaptureConfig, CaptureId, DRIVER_TEARDOWN_BUDGET_US, FrameInterval, MAX_FRAME_BYTES,
        OPEN_BUDGET_US, OperationBudget, READ_BUDGET_US, SourceId,
        linux::{LinuxConfig, LinuxPort, UsbIdentity},
    };
    use pai_eyes::{
        faces::Detector,
        kept::Presence,
        picture::Picture,
        sight::{Seen, choose},
        who::{self, Ask, NEAR_ENOUGH, People, Recogniser, Taking, plain_name},
    };
    use pai_turn_owner::{BootId, MonoTime};
    use std::io::Write;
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
    /// Time for STREAMOFF and the buffers' release to return when the camera
    /// is closed, so it is left stopped and freed before its file is closed.
    const STOP: u64 = DRIVER_TEARDOWN_BUDGET_US;
    /// A camera that failed while open is tried again after this.
    const RETRY: Duration = pai_eyes::reopen::RETRY;
    const REPORT_EVERY: Duration = Duration::from_secs(10);
    /// Who was at the lamp is said for this long after the last look.
    const KNOWN_FOR: Duration = Duration::from_secs(3);

    /// Remembering faces, for the people who asked.
    struct Who {
        recogniser: Recogniser,
        people: People,
        listener: UnixListener,
        known: Option<(String, f32, Instant)>,
        looked_for: Option<Instant>,
        /// The passing ids a print was read for, the newest
        /// `who::PRINTED_IDS_KEPT` (`PAI_FACE_REFOUND`, #4486).
        printed_ids: std::collections::VecDeque<String>,
        /// `PAI_FACE_STICKY`: a newly seen near face is checked at once
        /// while a name is held (`who::NewFace`).
        new_face: pai_eyes::who::NewFace,
        /// `PAI_FACE_REFOUND=on`: a new near id is recognised at once.
        refound: bool,
        taking: Option<(Taking, WhoReply)>,
        /// How often each remembered person comes by is counted
        /// (`--visits on`, #1670).
        visits: bool,
        /// When the day's visits were last looked at for writing.
        scored_looked: Option<Instant>,
        /// The lamp's zone, for the hour the day's visits are written.
        zone: Option<pai_local_time::LocalTime>,
        /// With `--photo-dir`: the faces added from photos, unconfirmed
        /// until their person says yes, in their own file (#1968).
        unconfirmed: Option<pai_eyes::photo::Unconfirmeds>,
        /// The unconfirmed face at the lamp now and when it was last seen.
        photo_here: Option<(String, Instant)>,
        /// When each unconfirmed face was last seen, monotonic, for the end
        /// of a meeting with no answer.
        photo_seen: Vec<(String, u64)>,
        /// When the faces from photos were last looked at for expiry and
        /// meetings with no answer.
        photos_looked: Option<Instant>,
        /// `PAI_FACE_KNOWN_HOLD=on`: hold the known person through a short miss.
        held: pai_eyes::who::Held,
        /// `PAI_FACE_STICKY=on`: another enrolled person's first look,
        /// waiting for a second before it takes the name (T4).
        takeover: pai_eyes::who::Takeover,
        /// `PAI_FACE_STICKY=on`: who was last matched, for a match again
        /// at the lower bar (T7). In memory only.
        recent: pai_eyes::who::Recent,
        /// `PAI_FACE_MISMATCH_LETS_GO=on`: clear prints not like the one
        /// held let them go; a print not clear enough counts neither way.
        mismatch: pai_eyes::identity::Mismatch,
        /// The bars a check matches at: the product's, or with
        /// `PAI_FACE_STRICT_MATCH=on` the strict ones.
        bars: pai_eyes::identity::Bars,
        /// Legacy requests refused for their caller (`who_callers`), and
        /// when their count was last said.
        refusals: pai_eyes::who_callers::Refusals,
        refusals_said: Instant,
        /// The one known at the lamp and the names that may be said, as the
        /// who socket answers them (`{"known":true}`, `{"tellable_check":…}`,
        /// #10152): in memory alone, in place of the old known file and its
        /// siblings.
        known_now: pai_eyes::known_now::KnownNow,
        /// Those subscribed to it (`{"known_subscribe":true}`): sent each
        /// change at the loop's next turn, as soon as the file showed it.
        subscribers: pai_eyes::known_now::Subscribers<UnixStream>,
        /// Subscribers dropped and refused, as last said in the journal.
        subscribers_said: (u64, u64),
        /// The bus's `eyes/who` (#10152), with `PAI_BUS=on`: every ask of
        /// the socket, taken from the parts that ask it as the kernel names
        /// each call (`services::who_call`), answered here.
        service: Option<pai_bus::service::Server>,
        /// The bus's `eyes/known` (#10152): the waits for who is known
        /// alone, apart from `eyes/who`, so a part's asks never queue behind
        /// its own wait. None in a recording session.
        known_service: Option<pai_bus::service::Server>,
        /// The bus's waits for who is known (`{"known_wait":REV}`), the
        /// subscription's form there.
        waiters: pai_eyes::known_now::Waiters<pai_bus::service::Request>,
        /// Waits refused, as last said in the journal.
        waiters_said: u64,
    }
    /// The most calls taken from the bus's `eyes/who` a turn of the loop:
    /// the voice's and the skills' waits, a few asks, and room to spare.
    const MOST_WHO_CALLS: usize = 16;
    /// Where a who ask is answered: its connection on the who socket, or
    /// its call on the bus's `eyes/who` (#10152).
    enum WhoReply {
        Socket(UnixStream),
        /// Boxed: a call is far larger than a connection.
        Bus(Box<pai_bus::service::Request>),
    }
    /// `value` to whoever asked: a line on the connection, or the call's
    /// reply on the bus. A caller gone or slow changes nothing here.
    fn answer_to(
        service: &mut Option<pai_bus::service::Server>,
        to: WhoReply,
        value: serde_json::Value,
    ) {
        match to {
            WhoReply::Socket(mut stream) => answer(&mut stream, value),
            WhoReply::Bus(call) => {
                if let Some(service) = service.as_mut() {
                    let _ = service.reply(*call, Ok(value));
                }
            }
        }
    }
    /// Who is known, sent now to the socket's subscribers and answered to
    /// the bus's waits when it changed or was renewed, or as their heartbeat
    /// (#10152).
    fn push_known(who: &mut Who) {
        let now = Instant::now();
        who.subscribers.turn(&who.known_now, now);
        let known = &mut who.known_service;
        who.waiters.turn(&who.known_now, now, &mut |call, said| {
            answer_to(
                known,
                WhoReply::Bus(Box::new(call)),
                serde_json::to_value(said)
                    .unwrap_or_else(|_| serde_json::json!({"error": "not_understood"})),
            )
        });
    }
    /// A wait for who is known taken from `eyes/known` (#10152): answered at
    /// once for a count not the eyes' own, else kept until a change or a
    /// heartbeat; past the caller's share, busy; from anyone else,
    /// authority.
    fn wait_known(
        who: &mut Who,
        after: Option<u64>,
        asker: Option<pai_eyes::who_callers::Asker>,
        call: pai_bus::service::Request,
    ) {
        use pai_eyes::{known_now::Of, who_callers::Asker};
        let of = match asker {
            Some(Asker::Voice) => Of::Voice,
            Some(Asker::Skills) => Of::Skills,
            Some(Asker::ByHand) => Of::ByHand,
            _ => {
                answer_to(
                    &mut who.known_service,
                    WhoReply::Bus(Box::new(call)),
                    serde_json::json!({"error": "authority"}),
                );
                return;
            }
        };
        let known = &mut who.known_service;
        if let Err(call) = who.waiters.add(
            call,
            of,
            after,
            &who.known_now,
            Instant::now(),
            &mut |call, said| {
                answer_to(
                    known,
                    WhoReply::Bus(Box::new(call)),
                    serde_json::to_value(said)
                        .unwrap_or_else(|_| serde_json::json!({"error": "not_understood"})),
                )
            },
        ) {
            answer_to(
                &mut who.known_service,
                WhoReply::Bus(Box::new(call)),
                serde_json::json!({"error": "busy"}),
            );
        }
    }
    /// A held check keeps the one known as they were, renewed; with the
    /// hold carried to a followed passing id by its print (`who::Held::carry`,
    /// #4885), their face is that id now.
    fn keep_held(who: &mut Who, carried: bool, near_id: Option<&str>) {
        // With `PAI_FACE_STICKY`, answered held, so no reader takes the held
        // name for a match (`KnownNow::mark_held`).
        if who.held.is_sticky() {
            if let Some((name, ..)) = who.known.as_ref().filter(|_| carried) {
                let id = who.people.id_of(name);
                who.known_now.keep_held(name, id.as_deref(), near_id);
                return;
            }
            if !who.known_now.is_unsure() {
                who.known_now.mark_held();
                who.known_now.renew();
                return;
            }
        }
        // Held unsure, the name moved aside (`KnownNow::hold_unsure`): this
        // print keeps them, so it is kept again, on the carried id or the
        // one held (#5738).
        if who.known_now.is_unsure()
            && let Some((name, ..)) = who.known.as_ref()
        {
            let face = if carried {
                near_id.map(str::to_owned)
            } else {
                who.known_now.unsure_face()
            };
            let id = who.people.id_of(name);
            who.known_now
                .keep(Some(name), id.as_deref(), face.as_deref());
            return;
        }
        match who.known.as_ref().filter(|_| carried) {
            Some((name, ..)) => {
                let id = who.people.id_of(name);
                who.known_now.keep(Some(name), id.as_deref(), near_id);
            }
            None => who.known_now.renew(),
        }
    }
    /// Counts the remembered person recognised at the lamp, at most once in
    /// sixteen hours, and says how familiar they are (#1670). A count that
    /// cannot be written is said and the level read as it was.
    fn familiar(
        people: &mut People,
        known: Option<&(String, f32, Instant)>,
    ) -> Option<pai_msgs::FamiliarLevel> {
        let (name, _, _) = known?;
        let now_unix_s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        people.seen(name, now_unix_s);
        people.familiar(name, now_unix_s).map(|level| match level {
            pai_eyes::who::Familiar::New => pai_msgs::FamiliarLevel::New,
            pai_eyes::who::Familiar::Regular => pai_msgs::FamiliarLevel::Regular,
            pai_eyes::who::Familiar::Close => pai_msgs::FamiliarLevel::Close,
        })
    }
    /// A yes or no to being named (#1997), saved, and what
    /// the voice is answered; the journal says which, never the name.
    fn visits_reply(people: &mut People, name: &str, yes: bool) -> serde_json::Value {
        let said = if yes { "yes" } else { "no" };
        match people.tell_visits(name, yes) {
            Ok(true) => {
                eprintln!(
                    "pai-eyes: someone the lamp knows said {said} to being named in Who was here"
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
                    "pai-eyes: remembered a face; {} replaced; {known} people known",
                    kept.replaced.len()
                );
                // With visits counted, the voice tells them so in one line
                // (the first builder on #1670, 12:19).
                kept.answer(visits)
            }
            // The face is known by another name: the voice asks the person
            // before it is replaced.
            Err(who::Refused::KnownAs(known)) => {
                eprintln!("pai-eyes: did not remember a face: it is known by another name");
                serde_json::json!({"error": "known_as", "known_as": known})
            }
            // Near someone known by a name one letter off: the voice asks
            // whether they are that person (#2176 row 4).
            Err(who::Refused::NearTo(near)) => {
                eprintln!(
                    "pai-eyes: did not remember a face: it is near someone known by a near name"
                );
                serde_json::json!({"error": "near_to", "near_to": near})
            }
            // A name the lamp knows, said by a face that isn't near theirs.
            Err(who::Refused::NotLikeThem) => {
                eprintln!(
                    "pai-eyes: did not remember a face: its name is someone's whose face it isn't"
                );
                serde_json::json!({"error": "not_like_them"})
            }
            // Asked to keep only a face it knows (#7704): the voice asks
            // the face question.
            Err(who::Refused::NotKnown) => {
                eprintln!(
                    "pai-eyes: did not remember a face: asked for a known face only, it is known as nobody"
                );
                serde_json::json!({"error": "not_known"})
            }
            Err(who::Refused::NotAName) => serde_json::json!({"error": "not_a_name"}),
            Err(who::Refused::Store(error)) => {
                eprintln!("pai-eyes: could not remember a face: {error}");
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
                    eprintln!("pai-eyes: a face from a photo was confirmed by its person");
                    who.photo_here = None;
                    who.photo_seen.retain(|(seen, _)| seen != name);
                }
                kept_reply(kept, who.visits, who.people.names().len())
            }
            Ok(None) => serde_json::json!({"error": "not_unconfirmed"}),
            Err(_) => serde_json::json!({"error": "storage"}),
        }
    }
    /// `{"known":true}` answered (#10152): in full for the voice and root by
    /// hand, the name, its id and its age alone for the skills
    /// (`who_callers::known_in_full`). Never journaled.
    fn known_reply(known: &pai_eyes::known_now::KnownNow, in_full: bool) -> serde_json::Value {
        let said = known.answer(Instant::now());
        let said = if in_full { said } else { said.for_skills() };
        serde_json::to_value(said)
            .unwrap_or_else(|_| serde_json::json!({"error": "not_understood"}))
    }
    fn answer(stream: &mut UnixStream, value: serde_json::Value) {
        // A caller that is gone or slow changes nothing here.
        let _ = writeln!(stream, "{value}");
    }

    fn answer_required(stream: &mut UnixStream, reply: pai_msgs::required_face::Reply) {
        // Never wait for a client while the camera loop is responsible for
        // privacy. A partial/nonreading client has an unknown RPC outcome and
        // must query the same attempt, never guess a rollback.
        let _ = stream.set_nonblocking(true);
        if let Ok(bytes) = pai_msgs::required_face::encode_reply(&reply) {
            let _ = stream.write_all(&bytes);
            let _ = stream.write_all(b"\n");
        }
    }

    // The photo folder (`/run/pai-photos` on a lamp, made at boot by the
    // product's tmpfiles, docs/cloud.md), before anything is asked of it.
    // One that can't be made or is open to others stops only photos, never
    // the camera, presence or recognition: each photo asked checks it again
    // (Reviewer-lead on #2273).
    if let Some(dir) = &arguments.photo_dir
        && let Err(error) = pai_eyes::photo::ready(dir)
    {
        eprintln!("pai-eyes: photos are off until the photo folder is ready: {error}");
    }
    let detector = Detector::load(&arguments.model)?;
    let load_mesh = || -> Result<_, Box<dyn std::error::Error + Send + Sync>> {
        arguments
            .mouth_model
            .as_deref()
            .map(pai_eyes::mesh::Mesh::load)
            .transpose()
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
    /// One read's outcome, how long it took, and when its face was seen.
    type SeemsRead = (Result<pai_msgs::HumanSeems, String>, Duration, u64);
    /// The look's mesh points or crop, the eye line, the time of the look,
    /// with PAI_EYES_NPU's `,expression` the face's box as the look cut it
    /// (`expression::Cut`, enlarged for the expression model on the seems
    /// thread, #1671), and the face read and its passing id (for the friend's
    /// judgement over seconds).
    type SeemsOffer = (
        pai_eyes::blendshapes::Input,
        (f32, f32),
        u64,
        Option<pai_eyes::expression::Cut>,
        pai_eyes::faces::Face,
        Option<u32>,
    );
    enum Reader {
        FerPlus(pai_eyes::seems::Reader),
        /// On its own thread: the look offers the face's mesh points, or
        /// its crop for the thread's own mesh when the look did not mesh
        /// it, newest only, and takes the reads that are done.
        Blendshapes {
            latest: pai_eyes::latest::Latest<SeemsOffer>,
            done: std::sync::mpsc::Receiver<SeemsRead>,
        },
    }
    struct Seems {
        reader: Reader,
        read_at: Option<Instant>,
        reads: u32,
        /// Of them, those the expression model said (#1671).
        by_model: u32,
        spent: Duration,
        /// The longest read: the most one look was held back by it.
        longest: Duration,
        told_at: Instant,
    }
    let mut readers = Vec::new();
    // The sitting's reads (`friend.rs`): judged on the seems thread, and
    // dropped by the look when the lamp has no yes to face reads or the
    // camera closes; an ended sitting by the next read. Never written.
    let friend = pai_eyes::friend::Shared::new();
    if let Some(model) = &arguments.seems {
        readers.push(Reader::FerPlus(pai_eyes::seems::Reader::load(model)?));
    }
    // With PAI_EYES_NPU's `,expression` (#1671): the seems read asks
    // pai-npu's expression model for the near face's mood, behind its own
    // breaker; with no answer the read is Blendshape V2's alone, as before.
    let expression_npu =
        pai_eyes::npu::Switch::parse(std::env::var(pai_eyes::npu::ENVIRONMENT).ok().as_deref())
            .is_ok_and(|switch| switch.mode != pai_eyes::npu::Mode::Off && switch.expression);
    if let Some(model) = &arguments.seems_blendshapes {
        let reader = pai_eyes::blendshapes::Reader::load(model)?;
        let mut mesh = load_mesh()?.ok_or("--seems-blendshapes needs --mouth-model")?;
        let mut expression_breaker = expression_npu.then(|| {
            pai_eyes::npu::Breaker::new("expression").standing_in(
                "Blendshape V2's read alone",
                pai_eyes::npu::EXPRESSION_COOL_OFF,
            )
        });
        if expression_npu {
            eprintln!(
                "pai-eyes: {} ,expression: the seems read asks pai-npu's expression model at {} for the near face's mood, and the friend at the desk judges the sitting's last seconds of reads together (friend.rs)",
                pai_eyes::npu::ENVIRONMENT,
                pai_eyes::npu::SOCKET
            );
        }
        let friend = friend.clone();
        let (latest, done) = pai_eyes::latest::worker(
            "eyes-seems",
            move |(input, eye_line, at_us, face_cut, face, id): SeemsOffer| -> SeemsRead {
                let began = Instant::now();
                let landmarks = match input {
                    pai_eyes::blendshapes::Input::Landmarks(landmarks) => Ok(landmarks),
                    pai_eyes::blendshapes::Input::Crop(crop) => {
                        mesh.landmarks_of(crop).map_err(|error| error.to_string())
                    }
                };
                let movements = landmarks.and_then(|landmarks| {
                    let points = pai_eyes::blendshapes::points(&landmarks, eye_line)
                        .ok_or("no face to read")?;
                    reader.scores(&points).map_err(|error| error.to_string())
                });
                // The expression model's eight scores, when it answers.
                let scores = match (expression_breaker.as_mut(), face_cut) {
                    (Some(breaker), Some(face_cut)) if movements.is_ok() => {
                        let now = Instant::now();
                        if breaker.allows(now) {
                            let answer = pai_eyes::npu::ask_expression(
                                std::path::Path::new(pai_eyes::npu::SOCKET),
                                &face_cut.bytes(),
                                pai_eyes::npu::EXPRESSION_WAIT,
                            );
                            if let Some(said) =
                                breaker.answered(answer.as_ref().err(), Instant::now())
                            {
                                eprintln!("pai-eyes: {said}");
                            }
                            answer.ok()
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                // Without `,expression`, Blendshape V2's read exactly as
                // before; with it, this read's kind from the yawn and the
                // model, or else Blendshape V2's kind with its smile, and the
                // mood the sitting's last seconds name together.
                let read = movements.and_then(|movements| {
                    if expression_npu {
                        pai_eyes::expression::read(scores.as_deref(), &movements).map(|mut read| {
                            let shares = scores.as_deref().and_then(pai_eyes::expression::shares);
                            if let Some(glance) = pai_eyes::friend::Glance::of(
                                at_us,
                                shares.as_ref(),
                                &movements,
                                &face,
                                id,
                            ) {
                                read.mood =
                                    Some(friend.see(glance).unwrap_or(pai_msgs::SeemsMood::None));
                            }
                            read
                        })
                    } else {
                        pai_eyes::blendshapes::judge(&movements)
                    }
                    .ok_or_else(|| "the model gave no 52 scores".to_owned())
                });
                (read, began.elapsed(), at_us)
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
            by_model: 0,
            spent: Duration::ZERO,
            longest: Duration::ZERO,
            told_at: Instant::now(),
        })
        .collect();
    // Whether the lamp's yes to face reads, for everyone it sees, was there
    // at the last ask, for the journal's one line each time it changes.
    let mut face_yes_told: Option<bool> = None;
    // With PAI_EYES_SPEAKING_HEARD=on, report speech only during a line.
    let heard_asked = pai_env::var(pai_eyes::speaking::HEARD_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on");
    let speaking_heard = heard_asked
        && pai_env::var("PAI_BUS").ok().as_deref() == Some("on")
        && pai_env::var("PAI_EYES_SPEAKING").ok().as_deref() == Some("on");
    if heard_asked && !speaking_heard {
        eprintln!(
            "pai-eyes: PAI_EYES_SPEAKING_HEARD=on needs PAI_BUS=on and PAI_EYES_SPEAKING=on: nothing changes"
        );
    }
    let subscribe_heard = || -> Result<_, Box<dyn std::error::Error + Send + Sync>> {
        Ok(pai_bus::Bus::from_environment()?.subscribe_typed(
            pai_msgs::Speech::TOPICS[0],
            "eyes_mouth",
            pai_msgs::Speech::TYPE,
        )?)
    };
    // With PAI_EYES_SPEECH_OWN=on too (#9157), the line gate is the eyes'
    // own speech detector's spans on mic2/audio, in place of voice/heard. A
    // model or a bus that cannot be had is said once and the switch is
    // dropped: the gate reads voice/heard as without it.
    let own_asked = pai_eyes::own_speech::on(
        pai_env::var(pai_eyes::own_speech::ENVIRONMENT)
            .ok()
            .as_deref(),
    );
    let own_speech = if own_asked && speaking_heard {
        let model = pai_eyes::own_speech::model_path();
        // SPAN's voice line by its speech marks needs PAI_EYES_HEARD_ACTIVITY,
        // as without the eyes' own detector.
        let voice_line = pai_env::var(pai_eyes::mesh::HEARD_ACTIVITY_ENVIRONMENT)
            .ok()
            .as_deref()
            == Some("on");
        match pai_eyes::own_speech::start(&model, voice_line) {
            Ok(spans) => {
                eprintln!(
                    "pai-eyes: PAI_EYES_SPEECH_OWN=on: the speaking read's line is the eyes' own speech spans on {} (Silero VAD, {}) or the voice's own speech parts on voice/activity, in place of voice/heard",
                    pai_eyes::own_speech::TOPIC,
                    model.display()
                );
                eprintln!("pai-eyes: {}", pai_eyes::own_speech::reading());
                Some(spans)
            }
            Err(error) => {
                eprintln!(
                    "pai-eyes: PAI_EYES_SPEECH_OWN=on but its detector cannot start ({error}): voice/heard's line, as without it"
                );
                None
            }
        }
    } else {
        if own_asked {
            eprintln!(
                "pai-eyes: PAI_EYES_SPEECH_OWN=on without PAI_EYES_SPEAKING_HEARD in force: nothing changes"
            );
        }
        None
    };
    // With PAI_EYES_SPEAKING_HEARD alone, a bus that cannot be read is said
    // once and the switch is dropped (`speaking_heard_lost`): the eyes start
    // and read speaking as without it.
    let mut speaking_heard_lost = false;
    // With PAI_EYES_SPEECH_OWN in force the eyes' own spans are the line
    // (own_speech::feed_heard), so voice/heard is not read.
    let mut heard_lines = if own_speech.is_some() {
        None
    } else if speaking_heard {
        match subscribe_heard() {
            Ok(lines) => Some(lines),
            Err(error) => {
                eprintln!(
                    "pai-eyes: PAI_EYES_SPEAKING_HEARD=on but voice/heard cannot be read ({error}): read as without it"
                );
                speaking_heard_lost = true;
                None
            }
        }
    } else {
        None
    };
    // With PAI_EYES_HEARD_ACTIVITY=on too (development, #9157): the voice's
    // own detector (`voice/activity`) opens the line while the words come,
    // as the product voice says a line on voice/heard only once finished.
    let mut activity_lines = if speaking_heard
        && heard_lines.is_some()
        && pai_env::var(pai_eyes::mesh::HEARD_ACTIVITY_ENVIRONMENT)
            .ok()
            .as_deref()
            == Some("on")
    {
        let subscribe = || -> Result<_, Box<dyn std::error::Error + Send + Sync>> {
            Ok(pai_bus::Bus::from_environment()?.subscribe_typed(
                pai_msgs::PersonActivity::TOPIC,
                "eyes_activity",
                pai_msgs::PersonActivity::TYPE,
            )?)
        };
        match subscribe() {
            Ok(activity) => {
                eprintln!(
                    "pai-eyes: {}=on: a line is heard from the voice's own speech marks (voice/activity) too",
                    pai_eyes::mesh::HEARD_ACTIVITY_ENVIRONMENT
                );
                Some(activity)
            }
            Err(error) => {
                eprintln!(
                    "pai-eyes: {}=on but voice/activity cannot be read ({error}): lines from voice/heard alone",
                    pai_eyes::mesh::HEARD_ACTIVITY_ENVIRONMENT
                );
                None
            }
        }
    } else {
        None
    };
    let mut heard = pai_eyes::mesh::Heard::default();
    let span_asked = pai_env::var(pai_eyes::speaking::SPAN_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on");
    // SPAN's line: the eyes' own spans (PAI_EYES_SPEECH_OWN), else
    // voice/activity's. With neither the switch is dropped (below), never
    // `no` for every face.
    let span_lost =
        span_asked && !(speaking_heard && (activity_lines.is_some() || own_speech.is_some()));
    let span_on = span_asked && !span_lost;
    if span_on {
        // Its line as read here: the voice's speech marks (voice/activity),
        // the eyes' own spans (PAI_EYES_SPEECH_OWN), or both joined.
        let marks = format!(
            "the voice's speech marks until {} ms past the last",
            pai_eyes::mesh::SPAN_HOLD_US / 1_000
        );
        // With the eyes' own detector, the voice's marks come in through it
        // (`own_speech::start`'s voice line) when PAI_EYES_HEARD_ACTIVITY is on;
        // without it, through `activity_lines`.
        let heard_activity = pai_env::var(pai_eyes::mesh::HEARD_ACTIVITY_ENVIRONMENT)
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
            "pai-eyes: {}=on: while its line is open ({line}), the one near face is read speaking, vetoed when its Light-ASD reads since the line began average under {}; with two or more, PAI_EYES_SPEAKING_HEARD's reading; with none open, no",
            pai_eyes::speaking::SPAN_ENVIRONMENT,
            pai_eyes::speaking::SPAN_ASD_VETO
        );
        if pai_env::var(pai_eyes::asd::ENVIRONMENT).ok().as_deref() != Some("on") {
            eprintln!(
                "pai-eyes: {}=on without PAI_EYES_SPEAKING_ASD=on: no Light-ASD read, so nothing is vetoed",
                pai_eyes::speaking::SPAN_ENVIRONMENT
            );
        }
    }
    // With PAI_EYES_ASD_CARRY=on (development, #9157): a SPAN line with no
    // Light-ASD read of its own yet takes the one near face's last veto.
    if pai_env::var(pai_eyes::speaking::CARRY_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on")
    {
        if span_on {
            eprintln!(
                "pai-eyes: {}=on: while a SPAN line has no Light-ASD read of its own yet, the lone face reads no if its own reads, as they stood at its last look judged on reads, averaged under {} over {} s or more of its sound, the newest at most {} s old",
                pai_eyes::speaking::CARRY_ENVIRONMENT,
                pai_eyes::speaking::SPAN_ASD_VETO,
                pai_eyes::speaking::CARRY_SOUND_US / 1_000_000,
                pai_eyes::speaking::CARRY_US / 1_000_000
            );
        } else {
            eprintln!(
                "pai-eyes: {}=on without {} in force: read as without it",
                pai_eyes::speaking::CARRY_ENVIRONMENT,
                pai_eyes::speaking::SPAN_ENVIRONMENT
            );
        }
    }
    if span_lost {
        eprintln!(
            "pai-eyes: {}=on needs PAI_EYES_SPEAKING_HEARD and a line to read, PAI_EYES_SPEECH_OWN in force or a readable PAI_EYES_HEARD_ACTIVITY: dropped, read as without it",
            pai_eyes::speaking::SPAN_ENVIRONMENT
        );
    }
    // With PAI_EYES_ASD_LOOK_WAITS=on (development, #9157): a look due while
    // Light-ASD asks pai-npu waits for it, at most `npu::ASD_LOOK_WAIT`, instead of
    // falling to the CPU: a slow CPU look stops the frames being read and
    // the camera drops them (9 Dec: 22.5 of 25 a second, gaps a second apart).
    // While pai-npu runs looks first (its answers say `looks_first`), it
    // holds Light-ASD for the look instead, so this one stands aside, said
    // once (`npu::asd_look_waits`).
    let asd_look_waits = pai_env::var("PAI_EYES_ASD_LOOK_WAITS").ok().as_deref() == Some("on");
    let mut asd_look_waited: u64 = 0;
    let mut asd_look_waits_aside_said = false;
    // Resolve once, outside the camera loop. Missing pai fails closed:
    // pai-cloud and the kit's bridge, which run as pai, then ask nothing.
    let pai_uid = pai_ipc::caller::uid_named("pai");
    // `PAI_FACE_STRICT_MATCH=on`: the stricter match and hold bars.
    let strict = pai_eyes::identity::strict_on();
    let mut who = match &arguments.who {
        Some((model, people_path, socket)) => {
            let recogniser = Recogniser::load(model)?;
            let people = People::open(people_path.clone())?;
            // Visitor naming permission (#1997): those who said yes, as they are now.
            let mut known_now = pai_eyes::known_now::KnownNow::default();
            known_now.keep_tellable(&people.tellable());
            match std::fs::remove_file(socket) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
            let listener = UnixListener::bind(socket)?;
            listener.set_nonblocking(true)?;
            eprintln!(
                "pai-eyes: remembers a face when asked; {} people known",
                people.names().len()
            );
            Some(Who {
                recogniser,
                people,
                listener,
                known: None,
                looked_for: None,
                printed_ids: std::collections::VecDeque::new(),
                new_face: pai_eyes::who::NewFace::default(),
                refound: pai_eyes::who::refound_on(),
                taking: None,
                visits: arguments.visits,
                scored_looked: None,
                zone: arguments
                    .visits
                    .then(|| match pai_local_time::LocalTime::zone("system") {
                        Ok(zone) => Some(zone),
                        Err(error) => {
                            eprintln!(
                                "pai-eyes: the lamp's zone can't be read ({error}); visits are written at 03:00 UTC"
                            );
                            None
                        }
                    })
                    .flatten(),
                unconfirmed: arguments.photo_dir.as_ref().map(|_| {
                    pai_eyes::photo::Unconfirmeds::open(
                        pai_eyes::photo::Unconfirmeds::beside(people_path),
                    )
                }),
                photo_here: None,
                photo_seen: Vec::new(),
                photos_looked: None,
                held: pai_eyes::who::Held::new(pai_eyes::who::known_hold_on())
                .following(pai_eyes::bus_out::follows_from_environment())
                .holds_on_id(pai_eyes::who::known_on_id_on())
                .sticky(pai_eyes::who::sticky_on())
                .follows_near(pai_eyes::who::follow_near_new_id_on())
                .follows_within_gap(pai_eyes::who::session_person_on())
                .holds_at(if strict {
                    pai_eyes::identity::STRICT_HOLD
                } else {
                    pai_eyes::who::HOLD_LIKENESS
                }),
                takeover: pai_eyes::who::Takeover::default(),
                recent: pai_eyes::who::Recent::default(),
                mismatch: pai_eyes::identity::Mismatch::from_environment(),
                bars: pai_eyes::identity::Bars::of(strict),
                refusals: pai_eyes::who_callers::Refusals::default(),
                refusals_said: Instant::now(),
                known_now,
                subscribers: pai_eyes::known_now::Subscribers::default(),
                subscribers_said: (0, 0),
                service: None,
                known_service: None,
                waiters: pai_eyes::known_now::Waiters::default(),
                waiters_said: 0,
            })
        }
        None => None,
    };
    if strict && who.is_some() {
        eprintln!(
            "pai-eyes: a match needs {}, a miss still like the one held {} (PAI_FACE_STRICT_MATCH)",
            pai_eyes::identity::STRICT_SAME,
            pai_eyes::identity::STRICT_HOLD
        );
    }
    // Said once, so a trial can tell the switch took.
    if let Some(gate) = who.as_ref().and_then(|who| who.mismatch.gate) {
        eprintln!(
            "pai-eyes: {} clear prints in a row under {} to the one held let them go, or {} of any score from whole faces scored {} or more, {} px or more between the eyes and turned at most {} deg; a print scored under {}, eyes under {} px apart, turned over {} deg, tilted over {} deg or cut off at the picture's edge is not clear; a new face away from the one held counts neither way while they were seen at their place within {} ms (PAI_FACE_MISMATCH_LETS_GO)",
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
    // The camera's grant, subscribed to at once so that the voice's next
    // yes finds the eyes: each message comes with its sender as the kernel
    // names it, from the first, and only pai-voice.service's as root is
    // taken (permit.rs, `pai_msgs::CameraPermit::WRITERS`).
    let permits = pai_eyes::permit::subscribe(&pai_bus::Bus::from_environment()?)?;
    let out = UnixDatagram::unbound()?;
    out.set_nonblocking(true)?;
    let tell = |seen: Seen| {
        if let Ok(text) = serde_json::to_vec(&seen) {
            // A body that is absent or slow changes nothing here.
            let _ = out.send_to(&text, &arguments.body_socket);
        }
    };

    let source = SourceId::new("pai-eyes").map_err(|error| format!("{error:?}"))?;
    let mut boot = [0u8; 16];
    boot[..4].copy_from_slice(&std::process::id().to_le_bytes());
    boot[4..12].copy_from_slice(&pai_ipc::monotonic_us().to_le_bytes());
    boot[15] = 1;
    let worker = BootId::new(boot).map_err(|error| format!("{error:?}"))?;
    let budget = |micros: u64| {
        let now = MonoTime::from_micros(pai_ipc::monotonic_us());
        OperationBudget {
            started_at: now,
            deadline: now.checked_add(micros).unwrap_or(now),
        }
    };

    // A full look (#836): a camera that did not open at the full size is
    // opened at the working size the next time.
    // Opens in a row that failed, and when to try the full size again
    // after falling back to the working size.
    let mut failures = 0u32;
    // Opens in a row that did not open, and the USB resets of a stuck
    // camera (#2126); apart from `failures`, which the full size's turns
    // also set.
    let mut reopen = pai_eyes::reopen::Reopen::default();
    let mut helper_asked = None;
    // Without `--device`: why no one camera was found, said once while it
    // stays so, and the port it was last found on.
    let (mut not_found, mut found_on): (Option<String>, Option<String>) = (None, None);
    let mut upgrade = pai_eyes::full_look::Upgrade::default();
    // With a full look, who listens on `camera/image`: the full size's retry
    // waits while a look does (`full_look::look_listens`).
    let listeners_bus = arguments
        .full_look
        .and_then(|_| pai_bus::Bus::from_environment().ok());
    // Every frame the camera has given.
    // The near face's size, said on eyes/near with the eyes' bus on (#10152).
    let mut presence = Presence::from_environment();
    // The picture's light, said on eyes/light with the eyes' bus on, and
    // what the dark pictures came to, said in the journal once a minute
    // (`dark.rs`).
    let mut light_out = pai_eyes::dark::LightOut::from_environment();
    let mut dark_looks = pai_eyes::dark::Dark::new(Instant::now());
    // The faces in view, for whoever listens on the lamp's bus.
    let mut bus_out = if arguments.mouth_diagnostics {
        diagnostic_bus
    } else {
        pai_eyes::bus_out::BusOut::from_environment(
            arguments.visits,
            arguments.seems.is_some() || arguments.seems_blendshapes.is_some(),
            activity_npu,
        )
    };
    // The camera stream for any program on the lamp (`camera/image`, #9416):
    // whenever the bus is on, the camera's own newest
    // frame in a file the group may read, said after each one. Removed with
    // the working frame at every close below.
    let mut camera_image = pai_eyes::camera_image::CameraImage::from_environment();
    // With PAI_EYES_NPU=shadow or on (#8964), YuNet is asked of pai-npu's
    // `faces` too; unset (`None`), each look runs the CPU detector alone,
    // exactly as before.
    let mut npu = pai_eyes::npu::Npu::from_environment();
    // With PAI_EYES_NPU's `,gaze` (`on,mesh`) and the bus: whether the
    // largest face looks at the lamp, read on a thread of its own after each
    // look has said its faces and told the body (`gaze_worker`), from the
    // face cut again from the frame at its own size; never the CPU's mesh.
    let mut gaze_worker = match npu.as_ref() {
        Some(npu) if npu.reads_gaze() && bus_out.is_some() => {
            match pai_eyes::gaze_worker::Worker::start(pai_eyes::npu::SOCKET.into()) {
                Ok(worker) => Some(worker),
                Err(error) => {
                    eprintln!(
                        "pai-eyes: the gaze's thread did not start, no gaze is read: {error}"
                    );
                    None
                }
            }
        }
        _ => None,
    };
    // Hands and gestures (the gestures goal): on the NPU alone, looked for
    // only while someone is near (`hands_look`).
    let mut hands_look = pai_eyes::hands_look::HandsLook::from_environment(npu.is_some());
    // With PAI_EYES_SPEAKING_ASD=on (#9157): Light-ASD reads the near faces
    // while a line is heard, on a thread of its own, its MFCCs the eyes' own,
    // made from mic2/audio on the speech detector's thread; with any part it
    // needs missing (that detector among them), said once, and
    // PAI_EYES_SPEAKING_HEARD's reading stands.
    let mut asd = if pai_eyes::asd::on() {
        start_asd(speaking_heard, bus_out.is_some(), own_speech.as_ref())
    } else {
        None
    };
    if let (Some(asd), Some(bus)) = (asd.as_ref(), bus_out.as_mut()) {
        bus.set_asd(asd.verdicts.clone());
    }
    // The body in view (`humans/bodies/tracked`): MoveNet, pai-npu's `pose`
    // on its faces socket, on each look's own picture (at most one each
    // 100 ms) while room/presence says someone, or while a sure body holds
    // it, for up to 10 minutes after the last face or voice (`bodies::open`);
    // with the NPU's faces in use and presence said.
    let mut bodies = if npu
        .as_ref()
        .is_some_and(|npu| npu.mode == pai_eyes::npu::Mode::On)
        && bus_out.as_ref().is_some_and(|bus| bus.says_presence())
    {
        pai_eyes::bodies::Worker::start(std::path::PathBuf::from(pai_eyes::npu::SOCKET))
    } else {
        None
    };
    // SPAN with Light-ASD asked and none started: nothing to veto by, so
    // each look reads as without SPAN (`speaking::Mouths`), said once here.
    if span_on && pai_eyes::asd::on() && asd.is_none() {
        eprintln!(
            "pai-eyes: {}=on with {}=on and no Light-ASD read (above): PAI_EYES_SPEAKING_HEARD's reading until the eyes start again",
            pai_eyes::speaking::SPAN_ENVIRONMENT,
            pai_eyes::asd::ENVIRONMENT
        );
    }
    // The last look's near faces, in the frame's pixels, for the read's
    // crops of every frame until the next look.
    let mut asd_faces: Vec<(u32, pai_eyes::asd::FaceBox)> = Vec::new();
    // Whether `asd_faces` is a look's not yet offered with a frame: the read
    // moves a held box toward the next look's.
    let mut asd_fresh = false;
    // The capture time of the frame that look was made on.
    let mut asd_look_us: u64 = 0;
    // With `,asd` (#9157): the next look's due, said to pai-npu with each
    // `faces` ask and kept here: no look begins before it.
    let next_look = npu.as_ref().and_then(|npu| npu.next_look.clone());
    if who.is_some()
        && let Some(bus) = bus_out.as_mut()
    {
        bus.activity_by_face();
    }
    // PAI_EYES_SPEAKING_HEARD whose voice/heard could not be read: the
    // speaking read goes on as without it, never `no` for want of a line.
    if speaking_heard_lost && let Some(bus) = bus_out.as_mut() {
        bus.drop_speaking_heard();
    }
    if span_lost && let Some(bus) = bus_out.as_mut() {
        bus.drop_speaking_span();
    }
    // Use the existing speaking judge and voice/state. Without either input
    // the body keeps receiving the usual near face (#1810).
    let mut answered = bus_out
        .as_ref()
        .filter(|bus| bus.reads_speaking())
        .map(|_| pai_eyes::answered::Answered::default());
    let mouth_full_look = pai_env::var(pai_eyes::mesh::FULL_LOOK_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on");
    // With PAI_EYES_SPEAKING_STEADY=on (#4558), what the body says of its
    // joints, read each look, so the mouths leave out the head's own moves.
    let steady_bus = (pai_env::var(pai_eyes::speaking::STEADY_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on"))
    .then(|| pai_bus::Bus::from_environment().ok())
    .flatten();
    let mut joint_history = pai_eyes::speaking::JointHistory::default();
    let voice_bus = answered
        .as_ref()
        .and_then(|_| pai_bus::Bus::from_environment().ok());
    // The activity read (#10529), with `,activity` and humans/doing_now
    // said: the look offers its picture, while a face is in view and the
    // seen-activity yes holds, at most every READ_EVERY, newest only, to
    // its own thread, which asks pai-npu's activity op behind its own
    // breaker (no CPU model: no answer, no read). The embeddings come back
    // here, where the last four are kept and read, and the call cue (with
    // the speaking read and voice/state above) is checked.
    /// The look's picture, its tallest face (the read's square is cut around
    /// it), when it was seen, and the window's generation.
    type DoingNowOffer = (Picture, Option<[f32; 4]>, u64, u64);
    /// The embedding pai-npu answered, if it did, how long the read took,
    /// and the offer's time and generation.
    type DoingNowRead = (Option<Vec<f32>>, Duration, u64, u64);
    struct DoingNow {
        latest: pai_eyes::latest::Latest<DoingNowOffer>,
        done: std::sync::mpsc::Receiver<DoingNowRead>,
        read_at: Option<Instant>,
        window: pai_eyes::doing_now::Window,
        /// With the speaking read and voice/state: the call cue.
        cue: Option<pai_eyes::doing_now::CallCue>,
        /// Whether the yes was there at the last ask, for one line each
        /// time it changes.
        yes_told: Option<bool>,
        /// Until when the op's breaker is open, as its thread last said: no
        /// picture is copied for it before then.
        open_until: std::sync::Arc<std::sync::Mutex<Option<Instant>>>,
        reads: u32,
        answered: u32,
        spent: Duration,
        told_at: Instant,
    }
    // When the activity read's ask began, while it is in flight: a due look
    // is held for its run (`npu::look_hold`) instead of falling to the CPU.
    // Never set without the read. The looks so held, for the minute line.
    let activity_run = pai_eyes::npu::ActivityRun::default();
    let mut activity_held = pai_eyes::npu::HeldLooks::default();
    let mut doing_now = if activity_npu && bus_out.as_ref().is_some_and(|bus| bus.says_doing_now())
    {
        let worker_run = activity_run.clone();
        let mut breaker = pai_eyes::npu::Breaker::new("activity")
            .standing_in("no activity read", pai_eyes::npu::ACTIVITY_COOL_OFF);
        let open_until = std::sync::Arc::new(std::sync::Mutex::new(None::<Instant>));
        let said_open = open_until.clone();
        let (latest, done) = pai_eyes::latest::worker(
            "eyes-activity",
            move |(picture, face, at_us, generation): DoingNowOffer| -> DoingNowRead {
                let began = Instant::now();
                // The breaker first: while it is open, no resize either.
                let allowed = breaker.allows(began);
                let embedding = match allowed
                    .then(|| pai_eyes::doing_now::picture_bytes(&picture, face))
                    .flatten()
                {
                    Some(bytes) => {
                        let answer = pai_eyes::npu::ask_activity_marked(
                            &worker_run,
                            Path::new(pai_eyes::npu::SOCKET),
                            &bytes,
                            pai_eyes::npu::ACTIVITY_WAIT,
                        );
                        if let Some(said) = breaker.answered(answer.as_ref().err(), Instant::now())
                        {
                            eprintln!("pai-eyes: {said}");
                        }
                        answer.ok()
                    }
                    None => None,
                };
                *said_open
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = breaker.open_until();
                (embedding, began.elapsed(), at_us, generation)
            },
        )?;
        eprintln!(
            "pai-eyes: {} ,activity: with the seen-activity yes ({}) and a face in view, the square {} face heights wide around the look's tallest face (its middle square for a near face) at most every {} ms to pai-npu's activity model at {}, read by the head {}, said on {}{}; no answer, no read",
            pai_eyes::npu::ENVIRONMENT,
            pai_eyes::doing_now::SEEN_ACTIVITY_FILE,
            pai_eyes::doing_now::AROUND,
            pai_eyes::doing_now::READ_EVERY.as_millis(),
            pai_eyes::npu::SOCKET,
            pai_eyes::doing_now::head::SOURCE,
            pai_msgs::HumanDoingNow::TOPIC,
            if voice_bus.is_some() {
                ", with the call cue"
            } else {
                ", without the call cue (no speaking read or voice/state)"
            }
        );
        Some(DoingNow {
            latest,
            done,
            read_at: None,
            window: pai_eyes::doing_now::Window::default(),
            cue: voice_bus
                .is_some()
                .then(pai_eyes::doing_now::CallCue::default),
            yes_told: None,
            open_until,
            reads: 0,
            answered: 0,
            spent: Duration::ZERO,
            told_at: Instant::now(),
        })
    } else {
        None
    };
    let mut epoch = 0u64;
    let mut port: Option<Box<dyn CameraPort>> = None;
    let permit = std::sync::Arc::new(pai_eyes::permit::Permit::hear(permits)?);
    // The bus's `eyes/who` and `eyes/known`, answered in the who block
    // below (#10152).
    let who_services = pai_eyes::services::start(permit.clone(), who.is_some())?;
    if let Some(who) = who.as_mut() {
        who.service = who_services.who;
        who.known_service = who_services.known;
    }
    // The receipt the voice asked for a close, said once the camera is shut.
    let mut receipt = pai_eyes::permit::CloseReceipt::default();
    let mut retry_at = Instant::now();
    let mut frame = vec![0u8; MAX_FRAME_BYTES];
    // Bytes of a frame that has not been looked at yet.
    let mut latest: Option<usize> = None;
    // When that frame was captured, monotonic µs.
    let mut latest_us = 0u64;
    let mut looked_at = Instant::now();
    let mut face_at: Option<Instant> = None;
    // With --record on, each look's frame and what the eyes made of it, for
    // measuring vision offline (`pai_eyes::record`, docs/vision-eval.md).
    let mut recorder = if arguments.record {
        let recorder = pai_eyes::record::Recorder::open(Path::new(pai_eyes::record::DIR))?;
        eprintln!(
            "pai-eyes: recording each look in {}",
            recorder.folder().display()
        );
        Some(recorder)
    } else {
        None
    };
    let (mut frames, mut looks, mut with_face, mut unreadable, mut passed) =
        (0u32, 0u32, 0u32, 0u32, 0u32);
    let mut spent = Duration::ZERO;
    // Each look's time since the last report, for its p50 and p95.
    let mut look_times: Vec<Duration> = Vec::new();
    // The loop's pace while the camera is open (`pace`): asleep until the
    // next frame can be read, woken at once by any grant the voice gives
    // (`voice/camera_permit` or the `eyes/permit` service).
    let mut pace = pai_eyes::pace::Pace::new(Duration::from_millis(
        1_000 / u64::from(pai_eyes::CAMERA_FPS),
    ));
    // The turns, and how long after its capture each frame was read, for the
    // ten-second line.
    let mut turns = 0u32;
    let mut read_after_us: Vec<u64> = Vec::new();
    // The looks' face regions decoded at the frame's size, and whole frames
    // decoded for want of one (`look_decode`), said in the ten-second line.
    let (mut regions_decoded, mut wholes_decoded) = (0u32, 0u32);
    let mut reported_at = Instant::now();
    // How the camera is, for the lamp's health.
    let mut camera = pai_eyes::bus_out::Camera::Closed;
    // How many people's records are set aside (#1505), and when last counted.
    const SET_ASIDE_EVERY: Duration = Duration::from_secs(60);
    let mut aside = 0;
    let mut aside_counted: Option<Instant> = None;
    // PAI_EYES_CAMERA_READ_RT (development, #9157): each camera read at
    // real-time priority, against reads held off their CPU past their budget
    // (read_rt.rs).
    let mut read_rt = pai_eyes::read_rt::ReadRt::from_environment();
    if let Some(priority) = read_rt.priority() {
        eprintln!(
            "pai-eyes: {}={priority}: each camera read at SCHED_FIFO {priority}, the ordinary policy again after it",
            pai_eyes::read_rt::ENVIRONMENT
        );
    }
    eprintln!("pai-eyes: ready; the camera stays closed until it is permitted");
    loop {
        // Who is known, sent to its subscribers as soon as it changed or was
        // renewed, at each turn, and as their heartbeat (#10152).
        if let Some(who) = who.as_mut() {
            push_known(who);
        }
        // With PAI_EYES_NPU, every 10 s: how the CPU and the NPU agreed,
        // or how often `on` fell back to the CPU.
        if let Some(said) = npu.as_mut().and_then(|npu| npu.report(Instant::now())) {
            eprintln!("pai-eyes: {said}");
        }
        // Every minute with a dark picture: its plain and lifted looks.
        if let Some(said) = dark_looks.counts.report(Instant::now()) {
            eprintln!("pai-eyes: {said}");
        }
        // With `,mesh`, every minute: how the two meshes agreed.
        if let Some(said) = npu.as_mut().and_then(|npu| npu.mesh_report(Instant::now())) {
            eprintln!("pai-eyes: {said}");
        }
        // With `,print`, every minute: how the prints went, naming nobody.
        if let Some(said) = npu
            .as_mut()
            .and_then(|npu| npu.print_report(Instant::now()))
        {
            eprintln!("pai-eyes: {said}");
        }
        // With PAI_EYES_SPEAKING_ASD, every minute: what the read did.
        if let Some(said) = asd.as_mut().and_then(|asd| asd.report(Instant::now())) {
            if asd_look_waits {
                eprintln!("pai-eyes: {said}; {asd_look_waited} turns a due look waited for it");
                asd_look_waited = 0;
            } else {
                eprintln!("pai-eyes: {said}");
            }
        }
        // On every turn, whatever the camera is doing: that the eyes are
        // there, and how they are.
        if let Some(bus) = bus_out.as_mut() {
            let now = pai_ipc::monotonic_us();
            bus.tick(now);
            // People's records set aside (#1505), counted once a minute: a
            // reset empties the folder, and a person may clear it by hand.
            if let Some((_, people_path, _)) = &arguments.who
                && aside_counted.is_none_or(|at| at.elapsed() >= SET_ASIDE_EVERY)
            {
                aside = pai_eyes::who::set_aside_count(people_path);
                aside_counted = Some(Instant::now());
            }
            bus.report(camera, aside, reopen.resets(), now);
        }
        // The activity read's answers, said as of when their face was seen;
        // the kept embeddings dropped after no face for FORGET_AFTER; and
        // once a minute how many reads there were, never what they named.
        if let Some(doing) = doing_now.as_mut() {
            let now_us = pai_ipc::monotonic_us();
            let done: Vec<DoingNowRead> = doing.done.try_iter().collect();
            for (embedding, took, at_us, generation) in done {
                doing.reads += 1;
                doing.spent += took;
                let Some(embedding) = embedding else { continue };
                doing.answered += 1;
                // The yes is read again before a read is said: one asked
                // before the yes went comes back up to ACTIVITY_WAIT later,
                // and is dropped with every kept embedding.
                if let Some(read) = doing.window.push(generation, &embedding)
                    && let Some(read) = pai_eyes::doing_now::said_with_yes(
                        &mut doing.window,
                        read,
                        pai_eyes::doing_now::seen_activity_yes(Path::new(
                            pai_eyes::doing_now::SEEN_ACTIVITY_FILE,
                        )),
                    )
                    && let Some(bus) = bus_out.as_mut()
                {
                    let read = doing
                        .cue
                        .as_ref()
                        .map_or(read, |cue| cue.over(read, now_us));
                    bus.doing_now(read, at_us);
                }
            }
            doing.window.forget_if_gone(Instant::now());
            if doing.told_at.elapsed() >= Duration::from_secs(60) {
                let (held, longest) = activity_held.take();
                if doing.reads > 0 {
                    eprintln!(
                        "pai-eyes: {} activity reads in the last minute, {} answered by pai-npu, {} ms each; {} looks held for its run, the longest {} ms past due",
                        doing.reads,
                        doing.answered,
                        doing.spent.as_millis() / u128::from(doing.reads),
                        held,
                        longest.as_millis()
                    );
                }
                doing.told_at = Instant::now();
                (doing.reads, doing.answered, doing.spent) = (0, 0, Duration::ZERO);
            }
        }
        // A frame kept under a permission that has since ended or changed
        // goes at once, and a failed removal is tried again (#9426).
        if let Some(image) = camera_image.as_mut() {
            image.alive(permit.held());
        }
        // Visits counted today reach the file once a UTC day begins, whoever
        // is at the lamp (#1670), looked at once a minute.
        if let Some(who) = who.as_mut()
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
                eprintln!("pai-eyes: the day's visits were not written: {error}");
            }
        }
        // Faces from photos, once a second: one asked with no answer by the
        // end of the meeting is let go, and one never confirmed in 30 days
        // is deleted (#1968).
        if let Some(who) = who.as_mut()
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
                    "pai-eyes: {gone} faces from photos were deleted: never confirmed in 30 days"
                ),
                Err(error) => eprintln!("pai-eyes: faces from photos not expired: {error}"),
            }
            let unanswered = pai_eyes::photo::unanswered(
                &unconfirmed.asked_names(),
                &who.photo_seen,
                pai_ipc::monotonic_us(),
            );
            // A let-go not saved keeps the face, asked and unseen: the
            // next look tries again.
            for name in unanswered {
                match unconfirmed.let_go(&name) {
                    Ok(true) => eprintln!(
                        "pai-eyes: a face from a photo was let go: no answer in its meeting"
                    ),
                    Ok(false) => {}
                    Err(error) => {
                        eprintln!("pai-eyes: a face from a photo was not let go: {error}")
                    }
                }
                who.photo_seen.retain(|(seen, _)| seen != &name);
            }
        }
        // What the voice service asks: one line. Remembering is answered
        // once the prints are taken.
        if let Some(who) = who.as_mut() {
            // This turn's asks: the bus's calls first (#10152), each taken
            // and checked as a socket line is (`services::who_call`), then
            // the socket's connections.
            let mut asks: Vec<(Option<Ask>, Option<pai_eyes::who_callers::Asker>, WhoReply)> =
                Vec::new();
            for _ in 0..MOST_WHO_CALLS {
                let Some(service) = who.service.as_mut() else {
                    break;
                };
                let Ok(Some(call)) = service.recv(Duration::ZERO) else {
                    break;
                };
                match pai_eyes::services::who_call(
                    call,
                    pai_uid,
                    pai_msgs::kit::on,
                    &mut who.refusals,
                ) {
                    pai_eyes::services::WhoCall::Answer(call, value) => {
                        answer_to(&mut who.service, WhoReply::Bus(Box::new(call)), value)
                    }
                    pai_eyes::services::WhoCall::Ask(ask, asker, call) => {
                        asks.push((ask, asker, WhoReply::Bus(Box::new(call))))
                    }
                }
            }
            // The waits on `eyes/known`, each taken and checked as a call on
            // `eyes/who` is; anything but a wait there is not understood.
            for _ in 0..MOST_WHO_CALLS {
                let Some(known) = who.known_service.as_mut() else {
                    break;
                };
                let Ok(Some(call)) = known.recv(Duration::ZERO) else {
                    break;
                };
                match pai_eyes::services::who_call(
                    call,
                    pai_uid,
                    pai_msgs::kit::on,
                    &mut who.refusals,
                ) {
                    pai_eyes::services::WhoCall::Answer(call, value) => {
                        answer_to(&mut who.known_service, WhoReply::Bus(Box::new(call)), value)
                    }
                    pai_eyes::services::WhoCall::Ask(Some(Ask::KnownWait(after)), asker, call) => {
                        wait_known(who, after, asker, call)
                    }
                    pai_eyes::services::WhoCall::Ask(_, _, call) => answer_to(
                        &mut who.known_service,
                        WhoReply::Bus(Box::new(call)),
                        serde_json::json!({"error": "not_understood"}),
                    ),
                }
            }
            for _ in 0..4 {
                // Each connection read and, a legacy line, checked against
                // its caller as it is taken (`accept_who`).
                let Some((mut stream, caller, asked)) =
                    accept_who_on_lamp(&who.listener, pai_uid, &mut who.refusals)
                else {
                    break;
                };
                let (ask, asker) = match asked {
                    WhoAsked::Answered => continue,
                    // The bus's wait is the bus's alone: a connection is not
                    // kept for it.
                    WhoAsked::Legacy(Some(Ask::KnownWait(_)), _) => {
                        answer(&mut stream, serde_json::json!({"error": "not_understood"}));
                        continue;
                    }
                    WhoAsked::Legacy(ask, asker) => (ask, asker),
                    // The caller named at accept: one `SO_PEERCRED` a
                    // request.
                    WhoAsked::V2(request) => {
                        if !pai_ipc::caller::is_unit_as(
                            caller.as_ref(),
                            Some(0),
                            "pai-voice.service",
                        ) {
                            answer_required(
                                &mut stream,
                                pai_eyes::required_face::runtime::unavailable_request(
                                    &request,
                                    pai_msgs::required_face::Unavailable::Authority,
                                ),
                            );
                            continue;
                        }
                        answer_required(
                            &mut stream,
                            pai_eyes::required_face::runtime::unavailable_request(
                                &request,
                                pai_msgs::required_face::Unavailable::Disabled,
                            ),
                        );
                        continue;
                    }
                };
                asks.push((ask, asker, WhoReply::Socket(stream)));
            }
            for (ask, asker, to) in asks {
                let reply = match ask {
                    // A subscription (#10152): kept on its own, sent the
                    // answer at once and each change after; past the bound,
                    // busy. It takes this accept and none after.
                    Some(Ask::KnownSubscribe) => {
                        let WhoReply::Socket(mut stream) = to else {
                            answer_to(
                                &mut who.service,
                                to,
                                serde_json::json!({"error": "not_understood"}),
                            );
                            continue;
                        };
                        use pai_eyes::{known_now::Of, who_callers::Asker};
                        // Each caller within its own share, so none takes
                        // the voice's room.
                        let of = match asker {
                            Some(Asker::Voice) => Of::Voice,
                            Some(Asker::Skills) => Of::Skills,
                            Some(Asker::ByHand) => Of::ByHand,
                            _ => {
                                answer(&mut stream, serde_json::json!({"error": "authority"}));
                                continue;
                            }
                        };
                        let _ = stream.set_nonblocking(true);
                        if let Err(mut refused) =
                            who.subscribers
                                .add(stream, of, &who.known_now, Instant::now())
                        {
                            let _ = refused.set_nonblocking(false);
                            answer(&mut refused, serde_json::json!({"error": "busy"}));
                        }
                        continue;
                    }
                    // The bus's match only while the camera is permitted, as
                    // its answer always was.
                    Some(Ask::Who) => match &to {
                        WhoReply::Bus(_) => pai_eyes::services::identity_permitted(
                            who.known.as_ref(),
                            permit.holds(),
                            KNOWN_FOR,
                        ),
                        WhoReply::Socket(_) => {
                            pai_eyes::services::identity(who.known.as_ref(), KNOWN_FOR)
                        }
                    },
                    // The waits are `eyes/known`'s alone (#10152).
                    Some(Ask::KnownWait(_)) => serde_json::json!({"error": "not_understood"}),
                    Some(Ask::List) => serde_json::json!({"people": who.people.names()}),
                    // The one known at the lamp (#10152): the voice's in
                    // full, the skills' the name and its id alone.
                    Some(Ask::Known) => {
                        known_reply(&who.known_now, pai_eyes::who_callers::known_in_full(asker))
                    }
                    // A yes to being named, as the names are now: a yes or
                    // no, never a name (#2562, #10152).
                    Some(Ask::TellableCheck(named)) => {
                        serde_json::json!({"tellable": who.known_now.tellable_check(&named)})
                    }
                    // Only pai-cloud's ask, for the owner's page that sent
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
                        // rename (#2176): only with PAI_MEMORY_STABLE_ID=on.
                        let id = who.people.id_of(&name);
                        let forgot = who.people.forget(&name).map_err(|error| error.to_string());
                        // Whether memory's by-name id for the name is nobody
                        // else's now: a person renamed from it keeps it, and
                        // the app's remove then leaves it (#2330).
                        let name_id_free = who.people.name_id_free(&name);
                        match let_go.and_then(|let_go| {
                            forgot.map(|forgot| pai_eyes::who::Forgot {
                                forgot: forgot.forgot || let_go,
                                ..forgot
                            })
                        }) {
                            // Set-aside files it could not search: said, with the
                            // forget waiting for them (#1586).
                            Ok(pai_eyes::who::Forgot { forgot, unsearched }) if unsearched > 0 => {
                                eprintln!(
                                    "pai-eyes: asked to forget a face; forgotten: {forgot}; {unsearched} set-aside files could not be searched, and the forget waits for them"
                                );
                                who.known = None;
                                who.held.let_go();
                                // Who is known goes with them now, fresh or held
                                // unsure, for the next ask and every subscriber at
                                // this turn, with no camera frame needed (Reviewer
                                // 3's HOLD on #10686).
                                who.known_now.keep(None, None, None);
                                let mut answer = serde_json::json!({"forgot": forgot, "unsearched": unsearched, "name_id_free": name_id_free});
                                if let Some(id) = id {
                                    answer["id"] = id.into();
                                }
                                answer
                            }
                            Ok(pai_eyes::who::Forgot { forgot, .. }) => {
                                eprintln!("pai-eyes: asked to forget a face; forgotten: {forgot}");
                                who.known = None;
                                who.held.let_go();
                                who.known_now.keep(None, None, None);
                                let mut answer = serde_json::json!({"forgot": forgot, "name_id_free": name_id_free});
                                if let Some(id) = id {
                                    answer["id"] = id.into();
                                }
                                answer
                            }
                            Err(error) => {
                                eprintln!("pai-eyes: could not forget a face: {error}");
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
                                let _ = pai_eyes::photo::take(dir, &file);
                                serde_json::json!({"error": "not_a_name"})
                            }
                            (Some(dir), Some(_)) if pai_eyes::photo::ready(dir).is_err() => {
                                eprintln!(
                                    "pai-eyes: did not add a face from a photo: the photo folder isn't ready"
                                );
                                serde_json::json!({"error": "photos_off"})
                            }
                            (Some(dir), Some(name)) => {
                                eprintln!("pai-eyes: asked to add a face from a photo");
                                match pai_eyes::photo::take(dir, &file).and_then(|bytes| {
                                    pai_eyes::photo::print_of(&bytes, &detector, &who.recogniser)
                                }) {
                                    Err(why) => {
                                        eprintln!(
                                            "pai-eyes: did not add a face from a photo: {}",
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
                                                "pai-eyes: did not add a face from a photo: it is known by another name"
                                            );
                                            serde_json::json!({"error": "known_as", "known_as": known})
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
                                                        "pai-eyes: added a face from a photo, unconfirmed until its person says yes"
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
                        Some(unconfirmed) => pai_eyes::photo::here_answer(
                            unconfirmed,
                            who.photo_here
                                .as_ref()
                                .map(|(name, at)| (name.as_str(), at.elapsed())),
                            KNOWN_FOR,
                        ),
                    },
                    // Taken only for the face at the lamp now (the reviewer on
                    // #1968, 22:28): never for a face elsewhere.
                    Some(Ask::PhotoAsked(name)) => {
                        let here = pai_eyes::photo::is_here(
                            who.photo_here
                                .as_ref()
                                .map(|(n, at)| (n.as_str(), at.elapsed())),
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
                                    who.photo_seen.push((name, pai_ipc::monotonic_us()));
                                }
                                serde_json::json!({"asked": asked})
                            }
                        }
                    }
                    // Only a face here that has been asked can confirm.
                    Some(Ask::PhotoYes(name)) => {
                        let here = pai_eyes::photo::is_here(
                            who.photo_here
                                .as_ref()
                                .map(|(n, at)| (n.as_str(), at.elapsed())),
                            &name,
                            KNOWN_FOR,
                        );
                        match who.unconfirmed.as_mut() {
                            None => serde_json::json!({"error": "photos_off"}),
                            Some(_) if !here => serde_json::json!({"error": "not_here"}),
                            Some(unconfirmed) if !unconfirmed.was_asked(&name) => {
                                serde_json::json!({"error": "not_asked"})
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
                                        "pai-eyes: a face from a photo was let go: its person said no"
                                    );
                                    who.photo_here = None;
                                    who.photo_seen.retain(|(seen, _)| seen != &name);
                                }
                                serde_json::json!({"let_go": gone})
                            }
                            Err(error) => {
                                eprintln!("pai-eyes: a face from a photo was not let go: {error}");
                                serde_json::json!({"error": "storage"})
                            }
                        },
                    },
                    Some(Ask::Remember(_) | Ask::RememberOne { .. }) if who.taking.is_some() => {
                        serde_json::json!({"error": "busy"})
                    }
                    Some(Ask::Remember(_) | Ask::RememberOne { .. }) if port.is_none() => {
                        serde_json::json!({"error": "eyes_shut"})
                    }
                    Some(Ask::Remember(name)) => match plain_name(&name) {
                        Some(name) => {
                            eprintln!("pai-eyes: asked to remember a face");
                            who.taking = Some((Taking::new(name, pai_ipc::monotonic_us()), to));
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
                                "pai-eyes: asked to remember a face, one name for it{}",
                                if replace { ", in place of another" } else { "" }
                            );
                            let mut taking = Taking::new(name, pai_ipc::monotonic_us());
                            taking.one_face = Some(replace);
                            taking.apart = apart;
                            taking.known_only = known_only;
                            who.taking = Some((taking, to));
                            continue;
                        }
                        None => serde_json::json!({"error": "not_a_name"}),
                    },
                    // Visitor naming permission (#1997): a yes only from the known
                    // face at the lamp now, so nothing elsewhere can say yes for
                    // someone; a no at any time, since it only narrows.
                    Some(Ask::VisitsYes(name))
                        if !pai_eyes::photo::is_here(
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
                answer_to(&mut who.service, to, reply);
                // After a yes, a no, a forget or a rename: the names as they are.
                let tellable = who.people.tellable();
                who.known_now.keep_tellable(&tellable);
            }
            // A request may have changed who is known or the names: sent now.
            push_known(who);
            // No call is answered again from a kept answer: who is known may
            // have changed since (#10152). The waits and a remembering stay.
            for service in [who.service.as_mut(), who.known_service.as_mut()]
                .into_iter()
                .flatten()
            {
                service.forget_kept();
            }
            // How many were refused for their caller, once a minute while any were.
            if who.refusals_said.elapsed() >= Duration::from_secs(60) {
                who.refusals_said = Instant::now();
                if let Some(said) = who.refusals.take_minute() {
                    eprintln!("{said}");
                }
                // The bus's waits refused for want of room, when any were.
                let refused = who.waiters.refused();
                if refused != who.waiters_said {
                    who.waiters_said = refused;
                    eprintln!(
                        "pai-eyes: eyes/known: {} known waits; since the eyes started {refused} refused (busy)",
                        who.waiters.len()
                    );
                }
                // And the known subscribers, when any were dropped or refused.
                let counts = who.subscribers.dropped_and_refused();
                if counts != who.subscribers_said {
                    who.subscribers_said = counts;
                    eprintln!(
                        "pai-eyes: who socket: {} known subscribers; since the eyes started {} dropped (a write that could not be made whole) and {} refused (busy)",
                        who.subscribers.len(),
                        counts.0,
                        counts.1
                    );
                }
            }
            // Remembering ends with enough prints, or without them in time.
            if let Some((mut taking, to)) = who.taking.take() {
                if let Some(prints) = taking.taken() {
                    let now_unix_s = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |since| since.as_secs());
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
                    pai_eyes::who::after_remembering(&mut who.looked_for, kept.is_ok());
                    let reply = kept_reply(kept, who.visits, who.people.names().len());
                    answer_to(&mut who.service, to, reply);
                    let tellable = who.people.tellable();
                    who.known_now.keep_tellable(&tellable);
                } else if let Some(why) = taking.given_up(pai_ipc::monotonic_us()) {
                    eprintln!("pai-eyes: did not remember a face: {}", why.code());
                    answer_to(
                        &mut who.service,
                        to,
                        serde_json::json!({"error": why.code()}),
                    );
                } else if port.is_none() {
                    answer_to(
                        &mut who.service,
                        to,
                        serde_json::json!({"error": "eyes_shut"}),
                    );
                } else {
                    who.taking = Some((taking, to));
                }
            }
        }
        for close in permit.receipts_asked() {
            receipt.asked(close);
        }
        if !permit.holds() {
            if let Some(mut open) = port.take() {
                receipt.stopped(open.stop(budget(STOP)));
                eprintln!("pai-eyes: camera closed: not permitted");
                tell(Seen { face: None });
            }
            // With the hold on (`PAI_FACE_KNOWN_HOLD`),
            // the camera closed lets the one known go at once: nothing is
            // held while it cannot see.
            if let Some(who) = who.as_mut().filter(|who| who.held.on())
                && who.known.take().is_some()
            {
                who.held.let_go();
                who.known_now.keep(None, None, None);
                push_known(who);
            }
            camera = pai_eyes::bus_out::Camera::Closed;
            // Light-ASD's read keeps nothing of a closed camera.
            if let Some(asd) = asd.as_ref() {
                asd.clear();
            }
            asd_faces.clear();
            asd_fresh = false;
            // Nor does the friend: the sitting ends with the camera.
            friend.clear();
            // After the stop has returned, never before (#1802).
            if let Some(closed) = receipt.due(port.is_none()) {
                eprintln!(
                    "pai-eyes: camera closed for the voice's asked close; released: {}",
                    closed.released
                );
                if let Some(bus) = bus_out.as_mut() {
                    bus.camera_closed(closed, pai_ipc::monotonic_us());
                }
            }
            // Nor does the activity read (#10529): its embeddings go with
            // the camera, as Light-ASD's crops do, and so do the call cue's
            // 20 s of looks.
            if let Some(doing) = doing_now.as_mut() {
                doing.window.forget();
                if let Some(cue) = doing.cue.as_mut() {
                    cue.forget();
                }
            }
            if let Some(image) = camera_image.as_mut() {
                image.closed();
            }
            // The next open's first look is plain, and says its light at once.
            dark_looks.lift.reset();
            if let Some(light) = light_out.as_mut() {
                light.closed();
            }
            if let Some(bus) = bus_out.as_mut() {
                bus.activity_forget_prints();
            }
            // A look held for the activity run before the close is not the
            // next open's first look.
            activity_held.forget();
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
            let (mut opening, reset): (Box<dyn CameraPort>, _) = if let Some(usb) = &arguments.usb {
                // The node and port: as given, or the one camera with the ids,
                // at --usb's port when it names one (#3504) or else on any port,
                // found now, since a reset or a replug may move it (#2190).
                let (device, usb_port) = match &arguments.device {
                    Some(device) => (device.clone(), usb.topology.clone()),
                    None => {
                        match pai_camera::linux::find_camera(usb.vendor, usb.product, &usb.topology)
                        {
                            Ok(Ok(found)) => found,
                            other => {
                                let why = match &other {
                                    Ok(Err(pai_camera::linux::NotFound::None))
                                        if usb.topology.is_empty() =>
                                    {
                                        "no camera with those ids".to_owned()
                                    }
                                    Ok(Err(pai_camera::linux::NotFound::None)) => {
                                        format!("no camera with those ids at port {}", usb.topology)
                                    }
                                    Ok(Err(pai_camera::linux::NotFound::Several(ports)))
                                        if !usb.topology.is_empty() =>
                                    {
                                        format!(
                                            "{} capture nodes with those ids at port {}",
                                            ports.len(),
                                            usb.topology
                                        )
                                    }
                                    Ok(Err(pai_camera::linux::NotFound::Several(ports))) => {
                                        format!(
                                            "{} cameras with those ids, on {}: name one's port in --usb",
                                            ports.len(),
                                            ports.join(", ")
                                        )
                                    }
                                    Err(error) => {
                                        format!("the cameras could not be listed: {error:?}")
                                    }
                                    Ok(Ok(_)) => unreachable!(),
                                };
                                if not_found.as_deref() != Some(why.as_str()) {
                                    eprintln!(
                                        "pai-eyes: camera {:04x}:{:04x} not opened: {why}",
                                        usb.vendor, usb.product
                                    );
                                    not_found = Some(why);
                                }
                                camera = pai_eyes::bus_out::Camera::NotOpening;
                                retry_at = Instant::now() + RETRY;
                                // Gone from its port's capture nodes but found
                                // there before (a probe that failed after a reset):
                                // a failed open at that port, so a stuck camera
                                // without a node is reset too (the reviewer's P3 on
                                // #2215). `reset_usb` checks the ids there.
                                if let (Ok(Err(pai_camera::linux::NotFound::None)), Some(at)) =
                                    (&other, found_on.as_deref())
                                {
                                    let failed = reopen.failed(permit.holds());
                                    if failed.reset {
                                        reset_camera(usb, at, &mut reopen);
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
                        }
                    }
                };
                if not_found.take().is_some() || found_on.as_deref() != Some(usb_port.as_str()) {
                    if arguments.device.is_none() {
                        eprintln!(
                            "pai-eyes: camera found at {} on port {usb_port}",
                            device.display()
                        );
                    }
                    found_on = Some(usb_port.clone());
                }
                let config = LinuxConfig::new(
                    device,
                    arguments.lock_directory.clone(),
                    source,
                    UsbIdentity {
                        vendor: usb.vendor,
                        product: usb.product,
                        topology: usb_port.clone(),
                        serial: None,
                        interface_number: 0,
                        capture_index: 0,
                    },
                )
                .map_err(|error| format!("camera configuration: {error:?}"))?;
                (Box::new(LinuxPort::new(config)), Some((usb, usb_port)))
            } else {
                (Box::new(pai_camera::rpicam::RpicamPort::new(source)), None)
            };
            epoch += 1;
            // The eyes' own size, whoever reads the frames: every other
            // program takes them from camera/image (#10152).
            let (width, height) = opened_at(arguments.full_look, failures);
            let opening_at = Instant::now();
            let started = opening.start(
                CaptureConfig {
                    source,
                    width,
                    height,
                    // UVC negotiates the stream rate. CSI requests 15 fps
                    // but its MJPEG pipe carries no actual frame interval.
                    interval: if arguments.usb.is_some() {
                        Some(
                            FrameInterval::new(1, pai_eyes::CAMERA_FPS)
                                .map_err(|error| format!("{error:?}"))?,
                        )
                    } else {
                        None
                    },
                    max_frame_bytes: MAX_FRAME_BYTES,
                    buffers: pai_eyes::CAMERA_BUFFERS,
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
            let took_ms = opening_at.elapsed().as_millis();
            match started {
                Ok(mode) => {
                    // The open may outlast the permission, or it may be taken
                    // back meanwhile: then no frame is read and it closes now.
                    let Some(opening) = permit.opened(opening, |mut opening| {
                        receipt.stopped(opening.stop(budget(STOP)));
                    }) else {
                        eprintln!(
                            "pai-eyes: camera closed: not permitted after opening in {took_ms} ms"
                        );
                        continue;
                    };
                    eprintln!(
                        "pai-eyes: camera open, {} by {}, in {took_ms} ms",
                        mode.width, mode.height
                    );
                    failures = 0;
                    if let Some(failed) = reopen.opened() {
                        eprintln!(
                            "pai-eyes: camera open again after {failed} opens in a row that did not"
                        );
                    }
                    if let Some(full) = arguments.full_look {
                        upgrade.opened((mode.width, mode.height) == full, pai_ipc::monotonic_us());
                    }
                    // The pace's interval is the mode's own (`pace`).
                    pace.opened(mode.interval.map(|interval| {
                        Duration::from_secs_f64(
                            f64::from(interval.numerator()) / f64::from(interval.denominator()),
                        )
                    }));
                    port = Some(opening);
                    camera = pai_eyes::bus_out::Camera::Open;
                    // Open with seeing permitted: the read's ring takes the
                    // eyes' own MFCCs again, until the next close clears it.
                    if let Some(asd) = asd.as_ref() {
                        asd.seeing();
                    }
                    reported_at = Instant::now();
                }
                Err(error) => {
                    eprintln!(
                        "pai-eyes: camera did not open: {error:?} {:?} after {took_ms} ms",
                        opening.fault()
                    );
                    receipt.stopped(opening.stop(budget(STOP)));
                    camera = pai_eyes::bus_out::Camera::NotOpening;
                    // The full size first, then the two in turn.
                    failures = failures.saturating_add(1);
                    let failed = reopen.failed(permit.holds());
                    if failed.stuck {
                        eprintln!(
                            "pai-eyes: camera did not open {} times in a row, the last {error:?}: the device seems stuck (minutes, or until a reboot); tried again every {} s now",
                            failed.failed,
                            pai_eyes::reopen::RETRY_STUCK.as_secs()
                        );
                    }
                    if failed.reset
                        && let Some((usb, usb_port)) = reset
                    {
                        // Closed above; nothing of ours holds the device.
                        reset_camera(usb, &usb_port, &mut reopen);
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
        if let Some(open) = port.as_mut() {
            loop {
                let asked_us = pai_ipc::monotonic_us();
                let image_before = camera_image.as_ref().and_then(|_| permit.held());
                // With PAI_EYES_CAMERA_READ_RT: raised before the read's
                // budget begins, back to the ordinary policy as it returns
                // or unwinds (read_rt::Raised).
                let read = read_rt.around(|| open.try_frame(&mut frame, budget(READ_BUDGET_US)));
                match read {
                    Ok(Some(got)) => {
                        // For the camera stream: the permission's hold this
                        // frame was read under, the same on both sides of its
                        // dequeue; none without the stream, or across a change.
                        let image_hold = frame_dequeue_hold(image_before, permit.held());
                        frames += 1;
                        let newest = got.bytes_used.min(frame.len());
                        latest = Some(newest);
                        latest_us = pai_eyes::photo::frame_us(got.timestamp);
                        pace.framed(latest_us, pai_ipc::monotonic_us());
                        if latest_us > 0 && read_after_us.len() < 4_096 {
                            read_after_us.push(pai_ipc::monotonic_us().saturating_sub(latest_us));
                        }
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
                        // PAI_EYES_SPEAKING_ASD: every frame while a line
                        // is heard, with one or two near faces, to the read;
                        // never a wait (a frame it has no room for is dropped).
                        if let Some(asd) = asd.as_ref()
                            && !asd_faces.is_empty()
                            && asd_faces.len() <= pai_eyes::asd::MOST_FACES
                        {
                            let at_us = if latest_us > 0 {
                                latest_us
                            } else {
                                pai_ipc::monotonic_us()
                            };
                            // With SPAN, every frame of a near face, so a line's
                            // first second has crops before it and the veto can
                            // read it at once (a read without the voice's sound
                            // asks pai-npu nothing).
                            if span_on || heard.hears(at_us) {
                                let fresh = std::mem::take(&mut asd_fresh);
                                // The line this frame is in, as the looks'
                                // SPAN reads it (`own_speech::feed_heard`): the
                                // read decodes frames and reads seconds only
                                // for one (`asd::Cropper::lazy`). Without SPAN
                                // the frame comes only while a line is heard,
                                // and every second is read, as before.
                                let line = if span_on {
                                    match own_speech.as_ref() {
                                        Some(own) => own.span_at(at_us),
                                        None => heard.span(at_us),
                                    }
                                } else {
                                    Some(0)
                                };
                                let offered = asd.offer(pai_eyes::asd::Job {
                                    at_us,
                                    jpeg: frame[..newest].to_vec(),
                                    faces: asd_faces.clone(),
                                    look: fresh,
                                    look_us: asd_look_us,
                                    generation: asd.generation(),
                                    line,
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
                        failed = Some((error, pai_ipc::monotonic_us().saturating_sub(asked_us)));
                        break;
                    }
                }
            }
        }
        if let Some((error, took_us)) = failed {
            eprintln!(
                "pai-eyes: camera failed: {error:?}; closing it (diagnostic: {:?}, the read {took_us} us)",
                port.as_ref().map(|open| open.fault())
            );
            camera = pai_eyes::bus_out::Camera::Failed;
            if let Some(mut open) = port.take() {
                receipt.stopped(open.stop(budget(STOP)));
            }
            // Light-ASD's read keeps nothing of a closed camera.
            if let Some(asd) = asd.as_ref() {
                asd.clear();
            }
            asd_faces.clear();
            asd_fresh = false;
            // Nor does the friend: the sitting ends with the camera.
            friend.clear();
            tell(Seen { face: None });
            // Nor does the activity read (#10529): its embeddings go with
            // the camera, as Light-ASD's crops do, and so do the call cue's
            // 20 s of looks.
            if let Some(doing) = doing_now.as_mut() {
                doing.window.forget();
                if let Some(cue) = doing.cue.as_mut() {
                    cue.forget();
                }
            }
            if let Some(image) = camera_image.as_mut() {
                image.closed();
            }
            // The next open's first look is plain, and says its light at once.
            dark_looks.lift.reset();
            if let Some(light) = light_out.as_mut() {
                light.closed();
            }
            if let Some(bus) = bus_out.as_mut() {
                bus.activity_forget_prints();
            }
            // A look held for the activity run before the close is not the
            // next open's first look.
            activity_held.forget();
            if let Some(presence) = presence.as_mut() {
                presence.gone();
            }
            latest = None;
            retry_at = Instant::now() + RETRY;
            continue;
        }
        // With PAI_EYES_SPEAKING_STEADY, the body's newest joint reading,
        // read at most every 40 ms (half its period, not each ~5 ms pass), so
        // a look finds the one nearest its frame's capture.
        if let Some(bus) = steady_bus.as_ref()
            && joint_history.read_due(pai_ipc::monotonic_us())
            && let Some(message) = bus.latest(pai_msgs::JointState::TOPIC).ok().flatten()
            && let Ok(joints) = message.parse::<pai_msgs::JointState>()
        {
            joint_history.push(&joints, message.header.at_unix_ms, message.expired);
        }
        // Streaming at the working size for want of the full one: try the
        // full size again once nobody is in view and no look waits. A look
        // from `camera/image` waits while the voice listens on it, and only
        // then (read only when the rest is due).
        if arguments.full_look.is_some()
            && upgrade.due(
                pai_ipc::monotonic_us(),
                face_at.is_some_and(|at| at.elapsed() < FOLLOW_FOR),
            )
            && !listeners_bus
                .as_ref()
                .and_then(|bus| bus.subscribers(pai_msgs::ImageRef::TOPIC).ok())
                .is_some_and(|listeners| pai_eyes::full_look::look_listens(&listeners))
            && let Some(mut open) = port.take()
        {
            let tries = upgrade.tried();
            eprintln!(
                "pai-eyes: closing the camera to try the full size again (try {tries}); at the working size if it does not open"
            );
            // Stopped with the STOP budget, as every close is (#921): the
            // budget is checked around the driver's blocking calls, so a
            // stuck ioctl or a failed STREAMOFF can still hold the buffers
            // (docs/camera-runtime.md). The reopen at the full size comes
            // next, through the same `permit.opened` as any open.
            receipt.stopped(open.stop(budget(STOP)));
            camera = pai_eyes::bus_out::Camera::Closed;
            // Light-ASD's read keeps nothing of a closed camera.
            if let Some(asd) = asd.as_ref() {
                asd.clear();
            }
            asd_faces.clear();
            asd_fresh = false;
            // Nor does the friend: the sitting ends with the camera.
            friend.clear();
            // Nor does the activity read (#10529): its embeddings go with
            // the camera, as Light-ASD's crops do, and so do the call cue's
            // 20 s of looks.
            if let Some(doing) = doing_now.as_mut() {
                doing.window.forget();
                if let Some(cue) = doing.cue.as_mut() {
                    cue.forget();
                }
            }
            if let Some(image) = camera_image.as_mut() {
                image.closed();
            }
            // The next open's first look is plain, and says its light at once.
            dark_looks.lift.reset();
            if let Some(light) = light_out.as_mut() {
                light.closed();
            }
            if let Some(bus) = bus_out.as_mut() {
                bus.activity_forget_prints();
            }
            // A look held for the activity run before the close is not the
            // next open's first look.
            activity_held.forget();
            latest = None;
            // One try at the full size, then the two in turn.
            failures = pai_eyes::full_look::FULL_FIRST - 1;
            retry_at = Instant::now();
            continue;
        }
        // Four looks a second with a face, or while a computer wants a hand
        // followed (pai-control lets a hand go after a second unheard).
        let every = if face_at.is_some_and(|at| at.elapsed() < FOLLOW_FOR)
            || hands_look.as_ref().is_some_and(|hands| hands.wants_hand())
        {
            LOOK_EVERY
        } else {
            GLANCE_EVERY
        };
        // PAI_EYES_ASD_LOOK_WAITS: while pai-npu reads for Light-ASD, a due
        // look waits (frames keep being read), up to `npu::ASD_LOOK_WAIT` past due.
        let look_waits_now = pai_eyes::npu::asd_look_waits(asd_look_waits, next_look.as_ref());
        if asd_look_waits && !look_waits_now && !asd_look_waits_aside_said {
            asd_look_waits_aside_said = true;
            eprintln!(
                "pai-eyes: PAI_EYES_ASD_LOOK_WAITS=on while pai-npu runs looks first: a due look no longer waits for Light-ASD's read, as pai-npu holds that read for the look"
            );
        }
        // A due look held (`npu::look_hold`): for Light-ASD's read with
        // PAI_EYES_ASD_LOOK_WAITS, or for the activity read's run while the
        // looks go to the NPU (`on`, the faces breaker closed).
        let gate_now = Instant::now();
        let hold = if latest.is_some() && looked_at.elapsed() >= every {
            pai_eyes::npu::look_hold(pai_eyes::npu::LookGate {
                past_due: looked_at.elapsed().saturating_sub(every),
                asd_waits: look_waits_now,
                asd_asking: asd.as_ref().is_some_and(|asd| asd.asking()),
                activity_for: activity_run.in_flight_for(gate_now),
                looks_on_npu: npu.as_ref().is_some_and(|npu| npu.looks_on_npu(gate_now)),
            })
        } else {
            pai_eyes::npu::Hold::None
        };
        match hold {
            pai_eyes::npu::Hold::Asd => asd_look_waited += 1,
            pai_eyes::npu::Hold::Activity => {
                activity_held.held(looked_at.elapsed().saturating_sub(every));
            }
            pai_eyes::npu::Hold::None => {}
        }
        if let Some(used) = latest
            && looked_at.elapsed() >= every
            && hold == pai_eyes::npu::Hold::None
            && pai_eyes::npu::may_look(next_look.as_ref(), Instant::now())
        {
            latest = None;
            let frame_us = latest_us;
            // With --record on, this look's frame as the camera made it, and
            // a line of what this look made of it, finished after the look.
            let mut look_record = recorder.as_mut().and_then(|recorder| {
                recorder.begin(frame_us, pai_eyes::full_look::unix_ms(), &frame[..used])
            });
            // With PAI_EYES_SPEAKING_STEADY, whether the head moved at this
            // frame, judged before the look's slow work from the joint
            // reading nearest the frame's capture (on the bus's wall clock),
            // not the judging: none within FRESH_MS of it is unknown. With
            // the frame's age at the look, for the mouth diagnostic.
            let head_at_frame = steady_bus.as_ref().map(|_| {
                let now_us = pai_ipc::monotonic_us();
                let captured_us = if frame_us > 0 { frame_us } else { now_us };
                let age_ms = now_us.saturating_sub(captured_us) / 1_000;
                let frame_unix_ms = pai_eyes::full_look::unix_ms().saturating_sub(age_ms);
                (joint_history.head_moved_at(frame_unix_ms), age_ms)
            });
            // Held to the cadence: a look begun within one of the old turns
            // of its due time counts from that time, so a turn's own work
            // never pushes the looks later (`pace`; four a second while
            // following, not 3.95 to 3.98). A look that waited longer (for
            // Light-ASD's read) counts from now.
            let look_began = Instant::now();
            activity_held.began();
            looked_at = pai_eyes::pace::look_start(looked_at, every, look_began);
            // Keep the full frame for the known hold and,
            // with `PAI_EYES_MOUTH_FULL_LOOK=on`, `--full-look` and
            // `--mouth-model`, for the mouths' mesh
            // (`mesh::crop_full`): a seated face's eyes are about 20 of the
            // picture's pixels apart, too few for the mesh to be judged on.
            // The picture is shrunk from that same decode, so keeping it
            // costs no second decode.
            let full_crop = who.as_ref().is_some_and(|who| who.held.on());
            let full_mouth = mouth_full_look && arguments.full_look.is_some() && mesh.is_some();
            // The gaze's crop and the hands are cut from the frame at its own
            // size, which the picture is shrunk from: keeping it costs no
            // second decode.
            let gaze_on = gaze_worker.is_some();
            let (decoded, full_frame) = if gaze_on || hands_look.is_some() {
                // libjpeg-turbo's whole frame (zune-jpeg's where it refuses
                // one, counted), shared with the gaze's thread, never copied.
                match pai_eyes::look_decode::whole(&frame[..used]) {
                    Ok((picture, full, turbo)) => {
                        wholes_decoded += u32::from(!turbo);
                        (Ok(picture), Some(std::sync::Arc::new(full)))
                    }
                    Err(error) => (Err(error), None),
                }
            } else {
                let decoded =
                    pai_eyes::look_decode::picture(&frame[..used]).map(|(picture, scaled)| {
                        wholes_decoded += u32::from(!scaled);
                        picture
                    });
                (decoded, None)
            };
            let mut pixels = pai_eyes::look_decode::LookPixels::new(&frame[..used]);
            // The body in view: this look's own picture (no second decode),
            // at most one each 100 ms while someone is at the lamp (a sure
            // body holds that, `away::Away::body_run`), handed to its thread,
            // never a wait.
            if let (Some(bodies), Ok(picture)) = (bodies.as_mut(), &decoded) {
                let now_us = pai_ipc::monotonic_us();
                let at_us = if frame_us > 0 { frame_us } else { now_us };
                let someone = bus_out.as_ref().is_some_and(|bus| bus.someone(now_us));
                let now_unix_us = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |since| since.as_micros() as u64);
                bodies.offer(
                    someone,
                    at_us,
                    pai_eyes::camera_image::stamp(at_us, now_us, now_unix_us),
                    picture,
                );
            }
            // Set when this look sends nothing (an answer's held face is gone).
            let mut quiet = false;
            // Set when this look was passed over in the dark (`dark::Looked`).
            let mut passed_over = false;
            // The largest face for the gaze's thread, once the look is told:
            // its passing id, the look's time and its box.
            let mut gaze_offer: Option<(u32, u64, pai_eyes::faces::Face)> = None;
            // This look's faces and its near face's index, for the hands.
            let mut hand_faces: Option<(Vec<pai_eyes::faces::Face>, Option<usize>)> = None;
            let found = decoded.and_then(|picture| {
                // With `,asd`: the next look due at this cadence, or at
                // four a second if slower (nobody followed: someone
                // arriving is looked at as soon as before). A quicker
                // one decided after this look begins from the next.
                if let Some(next) = next_look.as_ref() {
                    next.looking(
                        looked_at,
                        pai_eyes::npu::next_due_in(every, LOOK_EVERY),
                    );
                }
                // A dark picture (`dark.rs`): its light said on eyes/light,
                // and after a look that found no face in it, the next made
                // from it lifted, while that finds a face. One picture a
                // look, one detector run, as before.
                let light = pai_eyes::dark::luma(&picture);
                // Presence: a body run on a dark picture is no look at the
                // room (`away::Away::lit`).
                if let Some(bus) = bus_out.as_mut() {
                    bus.light(light);
                }
                if let Some(out) = light_out.as_mut() {
                    let now_s = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |since| since.as_secs());
                    let _ = out.looked(pai_ipc::monotonic_us(), now_s, light);
                }
                // A print due (a check, the sitter's print, someone being
                // remembered) waits for a plain look, as a lifted look
                // gives none (`dark::PrintDue`).
                let look_us = pai_ipc::monotonic_us();
                let seen = dark_looks.look(
                    &picture,
                    light,
                    who.as_ref()
                        .map(|who| pai_eyes::dark::Asking {
                            taking: who.taking.is_some(),
                            looked_for: who.looked_for,
                            new_face: &who.new_face,
                            unsure: who.held.unsure(),
                            refound: who.refound,
                            printed: &who.printed_ids,
                        })
                        .as_ref(),
                    bus_out
                        .as_ref()
                        .is_some_and(|bus| bus.activity_print_wanted(look_us)),
                    (Instant::now(), look_us),
                    |looked| match npu.as_mut() {
                        None => detector.find(looked),
                        Some(npu) => npu.find(looked, |picture| detector.find(picture)),
                    },
                );
                let (faces, lifted_look) = match seen {
                    // A plain try for a print that missed while the lift
                    // followed a face is passed over, as a frame not read:
                    // no "no face" for the gaze, no miss for the hold, no
                    // sitter lost (`dark::Looked::PassedOver`).
                    Ok(pai_eyes::dark::Looked::PassedOver) => {
                        quiet = true;
                        passed_over = true;
                        if let Some(record) = look_record.as_mut() {
                            record.passed_over = true;
                        }
                        return Ok(None);
                    }
                    Ok(pai_eyes::dark::Looked::Plain(faces)) => (Ok(faces), false),
                    Ok(pai_eyes::dark::Looked::Lifted(faces)) => (Ok(faces), true),
                    Err(error) => (Err(error), false),
                };
                faces
                    .map(|faces| {
                        // How open the largest face's mouth is (#720), how far apart
                        // its eyes, and how long the mesh took, for the journal and,
                        // with PAI_EYES_SPEAKING=on, for that face's `speaking`.
                        let now_us = pai_ipc::monotonic_us();
                        if let Some(lines) = heard_lines.as_mut() {
                            while let Ok(Some(message)) = lines.recv(Duration::ZERO) {
                                // A voice that restarted lost its line's end.
                                if message.publisher_restarted {
                                    heard.clear();
                                }
                                // When the words were heard, by the voice's monotonic
                                // clock, never later than now: lines that waited while
                                // the camera was closed are as old as they are.
                                if let Ok(line) = message.parse::<pai_msgs::Speech>() {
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
                                if let Ok(mark) = message.parse::<pai_msgs::PersonActivity>() {
                                    heard.activity(
                                        mark.speaking,
                                        mark.request,
                                        message.header.at_us.min(now_us),
                                    );
                                }
                            }
                        }
                        // With PAI_EYES_SPEECH_OWN, the eyes' own spans at the
                        // look's frame are the line; off, nothing changes.
                        pai_eyes::own_speech::feed_heard(
                            own_speech.as_ref(),
                            &mut heard,
                            if frame_us > 0 { frame_us } else { now_us },
                            now_us,
                        );
                        let mut opens = vec![None; faces.len()];
                        // Only the largest face gets a mouth mesh.
                        let heights: Vec<f32> = faces.iter().map(|face| face.height).collect();
                        // Each meshed face's points this look, for a
                        // Blendshape V2 read due on it below.
                        let mut meshed: Vec<(usize, Vec<f32>)> = Vec::new();
                        // The frame at its own size the mouths are cut
                        // from, with `--full-look`, and how many of its
                        // pixels a detector pixel is.
                        let mesh_scale = pixels.mesh_scale(full_mouth);
                        // None from a lifted look: its crop would be the
                        if let Some(mesh) = mesh.as_mut()
                            && let Some(index) = pai_eyes::mesh::face_to_mesh(&heights, lifted_look)
                        {
                            let face = &faces[index];
                            // A face under MESH_LEAST_EYES_PX can be skipped rather than meshed on the CPU.
                            if !npu.as_mut().is_some_and(|npu| npu.skips_mesh(pai_eyes::npu::eye_distance(face), mesh_scale)) {
                                let one = Instant::now();
                                // From the picture itself: a region at the
                                // frame's size every look would cost most of
                                // the decode's saving (look_decode).
                                let open = (if full_mouth {
                                    pixels.mesh_crop(picture.filled, face, true)
                                } else {
                                    pai_eyes::mesh::crop(&picture, face)
                                })
                                    .map(|input| match npu.as_mut() {
                                        // With PAI_EYES_NPU's `,mesh` (#8964): faces
                                        // from MESH_LEAST_EYES_PX on the NPU.
                                        Some(npu) if npu.meshes() => npu.mesh_landmarks(
                                            pai_eyes::npu::eye_distance(face),
                                            input,
                                            |input| mesh.landmarks_of(input),
                                        ),
                                        _ => mesh.landmarks_of(input),
                                    })
                                    .transpose()
                                    .map(|landmarks| {
                                        landmarks.and_then(|landmarks| {
                                            let open = pai_eyes::mesh::mouth_open(&landmarks);
                                            meshed.push((index, landmarks));
                                            open
                                        })
                                    });
                                let last = one.elapsed();
                                let eyes = pai_eyes::speaking::shape(&face.marks)
                                    .map_or(0.0, |shape| shape.1);
                                match open {
                                    Ok(Some(open)) => {
                                        opens[index] = Some(open);
                                        // Up to four a second a face: only when
                                        // asked for, never in the product's journal.
                                        if arguments.mouth_diagnostics {
                                            eprintln!(
                                                "pai-eyes: mouth open {open:.4} eyes {eyes:.0} px ({:.0} px meshed) mesh {} ms",
                                                eyes * mesh_scale,
                                                last.as_millis()
                                            );
                                        }
                                    }
                                    Ok(None) => {}
                                    Err(error) => eprintln!("pai-eyes: mouth not read: {error}"),
                                }
                            }
                        }
                        if let Some(bus) = bus_out.as_mut() {
                            let now = pai_ipc::monotonic_us();
                            bus.set_mesh_scale(mesh_scale);
                            bus.set_line_heard(heard.speech(now_us));
                            bus.set_span(heard.span(now_us));
                            if let Some((moved, age_ms)) = head_at_frame {
                                bus.set_head_moved(moved, age_ms);
                            }
                            // The gazes read beside the looks since the last,
                            // into their faces' votes.
                            if let Some(worker) = gaze_worker.as_ref() {
                                bus.gazed(&worker.reads());
                            }
                            bus.saw(&faces, &opens, picture.filled, now);
                            if gaze_on
                                && let Some(index) = pai_eyes::mesh::largest_face(&heights)
                                && let Some(id) = bus.id_at(index)
                            {
                                gaze_offer = Some((id, now, faces[index]));
                            }
                            if asd.is_some() {
                                // As shares of the frame: the read scales them
                                // by the size each frame decodes at. None from
                                // a lifted look: its crops would be the frames'
                                // own, near black (`asd::faces_to_crop`).
                                asd_fresh = true;
                                asd_look_us = if latest_us > 0 { latest_us } else { now_us };
                                asd_faces =
                                    pai_eyes::asd::faces_to_crop(bus.near_faces(), lifted_look);
                            }
                            // An unprinted check holds the known one only
                            // while their passing id stays in every look,
                            // but for a short run of looks with no face
                            // (`who::Held::looked`, the HOLD on #5546).
                            // Only a near face counts as someone there: a
                            // far or flicker face never ends it (#5546).
                            if let Some(who) = who.as_mut() {
                                let anyone =
                                    pai_eyes::who::any_near(&faces, picture.filled.1.max(1) as f32);
                                who.held.looked(|id| bus.in_view(id), anyone);
                            }
                            if let Some(answered) = answered.as_mut() {
                                answered.looked(now, bus.talking());
                            }
                            // The sitter told from others by face (#1678's
                            // (d)): a print held in memory only.
                            // Never from a lifted look: a lifted crop is
                            // not the face as the prints know it.
                            if !lifted_look
                                && let Some(who) = who.as_ref()
                                && let Some(index) = bus.activity_wants_print(now)
                            {
                                let print = faces
                                    .get(index)
                                    .and_then(|face| pixels.align(picture.filled, &face.marks, false))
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
                            record.lifted = lifted_look;
                            record.saw(&faces, picture.filled, near.map(|(index, _)| index));
                        }
                        // The faces and the near one, for the hands after
                        // the body is told (below).
                        if hands_look.is_some() {
                            hand_faces = Some((faces.clone(), near.map(|(index, _)| index)));
                        }
                        // That face's passing id, while speaking is
                        // judged: whose mouth the known name goes with.
                        let near_id = near.and_then(|(index, _)| {
                            bus_out.as_ref().and_then(|bus| bus.speaking_id(index))
                        });
                        // A newly seen near face while a name is held
                        // under PAI_FACE_STICKY: one print at once, outside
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
                            // PAI_FACE_FOLLOW_NEAR_NEW_ID, PAI_SESSION_PERSON).
                            if let Some((_, (face, _))) = near {
                                who.held.saw_near_at(
                                    Instant::now(),
                                    near_id.as_deref(),
                                    face.x + face.width / 2.0,
                                    face.width,
                                );
                            }
                        }
                        // No print, no remembering and no check from a
                        // lifted look (`dark::look`): a dark face's print is
                        // not the one its person is known by.
                        if !lifted_look
                            && let Some(who) = who.as_mut()
                            && (who.new_face.due(who.looked_for, Instant::now())
                                || pai_eyes::who::recognise_due_near(
                                who.looked_for,
                                who.taking.is_some(),
                                Instant::now(),
                                who.refound,
                                near_id.as_deref(),
                                &who.printed_ids,
                            ) || pai_eyes::who::recognise_due_unsure(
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
                            // (both `PAI_FACE_KNOWN_HOLD` and
                            // `PAI_FACE_REFOUND` on, `who::Held::follow`,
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
                                // With PAI_FACE_FOLLOW_NEAR_NEW_ID: a new id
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
                                        "pai-eyes: a new id in the held face's place, the sitter not standing up: followed (PAI_FACE_FOLLOW_NEAR_NEW_ID)"
                                    );
                                }
                            }
                            let print_began = Instant::now();
                            let npu_prints = npu
                                .as_mut()
                                .and_then(|npu| npu.print.as_mut())
                                .filter(|_| {
                                    pai_eyes::npu::print::may_ask(
                                        who.taking.is_some(),
                                        who.unconfirmed
                                            .as_ref()
                                            .is_some_and(|unconfirmed| !unconfirmed.is_empty()),
                                    )
                                });
                            let print = near
                                .and_then(|(_, (face, _))| {
                                    pixels.align(picture.filled, &face.marks, full_crop)
                                })
                                .and_then(|aligned| match npu_prints {
                                    // With PAI_EYES_NPU's `,print` (#8964): the
                                    // NPU's print for a recognition check, the
                                    // CPU's when any likeness it decides by is
                                    // at a bar, or when it fails.
                                    Some(prints) => prints
                                        .print(
                                            &aligned,
                                            |print| {
                                                pai_eyes::who::decision_likenesses(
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
                            // them is due at once (`PAI_FACE_REFOUND`, #4486).
                            if print.is_some()
                                && let Some(id) = near_id.as_deref()
                            {
                                pai_eyes::who::note_printed(&mut who.printed_ids, id);
                            }
                            // Each check with a face in view, at most every
                            // two seconds (with PAI_FACE_REFOUND also once for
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
                                    "pai-eyes: {}",
                                    pai_eyes::who::recognition_line(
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
                                let measures = pai_eyes::who::RecognitionMeasures {
                                    best: best.map(|(how, _)| how),
                                    second: print.as_ref().and_then(|print| who.people.second_likeness(print)),
                                    tallest: tallest.height / tall,
                                    eyes_px: near_face.map(|face| {
                                        let ((ax, ay), (bx, by)) = (face.marks[0], face.marks[1]);
                                        ((ax - bx).powi(2) + (ay - by).powi(2)).sqrt()
                                    }),
                                    turned_deg: near_face.and_then(|face| pai_eyes::facing::yaw_deg(&face.marks)),
                                    score: near_face.map(|face| face.score),
                                    print_ms,
                                    path: None,
                                };
                                // Said once the check has decided, with its path.
                                told = Some(measures);
                            }
                            if let Some((taking, _)) = who.taking.as_mut() {
                                pai_eyes::record::took(&mut look_record, "taking");
                                taking.look(&heights, print);
                            } else {
                                // Who is held after this check: one library
                                // function a replay runs too (`identity::check`);
                                // its side effects are made here.
                                let decision = pai_eyes::identity::check(
                                    &mut pai_eyes::identity::State {
                                        people: &who.people,
                                        recent: &mut who.recent,
                                        held: &mut who.held,
                                        takeover: &mut who.takeover,
                                        known: &mut who.known,
                                        mismatch: &mut who.mismatch,
                                    },
                                    pai_eyes::identity::Check {
                                        print: print.as_deref(),
                                        near: near.map(|(_, (face, _))| {
                                            pai_eyes::identity::near(
                                                face,
                                                picture.filled,
                                                near_id.as_deref(),
                                            )
                                        }),
                                        now: checked,
                                        takeover_score: pai_eyes::who::takeover_score_on(),
                                        bars: who.bars,
                                    },
                                    |print| {
                                        who.unconfirmed
                                            .as_ref()
                                            .and_then(|unconfirmed| unconfirmed.here(print))
                                    },
                                );
                                pai_eyes::record::took(&mut look_record, decision.path().as_str());
                                // The recognition line, with the way the check
                                // went: numbers and the path, never a name.
                                if let Some(mut measures) = told.take() {
                                    measures.path = Some(decision.path().as_str());
                                    eprintln!("{}", pai_eyes::who::recognition_told(&measures));
                                }
                                match decision {
                                    pai_eyes::identity::Decision::Printed(printed) => {
                                        if printed.path == pai_eyes::identity::Path::Away {
                                            keep_held(who, false, near_id.as_deref());
                                        } else if printed.held {
                                            keep_held(who, printed.carried, near_id.as_deref());
                                        }
                                        if let Some(gap) = &printed.gap {
                                            eprintln!("{gap}");
                                        }
                                        if let Some(name) = printed.matched
                                            && let Some(unconfirmed) = who.unconfirmed.as_mut()
                                            && let Some(print) = print.as_ref()
                                        {
                                            // As the lamp sees them, kept beside the
                                            // photo's on their yes (#2854).
                                            unconfirmed.saw(&name, print.clone());
                                            who.photo_seen.retain(|(seen, _)| seen != &name);
                                            who.photo_seen.push((name.clone(), pai_ipc::monotonic_us()));
                                            who.photo_here = Some((name, Instant::now()));
                                        }
                                        if who.visits && !printed.held && !printed.rematched {
                                            let level = familiar(&mut who.people, who.known.as_ref());
                                            if let Some(bus) = bus_out.as_mut() {
                                                bus.familiar(level, pai_ipc::monotonic_us());
                                            }
                                        }
                                        if !printed.held {
                                            let name = who.known.as_ref().map(|known| known.0.as_str());
                                            let id = name.and_then(|name| who.people.id_of(name));
                                            who.known_now.keep_found(
                                                name,
                                                id.as_deref(),
                                                near_id.as_deref(),
                                                printed.rematched,
                                            );
                                        }
                                    }
                                    pai_eyes::identity::Decision::Unprinted(unprinted) => {
                                        // Unsure: the name moved aside, so no
                                        // reader of it sees the name held
                                        // (`KnownNow::hold_unsure`, the
                                        // Reviewer-lead's P2 on #5743).
                                        match unprinted {
                                            pai_eyes::who::Unprinted::Unsure => {
                                                who.known_now.hold_unsure()
                                            }
                                            _ => {
                                                // Held, not matched: answered held
                                                // (`PAI_FACE_STICKY`).
                                                if who.held.is_sticky() {
                                                    who.known_now.mark_held();
                                                }
                                                who.known_now.renew()
                                            }
                                        }
                                    }
                                    pai_eyes::identity::Decision::Cleared => {
                                        who.known_now.keep(None, None, None);
                                        if who.visits
                                            && let Some(bus) = bus_out.as_mut()
                                        {
                                            bus.familiar(None, pai_ipc::monotonic_us());
                                        }
                                    }
                                }
                                // The check's word, to the subscribers now,
                                // as the known file was written here.
                                push_known(who);
                            }
                        }
                        // How the near face seems, at most every 2 s and
                        // only with the lamp's kept yes, for everyone it sees
                        // (privacy-switch.md):
                        // a kind and a confidence on the bus, no face or
                        // picture kept (the friend's numbers for the sitting,
                        // in memory, until it ends, the yes goes or the
                        // camera closes).
                        // One reader a look, so two readers' times never
                        // add up in one look's delay (the reviewer on
                        // #2132): the other's turn comes on the next.
                        // Blendshape V2 adds none: its read is offered to
                        // its worker and taken here once done.
                        let mut read_this_look = false;
                        // The face the seems worker reads for how it seems.
                        let mut seems_face = None;
                        for seems in seems.iter_mut() {
                            // A far face, its eyes too close together to
                            // read, gets no read rather than `unsure`; nor
                            // does a lifted look's, whose crop would be the
                            // plain picture's, near black (`dark.rs`).
                            let near = pai_eyes::seems::face_to_read(
                                &faces,
                                picture.filled.1.max(1) as f32,
                                lifted_look,
                            );
                            let due = !read_this_look
                                && near.is_some()
                                && match pai_eyes::seems::due(
                                    seems.read_at,
                                    std::path::Path::new(pai_eyes::seems::FACE_EXPRESSIONS_FILE),
                                ) {
                                    pai_eyes::seems::Due::NotYet => false,
                                    pai_eyes::seems::Due::NoYes => {
                                        // Asked again in 2 s, not every look.
                                        seems.read_at = Some(Instant::now());
                                        // No yes: the sitting's reads go too.
                                        friend.clear();
                                        if face_yes_told != Some(false) {
                                            eprintln!(
                                                "pai-eyes: no yes to face reads in {}: no face is read",
                                                pai_eyes::seems::FACE_EXPRESSIONS_FILE
                                            );
                                            face_yes_told = Some(false);
                                        }
                                        false
                                    }
                                    pai_eyes::seems::Due::Now => {
                                        if face_yes_told != Some(true) {
                                            eprintln!(
                                                "pai-eyes: a yes to face reads in {}: the near face is read",
                                                pai_eyes::seems::FACE_EXPRESSIONS_FILE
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
                                    pixels.align(picture.filled, &face.marks, false)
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
                                let at_us = pai_ipc::monotonic_us();
                                match &seems.reader {
                                    Reader::FerPlus(reader) => {
                                        let read = aligned
                                            .map(|aligned| reader.read(&aligned))
                                            .unwrap_or_else(|| Err("no face to read".into()))
                                            .map_err(|error| error.to_string());
                                        reads.push((read, began.elapsed(), at_us));
                                    }
                                    // Offered below.
                                    Reader::Blendshapes { .. } => {
                                        seems_face = Some((index, face));
                                    }
                                }
                            }
                            if let Reader::Blendshapes { done, .. } = &seems.reader {
                                reads.extend(done.try_iter());
                            }
                            for (read, took, at_us) in reads {
                                match read {
                                    Ok(read) => {
                                        seems.reads += 1;
                                        if read.from == pai_msgs::SeemsReader::Expression {
                                            seems.by_model += 1;
                                        }
                                        seems.spent += took;
                                        seems.longest = seems.longest.max(took);
                                        // As of when the face was seen, so a
                                        // read done off the look lasts no
                                        // longer for it (`HumanSeems::LASTS`).
                                        if let Some(bus) = bus_out.as_mut() {
                                            bus.seems(read, at_us);
                                        }
                                    }
                                    Err(error) => {
                                        eprintln!("pai-eyes: the face was not read: {error}");
                                    }
                                }
                            }
                            if seems.told_at.elapsed() >= Duration::from_secs(60) {
                                if seems.reads > 0 {
                                    eprintln!(
                                        "pai-eyes: {} face reads by {} in the last minute, {} ms each, the longest {} ms ({})",
                                        seems.reads,
                                        match seems.reader {
                                            Reader::FerPlus(_) => "FER+".to_owned(),
                                            Reader::Blendshapes { .. } if expression_npu => format!(
                                                "Blendshape V2 and the expression model ({} the model's)",
                                                seems.by_model
                                            ),
                                            Reader::Blendshapes { .. } => "Blendshape V2".to_owned(),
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
                                seems.by_model = 0;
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
                            // The face's box for the expression model (#1671),
                            // from the full look when the print uses it (the
                            // picture's for a face too near), only when it is
                            // asked: the look copies the square, the seems
                            // thread enlarges it.
                            let face_cut = expression_npu
                                .then(|| {
                                    full_frame
                                        .as_ref()
                                        .filter(|_| full_crop)
                                        .and_then(|full| pai_eyes::expression::cut_full(full, face))
                                        .or_else(|| pai_eyes::expression::cut(&picture, face))
                                })
                                .flatten();
                            // Its passing id: another id ends the sitting.
                            let id = bus_out.as_ref().and_then(|bus| bus.id_at(index));
                            match pai_eyes::blendshapes::input(points, index, || {
                                if full_mouth {
                                    pixels.mesh_crop(picture.filled, face, true)
                                } else {
                                    pai_eyes::mesh::crop(&picture, face)
                                }
                            })
                            .zip(pai_eyes::mesh::eye_line(face))
                            {
                                Some((input, eye_line)) => {
                                    latest.offer((
                                        input,
                                        eye_line,
                                        pai_ipc::monotonic_us(),
                                        face_cut,
                                        *face,
                                        id,
                                    ));
                                }
                                None => {
                                    eprintln!("pai-eyes: the face was not read: no face to read");
                                }
                            }
                        }
                        // The activity read (#10529): while a face is in
                        // view, the look's picture offered to its thread
                        // at most every READ_EVERY, only with the
                        // seen-activity yes; without it, nothing is kept.
                        if let Some(doing) = doing_now.as_mut()
                            && !faces.is_empty()
                        {
                            doing.window.saw_face(Instant::now());
                            // While the op's breaker is open (no model in the
                            // Store yet, a hung pai-npu), no picture is
                            // copied: the first due look past it offers one,
                            // the breaker's try. The yes is read as always,
                            // so a yes gone still forgets at once.
                            let open = doing
                                .open_until
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner())
                                .is_some_and(|until| Instant::now() < until);
                            match pai_eyes::doing_now::due(
                                doing.read_at,
                                Path::new(pai_eyes::doing_now::SEEN_ACTIVITY_FILE),
                            ) {
                                pai_eyes::seems::Due::NotYet => {}
                                pai_eyes::seems::Due::NoYes => {
                                    // Asked again after READ_EVERY.
                                    doing.read_at = Some(Instant::now());
                                    doing.window.forget();
                                    if doing.yes_told != Some(false) {
                                        eprintln!(
                                            "pai-eyes: no yes to seen activity in {}: no activity read",
                                            pai_eyes::doing_now::SEEN_ACTIVITY_FILE
                                        );
                                        doing.yes_told = Some(false);
                                    }
                                }
                                pai_eyes::seems::Due::Now if open => {
                                    doing.read_at = Some(Instant::now());
                                }
                                pai_eyes::seems::Due::Now => {
                                    doing.read_at = Some(Instant::now());
                                    if doing.yes_told != Some(true) {
                                        eprintln!(
                                            "pai-eyes: a yes to seen activity in {}: the look's picture is read",
                                            pai_eyes::doing_now::SEEN_ACTIVITY_FILE
                                        );
                                        doing.yes_told = Some(true);
                                    }
                                    doing.latest.offer((
                                        picture.clone(),
                                        pai_eyes::doing_now::tallest(&faces),
                                        pai_ipc::monotonic_us(),
                                        doing.window.generation(),
                                    ));
                                }
                            }
                        }
                        // What the voice is doing now, if it said so lately:
                        // for the answer's turn below and the activity
                        // read's call cue.
                        let now_us = pai_ipc::monotonic_us();
                        let voice_now = voice_bus
                            .as_ref()
                            .and_then(|bus| bus.latest(pai_msgs::VoiceState::TOPIC).ok().flatten())
                            .filter(|message| {
                                now_us.saturating_sub(message.header.at_us) < pai_eyes::answered::VOICE_FRESH_US
                            })
                            .and_then(|message| message.parse::<pai_msgs::VoiceState>().ok())
                            .map(|state| state.state);
                        // The call cue (#10529): this look's faces and how
                        // many read speaking, as humans/faces/tracked said
                        // them, and whether the voice was saying something.
                        if let Some(cue) = doing_now.as_mut().and_then(|doing| doing.cue.as_mut())
                            && let Some(bus) = bus_out.as_ref()
                        {
                            let (seen, speaking) = bus.said_speaking();
                            cue.looked(
                                now_us,
                                seen,
                                speaking,
                                voice_now == Some(pai_msgs::Voice::Speaking),
                            );
                        }
                        let mut sight = choose(&faces, picture.filled);
                        // While the voice answers, the face seen asking, if
                        // one was picked as the answer began and is in view.
                        if let Some(answered) = answered.as_mut() {
                            if let Some(id) = answered.voice(voice_now, now_us) {
                                eprintln!("pai-eyes: the answer turns to f{id}, the face seen asking");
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
                        sight
                    })
                    .map_err(|error| error.to_string())
            });
            spent += look_began.elapsed();
            look_times.push(look_began.elapsed());
            regions_decoded += pixels.regions;
            wholes_decoded += pixels.wholes;
            // With --record on: the name held after this look, then its line.
            if let (Some(recorder), Some(mut record)) = (recorder.as_mut(), look_record.take()) {
                record.known = who
                    .as_ref()
                    .and_then(|who| who.known.as_ref().map(|known| known.0.clone()));
                record.taking = who.as_ref().is_some_and(|who| who.taking.is_some());
                recorder.finish(record);
            }
            match found {
                Ok(_) if passed_over => passed += 1,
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
                    // Only now, the look said and told: the gaze's work runs
                    // beside the next wait, never before the body's datagram.
                    if let (Some(worker), Some((id, at_us, face)), Some(frame)) =
                        (gaze_worker.as_ref(), gaze_offer.take(), full_frame.as_ref())
                    {
                        worker.offer(pai_eyes::gaze_worker::Offer {
                            id,
                            at_us,
                            face,
                            frame: frame.clone(),
                            // The look's start: the gaze's asks end by
                            // DEADLINE after it, before the next look's.
                            given: looked_at,
                        });
                    }
                }
                Err(_) => {
                    unreadable += 1;
                }
            }
            // Hands and gestures, after the body has its face: nothing runs
            // unless the near face or a wanted hand calls for it.
            if let Some(hands) = hands_look.as_mut() {
                let (faces, near) = hand_faces.take().unwrap_or_default();
                let scale = full_frame.as_ref().map_or(1.0, |frame| frame.scale);
                hands.look(
                    full_frame.as_deref(),
                    &faces,
                    near,
                    scale,
                    pai_ipc::monotonic_us(),
                );
                if let Some(line) = hands.report(Instant::now()) {
                    eprintln!("pai-eyes: {line}");
                }
            }
            // A look whose faces ask waited out pai-npu's pace moves the look
            // grid (`npu::after_look`), after the gaze's offer took the
            // look's own start.
            looked_at = pai_eyes::npu::after_look(npu.as_ref(), looked_at);
        }
        turns += 1;
        if reported_at.elapsed() >= REPORT_EVERY {
            read_after_us.sort_unstable();
            let at = |share: f64| {
                read_after_us
                    .get(((read_after_us.len().saturating_sub(1)) as f64 * share) as usize)
                    .map_or(0.0, |us| *us as f64 / 1e3)
            };
            // A look passed over in the dark is no look with no face. Its
            // count comes last, after `ms a look`, so readers of the line as
            // it was still match it.
            let passed_line = if passed > 0 {
                format!(", {passed} passed over in the dark")
            } else {
                String::new()
            };
            eprintln!(
                "pai-eyes: {frames} frames, looked at {looks}, a face in {with_face}, {unreadable} unreadable, {:.0} ms a look (p50 {}, p95 {}){passed_line}; {turns} turns, each frame read p50 {:.1} p95 {:.1} ms after its capture; {regions_decoded} face regions decoded at the frame's size, {wholes_decoded} whole frames for want of libjpeg-turbo's",
                spent.as_secs_f32() * 1e3 / (looks + passed + unreadable).max(1) as f32,
                pai_eyes::npu::ms(pai_eyes::npu::percentile(&look_times, 0.5)),
                pai_eyes::npu::ms(pai_eyes::npu::percentile(&look_times, 0.95)),
                at(0.5),
                at(0.95),
            );
            turns = 0;
            read_after_us.clear();
            (frames, looks, with_face, unreadable, passed) = (0, 0, 0, 0, 0);
            (regions_decoded, wholes_decoded) = (0, 0);
            spent = Duration::ZERO;
            look_times.clear();
            if let Some(line) = gaze_worker
                .as_mut()
                .and_then(|worker| worker.report(Instant::now()))
            {
                eprintln!("pai-eyes: {line}");
            }
            reported_at = Instant::now();
        }
        // Until the next frame can be read or, with a frame held, the next
        // look is due; or any grant the voice gives (`voice/camera_permit`
        // or the `eyes/permit` service); and never past the permission's
        // life, so one that runs out (the voice gone) closes the camera on
        // time (`pace`).
        let now_us = pai_ipc::monotonic_us();
        let look_due_us = latest.map(|_| {
            now_us
                + u64::try_from(every.saturating_sub(looked_at.elapsed()).as_micros()).unwrap_or(0)
        });
        let sleep = pace
            .wait(now_us, look_due_us)
            .min(permit.remaining().unwrap_or(Duration::ZERO));
        permit.wait(sleep);
    }
}

#[cfg(test)]
mod tests {
    /// The review's P3-3 on 50c007f675: the eyes' loop pushes who is known
    /// to its subscribers where it wrote the known file, at that turn: the
    /// recognition check's word, before the look's other work; the camera's
    /// close; after the requests; and each pass's top, for the heartbeat.
    /// The loop runs on Linux only, so its own text is held to it here.
    #[test]
    fn the_loop_pushes_who_is_known_where_the_files_were_written() {
        let own = include_str!("main.rs");
        let push = "push_known(who);";
        let within = |from: &str, to: &str| {
            let start = own.find(from).expect(from);
            let end = start + own[start..].find(to).expect(to);
            own[start..end].contains(push)
        };
        assert!(within(
            "pai_eyes::identity::Decision::Cleared => {",
            "// How the near face seems"
        ));
        assert!(within(
            "// the camera closed lets the one known go at once",
            "camera = pai_eyes::bus_out::Camera::Closed;"
        ));
        assert!(within(
            "// A request may have changed who is known or the names",
            "// How many were refused for their caller"
        ));
        assert!(within(
            "as their heartbeat (#10152).",
            "// With PAI_EYES_NPU, every 10 s"
        ));
    }

    /// A forget lets go who is known in both its answers, before the answer
    /// and the subscribers' push at that turn, so an ask right after it, or a
    /// subscriber, hears nobody without another camera frame (Reviewer 3's
    /// HOLD on #10686). The loop runs on Linux only: its own text is read, as
    /// above.
    #[test]
    fn a_forget_lets_go_who_is_known_before_it_answers() {
        let own = include_str!("main.rs");
        let arm = {
            let start = own
                .find("Some(Ask::Forget(name)) => {")
                .expect("the forget arm");
            // The arm ends at its own closing brace, at its own indentation.
            let end = start
                + own[start..]
                    .find("\n                    }\n")
                    .expect("the arm's end");
            &own[start..end]
        };
        let let_go = "who.known_now.keep(None, None, None);";
        for answered in [
            "Ok(pai_eyes::who::Forgot { forgot, unsearched }) if unsearched > 0 => {",
            "Ok(pai_eyes::who::Forgot { forgot, .. }) => {",
        ] {
            let start = arm.find(answered).expect(answered);
            let path = &arm[start
                ..start
                    + arm[start..]
                        .find("\n                            }")
                        .unwrap()];
            let cleared = path.find(let_go).expect(answered);
            assert!(cleared < path.find("let mut answer").unwrap(), "{answered}");
        }
        assert!(!arm[arm.find("Err(error) => {").unwrap()..].contains(let_go));
    }

    use super::*;

    /// One connection to `listener` at `socket`: `line` sent, the eyes'
    /// `accept_who` with the kernel's naming given as `caller` and
    /// `in_session`, and what it took and what the client read back ("" for
    /// nothing: a request handed on is answered later, by the loop).
    fn take_who(
        listener: &std::os::unix::net::UnixListener,
        socket: &std::path::Path,
        line: &str,
        caller: Option<&pai_ipc::caller::Caller>,
        in_session: bool,
        kit_on: bool,
        refusals: &mut pai_eyes::who_callers::Refusals,
    ) -> (WhoAsked, String) {
        use std::io::{BufRead, BufReader, Write};
        let mut client = std::os::unix::net::UnixStream::connect(socket).unwrap();
        client
            .set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .unwrap();
        writeln!(client, "{line}").unwrap();
        let caller = caller.cloned();
        let (stream, _, asked) = accept_who(
            listener,
            move |_| WhoConnector {
                caller: caller.clone(),
                in_session,
            },
            Some(990),
            || kit_on,
            refusals,
        )
        .expect("a connection waits");
        drop(stream);
        let mut answer = String::new();
        BufReader::new(&client).read_line(&mut answer).unwrap();
        (asked, answer.trim().to_owned())
    }

    /// Every legacy request kind, as its product caller sends it, through
    /// the who socket's own accept (`accept_who`): handed on from that
    /// caller and from root in a login session, and answered
    /// `{"error":"authority"}` before it is handed on for any other part, a
    /// transient unit, a login session's `pai`, root with no login
    /// session's evidence (its cgroup unread, or another scope), the kit's
    /// bridge with Connect SDK off, or a caller the kernel did not name. Its
    /// lamp binding (`accept_who_on_lamp`) refuses this host's own peer.
    /// Host tests supply the kernel's naming; on a lamp it is always
    /// `who_connector_of`'s.
    #[test]
    fn each_legacy_request_kind_is_checked_as_the_who_socket_takes_it() {
        use pai_ipc::caller::Caller;
        use std::os::unix::net::{UnixListener, UnixStream};
        let named = |uid, unit: Option<&str>| Caller {
            pid: 7,
            uid,
            unit: unit.map(str::to_owned),
        };
        let voice = named(0, Some("pai-voice.service"));
        let cloud = named(990, Some("pai-cloud.service"));
        let kit = named(990, Some("pai-bridge.service"));
        let skills = named(990, Some("pai-skills.service"));
        let root = named(0, None);
        let strangers = [
            Some(named(990, Some("pai-tasks.service"))),
            Some(named(990, Some("run-u42.service"))),
            Some(named(990, None)),
            Some(named(0, Some("lamp-update.service"))),
            Some(named(990, Some("pai-voice.service"))),
            None,
        ];
        let cases: [(&str, &Caller); 16] = [
            (r#"{"remember":"Generated Person"}"#, &voice),
            (
                r#"{"remember":"Generated Person","one_face":true,"replace":true}"#,
                &voice,
            ),
            (
                r#"{"remember":"Generated Person","photo":"app-7.jpg"}"#,
                &cloud,
            ),
            (r#"{"photo_here":true}"#, &voice),
            (r#"{"photo_asked":"Generated Person"}"#, &voice),
            (r#"{"photo_yes":"Generated Person"}"#, &voice),
            (r#"{"photo_no":"Generated Person"}"#, &voice),
            (r#"{"visits_yes":"Generated Person"}"#, &voice),
            (r#"{"visits_no":"Generated Person"}"#, &voice),
            (r#"{"forget":"Generated Person"}"#, &cloud),
            (r#"{"list":true}"#, &voice),
            (r#"{"list":true,"waiting":true}"#, &cloud),
            (r#"{"who":true}"#, &kit),
            (r#"{"known":true}"#, &skills),
            (r#"{"known_subscribe":true}"#, &voice),
            (r#"{"tellable_check":["p-be9688998f085098"]}"#, &cloud),
        ];
        let folder = PathBuf::from(format!("/tmp/eyes-who-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("who.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let mut refusals = pai_eyes::who_callers::Refusals::default();
        let mut refused = 0;
        for (request, allowed) in cases {
            let expected = pai_eyes::who::ask_of(request.as_bytes());
            assert!(expected.is_some(), "{request}");
            for (caller, in_session, kit_on, taken) in [
                (Some(allowed), false, true, true),
                (Some(&root), true, false, true),
                (Some(&root), false, true, false),
                (Some(&kit), false, false, false),
            ]
            .into_iter()
            .chain(
                strangers
                    .iter()
                    .map(|caller| (caller.as_ref(), true, true, false)),
            ) {
                let (asked, answer) = take_who(
                    &listener,
                    &socket,
                    request,
                    caller,
                    in_session,
                    kit_on,
                    &mut refusals,
                );
                if taken {
                    assert!(
                        matches!(&asked, WhoAsked::Legacy(ask, _) if *ask == expected),
                        "{request} {caller:?}: {asked:?}"
                    );
                    assert_eq!(answer, "", "{request} {caller:?}: handed on unanswered");
                } else {
                    refused += 1;
                    assert!(matches!(asked, WhoAsked::Answered), "{request} {caller:?}");
                    assert_eq!(answer, r#"{"error":"authority"}"#, "{request} {caller:?}");
                }
            }
        }
        // Each refusal counted, by its unit.
        assert_eq!(refusals.all(), refused);
        assert_eq!(refusals.of("pai-tasks.service"), 16);
        assert_eq!(refusals.of("no system service as uid 990"), 16);
        assert_eq!(refusals.of("no system service as uid 0"), 16, "no session");
        assert_eq!(refusals.of("pai-bridge.service"), 16, "the kit off");
        // A line that is no request: refused from a stranger, handed on (to
        // be answered not_understood) from an asker.
        let (asked, answer) = take_who(
            &listener,
            &socket,
            "hello",
            None,
            false,
            true,
            &mut refusals,
        );
        assert!(matches!(asked, WhoAsked::Answered));
        assert_eq!(answer, r#"{"error":"authority"}"#);
        let (asked, answer) = take_who(
            &listener,
            &socket,
            "hello",
            Some(&voice),
            false,
            true,
            &mut refusals,
        );
        assert!(
            matches!(
                asked,
                WhoAsked::Legacy(None, Some(pai_eyes::who_callers::Asker::Voice))
            ),
            "{asked:?}"
        );
        assert_eq!(answer, "");
        // Too long for a legacy line, from anyone: not_understood, as before.
        let long = format!(r#"{{"forget":"{}"}}"#, "a".repeat(1100));
        let (asked, answer) = take_who(
            &listener,
            &socket,
            &long,
            Some(&voice),
            false,
            true,
            &mut refusals,
        );
        assert!(matches!(asked, WhoAsked::Answered));
        assert_eq!(answer, r#"{"error":"not_understood"}"#);
        // A v2 frame goes to the v2 path and its own check, whoever sent it.
        let frame = String::from_utf8(
            pai_msgs::required_face::encode_request(&pai_msgs::required_face::Request::State)
                .unwrap(),
        )
        .unwrap();
        let (asked, answer) =
            take_who(&listener, &socket, &frame, None, false, true, &mut refusals);
        assert!(
            matches!(asked, WhoAsked::V2(pai_msgs::required_face::Request::State)),
            "{asked:?}"
        );
        assert_eq!(answer, "");
        // The lamp's own binding, the kernel's naming of this host's peer:
        // never a lamp part, and root by hand only in a login session.
        let (one, _other) = UnixStream::pair().unwrap();
        let here = who_connector_of(&one);
        let by_hand_here = here.in_session;
        for request in [
            r#"{"list":true}"#,
            r#"{"who":true}"#,
            r#"{"forget":"Generated Person"}"#,
        ] {
            let mut client = UnixStream::connect(&socket).unwrap();
            client
                .set_read_timeout(Some(std::time::Duration::from_secs(2)))
                .unwrap();
            std::io::Write::write_all(&mut client, format!("{request}\n").as_bytes()).unwrap();
            let (stream, _, asked) =
                accept_who_on_lamp(&listener, Some(990), &mut refusals).expect("a connection");
            drop(stream);
            let mut answer = String::new();
            std::io::BufRead::read_line(&mut std::io::BufReader::new(&client), &mut answer)
                .unwrap();
            if by_hand_here {
                assert!(
                    matches!(
                        asked,
                        WhoAsked::Legacy(Some(_), Some(pai_eyes::who_callers::Asker::ByHand))
                    ),
                    "{asked:?}"
                );
            } else {
                assert!(matches!(asked, WhoAsked::Answered), "{asked:?}");
                assert_eq!(answer.trim(), r#"{"error":"authority"}"#);
            }
        }
        drop(listener);
        let _ = std::fs::remove_dir_all(&folder);
        // The check's cost: the kernel's naming and the check, a request.
        let list = pai_eyes::who::Ask::List;
        let started = std::time::Instant::now();
        const CHECKS: u32 = 1000;
        for _ in 0..CHECKS {
            let here = who_connector_of(&one);
            let refusal = legacy_caller_refusal(
                Some(&list),
                here.caller.as_ref(),
                here.in_session,
                Some(990),
                || true,
                &mut refusals,
            );
            assert_eq!(refusal.is_none(), by_hand_here, "{:?}", here.caller);
        }
        eprintln!(
            "who socket caller check, kernel read included: {:.1} us a request ({CHECKS} on this host)",
            started.elapsed().as_secs_f64() * 1e6 / f64::from(CHECKS)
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
    fn visits_file_cannot_inject_other_camera_options() {
        assert_eq!(visits_from_file(None), Ok(false));
        for (words, enabled) in [("", false), ("--visits off", false), ("--visits on", true)] {
            assert_eq!(visits_from_file(Some(words.as_ref())), Ok(enabled));
        }
        for words in ["on", "--record on", "--visits on --record on"] {
            assert!(visits_from_file(Some(words.as_ref())).is_err());
        }
    }

    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    const FULL: [&str; 10] = [
        "--device",
        "/dev/video0",
        "--lock-directory",
        "/home/test/private-camera-locks",
        "--usb",
        "01da:5875@3-1.1.4",
        "--model",
        "/opt/pai/eyes/face_detection_yunet_2023mar.onnx",
        "--body-socket",
        "/run/pai-body/gaze.sock",
    ];

    /// The permit socket is gone (#10152): a unit from before still passes
    /// `--permit-socket`, which is taken once and ignored; given twice it is
    /// refused like any option given twice.
    #[test]
    fn the_permit_socket_is_taken_once_and_ignored() {
        let old = ["--permit-socket", "/x/eyes/permit.sock"];
        let parsed = parse(args(&[&FULL[..], &old[..]].concat()))
            .unwrap()
            .unwrap();
        assert_eq!(parsed, parse(args(&FULL)).unwrap().unwrap());
        assert!(parse(args(&[&FULL[..], &old[..], &old[..]].concat())).is_err());
    }

    /// The private frame link for pai-seen is gone (#10152): its options
    /// are refused like any unknown one, never taken in silence. The pair
    /// first: before, `--frame-link` with `--frame-link-boots` was the line
    /// that served the link; each alone, or a boot on the line, was refused
    /// then too.
    #[test]
    fn the_frame_links_options_are_refused() {
        let hex = "0123456789abcdef0123456789abcdef";
        for given in [
            &[
                "--frame-link",
                "/x/camera.frames",
                "--frame-link-boots",
                "/x/f.env",
            ][..],
            &["--frame-link", "/x/camera.frames"][..],
            &["--frame-link-boots", "/x/f.env"][..],
            &["--frame-link-controller", hex][..],
            &["--frame-link-reader", hex][..],
        ] {
            assert!(
                parse(args(&[&FULL[..], given].concat())).is_err(),
                "{given:?}"
            );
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
            &["--mouth-model", "/opt/pai/eyes/models/face_mesh_v2.onnx"],
        ]
        .concat();
        assert_eq!(
            parse(args(&given)).unwrap().unwrap().mouth_model,
            Some(PathBuf::from("/opt/pai/eyes/models/face_mesh_v2.onnx"))
        );
        assert!(
            parse(args(
                &[&FULL[..], &["--mouth-model", "face_mesh_v2.onnx"]].concat()
            ))
            .is_err()
        );
        let twice = [&given[..], &["--mouth-model", "/tmp/other.onnx"]].concat();
        assert!(parse(args(&twice)).is_err());
    }

    #[test]
    fn faces_are_remembered_only_with_all_three_paths_and_the_known_file_is_ignored() {
        let who = [
            "--recogniser",
            "/opt/pai/eyes/face_recognition_sface_2021dec.onnx",
            "--people",
            "/var/lib/pai-eyes/people.json",
            "--who-socket",
            "/run/pai-eyes/who.sock",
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
        // Who is known is asked on the who socket now (#10152): a unit from
        // before it still passes --known-file, so it is taken once and
        // ignored, with or without the rest; twice is refused, as any
        // option is.
        let known = ["--known-file", "/run/x/known"];
        assert_eq!(
            parse(args(&[&FULL[..], &who[..], &known[..]].concat()))
                .unwrap()
                .unwrap()
                .who,
            value.who
        );
        assert!(parse(args(&[&FULL[..], &known[..]].concat())).is_ok());
        assert!(parse(args(&[&FULL[..], &known[..], &known[..]].concat())).is_err());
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
    fn csi_selects_no_usb_device_or_helper_and_never_falls_back() {
        let file = |eyes: &str| {
            pai_robot_file::RobotFile::parse(
                &format!("id = 'reachy-mini'\nname = 'Reachy'\n[voice]\n{eyes}"),
                "Read robot.toml for the installed camera.",
            )
            .unwrap()
        };
        let csi = file("[eyes]\ndriver = 'rpicam'");
        let minimal = [&FULL[2..4], &FULL[6..]].concat();
        let product = [
            &FULL[2..],
            &[
                "--camera-helper",
                "/run/camera.sock",
                "--full-look",
                "1280x960",
            ],
        ]
        .concat();
        for argv in [minimal.as_slice(), product.as_slice()] {
            let parsed = parse_for(args(argv), Some(&csi)).unwrap().unwrap();
            assert_eq!(parsed.usb, None);
            assert_eq!(parsed.camera_helper, None);
            assert_eq!(parsed.full_look, Some((1280, 720)));
        }
        assert!(parse_for(args(&FULL), Some(&csi)).is_err());
        for bad in [
            "",
            "[eyes]\ndriver = 'unknown'",
            "[eyes]\ndriver = 'rpicam'\nusb = '01da:5875'",
        ] {
            assert!(parse_for(args(&product), Some(&file(bad))).is_err());
        }
        let lamp = file("[eyes]\nusb = '01da:5875'");
        let parsed = parse_for(args(&minimal), Some(&lamp)).unwrap().unwrap();
        assert_eq!(parsed.usb, usb_of("01da:5875"));
    }

    #[test]
    fn every_path_and_the_camera_are_named_and_nothing_else_is_accepted() {
        let value = parse(args(&FULL)).unwrap().unwrap();
        assert_eq!(
            value.usb,
            Some(Usb {
                vendor: 0x01da,
                product: 0x5875,
                topology: "3-1.1.4".into()
            })
        );
        assert_eq!(value.body_socket, PathBuf::from("/run/pai-body/gaze.sock"));
        assert!(parse(args(&["--help"])).unwrap().is_none());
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
            &["--seems", "/opt/pai/eyes/models/emotion-ferplus-8.onnx"],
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
            "/opt/pai/eyes/models/face_blendshapes.onnx",
        ];
        let mesh = ["--mouth-model", "/opt/pai/eyes/models/face_mesh_v2.onnx"];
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
        // Faces from a photo: off unless given, and only with the recogniser.
        assert!(value.photo_dir.is_none());
        let photos = [&FULL[..], &["--photo-dir", "/var/lib/pai-eyes/photos"]].concat();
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
            &["--camera-helper", "/run/pai-eyes-camera/camera.sock"],
        ]
        .concat();
        assert_eq!(
            parse(args(&helper))
                .unwrap()
                .unwrap()
                .camera_helper
                .as_deref(),
            Some(Path::new("/run/pai-eyes-camera/camera.sock"))
        );
        assert!(
            parse(args(
                &[&FULL[..], &["--camera-helper", "camera.sock"]].concat()
            ))
            .is_err()
        );
        let twice = [&helper[..], &["--camera-helper", "/run/x.sock"]].concat();
        assert!(parse(args(&twice)).is_err());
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
        // No sight file is kept (#10152): a unit from before it still passes
        // --sight-file and --sight-from-look, so each is taken once and
        // ignored, whatever its value; twice is refused, as any option is.
        for old in [
            ["--sight-file", "/run/old-eyes/sight.jpg"],
            ["--sight-file", "sight.jpg"],
            ["--sight-from-look", "on"],
            ["--sight-from-look", "yes"],
        ] {
            let given = [&FULL[..], &old[..]].concat();
            assert_eq!(parse(args(&given)).unwrap().unwrap(), value);
            let twice = [&given[..], &old[..]].concat();
            assert_eq!(
                parse(args(&twice)).err(),
                Some("unknown or duplicate option")
            );
        }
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
        for missing in 1..FULL.len() / 2 {
            let mut some = FULL.to_vec();
            some.drain(missing * 2..missing * 2 + 2);
            assert!(parse(args(&some)).is_err());
        }
        assert!(parse(args(&[&FULL[..], &["--save-frames", "/tmp"]].concat())).is_err());
        assert!(
            parse(args(
                &[&FULL[..FULL.len() - 2], &["--body-socket", "gaze.sock"]].concat()
            ))
            .is_err()
        );
        assert!(
            parse(args(
                &[&FULL[..FULL.len() - 2], &["--body-socket", "/run/../etc/x"]].concat()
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
        assert_eq!(
            (value.device, value.usb.unwrap().topology.as_str()),
            (None, "")
        );
        // A device beside ids alone is refused: the port it is on would be
        // chosen by the device and not checked.
        let both = [&FULL[..4], &["--usb", "01da:5875"], &FULL[6..]].concat();
        assert!(parse(args(&both)).is_err());
        // With a port and no device: found at that port (#3504).
        let at_port = parse(args(&FULL[2..])).unwrap().unwrap();
        assert_eq!(
            (at_port.device, at_port.usb.unwrap().topology.as_str()),
            (None, "3-1.1.4")
        );
        assert_eq!(
            parse(args(&FULL)).unwrap().unwrap().device,
            Some(PathBuf::from("/dev/video0"))
        );
    }

    #[test]
    fn a_full_look_is_off_unless_given_a_size_and_makes_no_still() {
        // Without it the camera is opened at 320 by 240 as before.
        let without = parse(args(&FULL)).unwrap().unwrap();
        assert_eq!(without.full_look, None);
        let full = [&FULL[..], &["--full-look", "1280x960"]].concat();
        let with = parse(args(&full)).unwrap().unwrap();
        assert_eq!(with.full_look, Some((1_280, 960)));
        // The product's line from before #10152 (its still's file at another
        // path here) still starts the eyes: its sight file, the sight file's
        // frame from the look, and its still's file and movement are each
        // taken once and ignored, and change nothing else. A full look needs
        // no file of its own: no still is made for a look, and no sight file
        // is kept.
        let before = [
            &FULL[..],
            &[
                "--sight-file",
                "/run/old-eyes/sight.jpg",
                "--full-look",
                "1280x960",
                "--full-look-file",
                "/run/look.jpg",
                "--sight-from-look",
                "on",
                "--full-look-movement",
                "on",
            ],
        ]
        .concat();
        let from_before = parse(args(&before)).unwrap().unwrap();
        assert_eq!(from_before, with);
        // Its value is never read: not even a relative path is refused.
        let relative = [&full[..], &["--full-look-file", "look.jpg"]].concat();
        assert_eq!(parse(args(&relative)).unwrap().unwrap(), with);
        // Once each, as every option is.
        for twice in [
            ["--full-look-file", "/run/look.jpg"],
            ["--full-look-movement", "off"],
        ] {
            let again = [&full[..], &twice[..], &twice[..]].concat();
            assert_eq!(
                parse(args(&again)).err(),
                Some("unknown or duplicate option")
            );
        }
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
                parse(args(&[&FULL[..], &["--full-look", refused]].concat())).is_err(),
                "{refused}"
            );
        }
        assert!(parse(args(&[&full[..], &["--full-look", "640x480"]].concat())).is_err());
    }

    /// The largest full look is the largest size the camera opens (#836: at
    /// 1280x960 against a bound of 720 it never opened on lamp-52e6).
    #[cfg(target_os = "linux")]
    #[test]
    fn the_largest_full_look_is_the_camera_s_largest_size() {
        let (width, height) = (pai_camera::MAX_WIDTH, pai_camera::MAX_HEIGHT);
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
        assert_eq!(opened_at(with, pai_eyes::full_look::FULL_FIRST), (320, 240));
    }

    #[test]
    fn retired_camera_options_are_refused_and_absent_from_help() {
        for (option, value) in [
            ("--steady-rate", "on"),
            ("--look-on-change", "on"),
            ("--glance-log", "/var/lib/pai-eyes/glance.log"),
            ("--leave-still-faces", "on"),
            ("--seems-log", "/var/lib/pai-eyes/seems.log"),
            ("--mouth-on-heard", "on"),
            ("--mouth-runtime", "/tmp/runtime.so"),
        ] {
            assert!(!super::USAGE.contains(option), "{option}");
            let given = [&FULL[..], &[option, value]].concat();
            assert_eq!(
                parse(args(&given)).err(),
                Some("unknown or duplicate option"),
                "{option}"
            );
        }
    }

    /// No file lampOS deploys passes the test flag `--record`: a lamp in use
    /// never keeps its frames (`pai_eyes::record`, docs/vision-eval.md).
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
            deploy.join("product/pai-eyes.service").is_file(),
            "the eyes' unit moved"
        );
    }
}
