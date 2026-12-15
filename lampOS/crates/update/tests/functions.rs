//! The functions a product lamp's voice tells each session of, with every
//! product skill installed. A session takes at most `lamp_gemini::MAX_TOOLS`
//! (32). Past it the bound cuts by a declared order, never a core skill's
//! function (the owner's rule, on #2614): on the chat route the search's
//! fetch, the time elsewhere, the skills' not a core skill's, then the
//! search; with the lamp's own and core skills' alone over, the voice says
//! so on an error line (the coordinator, 19 Oct: lamp-4ace sat at exactly
//! 32, and switching onboarding on there pushed one of the actions part's
//! out). So the
//! product's count is pinned here, worked out by each part's own code: the
//! voice's own from the product voice unit's environment, the actions
//! part's whole catalog (its sound, its light and Schedule's), and the tools
//! of `install::PRODUCT_SKILLS` as install writes them and `lamp-skills`
//! writes their tools (those of `install::PRODUCT_SKILLS_OFF` are off).
use lamp_update::install;
use std::process::Command;

const VOICE: &str = include_str!("../../../deploy/product/lamp-voice.service");
/// Set only for the run in a process of its own: the folder of the
/// catalogs it reads, there as the product's `LAMP_ACTIONS_DIR`.
const CATALOGS: &str = "LAMP_TEST_PRODUCT_CATALOGS";
/// The test run in a process of its own.
const VOICE_SIDE: &str = "the_product_voice_s_functions_in_a_process_of_their_own";
/// How that process says each function a Live session is given, and each
/// the product's second route would refuse: found anywhere in a line, as
/// the test runner may begin the first with the test's name.
const DECLARED: &str = "declared: ";
const LEFT_OUT: &str = "left out: ";
/// Each function Live's link refuses of a Live session's (a per-lamp
/// drop-in, not the product's route), by name and why.
const LIVE_REFUSED: &str = "live refused: ";
/// Each function a chat request of the product's voice route is given.
const CHAT: &str = "chat: ";
/// Each skill a chat request reaches through `use_skill`
/// (`LAMP_USE_SKILL=on` in the product since #2826), by its own name.
const REACHED: &str = "reached: ";
/// Each skill whose line `use_skill`'s section does not tell whole
/// (shortened, named alone or left out) past its bound
/// (`lamp_voice::use_skill::SECTION_MOST_BYTES`), as a turn tells it: with
/// each skill's `when` line (`section_told`, #10552).
const CUT: &str = "cut: ";
/// `use_skill`'s section in bytes: as a turn tells it, with each skill's
/// `when` line (`section_told`), and every line without them (`section`),
/// beside its bound (#10552).
const SECTION_BYTES: &str = "section bytes: ";
/// What a chat request with those functions is told to say to "I'm
/// unplugging you" (#4595): `app`, `plug`, or `none` with
/// `prepare_to_unplug` offered.
const UNPLUG: &str = "unplug: ";
/// Each declared function's parameters, by name and their bytes as the
/// link counts them (#8002: with the make flow's switches on, the product's
/// `make_skill` came to 4,174 bytes and the link left it out).
const PARAMETER_BYTES: &str = "parameter bytes: ";
/// `lamp-services`' tools folder in the catalogs' folder: on a lamp it is
/// `lamp_voice::services::FOLDER`, and the product's `LAMP_SERVICES=on`
/// tells its three functions (#7433: without it this run counted three
/// fewer than a lamp's voice tells).
const SERVICES: &str = "services";

