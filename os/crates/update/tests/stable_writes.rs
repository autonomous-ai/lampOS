//! Stable 21233 (0fc31b4f00). Compare output, including comments, before a
//! source rename can turn a known installed file into an apparent local edit.
//! The fixture provenance and deliberate exceptions are in docs/updates.md.

use std::{collections::BTreeMap, fs, path::Path, process::Command, sync::OnceLock};

use pai_update::{
    agent_ns::{self, wrapper},
    harness_install, hermes_gateway,
    hermes_install::{self, Shown},
    install, openclaw_install, sdk_tree, tap_install, writer_unit,
};

// Use the installers' final output, including edits applied to the templates.
fn generated(mut check: impl FnMut(&str, &[u8])) {
    for (name, text) in install::PRODUCT {
        check(&format!("product/{name}"), text.as_bytes());
    }
    check("install-harness.sh", harness_install::product::INSTALLER);
    check("install-hermes.sh", hermes_install::INSTALLER);
    for (name, text) in [
        ("exit-note.conf", install::EXIT_NOTE),
        (
            install::TMPFILES_PATH
                .strip_prefix("/etc/tmpfiles.d/")
                .unwrap(),
            install::TMPFILES,
        ),
        (writer_unit::UNIT, writer_unit::TEXT),
        (harness_install::UNIT, harness_install::TEXT),
        (tap_install::START_UNIT, tap_install::START_UNIT_TEXT),
        ("sysstat.conf", install::SYSSTAT_DROPIN),
        ("timesyncd.conf", install::TIMESYNCD),
        ("fast-time.conf", install::FAST_TIME),
        ("dhcpcd.exit-hook", install::LEASE_HOOK),
        ("harness-hook", agent_ns::HOOK_SHIM_TEXT),
        ("hermes-run-env.sh", hermes_install::RUN_ENV_TEXT),
    ] {
        check(name, text.as_bytes());
    }
    for engine in tap_install::ENGINES {
        check(engine.name, engine.wrapper_text.as_bytes());
    }
    for skills in [false, true] {
        for (tasks, one_path) in [(false, false), (true, false), (true, true)] {
            let shown = Shown {
                skills,
                tasks,
                one_path,
            };
            let variant = format!("skills-{skills}-tasks-{tasks}-one-path-{one_path}");
            let mut script = |name: &str, text: String| {
                check(&format!("{variant}/{name}"), text.as_bytes());
            };
            script("hermes", hermes_install::wrapper_for(shown));
            let (path, namespace) = hermes_install::ns_for(shown);
            if one_path {
                assert_eq!(path, wrapper::NS);
                assert_eq!(namespace, wrapper::ns_text(shown));
            } else {
                assert_eq!(path, hermes_install::NS);
                script("hermes-ns", namespace);
            }
            script("hermes-gateway-ns", hermes_gateway::ns_text(shown));
            script(hermes_gateway::UNIT, hermes_gateway::unit_text(shown));
            script("openclaw", openclaw_install::wrapper_text_for(shown));
            script("openclaw-ns", openclaw_install::ns_text(shown));
            script(
                openclaw_install::UNIT,
                openclaw_install::unit_text_for(shown),
            );
            script("agent-ns", wrapper::ns_text(shown));
            script(
                "example-agent",
                wrapper::text_for("example", shown).unwrap(),
            );
            for engine in tap_install::ENGINES {
                script(
                    &format!("{}-ns", engine.name),
                    tap_install::ns_text(engine, shown),
                );
            }
        }
    }
}

const STABLE: &str = "tests/fixtures/21233";

/// Deliberate, reviewed edits to installed units since 21233 (docs/updates.md):
/// the fixture, the exact 21233 text after the installed-name replay, and what
/// replaces it, applied in order after the compatibility edits below.
/// Each 21233 text must be there once, so the rest of the file is held to its
/// shipped bytes.
const CHANGED: &[(&str, &str, &str)] = &[
    // #10152: pai-control asks `pose` and `status` on the bus's npu/app, so
    // pai-npu takes no --socket and serves no npu.sock.
    (
        "product/pai-npu.service",
        "ExecStart=/opt/pai/npu/current/pai-npu serve --socket /run/pai-npu/npu.sock --state",
        "# pai-control asks `pose` and `status` on the bus's private call npu/app, an app's JPEG attached (#10152,\n\
         # docs/npu.md): no socket of its own.\n\
         ExecStart=/opt/pai/npu/current/pai-npu serve --state",
    ),
    (
        "product/pai-control.service",
        "# `pose` (#7415, docs/npu.md): forwarded to pai-npu's /run/pai-npu/npu.sock (lampos's, 0700).\n\
         # Connecting needs no\n\
         # ReadWritePaths= (as the body's and the voice's sockets).\n",
        "# `pose` (#7415, docs/npu.md): asked of pai-npu on the bus's private call npu/app (#10152), the app's JPEG\n\
         # attached as a sealed memory file; the bus root is already writable here (--bus-root).\n",
    ),
    // #11536 (#10751): with no setup account (a robot set up on the network it
    // is already on), pai-cloud runs the agents' forwarder alone with the
    // voice's key: no account condition, an empty account credential, and
    // os-server stopped only when setup's account is there.
    (
        "product/pai-cloud.service",
        "# Not before setup has finished (#806), and only with setup's account, the voice's key and\n\
         # lamp-update's state to hand in: without them it has nothing to say who the lamp is.\n\
         ConditionPathExists=/var/lib/pai-setup/done\n\
         ConditionPathExists=/etc/pai/setup/backend.json\n",
        "# Not before setup has finished (#806), and only with the voice's key and lamp-update's state\n\
         # to hand in. Without setup's account (a robot set up on the network it is already on, #10751)\n\
         # it runs the agents' forwarder alone, with the voice's key, so Hermes and OpenClaw reach the\n\
         # model as on a lamp, with no Backend pairing; nothing that needs the account runs.\n\
         ConditionPathExists=/var/lib/pai-setup/done\n",
    ),
    (
        "product/pai-cloud.service",
        "ExecStartPre=-+/usr/bin/systemctl stop os-server.service\n",
        "# Only with setup's account: without it pai-cloud is the forwarder alone and never on the broker,\n\
         # so it must not stop os-server (#1418).\n\
         ExecStartPre=-+/bin/sh -c 'test -e /etc/pai/setup/backend.json || exit 0; exec /usr/bin/systemctl stop os-server.service'\n",
    ),
    (
        "product/pai-cloud.service",
        "# the voice's key (the ping's bearer) and lamp-update's state (the build, for `version`).\n",
        "# the voice's key (the ping's bearer) and lamp-update's state (the build, for `version`).\n\
         # No account (#10751): an empty one, which pai-cloud reads as none.\n\
         SetCredential=account:\\n\n",
    ),
];

