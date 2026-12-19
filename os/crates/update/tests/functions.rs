//! The functions a product lamp's voice tells each session of, with every
//! product skill installed. A session takes at most `pai_gemini::MAX_TOOLS`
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
//! of `install::PRODUCT_SKILLS` as install writes them and `pai-skills`
//! writes their tools.
use pai_update::install;
use std::process::Command;

const VOICE: &str = include_str!("../../../deploy/product/pai-voice.service");
/// Set only for the run in a process of its own: the folder of the
/// catalogs it reads, there as the product's `PAI_ACTIONS_DIR`.
const CATALOGS: &str = "PAI_TEST_PRODUCT_CATALOGS";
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
/// (`PAI_USE_SKILL=on` in the product since #2826), by its own name.
const REACHED: &str = "reached: ";
/// Each skill whose line `use_skill`'s section does not tell whole
/// (shortened, named alone or left out) past its bound
/// (`pai_voice::use_skill::SECTION_MOST_BYTES`), as a turn tells it: with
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
/// `pai-services`' tools folder in the catalogs' folder: on a lamp it is
/// `pai_voice::services::FOLDER`, and the product's `PAI_SERVICES=on`
/// tells its three functions (#7433: without it this run counted three
/// fewer than a lamp's voice tells).
const SERVICES: &str = "services";