/// The lamp's own functions a product lamp's chat request offers now, on the
/// product's route (`LAMP_VOICE_ROUTE=second`, bound
/// `lamp_voice::second_provider::MAX_TOOLS`): the voice's own 36 (the
/// voice asked out loud's `change_voice` beside it, #10737, with
/// `LAMP_CHOSEN_VOICE` on in the product; before it 35: the language asked out loud's `change_language`
/// since #10737, declared wherever root's change helper's socket is, a
/// set-up lamp; before it 34:
/// the desk
/// time's `desk_time` since `LAMP_DESK_TIME` is on in the product, #7694,
/// and before it 33: a made skill's change, `change_skill`, beside `make_skill` since #8008, so
/// `make_skill`'s parameters stay within
/// `lamp_voice::make_skill_local::PRODUCT_MOST_PARAMETERS_BYTES`; before
/// it 32: seen activity's `look_at_my_desk` and `stop_looking_at_my_desk`,
/// #6543, its
/// `offer_desk_noticing` not, `LAMP_SEEN_VOICE_OFFER` being off in the
/// product, and before them 30: lamp-services'
/// `services_connected`, `service_read` and `service_write` since
/// `LAMP_SERVICES` is on in the product, and before them 27, with
/// onboarding's two and memory's `forget_everything` since 25 Oct,
/// reports' `reports_stop` and `reports_state` since #2862, a made
/// skill's `make_skill` since fourteen-P15 (its `put_on_made_skill` gone
/// since #5977: a made skill goes on as soon as it is kept), and
/// the Harness sign-in's `sign_in_computer` and `sign_in_answer` since
/// `LAMP_TASKS_SIGN_IN` is on in the product, #5198, a person's role's
/// `set_role` and `end_role` since `LAMP_MEMORY_ROLE` is on in the
/// product, the memory owner's call of 9 Nov, and a face from a photo's
/// `photo_face_yes` and `photo_face_no` since `LAMP_PHOTO_FACES` is on in
/// the product, #5750, and Harness's `harness_status` since
/// `LAMP_TASKS_HARNESS_STATUS` is on in the product, #6061, and the asked
/// sleep's `go_to_sleep` with head touch and a durable mute record,
/// #6853, and `stop_agent_task` since stopping work by voice is always on
/// with the tasks part, #8995), the
/// actions part's 18 (`move_reminder` among them) and the skills' 1: `use_skill`, which reaches every
/// skill's function (`LAMP_USE_SKILL=on` since #2826; Dance's `dance`,
/// Pose's `set_pose` and the wellbeing skills' `[stop]`, `wellbeing_nudges`,
/// were 3 before it; the FAQ's `lamp_help` since #5790, Light show's
/// `light_show` since #5745, Light scenes' `light_scene` and Point the
/// light's `point_light` since #5744): 56, and 60 with the route's 4 (the
/// search, its fetch, the weather and the look), within the bound of 64;
/// 52 was past the bound of 48 it had until #7433, which left out the
/// fetch, the time elsewhere, `reports_state` and the weather on every lamp. However many skills
/// are installed, the skills' stay 1. The test prints this split. A change
/// to it is a change to what every session is told: say in its pull
/// request what is left out past the bound, if anything.
const PRODUCT_FUNCTIONS: usize = 56;

/// Every `Environment=` of a voice unit's `[Service]`.
fn voice_environment(unit: &str) -> Vec<(String, String)> {
    let mut inside = false;
    let mut set = Vec::new();
    for line in unit.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[Service]";
        } else if inside && let Some(pair) = line.strip_prefix("Environment=") {
            let (name, value) = pair.split_once('=').unwrap();
            set.push((name.to_owned(), value.to_owned()));
        }
    }
    set
}