// Replay the reviewed name map on the historical inputs only. The updater
// switches and recovery slices stay literal. Build all six agent layouts once.
fn expected_files() -> &'static BTreeMap<String, String> {
    static FILES: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    FILES.get_or_init(|| {
        let output = Command::new("python3")
            .args([
                "-I",
                "-B",
                "-c",
                r#"
import json, pathlib, runpy, sys
sys.path.insert(0, '../../tools')
tool = runpy.run_path('../../tools/rename-installed.py')
replay = tool['Replay'](json.loads(tool['MAP'].read_bytes()))
root = pathlib.Path(sys.argv[1])
files = {}
def add(key, text):
    if key in files:
        raise ValueError('duplicate fixture ' + key)
    files[key] = text

for path in root.rglob('*.fixture'):
    name = path.relative_to(root).with_suffix('').as_posix()
    folder, _, leaf = name.rpartition('/')
    text = path.read_bytes().decode()
    if folder.startswith('skills-'):
        mapped = True
    elif folder:
        mapped = folder in ('product', 'lamp-4ace', 'lamp-52e6') and not leaf.startswith('lamp-update')
    else:
        mapped = leaf in ('lampos.conf', 'exit-note.conf', 'sysstat.conf',
                          'lamp-skill-start-dir.service', 'codex', 'claude', 'hermes-run-env.sh')
    if name == 'lamp-update-harness.service':
        # Only the helper directory moves in this updater unit.
        text = text.replace('/usr/local/lib/lampos', '/usr/local/lib/pai')
    if not mapped or (folder == 'product' and leaf in replay.retain):
        add(name, text)
    if mapped:
        source = 'os/deploy/' + name if folder else tool['PRODUCT'] + leaf
        target = replay.destination(source).rsplit('/', 1)[1]
        expected = replay.rewrite(source, text)
        if folder.startswith('skills-'):
            # These settings belong to the fixed updater and its launch protocol.
            for key in ('HERMES_SKILLS', 'HERMES_GATEWAY', 'OPENCLAW_SKILLS',
                        'OPENCLAW_GATEWAY', 'OPENCLAW_NPM_CI', 'SKILL_DEFAULT_AGENT'):
                expected = expected.replace('PAI_' + key, 'LAMP_' + key)
        if folder.startswith('skills-') and leaf == 'openclaw':
            # The wrapper checks the gateway unit as an escaped cgroup suffix.
            expected = expected.replace(r'/lamp-openclaw-gateway\.service$',
                                        r'/pai-openclaw-gateway\.service$')
        add(folder + '/' + target if folder else target, expected)
json.dump(files, sys.stdout)
"#,
                STABLE,
            ])
            .output()
            .expect("run the installed-name replay on build 21233");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    })
}