/// The lamp's own functions a product lamp's chat request offers now, on the
/// product's route (`PAI_VOICE_ROUTE=second`, bound
/// `pai_voice::second_provider::MAX_TOOLS`): the voice's own 36 (the
/// voice asked out loud's `change_voice` beside it, #10737, with
/// `PAI_CHOSEN_VOICE` on in the product; before it 35: the language asked out loud's `change_language`
/// since #10737, declared wherever root's change helper's socket is, a
/// set-up lamp; before it 34:
/// the desk
/// time's `desk_time` since `PAI_DESK_TIME` is on in the product, #7694,
/// and before it 33: a made skill's change, `change_skill`, beside `make_skill` since #8008, so
/// `make_skill`'s parameters stay within
/// `pai_voice::make_skill_local::PRODUCT_MOST_PARAMETERS_BYTES`; before
/// it 32: seen activity's `look_at_my_desk` and `stop_looking_at_my_desk`,
/// #6543, its
/// `offer_desk_noticing` not, `PAI_SEEN_VOICE_OFFER` being off in the
/// product, and before them 30: pai-services'
/// `services_connected`, `service_read` and `service_write` since
/// `PAI_SERVICES` is on in the product, and before them 27, with
/// onboarding's two and memory's `forget_everything` since 25 Oct,
/// reports' `reports_stop` and `reports_state` since #2862, a made
/// skill's `make_skill` since fourteen-P15 (its `put_on_made_skill` gone
/// since #5977: a made skill goes on as soon as it is kept), and
/// the Harness sign-in's `sign_in_computer` and `sign_in_answer` since
/// `PAI_TASKS_SIGN_IN` is on in the product, #5198, a person's role's
/// `set_role` and `end_role` since `PAI_MEMORY_ROLE` is on in the
/// product, the memory owner's call of 9 Nov, and a face from a photo's
/// `photo_face_yes` and `photo_face_no` since `PAI_PHOTO_FACES` is on in
/// the product, #5750, and Harness's `harness_status` since
/// `PAI_TASKS_HARNESS_STATUS` is on in the product, #6061, and the asked
/// sleep's `go_to_sleep` since `PAI_SLEEP_ASKED` is on in the product,
/// #6853, and `stop_agent_task` since stopping work by voice is always on
/// with the tasks part, #8995), the
/// actions part's 18 (`move_reminder` among them) and the skills' 1: `use_skill`, which reaches every
/// skill's function (`PAI_USE_SKILL=on` since #2826; Dance's `dance`,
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
/// the product voice unit's environment and no inherited `PAI_` or legacy `LAMP_` setting, as
/// the voice's provider worker works it out: its flags from that
/// environment, its memory started (the rules' functions are told only
/// then), a Live session's functions, the product's second route's, and
/// what that route would refuse of them, by its own description bound
/// (`pai_voice::second_provider::MOST_DESCRIPTION_BYTES`, #8756). Does
/// nothing in any other run.
#[test]
fn the_product_voice_s_functions_in_a_process_of_their_own() {
    if std::env::var_os(CATALOGS).is_none() {
        return;
    }
    let mut flags = pai_voice::tools::arguments_from_environment();
    // pai-services' folder as a lamp has it, here beside the catalogs.
    if let Some(at) = flags
        .iter()
        .position(|flag| flag == pai_voice::services::FLAG)
    {
        flags[at + 1] = std::path::Path::new(&std::env::var_os(CATALOGS).unwrap())
            .join(SERVICES)
            .to_string_lossy()
            .into_owned();
    }
    // The language asked out loud: declared on a set-up lamp, where the
    // change helper's socket is, which no build machine has. Passed where
    // `take` reads it, right after the sleep's flag.
    if !flags
        .iter()
        .any(|flag| flag == pai_voice::language_asked::FLAG)
    {
        let at = flags
            .iter()
            .position(|flag| flag == pai_voice::sleep_asked::FLAG)
            .expect("the product's sleep flag");
        flags.insert(at + 1, pai_voice::language_asked::FLAG.to_owned());
        // The voice's beside it, as the product's chosen-voice switch says.
        if std::env::var(pai_msgs::chosen_voice::ENVIRONMENT).as_deref() == Ok("on") {
            flags.insert(at + 2, pai_voice::language_asked::VOICE_FLAG.to_owned());
        }
    }
    let (settings, rest) = pai_voice::tools::take(&flags).unwrap();
    assert!(rest.is_empty(), "{rest:?}");
    if let Some(socket) = &settings.memory {
        pai_voice::remember::start(socket.clone(), None);
    }
    let declared = pai_voice::tools::declared(&settings);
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
    let (kept, refused) = pai_voice::tools::admitted(declared);
    for tool in kept {
        println!("{DECLARED}{}", tool.name);
    }
    for why in refused {
        println!("{LIVE_REFUSED}{why}");
    }
    // The product's route (PAI_VOICE_ROUTE=second): its chat requests add
    // the web search's functions, PAI_SECOND_SEARCH=deepseek's two.
    let mut search =
        match std::env::var(pai_voice::second_provider::worker::SEARCH_ENVIRONMENT).as_deref() {
            Ok("deepseek") => pai_voice::second_provider::net::search::Search::deepseek("test")
                .unwrap()
                .declarations(),
            _ => Vec::new(),
        };
    // The weather's, beside the search's, as the worker always adds it
    // (#7433).
    search.push(pai_voice::second_provider::net::weather::declaration());
    // A spoken turn's look, as the worker offers it: with a full look
    // (#2905), which a voice given eyes takes from `camera/image` (#10152);
    // the product gives it eyes (`PAI_EYES_WHO_SOCKET`).
    let look = pai_voice::sight::looks();
    let chat = pai_voice::second_provider::worker::chat_tools(&settings, &search, look);
    for (at, tool) in chat.iter().enumerate() {
        // Held to the product route's own description bound, not Live's
        // 1,024 (#8756): with the memory profile's switches (#9933)
        // `recall` is past Live's and well within this one.
        if tool
            .validate_within(pai_voice::second_provider::MOST_DESCRIPTION_BYTES)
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
        let named = format!("{}:", pai_voice::use_skill::NAME);
        for reached in pai_voice::use_skill::reached(tool) {
            if let Some(skill) = reached.strip_prefix(&named) {
                println!("{REACHED}{skill}");
            }
        }
    }
    let skills = pai_voice::tools::skill_tools(&settings);
    let core = pai_voice::tools::core_skills(&settings);
    let offered = pai_voice::use_skill::offered(&skills);
    let whens = pai_voice::tools::skill_whens(&settings);
    let cut = pai_voice::use_skill::cut_told(offered, &core, &whens);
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
        pai_voice::use_skill::section_told(offered, &core, &whens).len(),
        pai_voice::use_skill::section(offered, &core).len(),
        pai_voice::use_skill::SECTION_MOST_BYTES
    );
    let told =
        pai_voice::without_a_tool::for_declared(&chat, settings.shutdown_from_app, settings.head);
    let unplug = if told.contains(pai_voice::without_a_tool::NO_UNPLUG_APP) {
        "app"
    } else if told.contains(pai_voice::without_a_tool::NO_UNPLUG) {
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
    executive: Vec<pai_actions::Function>,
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
    // there, and Schedule's (the product's PAI_SCHEDULE_TOOLS=on).
    let mut executive = pai_actions::catalog(true, true);
    executive.extend(pai_actions::schedule::catalog());
    std::fs::write(
        folder.path().join(pai_voice::tools::CATALOG_FILE),
        pai_actions::catalog_file(&executive),
    )
    .unwrap();
    // The skills' tools beside it, as `pai-skills --tools-dir` writes them.
    // The skills as install writes them, so those it installs off are off.
    let installed = tempfile::tempdir().unwrap();
    for (path, text) in install::SETTINGS {
        if let Some(file) = path.strip_prefix("/var/lib/pai/skills/") {
            let at = installed.path().join(file);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }
    }
    let skills: Vec<pai_skills::Skill> = install::PRODUCT_SKILLS
        .iter()
        // The product's skills set PAI_UNPLUG=on (#5747), so the runtime
        // catalog keeps prepare-unplug, as this fixture does.
        .map(|name| pai_skills::load(&installed.path().join(name)).unwrap())
        .collect();
    // pai-services' catalog, as its folder lists it on a lamp: the voice
    // takes only its three names from it.
    let services = folder.path().join(SERVICES);
    std::fs::create_dir(&services).unwrap();
    std::fs::write(
        services.join(pai_voice::tools::CATALOG_FILE),
        serde_json::json!({
            "tools": pai_voice::services::NAMES
                .iter()
                .map(|name| serde_json::json!({"name": name, "description": "A linked service."}))
                .collect::<Vec<_>>()
        })
        .to_string(),
    )
    .unwrap();
    let beside = folder.path().join(pai_voice::tools::SKILLS_DIR);
    std::fs::create_dir(&beside).unwrap();
    std::fs::write(
        beside.join(pai_voice::tools::CATALOG_FILE),
        pai_skills::tools_file(&skills).to_string(),
    )
    .unwrap();

    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args([VOICE_SIDE, "--exact", "--nocapture", "--test-threads=1"]);
    for (name, _) in std::env::vars_os() {
        let key = name.to_string_lossy();
        if key.starts_with("PAI_") || key.starts_with("LAMP_") {
            command.env_remove(name);
        }
    }
    for (name, value) in voice_environment(VOICE) {
        if name == "PAI_ACTIONS_DIR" {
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
        // A disabled skill's tool is never written (pai_skills::tools_file).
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
/// `pai_voice::make_skill_local::PRODUCT_MOST_PARAMETERS_BYTES`, short of
/// the link's 4,096 by the room a later parameter needs.
#[test]
fn a_product_lamp_s_make_skill_parameters_leave_room_within_the_link() {
    let Product {
        parameter_bytes, ..
    } = product_with(&[]);
    let named = format!("{} ", pai_voice::made_skill::MAKE);
    let bytes: usize = parameter_bytes
        .iter()
        .find_map(|line| line.strip_prefix(&named))
        .unwrap_or_else(|| panic!("no make_skill: {parameter_bytes:?}"))
        .parse()
        .unwrap();
    assert!(
        bytes <= pai_voice::make_skill_local::PRODUCT_MOST_PARAMETERS_BYTES,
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
        chat.iter().any(|told| told == pai_voice::remember::RECALL),
        "{chat:?}"
    );
    for name in executive.iter().map(|function| function.name) {
        assert!(
            chat.iter().any(|told| told == name),
            "{name} is left out of a product lamp's chat requests, past {}: {chat:?}",
            pai_voice::second_provider::MAX_TOOLS
        );
    }
    assert!(
        chat.iter().any(|told| told == pai_voice::use_skill::NAME),
        "{chat:?}"
    );
    for name in &skill_tools {
        assert!(reached.contains(name), "{name}: {reached:?}");
    }
    for name in &reached {
        assert!(!chat.contains(name), "{name} by its own name: {chat:?}");
    }
    let routes_own = [
        pai_voice::second_provider::net::search::NAME,
        pai_voice::second_provider::net::search::FETCH,
        pai_voice::second_provider::net::weather::NAME,
        pai_voice::second_provider::LOOK_CALL,
    ];
    let lamps: Vec<&String> = chat
        .iter()
        .filter(|name| !routes_own.contains(&name.as_str()))
        .collect();
    println!(
        "A product lamp's chat request offers {} of the lamp's own functions (of at most {} in all): the voice's own {}, the actions part's {}, the skills' 1 ({} reaching {})",
        lamps.len(),
        pai_voice::second_provider::MAX_TOOLS,
        lamps.len() - executive.len() - 1,
        executive.len(),
        pai_voice::use_skill::NAME,
        reached.join(", ")
    );
    assert!(chat.len() <= pai_voice::second_provider::MAX_TOOLS);
    assert_eq!(lamps.len(), PRODUCT_FUNCTIONS, "{chat:?}");
    // The product's voice has `PAI_REPORTS=on` (#2862): the person can stop
    // reports and ask about them on the product's route.
    for name in [
        pai_voice::reports_stop::NAME,
        pai_voice::reports_stop::STATE_NAME,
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
/// with no `prepare_to_unplug` (`PAI_UNPLUG` unset), told "I'm unplugging
/// you", says to turn it off from the app first (`PAI_SHUTDOWN` on, as in
/// the product since #3697), or with that switch off, that pulling the plug
/// is the only way for now, naming no app. Since #5747 the product's skills
/// set `PAI_UNPLUG=on`, so a product lamp offers the tool and is told
/// neither: it folds first.
#[test]
fn a_product_lamp_told_it_is_being_unplugged_folds_first() {
    let Product { chat, unplug, .. } = product_with(&[]);
    assert!(
        chat.iter().any(|name| name == pai_voice::use_skill::NAME),
        "{chat:?}"
    );
    assert_eq!(unplug, ["none"]);
    assert_eq!(
        product_with(&[(pai_msgs::SHUTDOWN_SWITCH, "off")]).unplug,
        ["none"]
    );
}

/// A product lamp's chat request (lamp-0c89, 21 Oct: "Lamp. Please dance
/// for me." answered "I've no legs to dance with" with no call, 32 tools
/// sent): the 31 above and the search, and Dance's `dance` among them.
/// Within the second route's own bound
/// (`pai_voice::second_provider::MAX_TOOLS`), not Live's, nothing is left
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
        chat.len() <= pai_voice::second_provider::MAX_TOOLS,
        "{chat:?}"
    );
    assert!(
        chat.iter()
            .any(|name| name == pai_voice::second_provider::net::search::FETCH),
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
        chat.iter().any(|name| name == pai_voice::use_skill::NAME),
        "{chat:?}"
    );
    assert!(reached.iter().any(|name| name == "dance"), "{reached:?}");
    // A lamp's drop-in with the switch off: `dance` by its own name again.
    let off = product_with(&[(pai_voice::use_skill::ENVIRONMENT, "off")]);
    assert!(
        off.chat.iter().any(|name| name == "dance"),
        "{:?}",
        off.chat
    );
    assert!(off.reached.is_empty(), "{:?}", off.reached);
    assert!(
        chat.iter()
            .any(|name| name == pai_voice::second_provider::net::search::NAME),
        "{chat:?}"
    );
    // The product's full look (#2791's product half): a spoken turn's look.
    assert!(
        chat.iter()
            .any(|name| name == pai_voice::second_provider::LOOK_CALL),
        "{chat:?}"
    );
    // A Live session's functions are all in the chat request too; the chat
    // request has the room Live's 32 doesn't (#3430).
    for name in &declared {
        assert!(chat.contains(name), "{name}: {chat:?}");
    }
}

/// The reviewer's P3 on #1906: with `PAI_REPORTS=on` the product voice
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
/// link refuses `recall` too, since `PAI_NEXT_WEEKDAY_NEXT_WEEK` (#9674)
/// `remember` as well, and since `PAI_MAKE_STANDING_TOLD` (#10046)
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
    } = product_with(&[(pai_voice::reports_stop::ENVIRONMENT, "on")]);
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
        chat.len() > pai_gemini::MAX_TOOLS && chat.len() <= pai_voice::second_provider::MAX_TOOLS,
        "{chat:?}"
    );
    assert!(
        chat.iter().any(|told| told == pai_voice::use_skill::NAME),
        "{chat:?}"
    );
    assert!(reached.iter().any(|told| told == "dance"), "{reached:?}");
    for kept in [
        pai_voice::second_provider::net::search::FETCH,
        pai_voice::reports_stop::STATE_NAME,
    ] {
        assert!(chat.iter().any(|told| told == kept), "{kept}: {chat:?}");
    }
    for name in [
        pai_voice::reports_stop::NAME,
        pai_voice::second_provider::net::search::NAME,
    ]
    .into_iter()
    .chain(executive.iter().map(|function| function.name))
    {
        assert!(chat.iter().any(|told| told == name), "{name}: {chat:?}");
    }

    assert!(left_out.is_empty(), "left out by the link: {left_out:?}");
    // On a Live drop-in (not the product's route, #8785) Live's link refuses
    // recall, remember and make_skill: with the product's memory profile
    // recall's description is 1,056 bytes (`PAI_MEMORY_HITS_TOLD`'s
    // opening, `remember::recall_tool`, beside the span and `history`),
    // remember's 1,097 (`PAI_NEXT_WEEKDAY_NEXT_WEEK`'s
    // `remember::on::NEXT_WEEK_DESCRIBED`, after `on::DESCRIBED`) and
    // make_skill's 2,297 (with #10680's calm-down and timed-light make
    // text). Restoring skill questions (#10529) removes the 93-byte
    // immediate-action instruction and adds 23 bytes to explain script
    // consent. The full unit environment includes `PAI_MAKE_STANDING_TOLD`
    // (#10046), which the Live provider worker never receives. See
    // `a_standing_ask_told_make_skill_is_past_live_alone`.
    // All three exceed Live's 1,024-byte limit. The product's
    // route holds its own 16,384 (`second_provider::MOST_DESCRIPTION_BYTES`)
    // and leaves none out (above), so a Live session has three fewer than
    // its bound. Said here so a change on Live is seen.
    assert_eq!(
        live_refused,
        [
            format!("{} (1097 bytes described)", pai_voice::remember::REMEMBER),
            format!("{} (1056 bytes described)", pai_voice::remember::RECALL),
            format!("{} (2297 bytes described)", pai_voice::made_skill::MAKE),
        ],
    );
    assert_eq!(declared.len(), pai_gemini::MAX_TOOLS - 3, "{declared:?}");
    assert!(
        declared
            .iter()
            .any(|told| told == pai_voice::use_skill::NAME),
        "{declared:?}"
    );
    assert!(
        !declared
            .iter()
            .any(|told| told == pai_voice::reports_stop::STATE_NAME),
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
            .any(|told| told == pai_voice::reports_stop::NAME),
        "{declared:?}"
    );
}