/// The voice's side, run in a process of its own by
/// [`a_product_lamp_declares_every_function_it_has_within_the_bound`] with
/// the product voice unit's environment and no other `LAMP_` setting, as
/// the voice's provider worker works it out: its flags from that
/// environment, its memory started (the rules' functions are told only
/// then), a Live session's functions, the product's second route's, and
/// what that route would refuse of them, by its own description bound
/// (`lamp_voice::second_provider::MOST_DESCRIPTION_BYTES`, #8756). Does
/// nothing in any other run.
#[test]
fn the_product_voice_s_functions_in_a_process_of_their_own() {
    if std::env::var_os(CATALOGS).is_none() {
        return;
    }
    let mut flags = lamp_voice::tools::arguments_from_environment();
    // lamp-services' folder as a lamp has it, here beside the catalogs.
    if let Some(at) = flags
        .iter()
        .position(|flag| flag == lamp_voice::services::FLAG)
    {
        flags[at + 1] = std::path::Path::new(&std::env::var_os(CATALOGS).unwrap())
            .join(SERVICES)
            .to_string_lossy()
            .into_owned();
    }
    // The language asked out loud: declared on a set-up lamp, where the
    // change helper's socket is, which no build machine has. Passed where
    // `take` reads it, right after the requested audio flag.
    if !flags
        .iter()
        .any(|flag| flag == lamp_voice::language_asked::FLAG)
    {
        let at = flags
            .iter()
            .position(|flag| flag == lamp_voice::requested_audio::FLAG)
            .expect("the product's requested audio flag");
        flags.insert(at + 1, lamp_voice::language_asked::FLAG.to_owned());
        // The voice's beside it, as the product's chosen-voice switch says.
        if std::env::var(lamp_msgs::chosen_voice::ENVIRONMENT).as_deref() == Ok("on") {
            flags.insert(at + 2, lamp_voice::language_asked::VOICE_FLAG.to_owned());
        }
    }
    let (mut settings, rest) = lamp_voice::tools::take(&flags).unwrap();
    // The coordinator passes head controls separately from the tools.
    let controls = lamp_voice::hand_controls::ControlsOptions {
        head_touch: lamp_voice::hand_controls::head_touch_from_environment(),
        mute_record: VOICE
            .lines()
            .find_map(|line| line.trim().strip_prefix("ExecStart="))
            .and_then(|line| {
                let mut args = line.split_whitespace();
                args.find(|arg| *arg == "--controls-mute")?;
                args.next().map(Into::into)
            }),
        ..Default::default()
    };
    settings.head =
        lamp_voice::without_a_tool::Head::of(controls.head_touch, controls.head_sleep());
    assert!(rest.is_empty(), "{rest:?}");
    if let Some(socket) = &settings.memory {
        lamp_voice::remember::start(socket.clone(), None);
    }
    let declared = lamp_voice::tools::declared(&settings);
    for tool in &declared {
        if let Some(parameters) = &tool.parameters {
            println!(
                "{PARAMETER_BYTES}{} {}",
                tool.name,
                parameters.to_string().len()
            );
        }
    }
    // A Live session's (a per-lamp drop-in): what Live's link takes.
    let (kept, refused) = lamp_voice::tools::admitted(declared);
    for tool in kept {
        println!("{DECLARED}{}", tool.name);
    }
    for why in refused {
        println!("{LIVE_REFUSED}{why}");
    }
    // The product's route (LAMP_VOICE_ROUTE=second): its chat requests add
    // the web search's functions, LAMP_SECOND_SEARCH=deepseek's two.
    let mut search =
        match std::env::var(lamp_voice::second_provider::worker::SEARCH_ENVIRONMENT).as_deref() {
            Ok("deepseek") => lamp_voice::second_provider::net::search::Search::deepseek("test")
                .unwrap()
                .declarations(),
            _ => Vec::new(),
        };
    // The weather's, beside the search's, as the worker always adds it
    // (#7433).
    search.push(lamp_voice::second_provider::net::weather::declaration());
    // A spoken turn's look, as the worker offers it: with a full look
    // (#2905), which a voice given eyes takes from `camera/image` (#10152);
    // the product gives it the eyes' socket.
    let look = lamp_voice::sight::looks();
    let chat = lamp_voice::second_provider::worker::chat_tools(&settings, &search, look);
    for (at, tool) in chat.iter().enumerate() {
        // Held to the product route's own description bound, not Live's
        // 1,024 (#8756): with the memory profile's switches (#9933)
        // `recall` is past Live's and well within this one.
        if tool
            .validate_within(lamp_voice::second_provider::MOST_DESCRIPTION_BYTES)
            .is_err()
            || chat[..at].iter().any(|earlier| earlier.name == tool.name)
        {
            println!(
                "{LEFT_OUT}{} ({} bytes described)",
                tool.name,
                tool.description.len()
            );
        }
        println!("{CHAT}{}", tool.name);
        let named = format!("{}:", lamp_voice::use_skill::NAME);
        for reached in lamp_voice::use_skill::reached(tool) {
            if let Some(skill) = reached.strip_prefix(&named) {
                println!("{REACHED}{skill}");
            }
        }
    }
    let skills = lamp_voice::tools::skill_tools(&settings);
    let core = lamp_voice::tools::core_skills(&settings);
    let offered = lamp_voice::use_skill::offered(&skills);
    let whens = lamp_voice::tools::skill_whens(&settings);
    let cut = lamp_voice::use_skill::cut_told(offered, &core, &whens);
    for skill in cut
        .shortened
        .iter()
        .chain(&cut.named_alone)
        .chain(&cut.left_out)
    {
        println!("{CUT}{skill}");
    }
    println!(
        "{SECTION_BYTES}{} told with when lines, {} without, of {}",
        lamp_voice::use_skill::section_told(offered, &core, &whens).len(),
        lamp_voice::use_skill::section(offered, &core).len(),
        lamp_voice::use_skill::SECTION_MOST_BYTES
    );
    let told =
        lamp_voice::without_a_tool::for_declared(&chat, settings.shutdown_from_app, settings.head);
    let unplug = if told.contains(lamp_voice::without_a_tool::NO_UNPLUG_APP) {
        "app"
    } else if told.contains(lamp_voice::without_a_tool::NO_UNPLUG) {
        "plug"
    } else {
        "none"
    };
    println!("{UNPLUG}{unplug}");
}