// #11080 and #11125 changed helper logic as well as names. Pin both the
// original and the reviewed installed bytes independently of the live tree.
fn installed_digests(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        // #10529 removes the speaker self-test and stall switches and the
        // adjacent stall comments; #11589 removes `PAI_RESTORED_MUTE` (and
        // lamp-4ace's comment on it), the restart guard's switch, which no
        // start reads since a crash never mutes. Pin both mapped 21233 units
        // and their replacements.
        // #10529 (#11329) also drops the PAI_MEMORY_HITS_PLACES_20 line and its
        // comment from the product unit only; the lamp-4ace unit never had it.
        // #9774 (#11489) also folds the about-me switch lines into one, in the
        // product unit only; the lamp-4ace unit never had them. #10529 group 8
        // (#11530) drops the PAI_MEMORY_NOTE_ABOUT_MOST line, product only.
        // #10529 group 7 (#11528) drops `PAI_MEMORY_NOTICED_IN_RANK`, product
        // only. #10529 group 4 (#11352) drops the journal, lookup focus and
        // day-lines switches from the product unit; the lamp-4ace unit is
        // unchanged. #10529 group 5 (#11513) drops `PAI_MEMORY_OVERALL_SPAN`,
        // product only.
        "product/pai-voice.service" => Some((
            "7cff9d8695d8a959c6e3a5b8a5c5f167e2d946f5297bc3db7f600040dd3c7e68",
            "b23b145500b8f348c795afabe67ea014484875e8e2d754b6e20a80410d506b0a",
        )),
        // #10529 group 7 (#11528) rewords the meaning-search comment: a fused
        // recall keeps fusion's order. #10152 then says its socket has the
        // trust the eyes' who.sock once gave, as that socket is gone. Pin the
        // mapped 21233 unit and its replacement.
        "product/pai-memory.service" => Some((
            "4154624237f75c48190be71e36c5e065ed90178b132a976f4212988d13bc8881",
            "f2b2caa3376108ac0199ad15c2eaa39bb7e7691743f7dee1ff2b49dca4300ec7",
        )),
        "lamp-4ace/pai-voice.service" => Some((
            "8fb512a48975ebf68ff943838fe0cd02b1409e0a488b29f8d89e3d011fb04ebe",
            "b03988188812be499a15aa9f1a9be0d7f4b876db1b19e5338d04356559aca0f0",
        )),
        // #11137 and the FAQ rename change 46 of 84 bundled skill files.
        // #10682 changes only the FAQ when line in that installed bundle, and
        // #11298 the when line of ten wellbeing skills (snooze vs off).
        // #11243 removes 13 files of five disabled trials. All 71 retained files match.
        // #11244 removes 12 more files and changes only faq/knowledge.md.
        // #10683 adds welcome-back's moment sentence (the model may call
        // `stay_quiet`) to its SKILL.md and nothing else. (#11135's light-out
        // comment is no longer in the bundle: light-out is one of the five.)
        // Pin both bundles so another edit, even in a comment, still fails.
        "lamp-product-skills" => Some((
            "84527224bb9cf941003ecd472cf75265aa715719d782857b26376547e1f0378a",
            "56328206965e4bc28ae01b971f597fdf4fe3b846bb935137b628187729221740",
        )),
        // #11176 also updates the connection hint for default-on access.
        // Prefer PAI sockets and tokens, respecting an explicitly empty token.
        // #11606: comments only; the gone app-tools switch is no longer named.
        "sdk-python/lampos/client.py" => Some((
            "f446ebd9ad0dbe0bf970d17ee3c677d444e576eddf3ce378bc8ea9c515e447f7",
            "cde7e851158f6bfe337dd658ee8fa3abcf27035e3fd93af28f013d2045e6ed74",
        )),
        // Prefer PAI_LOG.
        "sdk-python/lampos/debug.py" => Some((
            "9f71d4456cfa66af6446902392557e79ba4ea7726ba17a50a84a2f5365b3d948",
            "2a45ebff2e4f7d9918317623abdb2d0c2f6b818db7112d8c460424ee915c7e15",
        )),
        // Prefer PAI_HOME.
        "sdk-python/lampos/keys.py" => Some((
            "03e0ca1cd936142b02a6f61adb70c700561f8eca363bc563f89ed59cf69823a8",
            "7ec1166553eafb32149ca7991a9a8de247aa9b189e6e7efe735eb28e574e9f67",
        )),
        // Subscribe to robot/pause alongside lamp/pause.
        "sdk-python/lampos/push.py" => Some((
            "fc539b0aabe4d4c15cdbda4cdf1d2296189d25b9b1416e88a9119ef5ca437a2d",
            "0f5fa3e077ad3022fb4fc76e3b2fe14d744ca9dfc1043f8f4d23db323cfd973c",
        )),
        // #10971 synchronized the title across the three schema copies, and #11606
        // names the settings its descriptions give by their new names, with the
        // gone summary and sooner switches no longer named. Text only.
        "sdk-python/lampos/skill-format.schema.json" => Some((
            "9b7da564b75e6745658111726aee6b801f0a8431f42104c1832a09591e13c5cd",
            "88c0426492d8bd7aada7c8b818d952b17d5164cab3baae064290f3551b887ef3",
        )),
        // #11079: FakeLamp's `app.took` answers `taken` as the lamp does (only for a turn
        // `trigger()` named, once).
        // #11606: comments only; pai-control and pai_msgs named, the gone app-tools switch not.
        "sdk-python/lampos/testing.py" => Some((
            "d31cc3e84643974a284de97934d808750bb3f50ac0fd1709f894cddc23b4d04f",
            "d5bdc9138616053fd1a1bc07b2ed7e270c78c6b52dee14f46295555ba1048a3a",
        )),
        // Prefer PAI account, store and token settings.
        "sdk-python/lampos/store.py" => Some((
            "6ae5028553340b6c6126045ca93816db8742f03ff6dbbe286a8afaf7fd47473d",
            "7f889115b473095551b725c6ab51269b10a76e0c65b748a748827ff6569dcb48",
        )),
        // #11596 names the new settings, paths and `pai_msgs` in these five
        // files' messages, help and comments; `client.py`, `store.py` and
        // `testing.py` above moved with it. Text only.
        "sdk-python/lampos/app.py" => Some((
            "5e9a11c7eed9bf31a48a268d8bca595c8d77c1a1ba82378fbd32a7daa09bed4b",
            "b99fd41e19656905f9c712b02142eea355d0d9f9f1429a33b100474289571f97",
        )),
        "sdk-python/lampos/cli.py" => Some((
            "df10a4e74c075f76e80bb463868830c6143ee8865a3040e4f4ddff28b94aaa21",
            "ee854296284b5b7fedf814921e927f9a13d9e7608a791ea1afaeabbd3fd87ead",
        )),
        "sdk-python/lampos/moves.py" => Some((
            "14b7924c2d9886eaa51ee15ee3c11f6aa7fc799b1254d45add227d5779c9689c",
            "da9d1a72e05a1a2f8e2841f932f14fe57d3d3da2b8af995c246122e2594a1be5",
        )),
        "sdk-python/lampos/skillcheck.py" => Some((
            "ea3f70b2f636d6ca44bb60d2c509fc1e90f98a1b3d29c87700c4e4589d6803f0",
            "ef154e7b416085f3bdc46d2f9d652756ca3f1646afcbbe59171d0729c64a0ca1",
        )),
        "sdk-python/lampos/studio.py" => Some((
            "1bd2297088844e109cc1f8fd3aff872cb86debf54aacdcdb4dc29a47bbc06c83",
            "7cf717acb1bca530be8e44131f9a2a5c805b5481304b32a9dd67b095a3f25b90",
        )),
        // The docs' copies of the control schema, the hardware sheet and the
        // model name the new settings, paths and `pai_msgs` (#9961); the
        // gone app tools switch is no longer named. Text only.
        "sdk-python/lampos/control.schema.json" => Some((
            "8a0d7c7fe6375518f6d857ca0e36284fb25506da7a539945bc53b9ea76480abb",
            "ee6a98e601b300b7d3ac0c491f4f146d819daa00cc62e5eab71832a30ab1290a",
        )),
        "sdk-python/lampos/lamp.hardware.json" => Some((
            "31eb7a476d3914e3785a3a252d5e9ba767f6a293fc63f2d8512c1954e91edae3",
            "7aec927cf78d12a0f6445906594c5974494dc0bf65fba7c9ddc56f57dd028869",
        )),
        "sdk-python/lampos/lamp.model.json" => Some((
            "4e69d219efd4dc5a32d60ebe8159a44806288759b92c82985d4ca4ed0d91641b",
            "e0f6370e7006899e2389f0e0a34e5b7ae06d51e6000cddb973d21c85470bdb05",
        )),
        _ => None,
    }
}

