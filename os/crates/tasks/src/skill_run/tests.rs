use super::*;
use crate::skill_task::{Minted, Op, RunToken};
use std::cell::RefCell;
use std::os::unix::fs::PermissionsExt;

/// A stand-in for `unshare` where namespaces can't be made (a test's
/// machine): it takes the fence's arguments as the real one is given them,
/// makes no namespace, and does what the fence's last line does: the token
/// read from fd 3, `started` said on fd 4, the script run with the
/// fence's environment in the run's folder.
const FAKE_UNSHARE: &str = r#"#!/bin/sh
while [ "$1" != "--" ]; do shift; done
shift 4
r=$5 so=$7 py=$8 i=$9 s=${10}
IFS= read -r t <&3 || exit 1
exec 3<&-
printf 'started\n' >&4 || exit 1
exec 4>&-
cd "$r" || exit 1
exec env -i PATH=/usr/bin:/bin HOME="$r" PAI_CONTROL_SOCKET="$so" PYTHONPATH="$py" PAI_CONTROL_TOKEN="$t" "$i" "$s"
"#;

/// One that fails as a fence that couldn't be made, before `started`.
const FAILING_UNSHARE: &str =
    "#!/bin/sh\necho \"the run's fence was not made (/tmp): the script was not run\" >&2\nexit 1\n";

struct Place {
    dir: tempfile::TempDir,
}

impl Place {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("cgroup")).unwrap();
        Self { dir }
    }

    fn file(&self, name: &str, text: &str, mode: u32) -> PathBuf {
        let path = self.dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    /// A runner through `unshare`, its script run by `/bin/sh`.
    fn runner(&self, unshare: &str) -> DirectRunner {
        DirectRunner {
            unshare: self.file("unshare", unshare, 0o755),
            project: self.dir.path().join("runs"),
            hidden: vec![PathBuf::from("/nowhere")],
            interpreter: "/bin/sh".into(),
            tick: Duration::from_millis(5),
            most_output: MOST_OUTPUT,
            egress: None,
            cgroups: crate::run_cgroup::RunCgroups::Fake(self.dir.path().join("cgroup")),
            unfenced: None,
        }
    }

    /// The skill `tide` with `script` as its `scripts/main.py`.
    fn hand(&self, script: &str) -> HandOver {
        self.file("skills/tide/scripts/main.py", script, 0o644);
        HandOver {
            op: Op::SkillRun,
            skill: "tide".into(),
            task: "run its own script".into(),
            run: "scripts/main.py".into(),
            folder: self.dir.path().join("skills/tide"),
            sha256: "a".repeat(64),
            grants: vec!["speak".into()],
            asked_aloud: false,
            watch: false,
        }
    }
}

fn run_of(hand: &HandOver, id: &str) -> SkillRun {
    let mut run = SkillRun::of_run(hand, id, &RunToken::new("tok-1".into()));
    run.deadline = RUN_WITHIN;
    run
}