/// What the product voice declares, run in a process of its own with the
/// product voice unit's environment and `extra` on top: the actions part's
/// whole catalog, the product skills' tools, and the names given and left
/// out by the link.
struct Product {
    executive: Vec<lamp_actions::Function>,
    skill_tools: Vec<String>,
    declared: Vec<String>,
    left_out: Vec<String>,
    live_refused: Vec<String>,
    chat: Vec<String>,
    reached: Vec<String>,
    cut: Vec<String>,
    section_bytes: Vec<String>,
    unplug: Vec<String>,
    parameter_bytes: Vec<String>,
}

fn product_with(extra: &[(&str, &str)]) -> Product {
    let folder = tempfile::tempdir().unwrap();
    // The actions part's catalog with all it offers: sound and light, both
    // there, and Schedule's (the product's LAMP_SCHEDULE_TOOLS=on).
    let mut executive = lamp_actions::catalog(true, true);
    executive.extend(lamp_actions::schedule::catalog());
    std::fs::write(
        folder.path().join(lamp_voice::tools::CATALOG_FILE),
        lamp_actions::catalog_file(&executive),
    )
    .unwrap();
    // The skills' tools beside it, as `lamp-skills --tools-dir` writes them.
    // The skills as install writes them, so those it installs off are off.
    let installed = tempfile::tempdir().unwrap();
    for (path, text) in install::SETTINGS {
        if let Some(file) = path.strip_prefix("/var/lib/lampOS/skills/") {
            let at = installed.path().join(file);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }
    }
    let skills: Vec<lamp_skills::Skill> = install::PRODUCT_SKILLS
        .iter()
        // The product's skills set LAMP_UNPLUG=on (#5747), so the runtime
        // catalog keeps prepare-unplug, as this fixture does.
        .map(|name| lamp_skills::load(&installed.path().join(name)).unwrap())
        .collect();
    // lamp-services' catalog, as its folder lists it on a lamp: the voice
    // takes only its three names from it.
    let services = folder.path().join(SERVICES);
    std::fs::create_dir(&services).unwrap();
    std::fs::write(
        services.join(lamp_voice::tools::CATALOG_FILE),
        serde_json::json!({
            "tools": lamp_voice::services::NAMES
                .iter()
                .map(|name| serde_json::json!({"name": name, "description": "A linked service."}))
                .collect::<Vec<_>>()
        })
        .to_string(),
    )
    .unwrap();
    let beside = folder.path().join(lamp_voice::tools::SKILLS_DIR);
    std::fs::create_dir(&beside).unwrap();
    std::fs::write(
        beside.join(lamp_voice::tools::CATALOG_FILE),
        lamp_skills::tools_file(&skills).to_string(),
    )
    .unwrap();

    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args([VOICE_SIDE, "--exact", "--nocapture", "--test-threads=1"]);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("LAMP_") {
            command.env_remove(name);
        }
    }
    for (name, value) in voice_environment(VOICE) {
        if name == "LAMP_ACTIONS_DIR" {
            command.env(name, folder.path());
        } else {
            command.env(name, value);
        }
    }
    for (name, value) in extra {
        command.env(name, value);
    }
    let output = command.env(CATALOGS, folder.path()).output().unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let found = |mark: &str| -> Vec<String> {
        said.lines()
            .filter_map(|line| line.split_once(mark).map(|(_, rest)| rest.to_owned()))
            .collect()
    };
    Product {
        executive,
        // A disabled skill's tool is never written (lamp_skills::tools_file).
        skill_tools: skills
            .iter()
            .filter(|skill| skill.enabled)
            .filter_map(|skill| skill.tool.clone())
            .collect(),
        declared: found(DECLARED),
        left_out: found(LEFT_OUT),
        live_refused: found(LIVE_REFUSED),
        chat: found(CHAT),
        reached: found(REACHED),
        cut: found(CUT),
        section_bytes: found(SECTION_BYTES),
        unplug: found(UNPLUG),
        parameter_bytes: found(PARAMETER_BYTES),
    }
}