// #9961 (train 7.2) deliberately adds these lines to every namespace script
// the build writes for the product: the old name of each folder the
// namespace shows, as the move leaves it on the lamp. Allow only this exact
// change, once, before comparing with 21233.
const OLD_NAMES: &str = concat!(
    "# A moved folder's old name, a link on the lamp (#9961), is shown here too: launchers name it as text.\n",
    "for n in \"$H\" \"$W\"; do on=${n#/var/lib/}; on=${on%%/*}; case $on in pai-?*) [ -L \"/var/lib/lampos-${on#pai-}\" ] || ln -s \"$on\" \"/var/lib/lampos-${on#pai-}\" || fail \"old name of $n not shown\" ;; esac; done; unset n on\n",
    "if [ -n \"$K\" ]; then mkdir /var/lib/lampOS && ln -s ../pai/skills /var/lib/lampOS/skills || fail \"old name of $K not shown\"; fi\n",
);

/// Deliberate edits of installed files since 21233, each reviewed with its
/// effect on updates and recovery (docs/updates.md): the file's name, a
/// piece of its replayed historical bytes, and what replaces it. Each piece
/// is there exactly once, so an edit never matches by accident.
const EDITED: &[(&str, &str, &str)] = &[
    // #10152, the eyes' known files retired (#10686): who is known is asked on
    // the who socket. pai-eyes takes an old line's --known-file once and
    // ignores it; pai-cloud asks the eyes, not `tellable`; pai-skills is
    // given the eyes' who socket in place of the known file; and two
    // comments that named the known file say the eyes' answer.
    (
        "product/pai-eyes.service",
        " --known-file /run/pai-eyes/known",
        "",
    ),
    (
        "lamp-4ace/pai-eyes.service",
        " --known-file /run/pai-eyes/known",
        "",
    ),
    (
        "product/pai-cloud.service",
        "# The eyes' known file: beside it, their `tellable`, read just before guard mode's named text\n\
         # goes to the broker, so a yes taken back while it waited names nobody (#2562). Read only, as\n\
         # lampos, under ProtectSystem=strict (/run/pai-eyes is 0755, `tellable` the eyes' 0600 file\n\
         # of the same user); missing or unreadable, the text goes unnamed.\n\
         Environment=PAI_CLOUD_KNOWN_FILE=/run/pai-eyes/known\n",
        "",
    ),
    (
        "product/pai-skills.service",
        "# The eyes' known file (pai-eyes --known-file, 0600 to lampos), so a watch's own asker ends it by\n\
         # their face (#1685, docs/guard-mode.md); read only while a watch is on.\n\
         # An Environment= line too, as --known-file is as new as guard mode\n\
         # (19 Oct) and would end an older pai-skills at its start (#2157).\n\
         Environment=PAI_SKILLS_KNOWN_FILE=/run/pai-eyes/known\n",
        "# The eyes' who socket, subscribed to for who is known at the lamp ({\"known_subscribe\":true}: the name and its\n\
         # id alone, pushed on each change) so a watch's own asker ends it by their face (#1685, docs/guard-mode.md)\n\
         # and a hello is asked for its person:\n\
         # the eyes take it from this unit as pai alone (#10152, docs/eyes.md \"Who may ask\"). An Environment=\n\
         # line, as an older pai-skills ignores it.\n\
         Environment=PAI_EYES_WHO_SOCKET=/run/pai-eyes/who.sock\n",
    ),
    (
        "product/pai-skills.service",
        "# leaves the old name, which fails closed: the eyes' known file no longer shows that name, so the read stops at\n",
        "# leaves the old name, which fails closed: the eyes no longer name that person, so the read stops at\n",
    ),
    (
        "product/pai-eyes.service",
        "# One memory id per person, kept in people.json through a rename and said on the known file's second line (#2176\n\
         # row 3);",
        "# One memory id per person, kept in people.json through a rename and given in the eyes' answer of who is known\n\
         # (`id`, #2176 row 3);",
    ),
    (
        "lamp-4ace/pai-skills.service",
        "# PAI_SKILLS_KNOWN_FILE: the eyes' known file, for the person a hello is asked for (one an hour\n\
         # each), as the product unit; an older binary ignores it.\n",
        "# PAI_EYES_WHO_SOCKET: as the product unit gave it (#10686); pai-skills no longer reads it, as it asks the eyes\n\
         # on the bus (#10152), and the binary pinned below never did. The eyes answer pai-skills.service run as\n\
         # pai alone, so here, as orangepi, they would refuse it and nobody is known.\n",
    ),
    (
        "lamp-4ace/pai-skills.service",
        "Environment=PAI_SKILLS_KNOWN_FILE=/run/pai-eyes/known\n",
        "Environment=PAI_EYES_WHO_SOCKET=/run/pai-eyes/who.sock\n",
    ),
    // #10152, the app's photo of a person comes to the eyes in parts on the bus's
    // eyes/photo, held in their memory only: the folder pai-cloud and the eyes
    // shared (/run/pai-photos) is gone from tmpfiles and every unit. pai-eyes
    // takes an old line's --photo-dir once and ignores it; pai-cloud no longer
    // reads PAI_EYES_PHOTO_DIR.
    (
        "pai.conf",
        "# A face from the app's photo (#1968, docs/cloud.md): pai-cloud writes it, the eyes read and remove\n\
         # it. Neither unit's own folder, so neither one's stop or restart removes it under the other, and it\n\
         # is there before both start (Reviewer-lead on #2263). 0700, as the eyes require.\n\
         d /run/pai-photos 0700 pai pai -\n",
        "",
    ),
    (
        "product/pai-eyes.service",
        "# A face from the app's photo (#5750, cloud.md and eyes.md, \"A face from a photo\"): --photo-dir reads the photo\n\
         # pai-cloud put in /run/pai-photos (made at boot by pai.conf) once, removes it, and keeps its one face's print\n",
        "# A face from the app's photo (#5750, cloud.md and eyes.md, \"A face from a photo\"): pai-cloud sends it in parts on\n\
         # the bus's eyes/photo (#10152), held in memory only, and the eyes keep its one face's print\n",
    ),
    (
        "product/pai-eyes.service",
        " --photo-dir /run/pai-photos",
        "",
    ),
    (
        "product/pai-cloud.service",
        "# The app's faces.add_photo (#1968, cloud.md \"A face from the app's photo\"; on with the eyes' --photo-dir and the\n\
         # voice's asking, #5750): a JPEG of at most 8 MiB from the lamp's own account written as a new 0600 file in the\n\
         # photo folder, the eyes asked, and the file removed after, answered or not; nothing of a photo leaves the lamp.\n",
        "# The app's faces.add_photo (#1968, cloud.md \"A face from the app's photo\"; on with PAI_PHOTO_FACES and the\n\
         # voice's asking, #5750): a JPEG of at most 8 MiB from the lamp's own account handed to the eyes in parts on the\n\
         # bus's eyes/photo (#10152), held in their memory only; nothing of a photo leaves the lamp.\n",
    ),
    (
        "product/pai-cloud.service",
        "Environment=PAI_EYES_PHOTO_DIR=/run/pai-photos\n",
        "",
    ),
    (
        "product/pai-cloud.service",
        "# The bus (the microphones, health and the light) and pai-actions' socket (the volume); the\n\
         # app's photos, for the eyes, with PAI_PHOTO_FACES=on (docs/cloud.md; made by pai.conf at boot);\n",
        "# The bus (the microphones, health and the light, the app's photos for the eyes) and pai-actions'\n\
         # socket (the volume);\n",
    ),
    (
        "product/pai-cloud.service",
        " -/run/pai-photos -/run/pai-attachments",
        " -/run/pai-attachments",
    ),
    (
        "product/pai-bridge.service",
        " -/run/pai-records -/run/pai-photos\n",
        " -/run/pai-records\n",
    ),
    (
        "product/pai-bridge.service",
        "# the voice's, waking's and the records'; the photos, attachments, the eyes' kept sitting, the camera\n",
        "# the voice's, waking's and the records'; attachments, the eyes' kept sitting, the camera\n",
    ),
    (
        "product/pai-npu.service",
        " -/run/pai-eyes-kept -/run/pai-photos -/var/lib/pai-control",
        " -/run/pai-eyes-kept -/var/lib/pai-control",
    ),
    (
        "product/pai-seen.service",
        " -/run/pai-eyes-kept -/run/pai-photos -/var/lib/pai-control",
        " -/run/pai-eyes-kept -/var/lib/pai-control",
    ),
    // #10152, the eyes' who socket gone: every caller asks the eyes on the bus
    // (eyes/who, eyes/known), and pai-cloud and pai-skills read nothing
    // for them, so their lines go. pai-eyes' --who-socket and the voice's
    // PAI_EYES_WHO_SOCKET stay one build: an older pai-eyes will not start
    // with the recogniser and no --who-socket, and a newer one takes the flag
    // once and ignores it.
    (
        "product/pai-cloud.service",
        "Environment=PAI_EYES_WHO_SOCKET=/run/pai-eyes/who.sock\n",
        "",
    ),
    (
        "product/pai-skills.service",
        "# The eyes' who socket, subscribed to for who is known at the lamp ({\"known_subscribe\":true}: the name and its\n\
         # id alone, pushed on each change) so a watch's own asker ends it by their face (#1685, docs/guard-mode.md)\n\
         # and a hello is asked for its person:\n\
         # the eyes take it from this unit as pai alone (#10152, docs/eyes.md \"Who may ask\"). An Environment=\n\
         # line, as an older pai-skills ignores it.\n\
         Environment=PAI_EYES_WHO_SOCKET=/run/pai-eyes/who.sock\n",
        "",
    ),
];