/// #10046: `PAI_MAKE_STANDING_TOLD` (on in the product) tells `make_skill`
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
    let make = pai_voice::made_skill::MAKE;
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
    const CHILD: &str = "PAI_TEST_GENERIC_CLOCK";
    const TEST: &str = "the_generic_voice_declares_the_clock_and_receives_time_and_session_context";
    if std::env::var_os(CHILD).is_some() {
        let flags = pai_voice::tools::arguments_from_environment();
        let (settings, rest) = pai_voice::tools::take(&flags).unwrap();
        assert!(rest.is_empty(), "{rest:?}");
        assert!(settings.decline && settings.clock && settings.places);
        let declared = pai_voice::tools::declared(&settings);
        let clock = declared
            .iter()
            .find(|tool| tool.name == pai_voice::tools::THE_TIME)
            .expect("the generic voice offers no clock function");
        assert!(clock.parameters.as_ref().unwrap()["properties"]["place"].is_object());
        assert_eq!(
            pai_voice::tools::route(&settings, pai_voice::tools::THE_TIME),
            pai_voice::tools::Route::Clock
        );
        // The real opening-note path either names the local time or says
        // the kernel clock is unset; neither needs a product-only file.
        let note = pai_voice::local_time::told_here(settings.clock, settings.places)
            .expect("the generic voice has no time context");
        assert!(note.contains("The time"), "{note}");
        let kernel = std::env::var(pai_voice::local_time::KERNEL_CLOCK_ENVIRONMENT).unwrap();
        assert!(pai_voice::local_time::unset(Some(&kernel), Some(false)));
        let session = pai_voice::session_fact::arguments_from_environment();
        let (enabled, rest) = pai_voice::session_fact::take(&session);
        assert!(enabled && rest.is_empty());
        assert!(pai_gemini::wire::encode_context(pai_voice::session_fact::FACT).is_ok());
        return;
    }
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args([TEST, "--exact", "--nocapture", "--test-threads=1"]);
    for (name, _) in std::env::vars_os() {
        let key = name.to_string_lossy();
        if key.starts_with("PAI_") || key.starts_with("LAMP_") {
            command.env_remove(name);
        }
    }
    for (name, value) in voice_environment(include_str!("../../../deploy/units/pai-voice.service"))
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