/// #8002: with the product voice unit's environment (the make flow's five
/// switches on), `make_skill`'s parameters stay within
/// `lamp_voice::make_skill_local::PRODUCT_MOST_PARAMETERS_BYTES`, short of
/// the link's 4,096 by the room a later parameter needs.
#[test]
fn a_product_lamp_s_make_skill_parameters_leave_room_within_the_link() {
    let Product {
        parameter_bytes, ..
    } = product_with(&[]);
    let named = format!("{} ", lamp_voice::made_skill::MAKE);
    let bytes: usize = parameter_bytes
        .iter()
        .find_map(|line| line.strip_prefix(&named))
        .unwrap_or_else(|| panic!("no make_skill: {parameter_bytes:?}"))
        .parse()
        .unwrap();
    assert!(
        bytes <= lamp_voice::make_skill_local::PRODUCT_MOST_PARAMETERS_BYTES,
        "{bytes}"
    );
}

/// Every function the actions part and the product skills offer reaches a
/// product lamp's chat requests, on the product's second route, none left
/// out by order or by that route's own description bound (16,384 bytes,
/// #8756; not Live's 1,024), and the lamp's own are [`PRODUCT_FUNCTIONS`],
/// within that route's bound. Live's 32 (a per-lamp drop-in, not the
/// product's route) no longer bounds them since #3430: there the cut takes
/// the last past 32 and says so on the setup line. The skills' are reached
/// through `use_skill` alone (#2826), never by their own names.
#[test]
fn a_product_lamp_declares_every_function_it_has_within_the_bound() {
    let Product {
        executive,
        skill_tools,
        chat,
        reached,
        left_out,
        ..
    } = product_with(&[]);
    assert!(left_out.is_empty(), "left out by the link: {left_out:?}");
    // Recall is offered, though past Live's 1,024 with the memory profile (#9933).
    assert!(
        chat.iter().any(|told| told == lamp_voice::remember::RECALL),
        "{chat:?}"
    );
    for name in executive.iter().map(|function| function.name) {
        assert!(
            chat.iter().any(|told| told == name),
            "{name} is left out of a product lamp's chat requests, past {}: {chat:?}",
            lamp_voice::second_provider::MAX_TOOLS
        );
    }
    assert!(
        chat.iter().any(|told| told == lamp_voice::use_skill::NAME),
        "{chat:?}"
    );
    for name in &skill_tools {
        assert!(reached.contains(name), "{name}: {reached:?}");
    }
    for name in &reached {
        assert!(!chat.contains(name), "{name} by its own name: {chat:?}");
    }
    let routes_own = [
        lamp_voice::second_provider::net::search::NAME,
        lamp_voice::second_provider::net::search::FETCH,
        lamp_voice::second_provider::net::weather::NAME,
        lamp_voice::second_provider::LOOK_CALL,
    ];
    let lamps: Vec<&String> = chat
        .iter()
        .filter(|name| !routes_own.contains(&name.as_str()))
        .collect();
    println!(
        "A product lamp's chat request offers {} of the lamp's own functions (of at most {} in all): the voice's own {}, the actions part's {}, the skills' 1 ({} reaching {})",
        lamps.len(),
        lamp_voice::second_provider::MAX_TOOLS,
        lamps.len() - executive.len() - 1,
        executive.len(),
        lamp_voice::use_skill::NAME,
        reached.join(", ")
    );
    assert!(chat.len() <= lamp_voice::second_provider::MAX_TOOLS);
    assert_eq!(lamps.len(), PRODUCT_FUNCTIONS, "{chat:?}");
    // The product's voice has `LAMP_REPORTS=on` (#2862): the person can stop
    // reports and ask about them on the product's route.
    for name in [
        lamp_voice::reports_stop::NAME,
        lamp_voice::reports_stop::STATE_NAME,
    ] {
        assert!(chat.iter().any(|told| told == name), "{name}: {chat:?}");
    }
}