fn difference(name: &str, actual: &[u8]) -> Option<String> {
    let stripped;
    let actual = match std::str::from_utf8(actual) {
        Ok(text) if name.ends_with("-ns") && text.matches(OLD_NAMES).count() == 1 => {
            stripped = text.replacen(OLD_NAMES, "", 1);
            stripped.as_bytes()
        }
        _ => actual,
    };
    let text = expected_files()
        .get(name)
        .unwrap_or_else(|| panic!("unexpected installed file {name}"));
    if let Some((original, installed)) = installed_digests(name) {
        use pai_update::manifest::sha256_hex;
        assert_eq!(
            sha256_hex(text.as_bytes()),
            original,
            "{name}: changed 21233 fixture"
        );
        let digest = sha256_hex(actual);
        return (digest != installed)
            .then(|| format!("{name}: expected reviewed bytes {installed}, installed {digest}"));
    }
    // Exact compatibility edits applied after the installed-name replay.
    let mut expected = match name {
        // #9961 (the Lead's rule): the old agent folder's name is one link to
        // the new folder, never a link to a socket that may not be there.
        "pai.conf" => {
            let old = "L+ /run/lampos-agent/agent.sock - - - - /run/pai-agent/agent.sock\n";
            assert!(text.contains(old), "{name}: old agent socket link missing");
            text.replacen(
                old,
                concat!(
                    "# The old name points at the new folder (#9961): never dangling, the socket shows through it only while it is on.\n",
                    "L+ /run/lampos-agent - - - - /run/pai-agent\n",
                ),
                1,
            )
        }
        "product/pai-app@.service" | "product/pai-app-net@.service" => text.replacen(
            "BindReadOnlyPaths=/run/pai-apps\n",
            concat!(
                "BindReadOnlyPaths=/run/pai-apps\n",
                "# Older installed helpers use the old variable or the fixed path directly.\n",
                "BindReadOnlyPaths=/run/pai-apps:/run/lampos-apps\n",
            ),
            1,
        ),
        // #11108 adds one file alias after the private control socket is restored.
        name if name.contains("-tasks-true-") && name.ends_with("-ns") => {
            let restore = "if [ -n \"$L\" ]; then mkdir -p \"${L%/*}\" && touch \"$L\" && mount --move \"$S/l\" \"$L\" && ro \"$L\" || fail \"$L not shown\"; fi\n";
            let alias = "if [ -n \"$L\" ]; then mkdir /run/lampos-control && ln -s \"$L\" /run/lampos-control/control.sock || fail \"legacy control socket\"; fi\n";
            assert!(text.contains(restore), "{name}: control socket restore missing");
            text.replacen(restore, &format!("{restore}{alias}"), 1)
        }
        // #11176 keeps the setup check and removes the opt-in file condition.
        "product/pai-bridge.service" => text
            .replacen(
                "# Connect SDK is the kit switch; the organiser CLI writes the same setting.\n",
                "# After setup the kit is on unless the owner disables it in the app or CLI.\n",
                1,
            )
            .replacen(
                "ConditionPathExists=/etc/systemd/system/pai-control.service.d/developer.conf\n",
                "",
                1,
            )
            .replacen("runs as lampos", "runs as pai", 2)
            .replacen(
                "InaccessiblePaths=-/etc/pai -/etc/wpa_supplicant -/run/credentials\n",
                concat!(
                    "# The updater still uses the old roots. The bridge runs from /opt/pai.\n",
                    "InaccessiblePaths=-/etc/lampOS -/opt/lampOS -/var/lib/lampOS -/var/lib/lampos-skills-state\n",
                    "InaccessiblePaths=-/etc/pai -/etc/wpa_supplicant -/run/credentials\n",
                ),
                1,
            )
            .replacen(
                "InaccessiblePaths=-/var/lib/pai-journal ",
                "InaccessiblePaths=-/var/lib/lamp-journal -/var/lib/pai-journal ",
                1,
            ),
        // #11176 documents the new default.
        "product/pai-control.service" => text.replacen(
            concat!(
                "# installed and enabled on every lamp, and off unless the owner's developer setting in the app writes\n",
                "#   [Service]\n",
                "#   Environment=PAI_CONTROL=on\n",
                "# as a drop-in and restarts it. Off, the network door closes; product local sockets stay up.\n",
            ),
            concat!(
                "# After setup the LAN listener defaults on. The owner's Connect SDK choice or pai-setup kit off\n",
                "# closes it via the shared drop-in and restart. Local sockets stay up. Clients here still pair.\n",
            ),
            1,
        ),
        // #11176 documents the new default.
        "sdk-python/lampos/errors.py" => text.replacen(
            "    \"off\": \"Developer access is off on this lamp: the owner turns it on in the app. For `pose`, the lamp's NPU service is off (its LAMP_NPU switch).\",\n",
            "    \"off\": \"Check whether the owner disabled Connect SDK. For `pose`, check the lamp's NPU service.\",\n",
            1,
        ),
        // #9961 (tests-9674's checker): OpenClaw's gateway switch is
        // PAI_OPENCLAW_GATEWAY, with the old name kept on both sides for one
        // train, so either order of unit and wrapper finds its gateway.
        name if name.starts_with("skills-") && name.ends_with("/openclaw") => {
            let old = "A=${LAMP_OPENCLAW_GATEWAY-}\nunset LAMP_OPENCLAW_GATEWAY\n";
            assert!(text.contains(old), "{name}: old gateway switch missing");
            text.replacen(
                old,
                concat!(
                    "A=${PAI_OPENCLAW_GATEWAY-${LAMP_OPENCLAW_GATEWAY-}}\n",
                    "unset PAI_OPENCLAW_GATEWAY LAMP_OPENCLAW_GATEWAY\n",
                ),
                1,
            )
            .replace("LAMP_OPENCLAW_GATEWAY=on", "PAI_OPENCLAW_GATEWAY=on")
        }
        name if name.starts_with("skills-") && name.ends_with("/pai-openclaw-gateway.service") => {
            let renamed = text.replace("LAMP_OPENCLAW_GATEWAY=on", "PAI_OPENCLAW_GATEWAY=on");
            let set = " PAI_OPENCLAW_GATEWAY=on\n";
            assert_eq!(renamed.matches(set).count(), 1, "{name}: gateway switch");
            renamed.replacen(set, " PAI_OPENCLAW_GATEWAY=on LAMP_OPENCLAW_GATEWAY=on\n", 1)
        }
        // #10758 hands pai-cloud the reasoning agents' own model key, each file
        // with its blank fallback, after the fast brain's.
        "product/pai-cloud.service" => text.replacen(
            "LoadCredential=own_deepseek.checked:/etc/pai/voice/own/deepseek.checked\n",
            concat!(
                "LoadCredential=own_deepseek.checked:/etc/pai/voice/own/deepseek.checked\n",
                "# The reasoning agents' own model (#10758, docs/cloud.md), when the app set one: the same files from the keys\n",
                "# helper's /etc/pai/voice/agents (beside its own/, never in it), as own_agents_<file>, each with its blank fallback first. The fast brain's above.\n",
                "SetCredential=own_agents_openai_compatible.key:\\n\n",
                "LoadCredential=own_agents_openai_compatible.key:/etc/pai/voice/agents/openai_compatible.key\n",
                "SetCredential=own_agents_openai_compatible.url:\\n\n",
                "LoadCredential=own_agents_openai_compatible.url:/etc/pai/voice/agents/openai_compatible.url\n",
                "SetCredential=own_agents_openai_compatible.model:\\n\n",
                "LoadCredential=own_agents_openai_compatible.model:/etc/pai/voice/agents/openai_compatible.model\n",
                "SetCredential=own_agents_openai_compatible.checked:\\n\n",
                "LoadCredential=own_agents_openai_compatible.checked:/etc/pai/voice/agents/openai_compatible.checked\n",
                "SetCredential=own_agents_openrouter.key:\\n\n",
                "LoadCredential=own_agents_openrouter.key:/etc/pai/voice/agents/openrouter.key\n",
                "SetCredential=own_agents_openrouter.model:\\n\n",
                "LoadCredential=own_agents_openrouter.model:/etc/pai/voice/agents/openrouter.model\n",
                "SetCredential=own_agents_openrouter.checked:\\n\n",
                "LoadCredential=own_agents_openrouter.checked:/etc/pai/voice/agents/openrouter.checked\n",
                "SetCredential=own_agents_gemini.key:\\n\n",
                "LoadCredential=own_agents_gemini.key:/etc/pai/voice/agents/gemini.key\n",
                "SetCredential=own_agents_gemini.model:\\n\n",
                "LoadCredential=own_agents_gemini.model:/etc/pai/voice/agents/gemini.model\n",
                "SetCredential=own_agents_gemini.checked:\\n\n",
                "LoadCredential=own_agents_gemini.checked:/etc/pai/voice/agents/gemini.checked\n",
                "SetCredential=own_agents_anthropic.key:\\n\n",
                "LoadCredential=own_agents_anthropic.key:/etc/pai/voice/agents/anthropic.key\n",
                "SetCredential=own_agents_anthropic.model:\\n\n",
                "LoadCredential=own_agents_anthropic.model:/etc/pai/voice/agents/anthropic.model\n",
                "SetCredential=own_agents_anthropic.checked:\\n\n",
                "LoadCredential=own_agents_anthropic.checked:/etc/pai/voice/agents/anthropic.checked\n",
                "SetCredential=own_agents_deepseek.key:\\n\n",
                "LoadCredential=own_agents_deepseek.key:/etc/pai/voice/agents/deepseek.key\n",
                "SetCredential=own_agents_deepseek.url:\\n\n",
                "LoadCredential=own_agents_deepseek.url:/etc/pai/voice/agents/deepseek.url\n",
                "SetCredential=own_agents_deepseek.checked:\\n\n",
                "LoadCredential=own_agents_deepseek.checked:/etc/pai/voice/agents/deepseek.checked\n",
            ),
            1,
        )
        // #10758 part 2: then each task engine's own model, from its folder
        // under the agents', each file with its blank fallback.
        .replacen(
            "LoadCredential=own_agents_deepseek.checked:/etc/pai/voice/agents/deepseek.checked\n",
            &engine_credentials(),
            1,
        ),
        // #10758: the keys helper also writes the agents' folder beside its own.
        "product/pai-setup-keys@.service" => text.replacen(
            "ConfigurationDirectory=pai/voice/own\n",
            concat!(
                "ConfigurationDirectory=pai/voice/own\n",
                "# The reasoning agents' own model (#10758), beside the voice's folder, never in it.\n",
                "ConfigurationDirectory=pai/voice/agents\n",
            ),
            1,
        ),
        "product/pai-peek.service" => text.replacen("$$LAMP_PEEK", "$${PAI_PEEK-$$LAMP_PEEK}", 1),
        "product/pai-schedule.service" => {
            text.replacen("--zone ${PAI_ZONE}", "--zone environment", 1)
        }
        "product/pai-eyes.service" => text
            .replacen(
                "Environment=PAI_EYES_VISITS=\n",
                "# Leave both keys unset here. An empty new key would override a legacy file.\n",
                1,
            )
            .replacen("$PAI_EYES_VISITS", "--visits environment", 1),
        _ => text.clone(),
    };
    // #10797 deliberately turns the eyes' gaze on in the product: pai-eyes and
    // pai-npu add `,gaze` to PAI_EYES_NPU, each with its comment. Keep the
    // original fixtures and allow only this exact change.
    let gaze = match name {
        "product/pai-eyes.service" => Some(
            "# `,gaze`: the largest face's gaze from its mesh and the NPU's gaze model, said as `looking` on\n\
             # humans/faces/tracked (docs/eyes.md, \"Whether a face looks at the lamp\"); the mesh alone until the model is fetched.\n",
        ),
        "product/pai-npu.service" => Some(
            "# `,gaze`: the gaze model (ETH-XGaze ResNet-18), from the Store's gaze/ folder: whether a face looks at the lamp.\n",
        ),
        _ => None,
    };
    if let Some(comment) = gaze {
        expected = expected.replacen(
            "Environment=PAI_EYES_NPU=on,mesh,print,asd\n",
            &format!("{comment}Environment=PAI_EYES_NPU=on,mesh,print,asd,gaze\n"),
            1,
        );
    }
    // #10790 deliberately turns the expression model on in the product: pai-eyes
    // and pai-npu add `,expression` to PAI_EYES_NPU after `,gaze`, each with its
    // comment after the gaze's. Keep the original fixtures and allow only this
    // exact change.
    let expression = match name {
        "product/pai-eyes.service" => Some(
            "# `,expression`: the seems read asks the expression model for the near face's mood, Blendshape V2 alone without its\n\
             # answer (#1671; the owner approved AffectNet-trained mood models on 15 Dec, as relayed on #10529: https://github.com/autonomous-ai/physical-ai/issues/10529#issuecomment-7726443908).\n",
        ),
        "product/pai-npu.service" => Some(
            "# `,expression`: the expression read's model, from the Store's expression/ folder (#1671); until the Store has it, the\n\
             # op is refused `unavailable` and the eyes' seems read is Blendshape V2's alone.\n",
        ),
        _ => None,
    };
    if let Some(comment) = expression {
        expected = expected.replacen(
            "Environment=PAI_EYES_NPU=on,mesh,print,asd,gaze\n",
            &format!("{comment}Environment=PAI_EYES_NPU=on,mesh,print,asd,gaze,expression\n"),
            1,
        );
    }
    // #10814 deliberately turns the activity read on in the product: pai-eyes
    // and pai-npu add `,activity` to PAI_EYES_NPU after `,expression`, each with
    // its comment after the expression's. Keep the original fixtures and allow
    // only this exact change.
    let activity = match name {
        "product/pai-eyes.service" => Some(
            "# `,activity`: with the seen-activity yes and a face in view, the look's picture every 5.25 s to Perception Encoder Core B16 on the NPU,\n\
             # for what the person at the desk is doing on humans/doing_now, which stays on the lamp; no answer, no read (#10529).\n",
        ),
        "product/pai-npu.service" => Some(
            "# `,activity`: the activity read's model (Perception Encoder Core B16's image tower), from the Store's activity/ folder (#10529);\n\
             # until the Store has it, the op is refused `unavailable` and the eyes make no activity read.\n",
        ),
        _ => None,
    };
    if let Some(comment) = activity {
        expected = expected.replacen(
            "Environment=PAI_EYES_NPU=on,mesh,print,asd,gaze,expression\n",
            &format!(
                "{comment}Environment=PAI_EYES_NPU=on,mesh,print,asd,gaze,expression,activity\n"
            ),
            1,
        );
    }
    for (unit, from, to) in CHANGED {
        if name == *unit {
            assert_eq!(
                expected.matches(from).count(),
                1,
                "{name}: a reviewed edit's 21233 text"
            );
            expected = expected.replacen(from, to, 1);
        }
    }
    for (_, from, to) in EDITED.iter().filter(|(edited, ..)| *edited == name) {
        assert_eq!(expected.matches(from).count(), 1, "{name}: {from:?}");
        expected = expected.replacen(from, to, 1);
    }
    let expected = expected.into_bytes();
    (actual != expected).then(|| {
        let offset = actual
            .iter()
            .zip(&expected)
            .position(|(a, b)| a != b)
            .unwrap_or(actual.len().min(expected.len()));
        format!(
            "{name} differs from build 21233 at byte {offset}, check the installed bytes before changing the fixture"
        )
    })
}