/// Each of [`CONTROL_EDITS`] and [`CAPS_EDIT`] (and, for `net`,
/// [`RELAY_EDITS`]) is in the gateway's fence exactly once, so the run
/// step's fence is the gateway's with pai-control's socket alone shown
/// again: staged before anything is hidden, moved back after, and nothing
/// else changed.
#[test]
fn the_fence_is_the_gateways_with_its_control_socket_shown_alone() {
    for net in [false, true] {
        let gateway = crate::gateway::fence_text(net);
        let mut back = gateway.clone();
        let relay: &[(&str, &str)] = if net { &RELAY_EDITS } else { &[] };
        for (from, to) in CONTROL_EDITS.iter().chain(relay).chain([&CAPS_EDIT]) {
            assert_eq!(back.matches(from).count(), 1, "{from}");
            back = back.replacen(from, to, 1);
        }
        assert_eq!(back, fence_text(net));
        assert_eq!(
            fence_text(net).contains(crate::gateway::RELAY),
            net,
            "only a net run's fence shows pai-tasks' relay"
        );
    }
    for (_, to) in RELAY_EDITS {
        assert!(to.contains(crate::gateway::RELAY), "{to}");
    }
    let text = fence_text(false);
    let staged = text.find("mount -n --bind \"$so\" \"$t3\"").unwrap();
    let hidden = text.find("for h in \"$@\"; do").unwrap();
    let moved = text.find("mount -n --move \"$t3\" \"$so\"").unwrap();
    assert!(staged < hidden && hidden < moved, "{text}");
    for net in [false, true] {
        let run = fence_text(net);
        let alias = run
            .find(concat!(
                r#"ln -s "$so" /run/"#,
                "lampos-control/control.sock"
            ))
            .unwrap();
        assert!(run.find(r#"mount -n --move "$t3" "$so""#).unwrap() < alias);
        assert!(alias < run.find("exec nice -n 10 unshare --user").unwrap());
    }
    // The rest is the gateway's own: one exec, in a user namespace of its
    // own, the token from fd 3.
    assert_eq!(text.matches("exec nice -n 10 unshare --user").count(), 1);
    assert!(text.contains("IFS= read -r t <&3"));
    // `/var` and `/run` among what is hidden; pai-control's admin socket
    // is under `/run`, never shown again.
    assert!(HIDDEN.contains(&"/var") && HIDDEN.contains(&"/run"));
    assert!(!text.contains("admin.sock"));
    assert!(Path::new(PROJECT).starts_with("/var"));
}

/// The fence's arguments: the gateway's namespaces (a network of `lo`
/// alone, a PID namespace that dies with it), the run step's fence text,
/// the skill's folder, its script and every hidden path; never the token.
#[test]
fn the_fences_arguments_hold_its_namespaces_and_never_the_token() {
    let place = Place::new();
    let runner = DirectRunner::lamp();
    let hand = place.hand("exit 0\n");
    let run = run_of(&hand, "task-1-2-3");
    let args_of = |egress: Option<&Path>| -> Vec<String> {
        runner
            .args(
                &run,
                Path::new("/var/lib/pai-tasks/runs/run-task-1-2-3"),
                egress,
            )
            .into_iter()
            .map(|arg| arg.into_string().unwrap())
            .collect()
    };
    let args = args_of(None);
    for namespace in ["--user", "--net", "--mount", "--pid", "--kill-child"] {
        assert!(args.contains(&namespace.to_owned()), "{namespace}");
    }
    let text = fence_text(false).replace("\"$SCRIPT_PATH\"", crate::gateway::SCRIPT_PATH);
    assert!(args.contains(&text));
    // Granted `net`: the fence with its way out, its socket never an
    // argument (it comes on fd 5).
    let socket = Path::new("/run/pai-tasks/egress/skill-task-1-2-3.sock");
    let with_net = args_of(Some(socket));
    let net_text = fence_text(true).replace("\"$SCRIPT_PATH\"", crate::gateway::SCRIPT_PATH);
    assert!(with_net.contains(&net_text));
    assert!(net_text.contains("HTTPS_PROXY=http://127.0.0.1:3128"));
    assert!(net_text.contains("/proc/self/fd/5"));
    assert!(
        !with_net
            .iter()
            .any(|arg| arg.contains("skill-task-1-2-3.sock"))
    );
    assert!(args.contains(&hand.folder.display().to_string()));
    assert!(args.contains(&hand.folder.join("scripts/main.py").display().to_string()));
    assert!(args.contains(&"python3".to_owned()));
    for hidden in HIDDEN {
        assert!(args.contains(&hidden.to_owned()), "{hidden}");
    }
    assert!(!args.iter().any(|arg| arg.contains("tok-1")));
}

/// A script that ends well runs in its own folder with the fence's
/// environment alone, its token among it (from the pipe, never an
/// argument); the folder is gone after. The run's start is timed: from
/// the runner's call to the script's exec (#8158's latency, rule 7).
#[test]
fn a_script_that_ends_well_runs_in_its_own_folder_with_its_token() {
    let place = Place::new();
    let out = place.dir.path().join("seen");
    let hand = place.hand(&format!(
        "pwd > {out}; env | sort >> {out}\n",
        out = out.display()
    ));
    let runner = place.runner(FAKE_UNSHARE);
    let run = run_of(&hand, "task-1-2-3");
    let began = Instant::now();
    assert!(runner.run(&run, &|| {}).is_ok());
    let took = began.elapsed();
    assert!(run.started.load(Ordering::Acquire));
    let seen = std::fs::read_to_string(&out).unwrap();
    assert!(seen.contains("run-task-1-2-3"), "{seen}");
    assert!(seen.contains("PAI_CONTROL_TOKEN=tok-1"), "{seen}");
    assert!(
        seen.contains(&format!(
            "PAI_CONTROL_SOCKET={}",
            crate::skill_task::CONTROL_SOCKET
        )),
        "{seen}"
    );
    assert!(!place.dir.path().join("runs/run-task-1-2-3").exists());
    eprintln!(
        "#8158 timing: runner call to script end, fake fence: {} ms",
        took.as_millis()
    );
    assert!(took < Duration::from_secs(2), "{took:?}");
}

/// #8180: a run step runs in its own cgroup, which its fence's first
/// process joins before its exec (`0` written to its `cgroup.procs`), and
/// which is ended with the run however it ended: well, failed or past
/// its bound.
#[test]
fn a_run_step_runs_in_its_own_cgroup_ended_with_it() {
    let place = Place::new();
    let runner = place.runner(FAKE_UNSHARE);
    let mut over = run_of(&place.hand("sleep 5\n"), "task-8-1-3");
    over.deadline = Duration::from_millis(200);
    assert!(runner.run(&over, &|| {}).is_err());
    let well = run_of(&place.hand("exit 0\n"), "task-8-1-1");
    assert!(runner.run(&well, &|| {}).is_ok());
    let failed = run_of(&place.hand("exit 3\n"), "task-8-1-2");
    assert!(runner.run(&failed, &|| {}).is_err());
    let cgroups = place.dir.path().join("cgroup");
    for id in ["task-8-1-1", "task-8-1-2", "task-8-1-3"] {
        assert!(!cgroups.join(format!("run-{id}")).exists(), "{id}");
        let joined = std::fs::read_to_string(cgroups.join(format!("done-{id}/cgroup.procs")));
        assert_eq!(joined.unwrap(), "0", "{id}");
        let max = std::fs::read_to_string(cgroups.join(format!("done-{id}/memory.max")));
        assert_eq!(max.unwrap(), "512M", "{id}");
    }
}

/// #8180 (fail closed): a run step whose own cgroup can't be made is
/// refused with [`crate::run_cgroup::NO_CGROUP`], its script never run.
#[test]
fn a_run_step_without_its_own_cgroup_is_refused_and_never_runs() {
    let place = Place::new();
    let out = place.dir.path().join("ran");
    let hand = place.hand(&format!("touch {}\n", out.display()));
    let mut runner = place.runner(FAKE_UNSHARE);
    runner.cgroups = crate::run_cgroup::RunCgroups::Fake(place.dir.path().join("no-such-root"));
    let run = run_of(&hand, "task-8-2-1");
    assert_eq!(
        runner.run(&run, &|| {}),
        Err(crate::run_cgroup::NO_CGROUP.to_owned())
    );
    assert!(!out.exists());
    assert!(!run.started.load(Ordering::Acquire));
}

/// The container's switch (`PAI_TASKS_RUN_CGROUP=off`, a virtual lamp whose
/// `/sys/fs/cgroup` is read-only): a run step is NOT refused, runs its
/// script as on a lamp, and no cgroup is made; the fence's own caps are
/// still in the command it runs (so are the bound and the output cap, which
/// do not depend on a cgroup). The product's refusal above is unchanged.
#[test]
fn a_run_step_runs_with_the_fences_caps_alone_when_the_container_switch_is_off() {
    let place = Place::new();
    let out = place.dir.path().join("ran");
    let hand = place.hand(&format!("echo ran > {}\n", out.display()));
    let mut runner = place.runner(FAKE_UNSHARE);
    runner.cgroups = crate::run_cgroup::RunCgroups::Off;
    let run = run_of(&hand, "task-9-2-1");
    assert!(runner.run(&run, &|| {}).is_ok());
    assert!(run.started.load(Ordering::Acquire));
    assert_eq!(std::fs::read_to_string(&out).unwrap().trim(), "ran");
    // No cgroup was made for it: the place's cgroup folder holds none.
    let made = std::fs::read_dir(place.dir.path().join("cgroup"))
        .map(|entries| entries.flatten().count())
        .unwrap_or(0);
    assert_eq!(made, 0, "a cgroup was made for a run with the switch off");
    // The fence's per-process caps are still in what it runs.
    for cap in ["ulimit -v", "ulimit -t", "prlimit --nproc"] {
        assert!(
            CAPS_EDIT.1.contains(cap),
            "{cap} not in the caps: {}",
            CAPS_EDIT.1
        );
    }
}

/// A script that fails, outlives its bound, or writes past its output
/// cap is ended and told so; one whose fence was never made never ran.
#[test]
fn a_script_that_fails_overruns_or_floods_is_ended_and_told_why() {
    let place = Place::new();
    let runner = place.runner(FAKE_UNSHARE);
    let failed = place.hand("exit 3\n");
    assert_eq!(
        runner.run(&run_of(&failed, "task-1-1-1"), &|| {}),
        Err("its script ended with status 3".into())
    );
    let slow = place.hand("sleep 30\n");
    let mut run = run_of(&slow, "task-1-1-2");
    run.deadline = Duration::from_millis(300);
    let began = Instant::now();
    assert_eq!(
        runner.run(&run, &|| {}),
        Err("its script was ended at its 0 s limit".into())
    );
    assert!(began.elapsed() < Duration::from_secs(5));
    let mut small = place.runner(FAKE_UNSHARE);
    small.most_output = 1024;
    let flood = place.hand("while :; do echo 0123456789012345678901234567890123456789; done\n");
    assert_eq!(
        small.run(&run_of(&flood, "task-1-1-3"), &|| {}),
        Err("its script wrote more than 1 KiB, so it was ended".into())
    );
    let unmade = place.runner(FAILING_UNSHARE);
    let run = run_of(&place.hand("exit 0\n"), "task-1-1-4");
    let refused = unmade.run(&run, &|| {}).unwrap_err();
    assert!(!run.started.load(Ordering::Acquire));
    assert!(refused.starts_with("its fence was not made"), "{refused}");
    assert!(refused.contains("(/tmp)"), "{refused}");
}

/// pai-control as a test sees it: each mint names `grants`, each end
/// says `said`.
#[derive(Default)]
struct Control {
    grants: Vec<String>,
    said: Option<u32>,
    /// The owner's yes names `net` for the folder as it is.
    net_yes: bool,
    minted: RefCell<Vec<String>>,
    ended: RefCell<Vec<String>>,
}

impl Tokens for Control {
    fn mint(&self, _skill: &str, run: &str) -> Result<Minted, String> {
        self.minted.borrow_mut().push(run.to_owned());
        Ok(Minted {
            token: RunToken::new("tok-1".into()),
            grants: self.grants.clone(),
        })
    }

    fn end(&self, run: &str) {
        self.ended.borrow_mut().push(run.to_owned());
    }

    fn net_agreed(&self, _: &str, _: &str, grants: &[String]) -> bool {
        self.net_yes
            && grants
                .iter()
                .any(|grant| grant == crate::skill_task::NET_GRANT)
    }

    fn end_said(&self, run: &str) -> Option<u32> {
        self.end(run);
        self.said
    }
}

/// A runner that only says how it ended; it keeps whether each run was
/// granted `net`.
struct Ends(
    Result<u64, String>,
    bool,
    RefCell<usize>,
    RefCell<Vec<bool>>,
);

fn ends(ran: Result<u64, String>, began: bool) -> Ends {
    Ends(ran, began, RefCell::default(), RefCell::default())
}

impl Runner for Ends {
    fn run(&self, run: &SkillRun, _: &dyn Fn()) -> Result<u64, String> {
        *self.2.borrow_mut() += 1;
        self.3.borrow_mut().push(run.net);
        assert!(run.prompt.is_empty(), "no agent, no words");
        assert_eq!(run.deadline, RUN_WITHIN);
        run.started.store(self.1, Ordering::Release);
        self.0.clone()
    }
}

/// A run step succeeds only when its script exited 0 and something it
/// asked `lamp.say` for was said; its token is minted from the owner's yes,
/// held to exactly the skill's grants, and ended however it ends.
#[test]
fn a_run_succeeds_only_when_its_script_ended_well_and_said_something() {
    let place = Place::new();
    let hand = place.hand("exit 0\n");
    let said = |ran: Result<u64, String>, began: bool, said: Option<u32>| {
        let control = Control {
            grants: vec!["speak".into()],
            said,
            ..Control::default()
        };
        let answered = answer(&hand, &control, &ends(ran, began), false);
        assert_eq!(*control.ended.borrow(), *control.minted.borrow());
        answered
    };
    assert_eq!(
        said(Ok(0), true, Some(2)),
        json!({"ok": true, "id": 0, "said": 2})
    );
    assert_eq!(
        said(Ok(0), true, Some(0)),
        refusal("run_failed", SAID_NOTHING)
    );
    assert_eq!(said(Ok(0), true, None)["error"], "run_failed");
    assert_eq!(
        said(Err("its script ended with status 3".into()), true, Some(1)),
        refusal("run_failed", "its script ended with status 3")
    );
    assert_eq!(
        said(Err("its fence was not made".into()), false, Some(0))["error"],
        "not_started"
    );
}

/// What its grants don't name, it never gets: a token naming other grants
/// than the skill's is ended at once and nothing runs; a run step whose
/// skill names keys is refused before any token (no keys are given). (pai-control refuses the
/// script's own call outside its grants: `crates/control/tests/door.rs`'s
/// `a_token_with_light_sets_the_light_and_is_refused_the_camera`.)
#[test]
fn a_run_step_gets_its_skills_grants_and_nothing_more() {
    let place = Place::new();
    let hand = place.hand("exit 0\n");
    let runner = ends(Ok(0), true);
    let wider = Control {
        grants: vec!["speak".into(), "camera".into()],
        said: Some(1),
        ..Control::default()
    };
    assert_eq!(answer(&hand, &wider, &runner, false)["error"], "no_token");
    assert_eq!(*wider.ended.borrow(), *wider.minted.borrow());
    let control = Control {
        grants: vec!["speak".into()],
        said: Some(1),
        ..Control::default()
    };
    assert_eq!(
        answer(&hand, &control, &runner, true),
        refusal("bad_request", NO_KEYS_HERE)
    );
    assert!(control.minted.borrow().is_empty());
    assert_eq!(*runner.2.borrow(), 0);
}

/// A run step granted `net` runs with its way out only with pai-control
/// agreeing for its folder as it is, the same check as a net task's: the
/// owner's yes naming net, or, with `PAI_MADE_CODE_ON_AT_ONCE` on, a made
/// skill's folder with no yes (#8180, `pai_control::task_yes`'s
/// `agreed_with_no_yes`; with it off, a made skill's yes again). Not
/// agreed, refused before any token and its runner never runs; agreed,
/// its token names the skill's other grants (net is pai-tasks' own) and
/// its run is granted net. Keys stay refused.
#[test]
fn a_net_run_step_gets_its_egress_socket_only_as_control_agrees() {
    let place = Place::new();
    let mut hand = place.hand("exit 0\n");
    hand.grants.push(crate::skill_task::NET_GRANT.into());
    let control = |net_yes| Control {
        grants: vec!["speak".into()],
        said: Some(1),
        net_yes,
        ..Control::default()
    };
    let runner = ends(Ok(0), true);
    let no = control(false);
    assert_eq!(
        answer(&hand, &no, &runner, false),
        refusal("no_token", NO_NET_YES)
    );
    assert!(no.minted.borrow().is_empty());
    assert_eq!(*runner.2.borrow(), 0);
    let yes = control(true);
    assert_eq!(
        answer(&hand, &yes, &runner, false),
        json!({"ok": true, "id": 0, "said": 1})
    );
    assert_eq!(*runner.3.borrow(), [true]);
    assert_eq!(
        answer(&hand, &yes, &runner, true),
        refusal("bad_request", NO_KEYS_HERE)
    );
    // A run step not granted net is never granted it.
    let plain = place.hand("exit 0\n");
    assert_eq!(answer(&plain, &yes, &runner, false)["ok"], true);
    assert_eq!(*runner.3.borrow(), [true, false]);
}

/// The runner gives a net run its own egress socket, on fd 5 of its fence,
/// only when it holds pai-tasks' egress grant (`PAI_TASK_NET` on); with
/// none the run is refused before its fence starts, nothing made.
#[test]
fn a_net_run_without_lamp_tasks_egress_is_refused_before_its_fence() {
    let place = Place::new();
    let seen = place.dir.path().join("seen");
    let hand = place.hand(&format!("echo ran > {}\n", seen.display()));
    let runner = place.runner(FAKE_UNSHARE);
    let mut run = run_of(&hand, "task-1-5-1");
    run.net = true;
    let refused = runner.run(&run, &|| {}).unwrap_err();
    assert!(refused.contains(NET_SWITCH), "{refused}");
    assert!(!run.started.load(Ordering::Acquire));
    assert!(!seen.exists());
}

/// On Linux, with pai-tasks' egress grant, a net run's fence holds its
/// own egress socket on fd 5 while it runs, and the socket is gone after.
#[cfg(target_os = "linux")]
#[test]
fn a_net_run_holds_its_own_egress_socket_on_fd_5() {
    use std::os::unix::fs::DirBuilderExt;
    let place = Place::new();
    let seen = place.dir.path().join("seen");
    let unshare = FAKE_UNSHARE.replacen(
        "IFS= read",
        &format!(
            "if [ -S /proc/self/fd/5 ]; then echo socket > {seen}; fi\nIFS= read",
            seen = seen.display()
        ),
        1,
    );
    let egress = place.dir.path().join("egress");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&egress)
        .unwrap();
    let mut runner = place.runner(&unshare);
    runner.egress = Some(crate::egress::Grant {
        dir: egress.clone(),
        ..crate::egress::Grant::lamp()
    });
    let mut run = run_of(&place.hand("exit 0\n"), "task-1-5-2");
    run.net = true;
    assert!(runner.run(&run, &|| {}).is_ok());
    assert_eq!(std::fs::read_to_string(&seen).unwrap().trim(), "socket");
    assert!(!egress.join("skill-task-1-5-2.sock").exists());
}

/// The script's own caps, as a gateway agent's script gets them, set in
/// its fence just before its exec, after its relay: its memory
/// ([`SCRIPT_MEMORY_KB`]), its CPU time ([`SCRIPT_CPU_SECS`], its bound's)
/// and its niceness ([`SCRIPT_NICE`]) for each process, and the whole
/// run's processes and threads ([`SCRIPT_PROCESSES`], #8180), so the
/// per-process caps bound the whole; never pai-tasks' whole budget.
#[test]
fn a_run_steps_script_has_its_own_memory_and_cpu_caps() {
    assert_eq!(SCRIPT_CPU_SECS, RUN_WITHIN.as_secs());
    for net in [false, true] {
        let text = fence_text(net);
        let memory = format!("ulimit -v {SCRIPT_MEMORY_KB} ||");
        let cpu = format!("ulimit -t {SCRIPT_CPU_SECS} ||");
        let nice = format!("exec nice -n {SCRIPT_NICE} unshare --user");
        let processes =
            format!("prlimit --nproc={SCRIPT_PROCESSES}:{SCRIPT_PROCESSES} --pid $$ ||");
        for cap in ["ulimit -c 0 ||", &memory, &cpu, &processes, &nice] {
            assert_eq!(text.matches(cap).count(), 1, "{cap}\n{text}");
        }
        let capped = text.find(&memory).unwrap();
        assert!(capped > text.find("cd \"$r\"").unwrap(), "{text}");
        // The process cap is set just before the script's own user
        // namespace is made, so it is counted in that namespace alone.
        assert!(text.find(&processes).unwrap() < text.find(&nice).unwrap());
        // Never `ulimit -u`: dash, a lamp's /bin/sh, has no such flag.
        assert!(!text.contains("ulimit -u"), "{text}");
        if net {
            assert!(capped > text.find("net-relay").unwrap(), "{text}");
        }
        assert_eq!(text.matches("exec unshare --user").count(), 0);
    }
    let place = Place::new();
    let run = run_of(&place.hand("exit 0\n"), "task-1-5-3");
    let args = DirectRunner::lamp().args(&run, Path::new("/var/lib/pai-tasks/runs/x"), None);
    assert!(args.iter().any(|arg| {
        arg.to_str()
            .is_some_and(|arg| arg.contains("ulimit -v 786432"))
    }));
}

/// #8180 (Heron 3): on Linux, a script that starts more processes than
/// its run's cap ([`SCRIPT_PROCESSES`], the fence's own `prlimit` line,
/// set as the fence sets it: in a user namespace, before the script's
/// nested one) is refused the extra ones and its run ends `run_failed`,
/// while another task in pai-tasks still starts and answers. Skipped
/// where nested user namespaces, `prlimit` or `python3` can't be had.
#[cfg(target_os = "linux")]
#[test]
fn a_script_past_its_process_cap_fails_its_run_while_another_task_answers() {
    use std::process::Command;
    let works = |program: &str, args: &[&str]| {
        Command::new(program)
            .args(args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    if !works(
        "unshare",
        &[
            "--user",
            "--map-root-user",
            "--",
            "unshare",
            "--user",
            "--",
            "true",
        ],
    ) || !works("prlimit", &["--version"])
        || !works("python3", &["-c", "pass"])
    {
        eprintln!("skipped: no nested user namespace, prlimit or python3 here");
        return;
    }
    let place = Place::new();
    // The fence's own cap line, as its text has it.
    let cap = CAPS_EDIT
        .1
        .lines()
        .find(|line| line.starts_with("prlimit"))
        .unwrap();
    let inner = place.file(
        "inner.sh",
        &format!(
            "no() {{ echo \"$1\" >&2; exit 1; }}\n{cap}\nexec unshare --user --map-user=\"$1\" --map-group=\"$2\" -- env -i PATH=/usr/bin:/bin \"$3\" \"$4\"\n"
        ),
        0o644,
    );
    let unshare = FAKE_UNSHARE.replacen(
        "exec env -i PATH=/usr/bin:/bin HOME=\"$r\" PAI_CONTROL_SOCKET=\"$so\" PYTHONPATH=\"$py\" PAI_CONTROL_TOKEN=\"$t\" \"$i\" \"$s\"",
        &format!(
            "exec unshare --user --map-root-user -- /bin/sh {} \"$(id -u)\" \"$(id -g)\" \"$i\" \"$s\"",
            inner.display()
        ),
        1,
    );
    assert_ne!(unshare, FAKE_UNSHARE);
    let refused = place.dir.path().join("refused");
    let mut forks = place.runner(&unshare);
    forks.interpreter = "python3".into();
    // The count is written whole, to a part file renamed into place: an
    // `open(path, 'w')` makes the file before its number is in it, and the
    // poll below could read it empty in between (#9346).
    let hand = place.hand(&format!(
        "import os, sys, time\n\
         for n in range({}):\n    \
             try:\n        pid = os.fork()\n    \
             except OSError:\n        \
                 open({part:?}, 'w').write(str(n))\n        os.replace({part:?}, {refused:?})\n        \
                 time.sleep(2)\n        sys.exit(3)\n    \
             if pid == 0:\n        time.sleep(20)\n        os._exit(0)\n\
         sys.exit(0)\n",
        SCRIPT_PROCESSES * 4,
        part = format!("{}.part", refused.display()),
        refused = refused.display().to_string()
    ));
    let forked = std::thread::spawn(move || {
        let control = Control {
            grants: vec!["speak".into()],
            said: Some(1),
            ..Control::default()
        };
        answer(&hand, &control, &forks, false)
    });
    let began = Instant::now();
    while !refused.exists() {
        assert!(began.elapsed() < Duration::from_secs(20), "never refused");
        std::thread::sleep(Duration::from_millis(20));
    }
    let refused_at: u64 = std::fs::read_to_string(&refused).unwrap().parse().unwrap();
    assert!(refused_at < SCRIPT_PROCESSES, "{refused_at}");
    // Meanwhile another task still starts and answers.
    let other = Place::new();
    let runner = other.runner(FAKE_UNSHARE);
    let quick = Instant::now();
    assert!(
        runner
            .run(&run_of(&other.hand("exit 0\n"), "task-8-1-80"), &|| {})
            .is_ok()
    );
    assert!(quick.elapsed() < Duration::from_secs(5));
    assert_eq!(
        forked.join().unwrap(),
        refusal("run_failed", "its script ended with status 3")
    );
}

/// pai-control as the serve loop's threads see it (#8475): each mint names
/// `speak`, and each end is kept with whether the run's script was still
/// there then (its process group, by the pid its script wrote to `pid`).
struct SeenControl {
    pid: PathBuf,
    ended: std::sync::Mutex<Vec<(String, bool)>>,
}

impl Tokens for SeenControl {
    fn mint(&self, _: &str, _: &str) -> Result<Minted, String> {
        Ok(Minted {
            token: RunToken::new("tok-1".into()),
            grants: vec!["speak".into()],
        })
    }

    fn end(&self, run: &str) {
        let there = script_pid(&self.pid)
            .is_some_and(|pid| rustix::process::test_kill_process_group(pid).is_ok());
        self.ended.lock().unwrap().push((run.to_owned(), there));
    }
}

/// The pid a script wrote to `file`, if it has yet.
fn script_pid(file: &Path) -> Option<rustix::process::Pid> {
    std::fs::read_to_string(file)
        .ok()?
        .trim()
        .parse::<i32>()
        .ok()
        .and_then(rustix::process::Pid::from_raw)
}

/// No agent: a task's run is never asked of it in these tests.
struct NoAgent;

impl Runner for NoAgent {
    fn run(&self, _: &SkillRun, _: &dyn Fn()) -> Result<u64, String> {
        Err("no agent in this test".into())
    }
}

/// pai-tasks' hand-over socket served for `place`'s skills, its `run`
/// steps through a fake fence, `tokens` as pai-control.
fn serve_hand_overs(
    place: &Place,
    tokens: &std::sync::Arc<SeenControl>,
) -> (
    PathBuf,
    std::sync::Arc<AtomicBool>,
    std::thread::JoinHandle<()>,
) {
    // `runtime::bind` makes this 0700 folder of this user's.
    let socket = place.dir.path().join("s/skill-task.sock");
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let handle = crate::skill_task::HandOvers {
        socket: socket.clone(),
        skills: place.dir.path().join("skills"),
        tokens: tokens.clone(),
        runner: std::sync::Arc::new(NoAgent),
        caller: |_| true,
        net: None,
        held: None,
        work: None,
        keys: None,
        direct: Some(std::sync::Arc::new(place.runner(FAKE_UNSHARE))),
    }
    .start(stop.clone())
    .unwrap();
    (socket, stop, handle)
}

/// One line asked on `socket`, one JSON line read back, as pai-skills does.
fn ask_line(socket: &Path, line: &str) -> Value {
    let mut stream = std::os::unix::net::UnixStream::connect(socket).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    stream.write_all(format!("{line}\n").as_bytes()).unwrap();
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).unwrap();
    serde_json::from_str(answer.trim()).unwrap_or_else(|_| panic!("not JSON: {answer:?}"))
}

/// `hand`'s `run` step line, as pai-skills hands it over.
fn run_line(hand: &HandOver) -> String {
    json!({
        "op": OP,
        "skill": hand.skill,
        "task": hand.task,
        "run": hand.run,
        "folder": hand.folder.display().to_string(),
        "sha256": hand.sha256,
        "grants": hand.grants,
    })
    .to_string()
}

/// A sleeping `run` step handed over on the socket, waited for until its
/// script wrote its pid: the hand-over's answer comes on the returned
/// thread.
fn sleeping_run(
    place: &Place,
    socket: &Path,
    pid: &Path,
) -> std::thread::JoinHandle<(Value, Instant)> {
    let hand = place.hand(&format!("echo $$ > {}\nexec sleep 30\n", pid.display()));
    let (socket, line) = (socket.to_owned(), run_line(&hand));
    let handed = std::thread::spawn(move || {
        let answer = ask_line(&socket, &line);
        (answer, Instant::now())
    });
    let began = Instant::now();
    while script_pid(pid).is_none() {
        assert!(began.elapsed() < Duration::from_secs(10), "never started");
        std::thread::sleep(Duration::from_millis(10));
    }
    handed
}

/// #8475: a cancel line stops a sleeping run step at once: it is answered
/// at once with the run it stopped, the run's own hand-over is answered
/// stopped soon after, and its whole process group is gone.
#[test]
fn a_cancel_stops_a_sleeping_run_step_and_names_it() {
    let place = Place::new();
    let pid = place.dir.path().join("pid");
    let tokens = std::sync::Arc::new(SeenControl {
        pid: pid.clone(),
        ended: Default::default(),
    });
    let (socket, stop, handle) = serve_hand_overs(&place, &tokens);
    let handed = sleeping_run(&place, &socket, &pid);
    let script = script_pid(&pid).unwrap();
    // The Reviewer-lead's P2 on #8535: a stop for another skill's run (the
    // voice's, ended long ago) never ends this one, a task the voice never
    // asked for: nothing stopped, its token not ended, its script still
    // there.
    assert_eq!(
        ask_line(&socket, r#"{"op":"cancel","skill":"photo-booth"}"#),
        json!({"stopped": []})
    );
    assert!(tokens.ended.lock().unwrap().is_empty());
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        rustix::process::test_kill_process_group(script).is_ok(),
        "another skill's stop killed it"
    );
    let asked = Instant::now();
    let answer = ask_line(&socket, r#"{"op":"cancel","skill":"tide"}"#);
    let answered_in = asked.elapsed();
    let stopped = answer["stopped"].as_array().expect("a stopped list");
    assert_eq!(stopped.len(), 1, "{answer}");
    let run = stopped[0]["run"].as_str().unwrap().to_owned();
    assert!(crate::skill_task::made_run_id(&run), "{answer}");
    assert_eq!(stopped[0]["skill"], "tide", "{answer}");
    assert!(stopped[0]["ms"].as_u64().is_some(), "{answer}");
    let (told, told_at) = handed.join().unwrap();
    assert_eq!(
        told,
        json!({"ok": false, "error": "run_failed", "message": "the run was cancelled", "stopped": true})
    );
    let ended_in = told_at.duration_since(asked);
    eprintln!(
        "#8475 timing: cancel answered in {} ms, run's hand-over answered stopped {} ms after the cancel",
        answered_in.as_millis(),
        ended_in.as_millis()
    );
    assert!(answered_in < Duration::from_secs(1), "{answered_in:?}");
    assert!(ended_in < Duration::from_secs(3), "{ended_in:?}");
    let gone = Instant::now();
    while rustix::process::test_kill_process_group(script) != Err(rustix::io::Errno::SRCH) {
        assert!(
            gone.elapsed() < Duration::from_secs(2),
            "its group outlived it"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    // The place is free again: a second cancel finds nothing.
    assert_eq!(
        ask_line(&socket, r#"{"op":"cancel","skill":"tide"}"#),
        json!({"stopped": []})
    );
    stop.store(true, Ordering::Release);
    handle.join().unwrap();
}

/// #8475: a cancel with nothing running is answered an empty list; one
/// naming no skill, or with any other field, is refused.
#[test]
fn a_cancel_with_nothing_running_stops_nothing() {
    let place = Place::new();
    let tokens = std::sync::Arc::new(SeenControl {
        pid: place.dir.path().join("pid"),
        ended: Default::default(),
    });
    let (socket, stop, handle) = serve_hand_overs(&place, &tokens);
    assert_eq!(
        ask_line(&socket, r#"{"op":"cancel","skill":"tide"}"#),
        json!({"stopped": []})
    );
    for line in [
        r#"{"op":"cancel"}"#,
        r#"{"op":"cancel","skill":""}"#,
        r#"{"op":"cancel","run":"task-1-2-3"}"#,
        r#"{"op":"cancel","skill":"tide","run":"task-1-2-3"}"#,
    ] {
        let refused = ask_line(&socket, line);
        assert_eq!(refused["error"], "bad_request", "{line}: {refused}");
    }
    assert!(tokens.ended.lock().unwrap().is_empty());
    stop.store(true, Ordering::Release);
    handle.join().unwrap();
}

/// #8475: a cancel ends the run's token at pai-control while its script is
/// still there (never reaped yet), so a say or motion it queued is refused
/// before the kill; the run's own end after its exit is asked once more,
/// for a run already ended.
#[test]
fn a_cancel_ends_the_runs_token_before_its_script_is_reaped() {
    let place = Place::new();
    let pid = place.dir.path().join("pid");
    let tokens = std::sync::Arc::new(SeenControl {
        pid: pid.clone(),
        ended: Default::default(),
    });
    let (socket, stop, handle) = serve_hand_overs(&place, &tokens);
    let handed = sleeping_run(&place, &socket, &pid);
    let answer = ask_line(&socket, r#"{"op":"cancel","skill":"tide"}"#);
    let run = answer["stopped"][0]["run"].as_str().unwrap().to_owned();
    let (told, _) = handed.join().unwrap();
    assert_eq!(told["stopped"], true, "{told}");
    let ended = tokens.ended.lock().unwrap().clone();
    assert_eq!(
        ended,
        vec![(run.clone(), true), (run, false)],
        "first ended while its script was there, then once more after"
    );
    stop.store(true, Ordering::Release);
    handle.join().unwrap();
}

/// The switch is `off` exactly, in a container exactly; a lamp has neither.
#[test]
fn no_fence_is_asked_for_only_with_off_in_a_container() {
    let file = || Some(std::ffi::OsString::from("/keys.toml"));
    assert_eq!(
        Unfenced::asked(Some("off"), Some("1"), file()),
        Some(Unfenced {
            key_file: Some("/keys.toml".into())
        })
    );
    for (switch, container) in [
        (None, Some("1")),
        (Some("on"), Some("1")),
        (Some("OFF"), Some("1")),
        (Some("off "), Some("1")),
        (Some("off"), None),
        (Some("off"), Some("0")),
    ] {
        assert_eq!(Unfenced::asked(switch, container, file()), None);
    }
    assert_eq!(DirectRunner::lamp().unfenced, None);
}

/// A relay key anywhere it would be, or no file named, refuses.
#[test]
fn a_run_with_no_fence_is_refused_while_the_lamp_holds_a_key() {
    let place = Place::new();
    let names = |names: &[&str]| {
        names
            .iter()
            .map(std::ffi::OsString::from)
            .collect::<Vec<_>>()
            .into_iter()
    };
    let at = |key_file: Option<PathBuf>| Unfenced { key_file };
    assert_eq!(at(None).refused(names(&[])), Some(KEY_NOT_NAMED));
    let absent = at(Some(place.dir.path().join("none.toml")));
    assert_eq!(absent.refused(names(&["PATH", "PAI_SKILL_READS"])), None);
    for name in ["LAMPOS_VOICE_RELAY_KEY", "PAI_RELAY_KEY"] {
        assert_eq!(absent.refused(names(&["PATH", name])), Some(KEY_HELD));
    }
    let empty = place.file("empty.toml", "", 0o600);
    assert_eq!(at(Some(empty)).refused(names(&[])), None);
    let kept = place.file("keys.toml", "[relay]\nkey = \"k\"\n", 0o600);
    assert_eq!(at(Some(kept)).refused(names(&[])), Some(KEY_HELD));
    assert_eq!(
        at(Some(place.dir.path().to_owned())).refused(names(&[])),
        Some(KEY_HELD)
    );
}

/// With no fence the script runs with the fence's clean environment and its
/// token, in its run's folder, and `unshare` is never started; with a key
/// nothing starts at all.
#[test]
fn a_run_step_with_no_fence_runs_its_script_unless_a_key_is_there() {
    let place = Place::new();
    let out = place.dir.path().join("out");
    let hand = place.hand(&format!(
        "[ \"${legacy}_CONTROL_SOCKET\" = \"$PAI_CONTROL_SOCKET\" ] && [ \"${legacy}_CONTROL_TOKEN\" = \"$PAI_CONTROL_TOKEN\" ] || exit 91\nprintf '%s\\n' \"$PAI_CONTROL_TOKEN\" \"$HOME\" \"$(pwd)\" \"${{CARGO_MANIFEST_DIR:-clean}}\" \"$(nice)\" > {}\n",
        out.display(),
        legacy = "LAMP",
    ));
    let mut runner = place.runner(FAILING_UNSHARE);
    runner.unfenced = Some(Unfenced {
        key_file: Some(place.dir.path().join("none.toml")),
    });
    runner.run(&run_of(&hand, "task-1-2-7"), &|| {}).unwrap();
    let said = std::fs::read_to_string(&out).unwrap();
    let folder = runner.project.join("run-task-1-2-7");
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines[0], "tok-1");
    assert_eq!(Path::new(lines[1]), folder);
    assert_eq!(lines[3], "clean");
    assert!(lines[4].parse::<i32>().unwrap() >= 10, "{said}");
    assert!(!folder.exists());
    std::fs::remove_file(&out).unwrap();
    runner.unfenced = Some(Unfenced {
        key_file: Some(place.file("keys.toml", "key", 0o600)),
    });
    assert_eq!(
        runner.run(&run_of(&hand, "task-1-2-8"), &|| {}),
        Err(KEY_HELD.to_owned())
    );
    assert!(!out.exists());
}

/// Nothing the product ships sets the virtual lamp's switches, says it is a
/// container, or asks for `same-user`.
#[test]
fn no_product_file_takes_a_run_steps_fence_off() {
    fn walk(dir: &Path, seen: &mut usize) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, seen);
            } else if let Ok(text) = std::fs::read_to_string(&path) {
                *seen += 1;
                for name in [
                    FENCE_SWITCH,
                    crate::skill_task::SKILL_CALLER,
                    CONTAINER_ENV,
                    "same-user",
                ] {
                    assert!(!text.contains(name), "{} names {name}", path.display());
                }
            }
        }
    }
    let mut seen = 0;
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy"),
        &mut seen,
    );
    assert!(seen > 10);
}

/// A product lamp with [`crate::skill_task::SKILL_CALLER`] set, in no
/// container, still takes pai-skills' unit alone.
#[test]
fn same_user_is_taken_for_a_caller_only_in_a_container() {
    use crate::skill_task::{CALLER_UNIT, skill_caller};
    let own = rustix::process::geteuid().as_raw();
    let caller = |uid: u32, unit: Option<&str>| pai_ipc::caller::Caller {
        pid: 1,
        uid,
        unit: unit.map(str::to_owned),
    };
    let other_part = caller(own, Some("pai-cloud.service"));
    let desk = caller(own, None);
    for (switch, container) in [
        (Some("same-user"), None),
        (Some("same-user"), Some("0")),
        (None, Some("1")),
        (Some("on"), Some("1")),
    ] {
        let may = skill_caller(switch, container);
        assert!(!may(Some(&other_part)), "{switch:?} {container:?}");
        assert!(!may(Some(&desk)), "{switch:?} {container:?}");
        assert!(may(Some(&caller(own, Some(CALLER_UNIT)))));
    }
    let may = skill_caller(Some("same-user"), Some("1"));
    assert!(may(Some(&desk)) && may(Some(&other_part)));
    assert!(!may(Some(&caller(own.wrapping_add(1), None))));
    assert!(!may(None));
}