/// Every product skill's whole line is in `use_skill`'s section (#5790):
/// the model calls a skill from its line, so one cut to its name alone, or
/// left out, past the section's bound is one it no longer knows when to
/// call. The FAQ (`lamp_help`) among them, reached through `use_skill`.
/// Measured as a turn tells it, with each skill's `when` line, and whole:
/// none shortened either (#10552, Move's line among them).
#[test]
fn every_product_skill_s_line_is_whole_in_use_skill_s_section() {
    let Product {
        reached,
        cut,
        section_bytes,
        ..
    } = product_with(&[]);
    // The sizes, for the record (#10552): run with --nocapture to see them.
    println!("{SECTION_BYTES}{section_bytes:?}");
    assert_eq!(section_bytes.len(), 1, "{section_bytes:?}");
    assert!(cut.is_empty(), "cut from use_skill's lines: {cut:?}");
    assert!(
        reached.iter().any(|name| name == "lamp_help"),
        "{reached:?}"
    );
}

/// Migrate's #4595, option (b) (the first builder, 22:1x on 30 Oct): a lamp
/// with no `prepare_to_unplug` (`LAMP_UNPLUG` unset), told "I'm unplugging
/// you", says to turn it off from the app first (`LAMP_SHUTDOWN` on, as in
/// the product since #3697), or with that switch off, that pulling the plug
/// is the only way for now, naming no app. Since #5747 the product's skills
/// set `LAMP_UNPLUG=on`, so a product lamp offers the tool and is told
/// neither: it folds first.
#[test]
fn a_product_lamp_told_it_is_being_unplugged_folds_first() {
    let Product { chat, unplug, .. } = product_with(&[]);
    assert!(
        chat.iter().any(|name| name == lamp_voice::use_skill::NAME),
        "{chat:?}"
    );
    assert_eq!(unplug, ["none"]);
    assert_eq!(
        product_with(&[(lamp_msgs::SHUTDOWN_SWITCH, "off")]).unplug,
        ["none"]
    );
}

/// A product lamp's chat request (lamp-0c89, 21 Oct: "Lamp. Please dance
/// for me." answered "I've no legs to dance with" with no call, 32 tools
/// sent): the 31 above and the search, and Dance's `dance` among them.
/// Within the second route's own bound
/// (`lamp_voice::second_provider::MAX_TOOLS`), not Live's, nothing is left
/// out: the search's fetch is there too (lamp-4ace, 22 Oct, where Live's
/// bound left out the search itself). Since #2826 `dance` is reached
/// through `use_skill`.
#[test]
fn a_product_chat_request_offers_dance_at_the_bound() {
    let Product {
        declared,
        chat,
        reached,
        skill_tools,
        ..
    } = product_with(&[]);
    assert!(
        chat.len() <= lamp_voice::second_provider::MAX_TOOLS,
        "{chat:?}"
    );
    assert!(
        chat.iter()
            .any(|name| name == lamp_voice::second_provider::net::search::FETCH),
        "{chat:?}"
    );
    assert_eq!(
        skill_tools,
        [
            "dance",
            "prepare_to_unplug",
            "lamp_help",
            "set_pose",
            "move_lamp",
            "light_show",
            "light_scene",
            "point_light"
        ]
    );
    assert!(
        chat.iter().any(|name| name == lamp_voice::use_skill::NAME),
        "{chat:?}"
    );
    assert!(reached.iter().any(|name| name == "dance"), "{reached:?}");
    // A lamp's drop-in with the switch off: `dance` by its own name again.
    let off = product_with(&[(lamp_voice::use_skill::ENVIRONMENT, "off")]);
    assert!(
        off.chat.iter().any(|name| name == "dance"),
        "{:?}",
        off.chat
    );
    assert!(off.reached.is_empty(), "{:?}", off.reached);
    assert!(
        chat.iter()
            .any(|name| name == lamp_voice::second_provider::net::search::NAME),
        "{chat:?}"
    );
    // The product's full look (#2791's product half): a spoken turn's look.
    assert!(
        chat.iter()
            .any(|name| name == lamp_voice::second_provider::LOOK_CALL),
        "{chat:?}"
    );
    // A Live session's functions are all in the chat request too; the chat
    // request has the room Live's 32 doesn't (#3430).
    for name in &declared {
        assert!(chat.contains(name), "{name}: {chat:?}");
    }
}