fn compare(name: &str, actual: &[u8]) {
    if let Some(message) = difference(name, actual) {
        panic!("{message}");
    }
}

#[test]
fn the_installer_and_generated_scripts_keep_their_shipped_bytes() {
    // Both original updater slices survive alongside the renamed product ones.
    assert_eq!(install::PRODUCT.len(), 67);
    let mut errors = Vec::new();
    generated(|name, actual| {
        if let Some(message) = difference(name, actual) {
            errors.push(message);
        }
    });
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn the_published_units_and_installed_skills_keep_their_shipped_bytes() {
    let out = tempfile::tempdir().unwrap();
    fs::write(out.path().join("lamp-update"), "update").unwrap();
    let os = Path::new("../..");
    let build = pai_update::publish::make(
        out.path(),
        &os.join("deploy"),
        &os.join("../skills"),
        "lamp-voice",
        7,
        &"c".repeat(40),
        "https://channel.test/build-7/",
        None,
        Vec::new(),
    )
    .unwrap();
    for unit in &build.units {
        compare(
            &format!("{}/{}", unit.lamp, unit.on_lamp()),
            &fs::read(out.path().join(unit.file_name())).unwrap(),
        );
    }
    assert_eq!(build.units.len(), 83);
    compare(
        "lamp-product-skills",
        &fs::read(out.path().join(pai_update::product_skills::BUNDLE)).unwrap(),
    );
}

#[test]
fn the_staged_python_tree_keeps_its_paths_and_bytes() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("usr/local/lib/lampos/sdk-python");
    fs::create_dir_all(dir.parent().unwrap()).unwrap();
    sdk_tree::write(root.path()).unwrap();
    assert!(sdk_tree::present(root.path()));
    assert_eq!(sdk_tree::FILES.len(), 69);
    for (name, _) in sdk_tree::FILES {
        compare(
            &format!("sdk-python/{name}"),
            &fs::read(dir.join(name)).unwrap(),
        );
    }
}