/// The reviewer's P3 on #1906: with `LAMP_REPORTS=on` the product voice
/// declares its two reports functions too, `reports_stop` and
/// `reports_state`, before the actions part's and the skills'. Then the
/// voice's own 15, the actions part's 17 and Dance's are 33, and the chat
/// request's search makes 35. By the owner's rule (on #2614) Dance's, a
/// core skill's function, is never the one cut, and by the first builder's
/// on #2644 neither are the actions part's nor `reports_stop`: the chat
/// request leaves out the search's fetch, the time elsewhere and
/// `reports_state`, a Live session `reports_state` alone, with no error
/// line, and `dance` stays in both. Since the second route's own bound
/// (22 Oct) its chat request leaves none of them out; a Live session still
/// leaves out `reports_state`, and since the memory profile (#9933) its
/// link refuses `recall` too, since `LAMP_NEXT_WEEKDAY_NEXT_WEEK` (#9674)
/// `remember` as well, and since `LAMP_MAKE_STANDING_TOLD` (#10046)
/// `make_skill`, each with the product unit's whole environment. Since #2826 Dance's is reached through
/// `use_skill`, which is a core name in both and never the one cut.
#[test]
fn with_reports_on_dance_stays_at_the_bound() {
    let Product {
        executive,
        skill_tools,
        declared,
        left_out,
        live_refused,
        chat,
        reached,
        ..
    } = product_with(&[(lamp_voice::reports_stop::ENVIRONMENT, "on")]);
    assert_eq!(
        skill_tools,
        [
            "dance",
            "prepare_to_unplug",
            "lamp_help",
            "set_pose",
            "move_lamp",
            "light_show",
            "light_scene",
            "point_light"
        ]
    );
    assert!(
        chat.len() > lamp_gemini::MAX_TOOLS && chat.len() <= lamp_voice::second_provider::MAX_TOOLS,
        "{chat:?}"
    );
    assert!(
        chat.iter().any(|told| told == lamp_voice::use_skill::NAME),
        "{chat:?}"
    );
    assert!(reached.iter().any(|told| told == "dance"), "{reached:?}");
    for kept in [
        lamp_voice::second_provider::net::search::FETCH,
        lamp_voice::reports_stop::STATE_NAME,
    ] {
        assert!(chat.iter().any(|told| told == kept), "{kept}: {chat:?}");
    }
    for name in [
        lamp_voice::reports_stop::NAME,
        lamp_voice::second_provider::net::search::NAME,
    ]
    .into_iter()
    .chain(executive.iter().map(|function| function.name))
    {
        assert!(chat.iter().any(|told| told == name), "{name}: {chat:?}");
    }

    assert!(left_out.is_empty(), "left out by the link: {left_out:?}");
    // On a Live drop-in (not the product's route, #8785) Live's link refuses
    // recall, remember and make_skill: with the product's memory profile
    // recall's description is 1,056 bytes (`LAMP_MEMORY_HITS_TOLD`'s
    // opening, `remember::recall_tool`, beside the span and `history`),
    // remember's 1,097 (`LAMP_NEXT_WEEKDAY_NEXT_WEEK`'s
    // `remember::on::NEXT_WEEK_DESCRIBED`, after `on::DESCRIBED`) and
    // make_skill's 2,225. Restoring skill questions (#10529) removes the
    // 93-byte immediate-action instruction and adds 23 bytes to explain
    // script consent. The full unit environment includes `LAMP_MAKE_STANDING_TOLD`
    // (#10046), which the Live provider worker never receives. See
    // `a_standing_ask_told_make_skill_is_past_live_alone`.
    // All three exceed Live's 1,024-byte limit. The product's
    // route holds its own 16,384 (`second_provider::MOST_DESCRIPTION_BYTES`)
    // and leaves none out (above), so a Live session has three fewer than
    // its bound. Said here so a change on Live is seen.
    assert_eq!(
        live_refused,
        [
            format!("{} (1097 bytes described)", lamp_voice::remember::REMEMBER),
            format!("{} (1056 bytes described)", lamp_voice::remember::RECALL),
            format!("{} (2225 bytes described)", lamp_voice::made_skill::MAKE),
        ],
    );
    assert_eq!(declared.len(), lamp_gemini::MAX_TOOLS - 3, "{declared:?}");
    assert!(
        declared
            .iter()
            .any(|told| told == lamp_voice::use_skill::NAME),
        "{declared:?}"
    );
    assert!(
        !declared
            .iter()
            .any(|told| told == lamp_voice::reports_stop::STATE_NAME),
        "{declared:?}"
    );
    // On Live, a per-lamp drop-in, `reports_stop` and Dance's are never the
    // ones cut. Past 32 the actions part's last are taken out before the cut
    // there, and the error line names only what the cut took (here
    // `reports_state`): a Live limit, not the product's. The product's route
    // offers every one of them (above, #3430).
    assert!(
        declared
            .iter()
            .any(|told| told == lamp_voice::reports_stop::NAME),
        "{declared:?}"
    );
}