/// The lines #10758 part 2 adds to pai-cloud's unit after the agents'
/// last: each engine's model files, each with its blank fallback first.
fn engine_credentials() -> String {
    let files = [
        "openai_compatible.key",
        "openai_compatible.url",
        "openai_compatible.model",
        "openai_compatible.checked",
        "openrouter.key",
        "openrouter.model",
        "openrouter.checked",
        "gemini.key",
        "gemini.model",
        "gemini.checked",
        "anthropic.key",
        "anthropic.model",
        "anthropic.checked",
        "deepseek.key",
        "deepseek.url",
        "deepseek.checked",
    ];
    let mut lines = String::from(concat!(
        "LoadCredential=own_agents_deepseek.checked:/etc/pai/voice/agents/deepseek.checked\n",
        "# Each task engine's own model (#10758 part 2, docs/cloud.md), when the app set one: the same files from the keys\n",
        "# helper's /etc/pai/voice/agents/<engine>, as own_engine_<engine>_<file>, each with its blank fallback first. One line per file,\n",
        "# not one directory credential: systemd 252 fails the start on a missing LoadCredential= directory, and an engine's folder\n",
        "# exists only once the helper kept a key there; a per-file blank fallback keeps pai-cloud starting either way.\n",
    ));
    for engine in ["codex", "claude", "openclaw", "gemini", "opencode", "grok"] {
        for file in files {
            lines.push_str(&format!(
                "SetCredential=own_engine_{engine}_{file}:\\n\nLoadCredential=own_engine_{engine}_{file}:/etc/pai/voice/agents/{engine}/{file}\n"
            ));
        }
    }
    lines
}