/// #10046: `LAMP_MAKE_STANDING_TOLD` (on in the product) tells `make_skill`
/// a standing ask past Live's 1,024 bytes. With the product unit's whole
/// environment, as for recall, Live's link refuses it and never declares
/// it: counted as Live-refused, not a product failure (the provider worker,
/// which declares a Live session, never gets the switch). The product's route keeps it
/// within its own description bound (16,384, `MOST_DESCRIPTION_BYTES`),
/// never left out.
#[test]
fn a_standing_ask_told_make_skill_is_past_live_alone() {
    let Product {
        declared,
        left_out,
        live_refused,
        chat,
        ..
    } = product_with(&[]);
    let make = lamp_voice::made_skill::MAKE;
    assert!(
        live_refused
            .iter()
            .any(|why| why.starts_with(&format!("{make} ("))),
        "{live_refused:?}"
    );
    assert!(!declared.iter().any(|told| told == make), "{declared:?}");
    assert!(chat.iter().any(|told| told == make), "{chat:?}");
    assert!(left_out.is_empty(), "left out by the route: {left_out:?}");
}

/// Read the actual generic unit through the voice's flag parser and
/// declaration path, in a child so no test shares its environment.
#[test]
fn the_generic_voice_declares_the_clock_and_receives_time_and_session_context() {
    const CHILD: &str = "LAMP_TEST_GENERIC_CLOCK";
    const TEST: &str = "the_generic_voice_declares_the_clock_and_receives_time_and_session_context";
    if std::env::var_os(CHILD).is_some() {
        let flags = lamp_voice::tools::arguments_from_environment();
        let (settings, rest) = lamp_voice::tools::take(&flags).unwrap();
        assert!(rest.is_empty(), "{rest:?}");
        assert!(settings.decline && settings.clock && settings.places);
        let declared = lamp_voice::tools::declared(&settings);
        let clock = declared
            .iter()
            .find(|tool| tool.name == lamp_voice::tools::THE_TIME)
            .expect("the generic voice offers no clock function");
        assert!(clock.parameters.as_ref().unwrap()["properties"]["place"].is_object());
        assert_eq!(
            lamp_voice::tools::route(&settings, lamp_voice::tools::THE_TIME),
            lamp_voice::tools::Route::Clock
        );
        // The real opening-note path either names the local time or says
        // the kernel clock is unset; neither needs a product-only file.
        let note = lamp_voice::local_time::told_here(settings.clock, settings.places)
            .expect("the generic voice has no time context");
        assert!(note.contains("The time"), "{note}");
        let kernel = std::env::var(lamp_voice::local_time::KERNEL_CLOCK_ENVIRONMENT).unwrap();
        assert!(lamp_voice::local_time::unset(Some(&kernel), Some(false)));
        let session = lamp_voice::session_fact::arguments_from_environment();
        let (enabled, rest) = lamp_voice::session_fact::take(&session);
        assert!(enabled && rest.is_empty());
        assert!(lamp_gemini::wire::encode_context(lamp_voice::session_fact::FACT).is_ok());
        return;
    }
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args([TEST, "--exact", "--nocapture", "--test-threads=1"]);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("LAMP_") {
            command.env_remove(name);
        }
    }
    for (name, value) in voice_environment(include_str!("../../../deploy/units/lamp-voice.service"))
    {
        command.env(name, value);
    }
    let output = command.env(CHILD, "1").output().unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
