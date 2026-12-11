//! Finite child lifetimes and private IPC. A failed child ends a qualification
//! session; there is no silent restart that could reuse old conversation state.
use crate::{
    diagnostic_control::DiagnosticStarted,
    transport::WorkerChannels,
    wire::{Control, WorkerEvent},
};
use lamp_turn_owner::BootId;
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

mod ring_startup;
use ring_startup::RingResources;
pub(crate) use ring_startup::RingStartup;

pub const WORKER_STARTUP_TIMEOUT: Duration = Duration::from_secs(3);
/// A worker's readiness bound in place of [`WORKER_STARTUP_TIMEOUT`] for its
/// first ready in this process when it is started while the system is young
/// ([`YOUNG_BOOT`]) and `LAMP_VOICE_YOUNG_BOOT_GRACE=on` (#7224: lamp-c0a4's
/// cold boot, load 7.9, a worker missed its 3 s twice within 67 s of boot).
pub const YOUNG_BOOT_STARTUP_TIMEOUT: Duration = Duration::from_secs(10);
/// How long in all the `second` worker's ready is waited for when it is
/// still running at its deadline (#7224 fault 5): its deadline is moved on by
/// [`WORKER_STARTUP_TIMEOUT`] at a time, at most three times, up to this
/// bound from its spawn. A warm start is ready in about 2 s; lamp-06c1's
/// cold boot was still in the worker's setup at 3 s, and lamp-c0a4 under
/// load 7.9 needed more than 3 s. Ready is still required: a worker that
/// never says it ends with the same timeout, now at this bound.
pub const SECOND_READY_BOUND: Duration = Duration::from_secs(12);
/// The most deadline moves a `second` worker is given within
/// [`SECOND_READY_BOUND`].
const SECOND_READY_RETRIES: u32 = 3;
/// How long after boot, on `CLOCK_BOOTTIME`, the system counts as young.
pub const YOUNG_BOOT: Duration = Duration::from_secs(120);
const YOUNG_BOOT_GRACE: &str = "LAMP_VOICE_YOUNG_BOOT_GRACE";
/// The roles that have said ready once in this process with the grace's
/// switch on, each once: a worker of one of them started again is given no
/// young-boot grace. With the switch off it is never touched.
static READY_ONCE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
/// How long a worker whose peer went during startup is waited for to end
/// ([`Worker::ended_or`]).
const ENDED_WITHIN: Duration = Duration::from_millis(100);

/// The clock a worker's startup wait reads its deadline on: the host's. A
/// test build adds what a test has moved it on by (`startup_clock`), so a
/// test of the deadline need not wait it out.
fn startup_now() -> Instant {
    #[cfg(test)]
    {
        Instant::now() + startup_clock::moved()
    }
    #[cfg(not(test))]
    {
        Instant::now()
    }
}

/// How far this test's thread has moved the startup wait's clock on.
#[cfg(test)]
pub(crate) mod startup_clock {
    use std::{cell::Cell, time::Duration};

    thread_local! {
        static MOVED: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    }

    pub(crate) fn moved() -> Duration {
        MOVED.with(Cell::get)
    }

    /// Move it on by `by`: the wait runs on the thread that started it.
    pub(crate) fn move_on(by: Duration) {
        MOVED.with(|moved| moved.set(moved.get() + by));
    }
}

/// How long the system has been up, on `CLOCK_BOOTTIME` (suspend counted).
/// Off Linux there is none, so no start is young.
fn since_boot() -> Option<Duration> {
    #[cfg(target_os = "linux")]
    {
        let up = rustix::time::clock_gettime(rustix::time::ClockId::Boottime);
        Some(Duration::new(
            u64::try_from(up.tv_sec).ok()?,
            u32::try_from(up.tv_nsec).ok()?,
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Whether a worker started now is given the young-boot grace: the switch
/// on, its role not yet ready once in this process, and the system up less
/// than [`YOUNG_BOOT`]. Gives how long the system was up when it is.
/// `since_boot` is read only with the switch on.
fn young_boot_grace(
    on: bool,
    since_boot: impl FnOnce() -> Option<Duration>,
    ready_before: bool,
) -> Option<Duration> {
    if !on || ready_before {
        return None;
    }
    since_boot().filter(|up| *up < YOUNG_BOOT)
}

/// The readiness bound for a worker given the grace or not.
fn readiness_bound(grace: Option<Duration>) -> Duration {
    match grace {
        Some(_) => YOUNG_BOOT_STARTUP_TIMEOUT,
        None => WORKER_STARTUP_TIMEOUT,
    }
}

/// The readiness bound for `role`'s worker, read as it is spawned, with the
/// switch read by `var`, and whether the switch is on (for [`ready_noted`]);
/// one journal line when the grace is given (#7224).
fn startup_bound(role: &str, var: impl Fn(&str) -> Option<std::ffi::OsString>) -> (Duration, bool) {
    let on = var(YOUNG_BOOT_GRACE).is_some_and(|value| value == "on");
    let ready_before = || {
        READY_ONCE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .any(|ready| ready == role)
    };
    let grace = young_boot_grace(on, since_boot, on && ready_before());
    let bound = readiness_bound(grace);
    if let Some(up) = grace {
        eprintln!(
            "lamp-voice: {role} was given the young-boot grace (system up {} s): readiness bound {} s",
            up.as_secs(),
            bound.as_secs()
        );
    }
    (bound, on)
}

/// The journal line for the `second` worker's deadline moved on once more:
/// it was waited for `waited` ms, is still running, and is waited for up to
/// `window` ms more, retry `retry` of [`SECOND_READY_RETRIES`] (#7224).
fn second_retry_line(waited: u128, window: u128, retry: u32) -> String {
    format!(
        "lamp-voice: second worker not ready after {waited} ms and still running; \
         waiting up to {window} ms more (retry {retry} of {SECOND_READY_RETRIES}, bound {} ms)",
        SECOND_READY_BOUND.as_millis()
    )
}

/// Notes that `role`'s worker has said ready, with the grace's switch on
/// only, and each role once, so [`READY_ONCE`] holds at most one entry a
/// role and the switch off leaves it untouched.
fn ready_noted(role: &str, grace_on: bool) {
    if !grace_on {
        return;
    }
    let mut ready = READY_ONCE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if !ready.iter().any(|noted| noted == role) {
        ready.push(role.to_owned());
    }
}

pub fn new_boot() -> io::Result<BootId> {
    let mut bytes = [0u8; 16];
    fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    BootId::new(bytes).map_err(io::Error::other)
}

pub fn boot_text(boot: BootId) -> String {
    boot.bytes().iter().map(|b| format!("{b:02x}")).collect()
}
pub fn parse_boot(input: &str) -> io::Result<BootId> {
    if input.len() != 32 || !input.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid boot ID",
        ));
    }
    let mut bytes = [0; 16];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte =
            u8::from_str_radix(&input[index * 2..index * 2 + 2], 16).map_err(io::Error::other)?;
    }
    BootId::new(bytes).map_err(io::Error::other)
}

pub struct SessionDirectory {
    pub path: PathBuf,
}
impl SessionDirectory {
    pub fn create() -> io::Result<Self> {
        let path = PathBuf::from("/tmp").join(format!("lampOS-{}", boot_text(new_boot()?)));
        fs::create_dir(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
        Ok(Self { path })
    }
}
impl Drop for SessionDirectory {
    fn drop(&mut self) {
        // Endpoints remove only their own inodes. Never recursively erase a path
        // a different process might have populated or replaced.
        let _ = fs::remove_dir(&self.path);
    }
}

/// A worker's process found ended cleanly, said as `"{role} worker exited:
/// {status}"`.
#[derive(Debug)]
struct EndedCleanly(String);

impl std::fmt::Display for EndedCleanly {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EndedCleanly {}

pub struct Worker {
    pub channels: WorkerChannels,
    child: Child,
    pub boot: BootId,
    pub role: String,
    pub diagnostic_start: Option<DiagnosticStarted>,
    // Only the optional ring owns a separate startup namespace. Channels drop
    // before this directory; peer paths are removed only after verified exit.
    ring_resources: Option<RingResources>,
    /// Authority renewals skipped because this worker's control socket was
    /// full (#8204): [`RenewalStall::skipped`].
    pub renewal_stall: RenewalStall,
    /// A test fixture's own end of its child, run once Stop is sent: it closes
    /// the child's input and waits for the exit, so a busy host cannot make a
    /// fixture miss the 300 ms in `shutdown` (#1232).
    #[cfg(test)]
    on_stop: Option<Box<dyn FnOnce() -> io::Result<()> + Send>>,
    /// One-shot test barrier after native termination/reaping, before returning
    /// to the coordinator. It never replaces the real child cleanup.
    #[cfg(test)]
    after_terminate: Option<Box<dyn FnOnce() + Send>>,
}

/// A worker's run of authority renewals refused as a full control socket
/// (`WouldBlock`, #8204): a worker whose only thread waits (a one-face
/// forget's listing on a frozen lamp-memory waited up to 1.5 s) stops
/// reading, and the coordinator's 20 ms renewals fill its socket. Each is
/// a renewal skipped, never an exit: the next tick sends a whole new
/// snapshot, and the authority the worker holds lapses at its own lease
/// (`MAX_AUTHORITY_LEASE_US`, 250 ms), so a skip never lengthens what the
/// worker may do. One journal line when the run begins and one when a
/// renewal is taken again, counts only. A run longer than
/// [`RENEWAL_SKIPS_MOST_US`] is a worker that is not coming back: its
/// refusal ends the voice as before, so it restarts (Twelve's HOLD on
/// #8210).
#[derive(Debug, Default)]
pub struct RenewalStall {
    /// When the run's first renewal was skipped, on the monotonic clock.
    since_us: Option<u64>,
    /// How many renewals the run has skipped.
    skipped: u32,
}

/// The longest run of skipped renewals a worker's full control socket
/// costs before its refusal ends the voice as before (the first builder's
/// ruling on #8210): past #8204's 2 s of a worker not reading and the
/// known real stalls (a one-face forget's two listings, up to 1.5 s each),
/// while a worker deadlocked with its process alive still restarts the
/// voice.
pub const RENEWAL_SKIPS_MOST_US: u64 = 3_000_000;

impl RenewalStall {
    /// A renewal to `role`'s worker refused as a full socket at `now_us`:
    /// said once, when the run begins. `false` once the run is longer than
    /// [`RENEWAL_SKIPS_MOST_US`]: the refusal is then the error it was.
    pub fn skip(&mut self, role: &str, now_us: u64) -> bool {
        let since_us = *self.since_us.get_or_insert_with(|| {
            eprintln!(
                "lamp-voice: the {role} worker's control socket is full: its authority renewal is skipped, sent again on the next tick (#8204)"
            );
            now_us
        });
        self.skipped = self.skipped.saturating_add(1);
        let over = now_us.saturating_sub(since_us) > RENEWAL_SKIPS_MOST_US;
        if over {
            eprintln!(
                "lamp-voice: the {role} worker's control socket stayed full: {} renewals skipped over {} ms, past {} ms: it ends the voice (#8204)",
                self.skipped,
                now_us.saturating_sub(since_us) / 1_000,
                RENEWAL_SKIPS_MOST_US / 1_000
            );
        }
        !over
    }

    /// The run as if it began `us` before `now_us`, for a test that steps
    /// past [`RENEWAL_SKIPS_MOST_US`] without waiting for it.
    #[cfg(test)]
    pub(crate) fn began_before(&mut self, now_us: u64, us: u64) {
        if self.since_us.is_some() {
            self.since_us = Some(now_us.saturating_sub(us));
        }
    }

    /// A renewal to `role`'s worker taken at `now_us`: the run, if any, is
    /// over and said with its counts.
    pub fn delivered(&mut self, role: &str, now_us: u64) {
        let Some(since_us) = self.since_us.take() else {
            return;
        };
        eprintln!(
            "lamp-voice: the {role} worker takes its authority again: {} renewals skipped over {} ms (#8204)",
            self.skipped,
            now_us.saturating_sub(since_us) / 1_000
        );
        self.skipped = 0;
    }

    /// Renewals skipped in the run going on: 0 when none is.
    pub fn skipped(&self) -> u32 {
        self.skipped
    }
}

/// The voice starts a worker only in a role on its list, the one the records
/// guard reads too (#1071): a role missing there fails here, on the
/// builder's machine, never first as a refused cleanup on a lamp.
pub fn listed(role: &str) -> io::Result<lamp_voice_processes::WorkerRole> {
    lamp_voice_processes::WorkerRole::parse(role).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("worker role `{role}` is not on the voice's list (lamp-voice-processes)"),
        )
    })
}

impl Worker {
    /// The worker's process id, for a test that reads how it runs (#1608).
    pub fn process_id(&self) -> u32 {
        self.child.id()
    }

    #[cfg(test)]
    pub(crate) fn sleeping_fixture(directory: &Path, role: &str) -> (Self, WorkerChannels) {
        Self::command_fixture(directory, role, "exec sleep 60")
    }

    #[cfg(test)]
    pub(crate) fn command_fixture(
        directory: &Path,
        role: &str,
        command: &str,
    ) -> (Self, WorkerChannels) {
        let parent = new_boot().unwrap();
        let boot = new_boot().unwrap();
        let mut channels = WorkerChannels::bind(directory, role, parent, boot, false).unwrap();
        let mut peer = WorkerChannels::bind(directory, role, parent, boot, true).unwrap();
        channels.connect(directory, role, false).unwrap();
        peer.connect(directory, role, true).unwrap();
        // QEMU can return from spawn before the child's close-on-exec socket
        // references are released. The marker proves the first shell is running,
        // including closure of peer sockets belonging to earlier test fixtures.
        let mut child = Command::new("sh")
            .args([
                "-c",
                "printf R; exec >/dev/null; exec sh -c \"$1\"",
                "lamp-fixture",
                command,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        fixture_exec_barrier(&mut child, FIXTURE_EXEC_WAIT).unwrap();
        (
            Self {
                channels,
                child,
                boot,
                role: role.into(),
                diagnostic_start: None,
                ring_resources: None,
                renewal_stall: RenewalStall::default(),
                #[cfg(test)]
                on_stop: None,
                #[cfg(test)]
                after_terminate: None,
            },
            peer,
        )
    }

    #[cfg(test)]
    pub(crate) fn cooperative_fixture(
        directory: &Path,
        role: &str,
    ) -> (Self, WorkerChannels, std::process::ChildStdin) {
        Self::cooperative_fixture_with_readiness(directory, role, false)
    }

    /// The stepped fixture cannot rely on the scheduler running cat before
    /// logical time advances. Its echo proves exec/input readiness only.
    #[cfg(test)]
    pub(crate) fn cooperative_ready_fixture(
        directory: &Path,
        role: &str,
    ) -> (Self, WorkerChannels, std::process::ChildStdin) {
        Self::cooperative_fixture_with_readiness(directory, role, true)
    }

    #[cfg(test)]
    pub(crate) fn fixture_pid(&self) -> u32 {
        self.child.id()
    }

    /// Sends Stop until a send is refused because the peer is gone, for at
    /// most 5 s. A child another test forks just as the peer drops holds a
    /// copy of its socket until its exec (CLOEXEC), so a first send can still
    /// be accepted, or find the queue full (#1569, as #1478).
    #[cfg(test)]
    pub(crate) fn send_stop_until_peer_gone(&mut self) {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            match self.channels.control.send(Control::Stop) {
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::ConnectionReset
                            | io::ErrorKind::ConnectionRefused
                            | io::ErrorKind::NotConnected
                            | io::ErrorKind::BrokenPipe
                    ) =>
                {
                    return;
                }
                sent => assert!(
                    Instant::now() < until,
                    "{}'s peer was not gone after 5 s: {sent:?}",
                    self.role
                ),
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// What ends this fixture's child once Stop has been sent to it.
    #[cfg(test)]
    pub(crate) fn on_stop(&mut self, end: impl FnOnce() -> io::Result<()> + Send + 'static) {
        self.on_stop = Some(Box::new(end));
    }

    #[cfg(test)]
    pub(crate) fn after_terminate(&mut self, observe: impl FnOnce() + Send + 'static) {
        self.after_terminate = Some(Box::new(observe));
    }

    /// Closes a cooperative fixture's input as its Stop is sent, on the
    /// stopping thread, and waits there for the child's exit (observed, not
    /// reaped), so a busy host cannot hold that exit past the shutdown's
    /// 300 ms (#1249, #1569). A peer thread that waited to read the Stop
    /// first could be scheduled too late.
    #[cfg(test)]
    pub(crate) fn end_on_stop(&mut self, input: std::process::ChildStdin) {
        let pid = self.fixture_pid();
        self.on_stop(move || {
            drop(input);
            crate::scenario_clock::wait_child_exited(pid, Instant::now() + Duration::from_secs(5))
        });
    }

    /// The fixture's `on_stop`, taken out to be run by a shutdown that stops
    /// several workers at once (#1569).
    #[cfg(test)]
    pub(crate) fn take_on_stop(&mut self) -> Option<Box<dyn FnOnce() -> io::Result<()> + Send>> {
        self.on_stop.take()
    }

    /// Runs the fixture's `on_stop`, once, right after a Stop was sent: by
    /// `shutdown`, or by a cleanup of its own (#1249). A fixture that failed
    /// to end its child is caught after, as any child is.
    #[cfg(test)]
    pub(crate) fn run_on_stop(&mut self) {
        if let Some(on_stop) = self.on_stop.take() {
            let _ = on_stop();
        }
    }

    #[cfg(test)]
    fn cooperative_fixture_with_readiness(
        directory: &Path,
        role: &str,
        ready: bool,
    ) -> (Self, WorkerChannels, std::process::ChildStdin) {
        let parent = new_boot().unwrap();
        let boot = new_boot().unwrap();
        let mut channels = WorkerChannels::bind(directory, role, parent, boot, false).unwrap();
        let mut peer = WorkerChannels::bind(directory, role, parent, boot, true).unwrap();
        channels.connect(directory, role, false).unwrap();
        peer.connect(directory, role, true).unwrap();
        // The test peer drops stdin only after observing priority Stop. The
        // ordinary child then exits zero, exercising actual supervisor reaping.
        let mut child = Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(if ready { Stdio::piped() } else { Stdio::null() })
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        if ready {
            // The child remains owned and is killed/reaped on either write or
            // read failure. No fixture process is leaked by a startup panic.
            use std::io::Write;
            let sent = child.stdin.as_mut().expect("piped input").write_all(b"R");
            if let Err(error) = sent {
                panic!("{}", failed_fixture(&mut child, error));
            }
            fixture_exec_barrier(&mut child, FIXTURE_EXEC_WAIT).unwrap();
        }
        let input = child.stdin.take().unwrap();
        (
            Self {
                channels,
                child,
                boot,
                role: role.into(),
                diagnostic_start: None,
                ring_resources: None,
                renewal_stall: RenewalStall::default(),
                #[cfg(test)]
                on_stop: None,
                #[cfg(test)]
                after_terminate: None,
            },
            peer,
            input,
        )
    }

    pub fn spawn(
        executable: &Path,
        directory: &Path,
        role: &str,
        parent: BootId,
        extra: &[&str],
    ) -> io::Result<Self> {
        Self::spawn_with_tick(executable, directory, role, parent, extra, || Ok(()))
    }

    pub fn spawn_with_tick(
        executable: &Path,
        directory: &Path,
        role: &str,
        parent: BootId,
        extra: &[&str],
        on_wait: impl FnMut() -> io::Result<()>,
    ) -> io::Result<Self> {
        Self::spawn_with_boot_and_tick(
            executable,
            directory,
            role,
            parent,
            new_boot()?,
            extra,
            on_wait,
        )
    }

    /// Trusted preallocation permits mutually authenticated direct worker links.
    /// Existing spawn entry points still allocate a fresh random boot themselves.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_with_boot_and_tick(
        executable: &Path,
        directory: &Path,
        role: &str,
        parent: BootId,
        boot: BootId,
        extra: &[&str],
        on_wait: impl FnMut() -> io::Result<()>,
    ) -> io::Result<Self> {
        Self::spawn_given(
            executable,
            directory,
            role,
            (parent, boot),
            extra,
            on_wait,
            |name| std::env::var_os(name),
        )
    }

    /// [`Self::spawn_with_boot_and_tick`] with the switches read by `var`
    /// rather than from the voice's own environment: a test's own (#1608).
    pub fn spawn_given(
        executable: &Path,
        directory: &Path,
        role: &str,
        (parent, boot): (BootId, BootId),
        extra: &[&str],
        mut on_wait: impl FnMut() -> io::Result<()>,
        var: impl Fn(&str) -> Option<std::ffi::OsString>,
    ) -> io::Result<Self> {
        listed(role)?;
        let channels = WorkerChannels::bind(directory, role, parent, boot, false)?;
        let child = spawn_named(&mut worker_command(
            executable,
            directory,
            role,
            (parent, boot),
            extra,
            &var,
        ))?;
        let (bound, grace_on) = startup_bound(role, &var);
        let mut worker = Self {
            channels,
            child,
            boot,
            role: role.into(),
            diagnostic_start: None,
            ring_resources: None,
            renewal_stall: RenewalStall::default(),
            #[cfg(test)]
            on_stop: None,
            #[cfg(test)]
            after_terminate: None,
        };
        worker.wait_until_ready(directory, bound, &mut on_wait)?;
        ready_noted(role, grace_on);
        Ok(worker)
    }

    /// A peer gone during startup is most often its process ending, its
    /// sockets removed before its exit can be read: that exit, read within
    /// [`ENDED_WITHIN`], says why, so a worker that ended cleanly (the
    /// privacy worker with Controls stopped) is told as such, not as the
    /// socket's `No such file or directory` (lamp-52e6, 27 Oct 17:16:43,
    /// #3697: the voice exited 1 and came back muted by the restart guard).
    /// One still running then keeps `error`.
    pub(crate) fn ended_or(&mut self, error: io::Error) -> io::Error {
        let until = Instant::now() + ENDED_WITHIN;
        loop {
            match self.check_running() {
                Err(ended) => return ended,
                Ok(()) if Instant::now() < until => std::thread::sleep(Duration::from_millis(5)),
                Ok(()) => return error,
            }
        }
    }

    /// Waits for the worker's ready for up to `bound` ([`startup_bound`]:
    /// [`WORKER_STARTUP_TIMEOUT`], or the young-boot grace's).
    fn wait_until_ready(
        &mut self,
        directory: &Path,
        bound: Duration,
        mut on_wait: impl FnMut() -> io::Result<()>,
    ) -> io::Result<()> {
        // Read right after the spawn, so a timeout can say how long this
        // worker was waited for (#7224).
        let began = startup_now();
        let mut deadline = began + bound;
        let mut busy_at_start = false;
        let mut retries = 0;
        let role = self.role.clone();
        let peer_c = directory.join(format!("{role}.c.w"));
        let peer_d = directory.join(format!("{role}.d.w"));
        // Startup waits run before listening readiness is advertised. A later
        // recovery must use a separate supervisor path, never block live audio.
        loop {
            if let Some(resources) = &mut self.ring_resources {
                resources.observe_peers()?;
            }
            if peer_sockets_ready(&[&peer_c, &peer_d])? {
                break;
            }
            on_wait()?;
            self.check_running()?;
            if startup_now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "worker socket startup timed out",
                ));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if let Err(error) = self.channels.connect(directory, &role, false) {
            return Err(self.ended_or(error));
        }
        loop {
            on_wait()?;
            self.check_running()?;
            let received = match self.channels.control.receive() {
                Ok(received) => received,
                Err(error) => return Err(self.ended_or(error)),
            };
            match received {
                Some(WorkerEvent::Ready) => return Ok(()),
                // The speaker's device is busy at start and tried again for
                // up to its bound (#4332): ready is waited for that much
                // longer, once, with the usual time for the rest of its start
                // after. No authority is sent to it before ready, so none of
                // its leases can lapse; `on_wait` keeps the other workers'
                // renewed and ends the wait on a stop, the child killed.
                // The usual time is the worker's own bound, so a speaker
                // given the young-boot grace keeps it after (#7224).
                Some(WorkerEvent::BusyAtStart) if role == "speaker" && !busy_at_start => {
                    busy_at_start = true;
                    deadline = startup_now() + crate::open_at_start::SPEAKER_BUSY_AT_START + bound;
                }
                Some(WorkerEvent::DiagnosticsStarted { started })
                    if self.diagnostic_start.is_none()
                        && matches!(role.as_str(), "capture" | "speaker") =>
                {
                    self.diagnostic_start = Some(started);
                }
                Some(_) => return Err(io::Error::other("unexpected worker startup message")),
                None => {}
            }
            if startup_now() >= deadline && role == "second" && retries < SECOND_READY_RETRIES {
                // The `second` worker does its whole setup before it says
                // ready, and at a cold boot that can run past 3 s (#7224
                // fault 5). It was found running just above, so it is waited
                // for longer rather than the run ended: never past
                // [`SECOND_READY_BOUND`] from its spawn, and still only
                // ready ends the wait.
                let cap = began + bound.max(SECOND_READY_BOUND);
                if deadline < cap {
                    let now = startup_now();
                    retries += 1;
                    deadline = (deadline + WORKER_STARTUP_TIMEOUT).min(cap);
                    eprintln!(
                        "{}",
                        second_retry_line(
                            (now - began).as_millis(),
                            deadline.saturating_duration_since(now).as_millis(),
                            retries,
                        )
                    );
                }
            }
            if startup_now() >= deadline {
                // The role and the wait are named, so a journal tells which
                // worker missed its bound (#7224).
                let waited = (startup_now() - began).as_millis();
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("worker readiness timed out ({role} after {waited} ms)"),
                ));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    pub fn check_running(&mut self) -> io::Result<()> {
        if let Some(status) = self.child.try_wait()? {
            let said = format!("{} worker exited: {status}", self.role);
            // Only a clean end can be the worker's own choice (#1396); a
            // panic, a signal or any other status stays an abnormal exit.
            return Err(if status.success() {
                io::Error::other(EndedCleanly(said))
            } else {
                io::Error::other(said)
            });
        }
        Ok(())
    }

    /// Whether `error` says a worker's process had ended cleanly, status 0
    /// ([`Self::check_running`]), so a caller can tell the worker's own end
    /// from a crash or any other start failure (#1396, the reviewer-lead's
    /// P2 on #2506).
    pub fn ended_cleanly(error: &io::Error) -> bool {
        error
            .get_ref()
            .is_some_and(|inner| inner.is::<EndedCleanly>())
    }
    pub(crate) fn try_exit(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }
    /// Wait at most 300 ms for cooperative stop, then kill and reap. A forced
    /// termination or abnormal exit is a failure even when cleanup succeeds.
    /// The grace/poll loop is bounded; kernel kill/wait has no userspace hard
    /// deadline. Drop remains best-effort cleanup, never evidence of success.
    pub fn shutdown(&mut self) -> io::Result<()> {
        match self.child.try_wait() {
            Ok(Some(status)) => return self.exit_result(status),
            Ok(None) => {}
            Err(error) => {
                return Err(self.terminate_and_reap(
                    io::ErrorKind::Other,
                    format!("status check before shutdown failed: {error}"),
                ));
            }
        }
        let stop_error = self.channels.control.send(Control::Stop).err();
        #[cfg(test)]
        self.run_on_stop();
        let deadline = Instant::now() + Duration::from_millis(300);
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => return self.exit_result(status),
                Ok(None) => {}
                Err(error) => {
                    return Err(self.terminate_and_reap(
                        io::ErrorKind::Other,
                        format!("status check during shutdown failed: {error}"),
                    ));
                }
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut reason = "did not stop within 300 ms; forced termination required".to_owned();
        if let Some(error) = stop_error {
            reason.push_str(&format!("; stop delivery failed: {error}"));
        }
        Err(self.terminate_and_reap(io::ErrorKind::TimedOut, reason))
    }

    pub(crate) fn exit_result(&mut self, status: ExitStatus) -> io::Result<()> {
        let cleanup = self.cleanup_ring_paths();
        match (status.success(), cleanup) {
            (true, result) => result,
            (false, result) => Err(io::Error::other(format!(
                "{} worker exited abnormally: {status}{}",
                self.role,
                result.err().map_or(String::new(), |e| format!("; {e}"))
            ))),
        }
    }

    pub(crate) fn cleanup_ring_paths(&mut self) -> io::Result<()> {
        match &mut self.ring_resources {
            Some(resources) => resources.cleanup_after_exit(),
            None => Ok(()),
        }
    }

    /// Always attempt wait, even if kill races a child that has already exited.
    /// Preserve both cleanup errors rather than returning early and losing a reap.
    pub(crate) fn terminate_and_reap(&mut self, kind: io::ErrorKind, reason: String) -> io::Error {
        self.kill_and_reap(kind, reason).1
    }

    /// [`Self::terminate_and_reap`], and whether the child is verified gone: the
    /// kill did not fail, the wait returned a status and its paths were cleaned.
    /// The error is the same either way (what happened, in words).
    pub(crate) fn kill_and_reap(
        &mut self,
        kind: io::ErrorKind,
        reason: String,
    ) -> (bool, io::Error) {
        let killed = self.child.kill();
        let reaped = self.child.wait();
        let mut verified = true;
        let mut message = format!("{} worker {reason}", self.role);
        if let Err(error) = killed {
            verified = false;
            message.push_str(&format!("; kill failed: {error}"));
        }
        match reaped {
            Ok(status) => {
                message.push_str(&format!("; reaped with {status}"));
                if let Err(error) = self.cleanup_ring_paths() {
                    verified = false;
                    message.push_str(&format!("; {error}"));
                }
            }
            Err(error) => {
                verified = false;
                message.push_str(&format!("; reap failed: {error}"));
            }
        }
        #[cfg(test)]
        if let Some(observe) = self.after_terminate.take() {
            observe();
        }
        (verified, io::Error::new(kind, message))
    }
    /// Signal only this owned child, without waiting for kernel teardown or
    /// reaping. Live optional-worker failure uses this once, then `try_exit`;
    /// final shared shutdown still owns reaping and reports forced termination.
    pub(crate) fn request_termination(&mut self) -> io::Result<()> {
        self.child.kill()
    }
}

/// The longest a fixture's first `sh` has to print its marker. A start takes
/// milliseconds, so this is far above it: only a fixture that never starts
/// fails here, not a host that stalled for seconds in a long run beside other
/// work (#1317, as the serve fixtures' bound). The lamp's own
/// `WORKER_STARTUP_TIMEOUT` is not this.
#[cfg(test)]
const FIXTURE_EXEC_WAIT: Duration = Duration::from_secs(30);

/// A test's run of a script it has just written, to its end. On Linux an
/// exec fails with `ETXTBSY` while any process still holds the file open
/// for writing, and a child another test forks holds a new script that way
/// until its own exec (CLOEXEC): that is waited out, for at most 15 s, as
/// the motor fixture does (Ten on #705, 18 Oct).
#[cfg(test)]
pub(crate) fn status_of_fresh(command: &mut Command) -> ExitStatus {
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        match command.status() {
            Err(error)
                if error.kind() == io::ErrorKind::ExecutableFileBusy && Instant::now() < until =>
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            status => return status.unwrap(),
        }
    }
}

/// Test-only exec completion, never an audio/runtime readiness signal. The
/// one-byte pipe is nonblocking and has a finite bound, [`FIXTURE_EXEC_WAIT`]
/// for the fixtures.
#[cfg(test)]
fn fixture_exec_barrier(child: &mut Child, timeout: Duration) -> io::Result<()> {
    let result = (|| {
        let mut output = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("fixture has no marker pipe"))?;
        let flags = rustix::fs::fcntl_getfl(&output)?;
        rustix::fs::fcntl_setfl(&output, flags | rustix::fs::OFlags::NONBLOCK)?;
        let deadline = Instant::now() + timeout;
        let mut marker = [0_u8; 1];
        loop {
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "fixture exec marker timed out",
                ));
            }
            match output.read(&mut marker) {
                Ok(1) if marker[0] == b'R' => return Ok(()),
                Ok(0) => {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "fixture exited before exec marker",
                    ));
                }
                Ok(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid fixture exec marker",
                    ));
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
    })();
    if let Err(error) = result {
        // A failed fixture must not leak a child just because no Worker was built.
        return Err(failed_fixture(child, error));
    }
    Ok(())
}

#[cfg(test)]
fn failed_fixture(child: &mut Child, error: io::Error) -> io::Error {
    let killed = child.kill();
    let reaped = child.wait();
    io::Error::new(
        error.kind(),
        format!("{error}; fixture kill={killed:?}, reap={reaped:?}"),
    )
}

#[cfg(test)]
mod fixture_tests {
    use super::*;

    /// A speaker busy at start says so before it is ready (#4332): its
    /// readiness is waited for up to 20 s past then plus the usual 3 s, once;
    /// without the word, or from another role, the usual 3 s hold.
    #[test]
    fn a_speaker_busy_at_start_is_waited_for_past_the_usual_three_seconds() {
        // Each wait moves the startup clock on by 500 ms, so the host's own
        // time in the wait counts little; Ready is sent once it has moved
        // `ready_after`, if at all.
        let start = |role: &str, busy: bool, ready_after: Option<Duration>| {
            let directory = SessionDirectory::create().unwrap();
            let dir = &directory.path;
            let (parent, boot) = (new_boot().unwrap(), new_boot().unwrap());
            // The parent's side is left for `wait_until_ready` to connect.
            let channels = WorkerChannels::bind(dir, role, parent, boot, false).unwrap();
            let mut peer = WorkerChannels::bind(dir, role, parent, boot, true).unwrap();
            peer.connect(dir, role, true).unwrap();
            let child = Command::new("sleep")
                .arg("60")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let mut worker = Worker {
                channels,
                child,
                boot,
                role: role.into(),
                diagnostic_start: None,
                ring_resources: None,
                renewal_stall: RenewalStall::default(),
                on_stop: None,
                after_terminate: None,
            };
            if busy {
                peer.control.send(WorkerEvent::BusyAtStart).unwrap();
            }
            let mut moved = Duration::ZERO;
            let result = worker.wait_until_ready(&directory.path, WORKER_STARTUP_TIMEOUT, || {
                startup_clock::move_on(Duration::from_millis(500));
                moved += Duration::from_millis(500);
                if ready_after == Some(moved) {
                    peer.control.send(WorkerEvent::Ready)?;
                }
                Ok(())
            });
            (result, moved)
        };
        let (ready, _) = start("speaker", true, Some(Duration::from_secs(20)));
        ready.unwrap();
        let (late, moved) = start("speaker", true, None);
        assert_eq!(late.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(moved > Duration::from_secs(20), "{moved:?}");
        let (unsaid, moved) = start("speaker", false, Some(Duration::from_secs(5)));
        assert_eq!(unsaid.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(moved < Duration::from_secs(4), "{moved:?}");
        let (capture, moved) = start("capture", true, Some(Duration::from_secs(5)));
        let error = capture.unwrap_err();
        assert!(
            error
                .to_string()
                .contains("unexpected worker startup message")
        );
        assert!(moved < Duration::from_secs(1), "{moved:?}");
    }

    /// A worker that never says Ready is named in the timeout with how long
    /// it was waited for, so a journal tells which role missed its bound
    /// (#7224: lamp-c0a4's cold boot ended twice on a bare "timed out").
    #[test]
    fn a_worker_that_never_says_ready_is_named_with_how_long_it_waited() {
        let directory = SessionDirectory::create().unwrap();
        let dir = &directory.path;
        let (parent, boot) = (new_boot().unwrap(), new_boot().unwrap());
        let channels = WorkerChannels::bind(dir, "capture", parent, boot, false).unwrap();
        let mut peer = WorkerChannels::bind(dir, "capture", parent, boot, true).unwrap();
        peer.connect(dir, "capture", true).unwrap();
        let child = Command::new("sleep")
            .arg("60")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut worker = Worker {
            channels,
            child,
            boot,
            role: "capture".into(),
            diagnostic_start: None,
            ring_resources: None,
            renewal_stall: RenewalStall::default(),
            on_stop: None,
            after_terminate: None,
        };
        // Each wait moves the startup clock on by 500 ms, as above.
        let error = worker
            .wait_until_ready(dir, WORKER_STARTUP_TIMEOUT, || {
                startup_clock::move_on(Duration::from_millis(500));
                Ok(())
            })
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        let said = error.to_string();
        let waited = said
            .strip_prefix("worker readiness timed out (capture after ")
            .and_then(|rest| rest.strip_suffix(" ms)"))
            .and_then(|ms| ms.parse::<u128>().ok())
            .unwrap_or_else(|| panic!("role and wait not named: {said}"));
        assert!((3000..4000).contains(&waited), "waited {waited} ms: {said}");
    }

    /// A `role` worker waited for up to `bound`, the startup clock moved on
    /// 500 ms each wait and Ready sent once it has moved `ready_after`, if
    /// at all; gives the wait's result and how far the clock moved.
    fn capture_waited(
        role: &str,
        bound: Duration,
        ready_after: Option<Duration>,
    ) -> (io::Result<()>, Duration) {
        let directory = SessionDirectory::create().unwrap();
        let dir = &directory.path;
        let (parent, boot) = (new_boot().unwrap(), new_boot().unwrap());
        let channels = WorkerChannels::bind(dir, role, parent, boot, false).unwrap();
        let mut peer = WorkerChannels::bind(dir, role, parent, boot, true).unwrap();
        peer.connect(dir, role, true).unwrap();
        let child = Command::new("sleep")
            .arg("60")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut worker = Worker {
            channels,
            child,
            boot,
            role: role.into(),
            diagnostic_start: None,
            ring_resources: None,
            renewal_stall: RenewalStall::default(),
            on_stop: None,
            after_terminate: None,
        };
        let mut moved = Duration::ZERO;
        let result = worker.wait_until_ready(dir, bound, || {
            startup_clock::move_on(Duration::from_millis(500));
            moved += Duration::from_millis(500);
            if ready_after == Some(moved) {
                peer.control.send(WorkerEvent::Ready)?;
            }
            Ok(())
        });
        (result, moved)
    }

    /// How long a timed-out capture worker says it waited.
    fn waited_ms(result: io::Result<()>) -> u128 {
        role_waited_ms("capture", result)
    }

    /// How long a timed-out `role` worker says it waited.
    fn role_waited_ms(role: &str, result: io::Result<()>) -> u128 {
        let error = result.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        let said = error.to_string();
        said.strip_prefix(&format!("worker readiness timed out ({role} after "))
            .and_then(|rest| rest.strip_suffix(" ms)"))
            .and_then(|ms| ms.parse::<u128>().ok())
            .unwrap_or_else(|| panic!("role and wait not named: {said}"))
    }

    /// A `second` worker still in its setup at 3 s is waited for, not
    /// ended (#7224 fault 5: lamp-06c1's cold boot).
    #[test]
    fn a_second_worker_ready_after_three_seconds_is_waited_for() {
        let (ready, moved) = capture_waited(
            "second",
            WORKER_STARTUP_TIMEOUT,
            Some(Duration::from_millis(3500)),
        );
        ready.unwrap();
        assert_eq!(moved, Duration::from_millis(3500));
    }

    /// Twice past its 3 s, a `second` worker is still waited for.
    #[test]
    fn a_second_worker_ready_after_six_seconds_is_waited_for() {
        let (ready, moved) = capture_waited(
            "second",
            WORKER_STARTUP_TIMEOUT,
            Some(Duration::from_millis(6500)),
        );
        ready.unwrap();
        assert_eq!(moved, Duration::from_millis(6500));
    }

    /// A `second` worker that never says ready ends at the 12 s bound, with
    /// the usual timeout's words.
    #[test]
    fn a_second_worker_never_ready_ends_at_twelve_seconds() {
        let waited = role_waited_ms(
            "second",
            capture_waited("second", WORKER_STARTUP_TIMEOUT, None).0,
        );
        assert!((12_000..13_000).contains(&waited), "waited {waited} ms");
    }

    /// Only the `second` worker is waited for past its bound: a capture
    /// worker ready at 3.5 s still ends at 3 s.
    #[test]
    fn a_capture_worker_is_not_retried() {
        let waited = waited_ms(
            capture_waited(
                "capture",
                WORKER_STARTUP_TIMEOUT,
                Some(Duration::from_millis(3500)),
            )
            .0,
        );
        assert!((3000..4000).contains(&waited), "waited {waited} ms");
    }

    /// The retry's journal line says the wait so far, the window and the
    /// bound.
    #[test]
    fn second_retry_line_says_the_wait() {
        assert_eq!(
            second_retry_line(3000, 3000, 1),
            "lamp-voice: second worker not ready after 3000 ms and still running; \
             waiting up to 3000 ms more (retry 1 of 3, bound 12000 ms)"
        );
    }

    const YOUNG: fn() -> Option<Duration> = || Some(Duration::from_secs(31));
    const NOT_YOUNG: fn() -> Option<Duration> = || Some(Duration::from_secs(300));

    /// With LAMP_VOICE_YOUNG_BOOT_GRACE=on a worker started 31 s after boot
    /// has 10 s for its first ready, so one ready at 5 s starts (#7224).
    #[test]
    fn a_worker_started_young_with_the_grace_on_is_ready_at_five_seconds() {
        let bound = readiness_bound(young_boot_grace(true, YOUNG, false));
        assert_eq!(bound, YOUNG_BOOT_STARTUP_TIMEOUT);
        let (ready, moved) = capture_waited("capture", bound, Some(Duration::from_secs(5)));
        ready.unwrap();
        assert_eq!(moved, Duration::from_secs(5));
    }

    /// The grace's 10 s still end a worker that never says ready, named
    /// with how long it waited.
    #[test]
    fn a_worker_started_young_with_the_grace_on_that_never_says_ready_ends_at_ten_seconds() {
        let bound = readiness_bound(young_boot_grace(true, YOUNG, false));
        let waited = waited_ms(capture_waited("capture", bound, None).0);
        assert!((10_000..11_000).contains(&waited), "waited {waited} ms");
    }

    /// Past the boot's first two minutes, or a role already ready once in
    /// this process, the grace is not given: the usual 3 s.
    #[test]
    fn a_worker_started_after_two_minutes_with_the_grace_on_ends_at_three_seconds() {
        assert_eq!(young_boot_grace(true, NOT_YOUNG, false), None);
        assert_eq!(young_boot_grace(true, || None, false), None);
        assert_eq!(young_boot_grace(true, YOUNG, true), None);
        let bound = readiness_bound(young_boot_grace(true, NOT_YOUNG, false));
        let waited = waited_ms(capture_waited("capture", bound, Some(Duration::from_secs(5))).0);
        assert!((3000..4000).contains(&waited), "waited {waited} ms");
    }

    /// Off, a young start is as before: 3 s, and the boot clock not read.
    #[test]
    fn a_worker_started_young_with_the_grace_off_ends_at_three_seconds() {
        let grace = young_boot_grace(
            false,
            || panic!("boot clock read with the grace off"),
            false,
        );
        assert_eq!(grace, None);
        let waited = waited_ms(
            capture_waited(
                "capture",
                readiness_bound(grace),
                Some(Duration::from_secs(5)),
            )
            .0,
        );
        assert!((3000..4000).contains(&waited), "waited {waited} ms");
    }

    /// A ready is noted only with the switch on, and each role once, so the
    /// set stays bounded by the roles across every run's spawns, and the
    /// switch off never touches it.
    #[test]
    fn a_ready_is_noted_once_a_role_and_only_with_the_grace_on() {
        let noted = |role: &str| {
            READY_ONCE
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .iter()
                .filter(|ready| *ready == role)
                .count()
        };
        let (ready, _) = capture_waited(
            "capture",
            WORKER_STARTUP_TIMEOUT,
            Some(Duration::from_secs(1)),
        );
        ready.unwrap();
        ready_noted("grace-off-probe", false);
        ready_noted("grace-off-probe", false);
        assert_eq!(noted("grace-off-probe"), 0);
        ready_noted("grace-on-probe", true);
        ready_noted("grace-on-probe", true);
        assert_eq!(noted("grace-on-probe"), 1);
        // A role noted ready is given no grace on its next start.
        assert_eq!(
            young_boot_grace(true, YOUNG, noted("grace-on-probe") > 0),
            None
        );
    }

    /// The switch is read as `on` exactly, by the spawning process's `var`.
    #[test]
    fn the_grace_is_on_only_for_on_exactly() {
        let given = |value: &'static str| {
            startup_bound("grace-probe", move |name| {
                (name == "LAMP_VOICE_YOUNG_BOOT_GRACE").then(|| value.into())
            })
            .0
        };
        assert_eq!(given("off"), WORKER_STARTUP_TIMEOUT);
        assert_eq!(given("ON"), WORKER_STARTUP_TIMEOUT);
        assert_eq!(
            startup_bound("grace-probe", |_| None).0,
            WORKER_STARTUP_TIMEOUT
        );
    }

    #[test]
    fn cooperative_ready_child_exit_observation_does_not_reap_or_hide_a_timeout() {
        let directory = SessionDirectory::create().unwrap();
        let (mut worker, _peer, input) =
            Worker::cooperative_ready_fixture(&directory.path, "probe");
        let pid = worker.fixture_pid();
        worker.check_running().unwrap();
        let error = crate::scenario_clock::wait_child_exited(
            pid,
            Instant::now() + Duration::from_millis(2),
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        drop(input);
        let deadline = Instant::now() + WORKER_STARTUP_TIMEOUT;
        crate::scenario_clock::wait_child_exited(pid, deadline).unwrap();
        crate::scenario_clock::wait_child_exited(pid, deadline).unwrap();
        // A deadline already passed is a one-shot probe: it still sees the exit.
        crate::scenario_clock::wait_child_exited(pid, Instant::now()).unwrap();
        let status = worker
            .try_exit()
            .unwrap()
            .expect("supervisor still owns reap");
        worker.exit_result(status).unwrap();
        assert!(
            crate::scenario_clock::wait_child_exited(pid, deadline).is_err(),
            "a reaped child cannot provide a new exit receipt"
        );
    }

    #[test]
    fn child_exit_observation_rejects_nonzero_and_signal_death() {
        let directory = SessionDirectory::create().unwrap();
        let (mut failed, _failed_peer) =
            Worker::command_fixture(&directory.path, "capture", "exit 7");
        let error = crate::scenario_clock::wait_child_exited(
            failed.fixture_pid(),
            Instant::now() + WORKER_STARTUP_TIMEOUT,
        )
        .unwrap_err();
        assert!(error.to_string().contains("exited abnormally"), "{error}");
        assert_eq!(failed.child.wait().unwrap().code(), Some(7));
        let (mut killed, _killed_peer, input) =
            Worker::cooperative_ready_fixture(&directory.path, "speaker");
        killed.child.kill().unwrap();
        let error = crate::scenario_clock::wait_child_exited(
            killed.fixture_pid(),
            Instant::now() + WORKER_STARTUP_TIMEOUT,
        )
        .unwrap_err();
        assert!(error.to_string().contains("exited abnormally"), "{error}");
        assert!(!killed.child.wait().unwrap().success());
        drop(input);
    }

    #[test]
    fn exec_barrier_closes_earlier_peer_descriptors_without_exiting_workers() {
        let directory = SessionDirectory::create().unwrap();
        let (mut capture, capture_peer) = Worker::sleeping_fixture(&directory.path, "capture");
        let (mut provider, _provider_peer) = Worker::sleeping_fixture(&directory.path, "provider");
        let (mut ring, ring_peer) = Worker::sleeping_fixture(&directory.path, "ring");
        #[cfg(target_os = "linux")]
        let dropped: Vec<String> = [&capture_peer, &ring_peer]
            .into_iter()
            .flat_map(|peer| [&peer.control, &peer.data])
            .map(|channel| {
                let inode = rustix::fs::fstat(channel.socket()).unwrap().st_ino;
                format!("socket:[{inode}]")
            })
            .collect();
        drop(capture_peer);
        drop(ring_peer);
        // The barrier's own claim, read at once from each worker with no retry:
        // none holds a dropped peer's socket. Only Linux shows it in /proc, and
        // only QEMU's spawn needs the barrier (#1569).
        #[cfg(target_os = "linux")]
        for worker in [&capture, &provider, &ring] {
            let fds = format!("/proc/{}/fd", worker.fixture_pid());
            for fd in fs::read_dir(&fds).unwrap() {
                let held = fs::read_link(fd.unwrap().path()).unwrap_or_default();
                assert!(
                    !dropped
                        .iter()
                        .any(|socket| held.as_os_str() == socket.as_str()),
                    "{} holds a dropped peer's {}",
                    worker.role,
                    held.display()
                );
            }
        }
        // The transport sees each peer gone. No worker is killed to make it so.
        capture.send_stop_until_peer_gone();
        ring.send_stop_until_peer_gone();
        capture.check_running().unwrap();
        provider.check_running().unwrap();
        ring.check_running().unwrap();
    }

    fn unmarked_child(script: &str) -> Child {
        Command::new("sh")
            .args(["-c", script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    #[test]
    fn exec_barrier_timeout_reaps_only_its_owned_child() {
        let mut child = unmarked_child("exec sleep 60");
        let error = fixture_exec_barrier(&mut child, Duration::from_millis(20)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(!child.try_wait().unwrap().unwrap().success());
    }

    #[test]
    fn exec_barrier_rejects_wrong_marker_and_reaps_child() {
        let mut child = unmarked_child("printf X; exec sleep 60");
        let error = fixture_exec_barrier(&mut child, WORKER_STARTUP_TIMEOUT).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(!child.try_wait().unwrap().unwrap().success());
    }
}

/// `bind` publishes a pathname before Endpoint finishes setting mode 0600.
/// Do not race that finalization or connect one half of the channel pair first.
/// This runs only inside the existing bounded pre-readiness startup loop.
fn peer_sockets_ready(paths: &[&Path]) -> io::Result<bool> {
    let mut ready = true;
    for path in paths {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                ready = false;
                continue;
            }
            Err(error) => return Err(error),
        };
        if !metadata.file_type().is_socket()
            || metadata.uid() != rustix::process::geteuid().as_raw()
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "worker peer must be a socket owned by this user",
            ));
        }
        // A permanently unprivate socket is never connected; startup times out.
        ready &= metadata.mode() & 0o077 == 0;
    }
    Ok(ready)
}

#[cfg(test)]
mod startup_tests {
    use super::*;
    use std::os::unix::{fs::symlink, net::UnixDatagram};

    #[test]
    fn startup_waits_for_both_sockets_to_finish_becoming_private() {
        let directory = SessionDirectory::create().unwrap();
        let control = directory.path.join("c");
        let data = directory.path.join("d");
        let paths = [control.as_path(), data.as_path()];
        assert!(!peer_sockets_ready(&paths).unwrap());
        let c = UnixDatagram::bind(&control).unwrap();
        let d = UnixDatagram::bind(&data).unwrap();
        fs::set_permissions(&control, fs::Permissions::from_mode(0o666)).unwrap();
        fs::set_permissions(&data, fs::Permissions::from_mode(0o666)).unwrap();
        assert!(!peer_sockets_ready(&paths).unwrap());
        fs::set_permissions(&control, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(!peer_sockets_ready(&paths).unwrap());
        fs::set_permissions(&data, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(peer_sockets_ready(&paths).unwrap());
        drop((c, d));
        fs::remove_file(control).unwrap();
        fs::remove_file(data).unwrap();
    }

    #[test]
    fn startup_rejects_files_and_symlinks_instead_of_calling_them_ready() {
        let directory = SessionDirectory::create().unwrap();
        let path = directory.path.join("peer");
        fs::write(&path, []).unwrap();
        assert_eq!(
            peer_sockets_ready(&[&path]).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        fs::remove_file(&path).unwrap();
        let bound = directory.path.join("bound");
        let peer = UnixDatagram::bind(&bound).unwrap();
        fs::set_permissions(&bound, fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&bound, &path).unwrap();
        assert_eq!(
            peer_sockets_ready(&[&path]).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        drop(peer);
        fs::remove_file(path).unwrap();
        fs::remove_file(bound).unwrap();
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        // Never leave microphone/provider children behind after startup errors.
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
        }
        if self.child.wait().is_ok() {
            let _ = self.cleanup_ring_paths();
        }
    }
}

// The sound session's names, to the two workers that open a sound device, only on a computer that named its devices
// (`--speaker-device`, `--microphone-device`: a developer's, never a product unit's, which names neither): the
// workers start with an empty environment, so ALSA's `default` on a desktop's PipeWire or PulseAudio cannot find the sound
// server's socket without `XDG_RUNTIME_DIR` (and `PULSE_*`, `PIPEWIRE_*`). `environment` is the voice's own.
fn sound_session_worker_environment(
    role: &str,
    devices_named: bool,
    environment: impl Iterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    use std::os::unix::ffi::OsStrExt;
    if !devices_named || !matches!(role, "capture" | "speaker") {
        return Vec::new();
    }
    environment
        .filter(|(name, _)| {
            let name = name.as_bytes();
            name == b"XDG_RUNTIME_DIR"
                || name.starts_with(b"PULSE_")
                || name.starts_with(b"PIPEWIRE_")
        })
        .collect()
}

static DEVICES_NAMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Said once at start by the coordinator: the options named a speaker or a microphone device, so the audio workers are
/// given the sound session's names ([`sound_session_worker_environment`]).
pub fn name_devices(named: bool) {
    DEVICES_NAMED.store(named, std::sync::atomic::Ordering::Relaxed);
}

/// `command` spawned, its failure naming the program (#7402): a bare
/// `No such file or directory (os error 2)` did not say which was missing.
/// The error's kind is kept.
pub(crate) fn spawn_named(command: &mut Command) -> io::Result<Child> {
    command
        .spawn()
        .map_err(|error| spawn_failed(Path::new(command.get_program()), error))
}

/// `spawn <program>: <error>`, with `error`'s kind (#7402).
fn spawn_failed(program: &Path, error: io::Error) -> io::Error {
    io::Error::new(
        error.kind(),
        format!("spawn {}: {error}", program.display()),
    )
}

/// The voice's own binary, the program its workers are spawned from, a
/// failure to read it named as that spawn's (#7402).
pub(crate) fn own_binary() -> io::Result<PathBuf> {
    std::env::current_exe()
        .map_err(|error| spawn_failed(Path::new("lamp-voice's own binary"), error))
}

/// Where the running binary was, when `running` (`current_exe()`) reads as
/// `<path> (deleted)`: Linux's `/proc/self/exe` once its file is removed,
/// the same rule as lamp-update's `own.rs` (#7402). None while it is there.
fn removed_binary(running: &Path) -> Option<&Path> {
    running.to_str()?.strip_suffix(" (deleted)").map(Path::new)
}

/// A serve's refusal to start when its own binary, `running`, is gone
/// ([`removed_binary`], #7402): no worker could be spawned from it.
pub(crate) fn refuse_removed_binary(running: &Path) -> io::Result<()> {
    match removed_binary(running) {
        Some(path) => Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "its own binary {} was removed while it ran: it cannot start its workers; start lamp-voice again from an installed build",
                path.display()
            ),
        )),
        None => Ok(()),
    }
}

/// The command a worker starts with: its arguments, and a cleared
/// environment with only what its role is given, the switches read with
/// `var` from the voice's own.
fn worker_command(
    executable: &Path,
    directory: &Path,
    role: &str,
    (parent, boot): (BootId, BootId),
    extra: &[&str],
    var: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Command {
    let mut command = Command::new(executable);
    command
        .arg(lamp_voice_processes::Command::Worker.as_str())
        .arg(role)
        .arg(directory)
        .arg(boot_text(parent))
        .arg(boot_text(boot))
        .args(extra)
        .env_clear()
        .envs(sound_session_worker_environment(
            role,
            DEVICES_NAMED.load(std::sync::atomic::Ordering::Relaxed),
            std::env::vars_os(),
        ))
        .envs(crate::stalls::passed_on())
        .envs(crate::code_lock::passed_on())
        .envs(memory_days_worker_environment(
            role,
            var("LAMP_MEMORY_DAYS").as_deref(),
        ))
        .envs(memory_rules_worker_environment(
            role,
            var(crate::rules::ENVIRONMENT).as_deref(),
        ))
        .envs(memory_threads_worker_environment(
            role,
            var(crate::remember::THREADS_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_events_worker_environment(
            role,
            var(crate::remember::EVENTS_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_forget_all_worker_environment(
            role,
            var(crate::remember::FORGET_ALL_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_journal_resumes_worker_environment(
            role,
            var(crate::remember::JOURNAL_RESUMES_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_recall_v2_worker_environment(
            role,
            var(crate::remember::RECALL_V2_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_newer_first_worker_environment(
            role,
            var(crate::remember::NEWER_FIRST_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_strength_worker_environment(
            role,
            var(crate::remember::STRENGTH_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_semantic_worker_environment(
            role,
            var(crate::remember::SEMANTIC_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_recall_fused_worker_environment(
            role,
            var(crate::remember::RECALL_FUSED_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_day_lines_no_word_worker_environment(
            role,
            var(crate::remember::DAY_LINES_NO_WORD_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_profile_worker_environment(
            role,
            var(crate::remember::PROFILE_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_note_rich_worker_environment(
            role,
            var(crate::remember::NOTE_RICH_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_note_habits_worker_environment(
            role,
            var(crate::remember::NOTE_HABITS_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_note_nightly_summary_worker_environment(
            role,
            var(crate::remember::NOTE_NIGHTLY_SUMMARY_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_note_bytes_worker_environment(
            role,
            var(crate::remember::NOTE_BYTES_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_note_about_most_worker_environment(
            role,
            var(crate::remember::NOTE_ABOUT_MOST_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_role_worker_environment(
            role,
            var(crate::remember::role::ENVIRONMENT).as_deref(),
        ))
        .envs(service_records_worker_environment(
            role,
            var(crate::service_records::ENVIRONMENT).as_deref(),
        ))
        .envs(service_records_told_worker_environment(
            role,
            var(crate::service_records::told::ENVIRONMENT).as_deref(),
        ))
        .envs(service_contacts_worker_environment(
            role,
            var(crate::service_contacts::ENVIRONMENT).as_deref(),
        ))
        .envs(service_redo_worker_environment(
            role,
            var(crate::service_records::redo::ENVIRONMENT).as_deref(),
        ))
        .envs(service_records_tasks_worker_environment(
            role,
            var(crate::service_records::task_rows::ENVIRONMENT).as_deref(),
        ))
        .envs(service_records_reminders_worker_environment(
            role,
            var(crate::service_records::reminder_rows::ENVIRONMENT).as_deref(),
        ))
        .envs(service_records_source_worker_environment(
            role,
            var(crate::service_records::source::ENVIRONMENT).as_deref(),
        ))
        .envs(service_records_agent_worker_environment(
            role,
            var(crate::service_records::agent_rows::ENVIRONMENT).as_deref(),
        ))
        .envs(service_records_sdk_worker_environment(
            role,
            var(crate::service_records::sdk_counts::ENVIRONMENT).as_deref(),
        ))
        .envs(service_records_linked_told_worker_environment(
            role,
            var(crate::service_records::told::LINKED_ENVIRONMENT).as_deref(),
        ))
        .envs(service_read_ids_worker_environment(
            role,
            var(crate::service_read_ids::ENVIRONMENT).as_deref(),
        ))
        .envs(memory_early_words_worker_environment(
            role,
            var(crate::early_words::ENVIRONMENT).as_deref(),
        ))
        .envs(memory_follows_face_worker_environment(
            role,
            var(crate::follows_face::ENVIRONMENT).as_deref(),
        ))
        .envs(memory_forget_about_worker_environment(
            role,
            var(crate::remember::FORGET_ABOUT_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_forget_just_kept_worker_environment(
            role,
            var(crate::remember::FORGET_JUST_KEPT_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_forget_never_kept_worker_environment(
            role,
            var(crate::remember::never_kept::ENVIRONMENT).as_deref(),
        ))
        .envs(memory_room_not_asker_worker_environment(
            role,
            var(crate::remember::ROOM_NOT_ASKER_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_personal_needs_face_worker_environment(
            role,
            var(crate::remember::needs_face::ENVIRONMENT).as_deref(),
        ))
        .envs(memory_room_after_forget_worker_environment(
            role,
            var(crate::remember::ROOM_AFTER_FORGET_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_link_used_worker_environment(
            role,
            var(crate::remember::LINK_USED_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_room_speaker_worker_environment(
            role,
            var(crate::remember::ROOM_SPEAKER_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_keep_asked_worker_environment(
            role,
            var(crate::remember::asked::ENVIRONMENT).as_deref(),
        ))
        .envs(schedule_asked_worker_environment(
            role,
            var(crate::tools::schedule_asked::ENVIRONMENT).as_deref(),
        ))
        .envs(reminders_asked_worker_environment(
            role,
            var(crate::tools::reminders_asked::ENVIRONMENT).as_deref(),
        ))
        .envs(skill_asked_worker_environment(
            role,
            var(crate::tools::skill_asked::ENVIRONMENT).as_deref(),
        ))
        .envs(skill_named_worker_environment(
            role,
            var(crate::skill_named::ENVIRONMENT).as_deref(),
        ))
        .envs(told_when_asked_worker_environment(
            role,
            var(crate::told_when_asked::ENVIRONMENT).as_deref(),
        ))
        .envs(named_agent_takes_line_worker_environment(
            role,
            var(crate::agent_tasks::NAMED_AGENT_TAKES_LINE_ENVIRONMENT).as_deref(),
        ))
        .envs(did_keep_worker_environment(
            role,
            var(crate::did_history::ENVIRONMENT).as_deref(),
        ))
        .envs(history_send_worker_environment(
            role,
            var(crate::history_send::ENVIRONMENT).as_deref(),
        ))
        .envs(did_ring_worker_environment(
            role,
            var(crate::did_ring::ENVIRONMENT).as_deref(),
        ))
        .envs(app_triggers_worker_environment(
            role,
            var(crate::app_triggers::ENVIRONMENT).as_deref(),
        ))
        .envs(app_tools_worker_environment(
            role,
            var(crate::app_tools::ENVIRONMENT).as_deref(),
        ))
        .envs(app_help_worker_environment(
            role,
            var(crate::app_help::ENVIRONMENT).as_deref(),
        ))
        .envs(app_known_worker_environment(
            role,
            var(crate::app_known::ENVIRONMENT).as_deref(),
        ))
        .envs(doctor_turns_worker_environment(
            role,
            var(crate::turn_ledger::ENVIRONMENT).as_deref(),
        ))
        .envs(make_skill_asked_worker_environment(
            role,
            var(crate::tools::make_skill_asked::ENVIRONMENT).as_deref(),
        ))
        .envs(memory_observe_worker_environment(
            role,
            var(crate::remember::OBSERVE_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_observe_folds_worker_environment(
            role,
            var(crate::remember::OBSERVE_FOLDS_ENVIRONMENT).as_deref(),
        ))
        .envs(conversation_summary_worker_environment(
            role,
            var(crate::conversation_summary::ENVIRONMENT).as_deref(),
        ))
        .envs(memory_reopen_quiet_worker_environment(
            role,
            var(crate::second_provider::worker::REOPEN_QUIET_ENVIRONMENT).as_deref(),
        ))
        .envs(weekly_chapters_worker_environment(
            role,
            var(crate::nightly::ENVIRONMENT).as_deref(),
            var(crate::nightly::CHAPTERS_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_keep_heard_worker_environment(
            role,
            var(crate::remember::heard::ENVIRONMENT).as_deref(),
        ))
        .envs(memory_numbers_recall_fit_worker_environment(
            role,
            var(crate::remember::NUMBERS_RECALL_FIT_ENVIRONMENT).as_deref(),
        ))
        .envs(keep_quietly_worker_environment(
            role,
            var(crate::keep_quietly::ENVIRONMENT).as_deref(),
        ))
        .envs(app_memory_worker_environment(
            role,
            var(crate::app_context::ENVIRONMENT).as_deref(),
        ))
        .envs(memory_remember_once_worker_environment(
            role,
            var(crate::remember::REMEMBER_ONCE_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_replaces_worker_environment(
            role,
            var(crate::remember::REPLACES_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_forget_asks_worker_environment(
            role,
            var(crate::remember::FORGET_ASKS_ENVIRONMENT).as_deref(),
        ))
        .envs(keep_dates_worker_environment(
            role,
            var(crate::remember::dates::ENVIRONMENT).as_deref(),
        ))
        .envs(told_dates_worker_environment(
            role,
            var(crate::remember::dates::TOLD_ENVIRONMENT).as_deref(),
        ))
        .envs(memory_stable_id_worker_environment(
            role,
            var(lamp_msgs::known::ENVIRONMENT).as_deref(),
        ))
        .envs(kernel_clock_worker_environment(
            role,
            var(crate::local_time::KERNEL_CLOCK_ENVIRONMENT).as_deref(),
        ))
        .envs(near_calibrated_worker_environment(
            role,
            var(crate::attention::NEAR_CALIBRATED_ENVIRONMENT).as_deref(),
        ))
        .envs(face_gap_worker_environment(
            role,
            var(crate::memory_scope::GAP_ENVIRONMENT).as_deref(),
        ))
        .envs(desk_owner_hold_worker_environment(
            role,
            var(crate::at_desk::ENVIRONMENT).as_deref(),
        ))
        .envs(owner_away_keep_worker_environment(
            role,
            var(crate::at_desk::OWNER_AWAY_ENVIRONMENT).as_deref(),
        ))
        .envs(face_no_face_hold_worker_environment(
            role,
            var(crate::memory_scope::NO_FACE_HOLD_ENVIRONMENT).as_deref(),
        ))
        .envs(face_sticky_worker_environment(
            role,
            var(crate::known_faces::STICKY_ENVIRONMENT).as_deref(),
        ))
        .envs(carried_journal_worker_environment(
            role,
            var(crate::second_provider::worker::CARRIED_JOURNAL_ENVIRONMENT).as_deref(),
        ))
        .envs(session_person_worker_environment(
            role,
            var(crate::second_provider::worker::SESSION_PERSON_ENVIRONMENT).as_deref(),
        ))
        .envs(quiet_evidence_worker_environment(
            role,
            var(crate::quiet_pace::EVIDENCE_ENVIRONMENT).as_deref(),
        ))
        .envs(capture_wait_worker_environment(
            role,
            var(crate::quiet_pace::CAPTURE_WAIT_ENVIRONMENT).as_deref(),
        ))
        .envs(unstarted_frame_drop_worker_environment(
            role,
            var(crate::unstarted_frames::ENVIRONMENT).as_deref(),
        ))
        .envs(stall_keeps_voice_worker_environment(
            role,
            var(crate::stall_keeps_voice::ENVIRONMENT).as_deref(),
        ))
        .envs(vad_input_worker_environment(
            role,
            var(crate::activity::INPUT_ENVIRONMENT).as_deref(),
        ))
        .envs(capture_cores_worker_environment(
            role,
            var(crate::capture_cores::ENVIRONMENT),
        ))
        .envs(bus_root_worker_environment(
            role,
            var(lamp_bus::ROOT_VARIABLE),
        ))
        .envs(capture_stages_worker_environment(
            role,
            var(crate::stage_cost::ENVIRONMENT).as_deref(),
        ))
        .envs(person_name_worker_environment(
            role,
            var(crate::person::ENVIRONMENT).as_deref(),
        ))
        .envs(person_name_owner_only_worker_environment(
            role,
            var(crate::person::OWNER_ONLY_ENVIRONMENT).as_deref(),
        ))
        .envs(faces_at_desk_worker_environment(
            role,
            var(crate::known_faces::AT_DESK_ENVIRONMENT).as_deref(),
        ))
        .envs(lamp_lines_owner_worker_environment(
            role,
            var(crate::lamp_lines_owner::ENVIRONMENT).as_deref(),
        ))
        .envs(services_told_worker_environment(
            role,
            var(crate::services_told::ENVIRONMENT).as_deref(),
        ))
        .envs(tasks_told_worker_environment(
            role,
            var(crate::task_news::TOLD_ENVIRONMENT).as_deref(),
        ))
        .envs(say_socket_worker_environment(
            role,
            var(crate::say::SOCKET_ENVIRONMENT).as_deref(),
        ))
        .envs(credentials_worker_environment(
            role,
            var(crate::second_config::CREDENTIALS_ENV).as_deref(),
        ))
        .envs(second_route_worker_environment(role, &var))
        .envs(second_scoped_context_worker_environment(
            role,
            var(crate::second_provider::worker::SCOPED_CONTEXT_ENVIRONMENT).as_deref(),
        ))
        .envs(unplug_worker_environment(
            role,
            var(lamp_body::unplug::ENVIRONMENT).as_deref(),
        ))
        .envs(shutdown_worker_environment(
            role,
            var(lamp_msgs::SHUTDOWN_SWITCH).as_deref(),
        ))
        .envs(setup_press_worker_environment(
            role,
            var(lamp_msgs::SETUP_PRESS_SWITCH).as_deref(),
        ))
        .envs(night_worker_environment(
            role,
            var(crate::ring_night::ENVIRONMENT).as_deref(),
        ))
        .envs(ring_update_worker_environment(
            role,
            var(crate::ring_update::ENVIRONMENT).as_deref(),
        ))
        .envs(ring_capture_barrier_worker_environment(
            role,
            var(crate::onboarding::walk_v2::ENVIRONMENT).as_deref(),
        ))
        .envs(rest_through_sounds_worker_environment(
            role,
            var(crate::second_provider::REST_THROUGH_SOUNDS_ENVIRONMENT).as_deref(),
        ))
        .envs(scheduling_worker_environment(
            role,
            var(crate::worker_scheduling::ENVIRONMENT).as_deref(),
        ))
        .envs(skill_reads_worker_environment(
            role,
            var(crate::made_skill::READS_ENVIRONMENT).as_deref(),
        ))
        .envs(skill_writes_worker_environment(
            role,
            var(crate::made_skill::WRITES_ENVIRONMENT).as_deref(),
        ))
        .envs(skill_tasks_worker_environment(
            role,
            var(crate::skill_task_yes::ENVIRONMENT).as_deref(),
        ))
        .envs(skill_state_told_worker_environment(
            role,
            var(crate::skill_about::ENVIRONMENT).as_deref(),
        ))
        .envs(
            skill_state_told_worker_environment(
                role,
                var(crate::skill_about::PRESENT_ENVIRONMENT).as_deref(),
            )
            .map(|_| (crate::skill_about::PRESENT_ENVIRONMENT, "on")),
        )
        .envs(made_scripts_worker_environment(
            role,
            var(crate::made_skill::SCRIPTS_ENVIRONMENT).as_deref(),
        ))
        .envs(agent_services_worker_environment(
            role,
            var(crate::made_skill::AGENT_SERVICES_ENVIRONMENT).as_deref(),
        ))
        .envs(made_code_at_once_worker_environment(
            role,
            var(crate::made_skill::CODE_AT_ONCE_ENVIRONMENT).as_deref(),
        ))
        .envs(task_no_yes_worker_environment(
            role,
            var(lamp_services::task_no_yes::ENVIRONMENT).as_deref(),
        ))
        .envs(upload_agent_worker_environment(
            role,
            var(crate::upload_agent::ENVIRONMENT).as_deref(),
        ))
        .envs(task_net_worker_environment(
            role,
            var(crate::skill_task_yes::NET_ENVIRONMENT).as_deref(),
        ))
        .envs(task_net_gateway_worker_environment(
            role,
            var(crate::skill_task_yes::GATEWAY_NET_ENVIRONMENT).as_deref(),
        ))
        .envs(skill_secrets_worker_environment(
            role,
            var(crate::upload_agent::SECRETS_ENVIRONMENT).as_deref(),
        ))
        .envs(skill_loose_worker_environment(
            role,
            var(crate::made_skill::LOOSE_ENVIRONMENT).as_deref(),
        ))
        .envs(made_said_worker_environment(
            role,
            var(crate::made_skill::SAID_ENVIRONMENT).as_deref(),
        ))
        .envs(made_asks_worker_environment(
            role,
            var(crate::made_skill::ASKS_ENVIRONMENT).as_deref(),
        ))
        .envs(made_off_said_worker_environment(
            role,
            var(crate::made_skill::OFF_SAID_ENVIRONMENT).as_deref(),
        ))
        .envs(made_unrelated_worker_environment(
            role,
            var(crate::made_skill::UNRELATED_ENVIRONMENT).as_deref(),
        ))
        .envs(made_notes_worker_environment(
            role,
            var(crate::made_skill::NOTES_ENVIRONMENT).as_deref(),
        ))
        .envs(make_no_asks_worker_environment(
            role,
            var(crate::make_no_asks::ENVIRONMENT).as_deref(),
        ))
        .envs(onboarding_worker_environment(
            role,
            var(crate::onboarding::ENVIRONMENT).as_deref(),
            var(crate::onboarding::FILE_ENVIRONMENT).as_deref(),
            var(crate::onboarding::NUDGE_ENVIRONMENT).as_deref(),
        ))
        .envs(private_room_worker_environment(
            role,
            var(crate::person::PRIVATE_ROOM_ENVIRONMENT).as_deref(),
        ))
        .envs(rides_stall_worker_environment(
            role,
            var(crate::privacy_gap::STALL_SWITCH).as_deref(),
        ))
        .envs(late_told_worker_environment(
            role,
            var(crate::privacy_gap::LATE_TOLD_SWITCH).as_deref(),
        ))
        .envs(noticing_by_default_worker_environment(
            role,
            var(lamp_msgs::consent::NOTICING_BY_DEFAULT).as_deref(),
        ))
        .envs(ledger_refence_worker_environment(
            role,
            var(crate::reminders::REFENCE_VARIABLE).as_deref(),
            var(crate::reminders::LEDGER_VARIABLE).as_deref(),
        ))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit());
    command
}

// Keep the voice routes' one opt-in explicit (the Live provider and the
// second route share the memory). No other coordinator environment reaches
// a worker, and unset, non-Unicode and unrecognized values stay off.
fn memory_days_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some(("LAMP_MEMORY_DAYS", "on"))
}

// Desk noticing on by default (#7767, `LAMP_NOTICING_BY_DEFAULT`): the exact
// `on`, to the two routes whose functions read it in their own process
// (`seen_yes::tools`, `look_at_my_desk`, the forget's kept nos), through
// `lamp_msgs::consent::noticing_by_default`. Without it the second worker on
// lamp-06c1 (26 Nov) still offered to look and said noticing was off while
// bursts ran.
fn noticing_by_default_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((lamp_msgs::consent::NOTICING_BY_DEFAULT, "on"))
}

// Riding the voice's own stall closed (#5611, `LAMP_PRIVACY_RIDES_STALL`):
// the exact `on`, to the two workers whose lease lapse it rides, the privacy
// worker and the second route. Each reads it itself; no other gets it.
fn rides_stall_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "privacy" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::privacy_gap::STALL_SWITCH, "on"))
}

// Telling a privacy reading only late (#9142, `LAMP_PRIVACY_LATE_TOLD`): the
// exact `on`, to the privacy worker alone, which reads it itself; no other
// gets it.
fn late_told_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "privacy" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::privacy_gap::LATE_TOLD_SWITCH, "on"))
}

// Each worker's own scheduling (#1608, `LAMP_WORKER_SCHEDULING`): the exact
// `on`, to every worker on the voice's list, each of which reads it in `main`.
fn scheduling_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (lamp_voice_processes::WorkerRole::parse(role).is_some()
        && value == Some(std::ffi::OsStr::new("on")))
    .then_some((crate::worker_scheduling::ENVIRONMENT, "on"))
}

// A made skill's reads (#5288, #5303), passed the same narrow way: the
// exact `on`, to the two routes whose `make_skill` briefs and checks the
// skill (`made_skill::reads_on`). Without it the routes' cleared environment
// had it off whatever the unit said: on lamp-9adf on 4 Nov, 23:51, a
// calendar read skill was "not possible yet" with the switch on.
fn skill_reads_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::made_skill::READS_ENVIRONMENT, "on"))
}

// A made skill's writes (#6066), passed the same narrow way: the exact
// `on`, to the two routes whose `make_skill` briefs, checks and takes the
// yes to one (`made_skill::writes_on`).
fn skill_writes_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::made_skill::WRITES_ENVIRONMENT, "on"))
}

// The lamp's agent's connectors (`LAMP_AGENT_SERVICES`), passed the same
// narrow way: the exact `on`, to the two routes whose `make_skill` makes a
// service skill as a `do.task` and says its service grants back
// (`made_skill::agent_services_here`).
fn agent_services_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::made_skill::AGENT_SERVICES_ENVIRONMENT, "on"))
}

// A made skill's code (#6307), passed the same narrow way: the exact `on`,
// to the two routes whose `make_skill` makes a skill, says its code back
// and takes the yes to it (`made_skill::scripts_on`).
fn made_scripts_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::made_skill::SCRIPTS_ENVIRONMENT, "on"))
}

// A made skill's code put on at once (`LAMP_MADE_CODE_ON_AT_ONCE`), passed
// the same narrow way: the exact `on`, to the two routes whose
// `make_skill` makes a skill with code and puts it on
// (`made_skill::code_on_at_once`).
fn made_code_at_once_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::made_skill::CODE_AT_ONCE_ENVIRONMENT, "on"))
}

// A skill's task with no folder yes (`LAMP_TASK_NO_YES`, #8475), passed
// the same narrow way: the exact `on`, to the two routes whose call of a
// skill tells lamp-skills whether the owner named it
// (`tools::SPOKEN_ASK`).
fn task_no_yes_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((lamp_services::task_no_yes::ENVIRONMENT, "on"))
}

// A skill's tasks (#6305), passed the same narrow way: the exact `on`, to
// the two routes whose `make_skill` reads a skill's task back and takes the
// yes to it (`skill_task_yes::on`).
fn skill_tasks_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::skill_task_yes::ENVIRONMENT, "on"))
}

// A question about a skill on the lamp told from its records
// (`skill_about::on`), passed the same narrow way: the exact `on`, to the
// two routes whose `make_skill` answers it; and `LAMP_NUDGES_PRESENT`'s
// exact `on` beside it, so a skill's `[present]` is read as lamp-skills
// reads it.
fn skill_state_told_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::skill_about::ENVIRONMENT, "on"))
}

// An agent skill added from a file (`upload_agent::on`), passed the same
// narrow way: the exact `on`, to the two routes whose tool call asks its
// first run's yes and whose `make_skill` takes it.
fn upload_agent_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::upload_agent::ENVIRONMENT, "on"))
}

// A task's `net` grant (`skill_task_yes::net_on`), passed the same narrow
// way: the exact `on`, to the two routes that say a task's grants back.
fn task_net_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::skill_task_yes::NET_ENVIRONMENT, "on"))
}

// A gateway agent's `net` run (`skill_task_yes::gateway_net_on`, #7742),
// passed the same narrow way: the exact `on`, to the two routes whose
// `make_skill` hands a make to the lamp's agent.
fn task_net_gateway_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::skill_task_yes::GATEWAY_NET_ENVIRONMENT, "on"))
}

// A skill's keys given in the app (`upload_agent::secrets_on`), passed the
// same narrow way: the exact `on`, to the two routes whose agent skill's
// tool call checks its keys and whose `make_skill` keeps an upload.
fn skill_secrets_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::upload_agent::SECRETS_ENVIRONMENT, "on"))
}

// A made skill loosened (#6059, `made_skill::loose_on`), passed the same
// narrow way: the exact `on`, to the two routes whose `make_skill` briefs,
// paces, says and checks the skill.
fn skill_loose_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::made_skill::LOOSE_ENVIRONMENT, "on"))
}

// A made skill's said start (#6526, `made_skill::said_on`), passed the same
// narrow way: the exact `on`, to the two routes whose `make_skill` briefs
// and keeps it.
fn made_said_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::made_skill::SAID_ENVIRONMENT, "on"))
}

// A made skill started by its own words (`made_skill::asks_on`), passed
// the same narrow way: the exact `on`, to the two routes whose
// `make_skill` briefs and keeps it, and whose heard words run it
// (`skill_named`, the second route's).
fn made_asks_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::made_skill::ASKS_ENVIRONMENT, "on"))
}

// A made skill's notes (#7245, `made_skill::notes_on`), passed the same
// narrow way: the exact `on`, to the two routes whose `make_skill` tells
// the model the notes calls and takes a notes grant. Unpassed, lamp-c0a4's
// makes on 18 Nov had no notes calls in their prompt and kept OpenClaw's
// `notes-write` as it came.
fn made_notes_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::made_skill::NOTES_ENVIRONMENT, "on"))
}

// A made skill turned off and on by voice (#7445,
// `made_skill::off_said_on`), passed the same narrow way: the exact `on`,
// to the two routes whose `make_skill` offers and takes it.
fn made_off_said_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::made_skill::OFF_SAID_ENVIRONMENT, "on"))
}

// A make with nothing of what was heard refused (#7621,
// `made_skill::unrelated_on`), passed the same narrow way: the exact `on`,
// to the two routes whose `make_skill` makes and keeps it.
fn made_unrelated_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::made_skill::UNRELATED_ENVIRONMENT, "on"))
}

// Nothing asked in a make or a remove (`LAMP_MAKE_NO_ASKS`,
// `make_no_asks::on`), passed the same narrow way: the exact `on`, to the
// two routes whose `make_skill` makes, removes and undoes.
fn make_no_asks_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::make_no_asks::ENVIRONMENT, "on"))
}

// The second route's scoped context (#1675, #1839), passed the same narrow
// way: the exact `on`, to the second route only, which reads it.
fn second_scoped_context_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on"))).then_some((
        crate::second_provider::worker::SCOPED_CONTEXT_ENVIRONMENT,
        "on",
    ))
}

// The rules' switch (#813), passed the same narrow way: the exact `on`, to
// the two routes that offer the memory's functions (twelve-P2): the second
// route keeps and lists rules through the same Days client.
fn memory_rules_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::rules::ENVIRONMENT, "on"))
}

// Forgetting that reaches everything (#1693), passed the same narrow way:
// the exact `on`, to the two routes that offer the memory's functions, as the
// Days store's own switch is. The second route starts the same Days client;
// without it there, "forget that" and "forget everything" ran as before
// #1723 on the new flow (twelve-P2).
fn memory_forget_all_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::FORGET_ALL_ENVIRONMENT, "on"))
}

// Forgetting what a thing was about (#2176), passed the same narrow way, to
// the same two routes as forgetting everything.
fn memory_forget_about_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::FORGET_ABOUT_ENVIRONMENT, "on"))
}

// A bare "forget that" right after the person's own keep forgets that keep
// (C88, #5022), passed the same narrow way, to the same two routes.
fn memory_forget_just_kept_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::FORGET_JUST_KEPT_ENVIRONMENT, "on"))
}

// A forget of a keep refused while nobody was known is told it was never
// kept (#9695), passed the same narrow way, to the two routes that run
// `remember` and `forget`.
fn memory_forget_never_kept_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::never_kept::ENVIRONMENT, "on"))
}

// Journalling resumed with a fresh session (#2176 row 1b), passed the same
// narrow way: the exact `on`, to the two routes whose Days client stops and
// resumes it.
fn memory_journal_resumes_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::JOURNAL_RESUMES_ENVIRONMENT, "on"))
}

// Recall's second version (#2176), passed the same narrow way: the exact
// `on`, to the two routes that offer recall through the Days client.
fn memory_recall_v2_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::RECALL_V2_ENVIRONMENT, "on"))
}

// The Tiers-ideas fields (3 Nov plan), each passed the same narrow way: the
// exact `on`, to the two routes that recall and open a session note through
// the Days client (each reads it in `remember::start`).
fn memory_newer_first_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::NEWER_FIRST_ENVIRONMENT, "on"))
}

// `LAMP_MEMORY_DAY_LINES_NO_WORD`, the same narrow way: the exact `on`, to
// the two routes that recall through the Days client.
fn memory_day_lines_no_word_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::DAY_LINES_NO_WORD_ENVIRONMENT, "on"))
}

fn memory_strength_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::STRENGTH_ENVIRONMENT, "on"))
}

/// Meaning search (#9388): the exact `on`, to the two routes that recall
/// and tell a turn's hits through the Days client (`remember::start`).
fn memory_semantic_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::SEMANTIC_ENVIRONMENT, "on"))
}

/// Recall fused in the memory (#9681): the exact `on`, to the two routes
/// that recall through the Days client.
fn memory_recall_fused_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::RECALL_FUSED_ENVIRONMENT, "on"))
}

fn memory_profile_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::PROFILE_ENVIRONMENT, "on"))
}

// A rich session note (#9389), passed the same narrow way: the exact `on`,
// to the two routes that open a session note through the Days client.
fn memory_note_rich_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::NOTE_RICH_ENVIRONMENT, "on"))
}

// A person's habits in their note (#9425), passed the same narrow way: the
// exact `on`, to the two routes that open a session note.
fn memory_note_habits_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::NOTE_HABITS_ENVIRONMENT, "on"))
}

// The nightly summary in a rich note (#9395), passed the same narrow way.
fn memory_note_nightly_summary_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::NOTE_NIGHTLY_SUMMARY_ENVIRONMENT, "on"))
}

// A rich note's cap (#9389), to the second route alone, only as a whole
// number of bytes: the worker clamps it (`remember::rich_note_bytes`). The
// Live route keeps today's 1,200 bytes (`remember::on_the_live_route`).
fn memory_note_bytes_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, std::ffi::OsString)> {
    value
        .filter(|value| {
            role == "second"
                && value.to_str().is_some_and(|value| {
                    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
                })
        })
        .map(|value| (crate::remember::NOTE_BYTES_ENVIRONMENT, value.to_owned()))
}

// The nightly summary's cut in a note, passed as the note's cap is: to the
// second route alone, only as a whole number of bytes.
fn memory_note_about_most_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, std::ffi::OsString)> {
    memory_note_bytes_worker_environment(role, value)
        .map(|(_, value)| (crate::remember::NOTE_ABOUT_MOST_ENVIRONMENT, value))
}

// A person's role (the memory owner's design, 6 Nov), passed the same
// narrow way: the exact `on`, to the second route alone, the one that tells
// each turn its role line (`remember::role`).
fn memory_role_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::role::ENVIRONMENT, "on"))
}

// Service records (the connector records plan, PR 1a), passed the same
// narrow way: the exact `on`, to the second route alone, the one that sends.
fn service_records_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::service_records::ENVIRONMENT, "on"))
}

// Service records told (the connector records plan, PR 1b), passed the
// same narrow way: the exact `on`, to the second route alone, where the
// records are kept.
fn service_records_told_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::service_records::told::ENVIRONMENT, "on"))
}

// Service contacts (the connector records plan, PR 1c), passed the same
// narrow way as the records they need: the exact `on`, to the second route
// alone.
fn service_contacts_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::service_contacts::ENVIRONMENT, "on"))
}

// A write redone from its record (the connector records plan, PR 1d),
// passed the same narrow way: the exact `on`, to the second route alone.
// It acts only beside `LAMP_SERVICE_RECORDS` (`service_records::redo::on`).
fn service_redo_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::service_records::redo::ENVIRONMENT, "on"))
}

// Harness task rows (the linked-service memory plan, slice 3), passed the
// same narrow way: the exact `on`, to the second route alone, where the
// hand-over's yes is heard. It acts only beside `LAMP_SERVICE_RECORDS`
// (`service_records::task_rows::on`).
fn service_records_tasks_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::service_records::task_rows::ENVIRONMENT, "on"))
}

// Reminder rows (the linked-service memory plan, slice 6), passed the same
// narrow way: the exact `on`, to the second route alone, where reminders
// are set and said with their records. It acts only beside
// `LAMP_SERVICE_RECORDS` (`service_records::reminder_rows::on`).
fn service_records_reminders_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::service_records::reminder_rows::ENVIRONMENT, "on"))
}

// A record's source fetched (the linked-service memory plan, slice 7),
// passed the same narrow way: the exact `on`, to the second route alone,
// where the records are told. It acts only beside `LAMP_SERVICE_RECORDS`
// (`service_records::source::on`).
fn service_records_source_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::service_records::source::ENVIRONMENT, "on"))
}

// Agent rows (the linked-service memory plan, slice 5), passed the same
// narrow way: the exact `on`, to the second route alone, where a skill
// run's write is read back. It acts only beside `LAMP_SERVICE_RECORDS`
// (`service_records::agent_rows::on`).
fn service_records_agent_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::service_records::agent_rows::ENVIRONMENT, "on"))
}

// A paired computer's daily notes count (tracker row C157), passed the
// same narrow way: the exact `on`, to the second route alone. It acts only
// beside `LAMP_SERVICE_RECORDS` (`service_records::sdk_counts::on`).
fn service_records_sdk_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::service_records::sdk_counts::ENVIRONMENT, "on"))
}

// Linked records told (the linked-service memory plan, slice 8), passed
// the same narrow way: the exact `on`, to the second route alone, where
// the records are told. It acts only beside `LAMP_SERVICE_RECORDS_TOLD`
// (`service_records::told::linked_on`).
fn service_records_linked_told_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::service_records::told::LINKED_ENVIRONMENT, "on"))
}

// A calendar read's event ids kept for the next request (tracker row
// C132), passed the same narrow way: the exact `on`, to the second route
// alone, the one that prepares writes.
fn service_read_ids_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::service_read_ids::ENVIRONMENT, "on"))
}

// A remember of what is kept already (#2176), passed the same narrow way:
// the exact `on`, to the two routes that offer `remember`.
fn memory_remember_once_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::REMEMBER_ONCE_ENVIRONMENT, "on"))
}

// The room's early words following a lone face once known (#2176, 5a),
// passed the same narrow way: the exact `on`, to the Live route alone, the
// one that reads the eyes' faces between turns (`early_words`).
fn memory_early_words_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "provider" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::early_words::ENVIRONMENT, "on"))
}

// The caller's own early lines following their face once known (#2176),
// passed the same narrow way: the exact `on`, to the second route alone, the
// one that keeps each line's voice and speaking faces (`follows_face`).
fn memory_follows_face_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::follows_face::ENVIRONMENT, "on"))
}

// The observation pass's switch (#1693 (2)), passed the same narrow way:
// the exact `on`, to the second route alone, the one worker with a model's
// credential (`credentials_worker_environment`) to ask.
fn memory_observe_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::OBSERVE_ENVIRONMENT, "on"))
}

// Each fold of the running summary observed too (#9399), passed the same
// narrow way: the exact `on`, to the second route alone, the one with the
// observation pass and the summary.
fn memory_observe_folds_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::OBSERVE_FOLDS_ENVIRONMENT, "on"))
}

// The conversation's running summary (#1693's long-conversation plan, step
// 3), passed the same narrow way: the exact `on`, to the second route
// alone, the one with the chat's model to ask.
fn conversation_summary_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::conversation_summary::ENVIRONMENT, "on"))
}

// Keeping a fact as it was heard (#2176), passed the same narrow way: the
// exact `on`, to the two routes that run `remember` for a heard line.
fn memory_keep_heard_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::heard::ENVIRONMENT, "on"))
}

// #8570 S8's number fold (a kept heard line) and recall fit (the talk
// notes), passed the same narrow way: the exact `on`, to the two routes that
// run `remember` for a heard line and a recall.
fn memory_numbers_recall_fit_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::NUMBERS_RECALL_FIT_ENVIRONMENT, "on"))
}

// Plain facts kept quietly, few offers to keep (`LAMP_KEEP_QUIETLY`),
// passed the same narrow way: the exact `on`, to the second route alone,
// whose turns say the offers and are told the words.
fn keep_quietly_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::keep_quietly::ENVIRONMENT, "on"))
}

// An app's live context lines (`LAMP_APP_MEMORY`, #7415), the same narrow
// way: the exact `on`, to the second route alone, whose spoken turns tell
// them and whose `remember` refuses one that carries a line.
fn app_memory_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::app_context::ENVIRONMENT, "on"))
}

// The private room (`person::private_room`), to the two routes that run the
// linked services, the name and the reminders. Cleared like every other
// switch, it would not reach them.
fn private_room_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::person::PRIVATE_ROOM_ENVIRONMENT, "on"))
}

// The setup walk's file (`LAMP_ONBOARDING`, `LAMP_ONBOARDING_FILE`), to the
// second route alone: a held setup face save it drops or takes posts the
// walk's let-go there (`second_provider::let_the_walk_go`). Cleared like
// every other switch, it never reached the worker, so on lamp-52e6 the step
// waited out the whole hold after a drop (Fifth's row 6 on 10441, #5139).
// Only as the walk itself reads it: the exact `on` and an absolute path.
// The ledger's re-fence (#5560): both routes run `set_timer`, which is not set
// while the consumer keeps its cannot-ring file (`reminders::cannot_ring`).
// The exact `on`, and the delivery directory, each as given; the worker
// refuses a set only with both.
fn ledger_refence_worker_environment(
    role: &str,
    switch: Option<&std::ffi::OsStr>,
    directory: Option<&std::ffi::OsStr>,
) -> Vec<(&'static str, std::ffi::OsString)> {
    if !matches!(role, "provider" | "second") {
        return Vec::new();
    }
    let switch = switch
        .filter(|switch| *switch == "on")
        .map(|_| (crate::reminders::REFENCE_VARIABLE, "on".into()));
    let directory =
        directory.map(|directory| (crate::reminders::LEDGER_VARIABLE, directory.to_owned()));
    switch.into_iter().chain(directory).collect()
}

// With the walk's file above, the nudge (`LAMP_ONBOARDING_NUDGE`, the exact
// `on`): with the nudge off, a line that spells the person's name is told
// its read-back there (`onboarding::spelled_name_note_now`, #5580 row 2).
fn onboarding_worker_environment(
    role: &str,
    switch: Option<&std::ffi::OsStr>,
    file: Option<&std::ffi::OsStr>,
    nudge: Option<&std::ffi::OsStr>,
) -> Vec<(&'static str, std::ffi::OsString)> {
    if role != "second" {
        return Vec::new();
    }
    // The nudge on its own does nothing there: the read-back note also
    // needs the walk's file below.
    let mut environment = Vec::new();
    if nudge == Some(std::ffi::OsStr::new("on")) {
        environment.push((crate::onboarding::NUDGE_ENVIRONMENT, "on".into()));
    }
    if let Some(file) = crate::onboarding::switched_on(
        switch.and_then(std::ffi::OsStr::to_str),
        file.and_then(std::ffi::OsStr::to_str),
    ) {
        environment.push((crate::onboarding::ENVIRONMENT, "on".into()));
        environment.push((crate::onboarding::FILE_ENVIRONMENT, file.into_os_string()));
    }
    environment
}

// A correction replacing a kept thing (#2510), passed the same narrow way:
// the exact `on`, to the two routes that run `remember` (each reads it in
// `remember::start`; the second route also for its turns' journal lines).
fn memory_replaces_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::REPLACES_ENVIRONMENT, "on"))
}

// A forget that found nothing asks about a kept thing near misheard words,
// passed the same narrow way: the exact `on`, to the two routes that run
// `remember` (each reads it in `remember::start`).
fn memory_forget_asks_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::FORGET_ASKS_ENVIRONMENT, "on"))
}

// A keep's relative day words dated (#9377), passed the same narrow way:
// the exact `on`, to the two routes that run `remember` (each reads it in
// `remember::start`).
fn keep_dates_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::dates::ENVIRONMENT, "on"))
}

// A told line's relative day words dated as recall reads it back, passed
// the same narrow way: the exact `on`, to the two routes that run `recall`
// (each reads it in `remember::start`).
fn told_dates_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::dates::TOLD_ENVIRONMENT, "on"))
}

// Memory keyed on the eyes' stable id (#2176), passed the same narrow way:
// the exact `on`, to the two routes that make a memory id from a name the
// eyes gave (`known_faces::memory_person`).
fn memory_stable_id_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((lamp_msgs::known::ENVIRONMENT, "on"))
}

// The note asked again after ten quiet minutes (#1693 (1)), passed the
// same narrow way: the exact `on`, to the second route alone, whose run of
// turns is otherwise asked its note only when the person changes (a Live
// session is opened anew after a quiet already).
fn memory_reopen_quiet_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on"))).then_some((
        crate::second_provider::worker::REOPEN_QUIET_ENVIRONMENT,
        "on",
    ))
}

// A recall's weekly chapters (`LAMP_MEMORY_WEEKLY_CHAPTERS`) and the
// nightly pass's own switch (`LAMP_MEMORY_NIGHTLY`), each the exact `on`, to
// the two routes whose recall runs in their own worker. The worker's
// `nightly::chapters_from_environment` needs both, as the coordinator's
// `nightly::chapters_on` does; no other worker gets either.
fn weekly_chapters_worker_environment(
    role: &str,
    nightly: Option<&std::ffi::OsStr>,
    chapters: Option<&std::ffi::OsStr>,
) -> Vec<(&'static str, &'static str)> {
    if !matches!(role, "provider" | "second") {
        return Vec::new();
    }
    let on = Some(std::ffi::OsStr::new("on"));
    [
        (crate::nightly::ENVIRONMENT, nightly),
        (crate::nightly::CHAPTERS_ENVIRONMENT, chapters),
    ]
    .into_iter()
    .filter(|(_, value)| *value == on)
    .map(|(name, _)| (name, "on"))
    .collect()
}

// The open threads' switch (#1693 (3)), passed the same narrow way: the
// exact `on`, to the two routes that open the sessions told of them (each
// through `remember::told_for_session`; twelve-P2).
fn memory_threads_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::THREADS_ENVIRONMENT, "on"))
}

// The dated events (#1693), passed the same narrow way: the exact `on`, to
// the two routes that tell a follow-up (`remember::told_for_session`); the
// second's observation pass dates them.
fn memory_events_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::EVENTS_ENVIRONMENT, "on"))
}

// The room's kept things told as someone in the room's (#2176), passed the
// same narrow way: the exact `on`, to the two routes that open the sessions
// told of them (each through `remember::told_for_session`).
fn memory_room_not_asker_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::ROOM_NOT_ASKER_ENVIRONMENT, "on"))
}

// Nothing about a person kept while nobody is known, passed the same narrow
// way: the exact `on`, to the two routes that run `remember` (the second's
// observation pass too).
fn memory_personal_needs_face_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::needs_face::ENVIRONMENT, "on"))
}

// The room's lines about a person kept from whoever forgot everything, for
// the rest of that day (#2849), passed the same narrow way: the exact `on`,
// to the two routes that recall and open sessions through the Days client.
fn memory_room_after_forget_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::ROOM_AFTER_FORGET_ENVIRONMENT, "on"))
}

// An exchange linked only to what its turn used (#2176 finding 14), passed
// the same narrow way: the exact `on`, to the two routes that journal
// exchanges through the Days client.
fn memory_link_used_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::LINK_USED_ENVIRONMENT, "on"))
}

// Who said a room line (#2849), passed the same narrow way: the exact `on`,
// to the second route alone, the one that reads which face was seen saying
// each line (`speaking_faces`).
fn memory_room_speaker_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::ROOM_SPEAKER_ENVIRONMENT, "on"))
}

// A plain ask to keep something calls remember (`remember::asked`), passed
// the same narrow way: the exact `on`, to the second route, whose chat can
// be made to call a function.
fn memory_keep_asked_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::remember::asked::ENVIRONMENT, "on"))
}

// A plain ask for a timer or a reminder calls the function that sets it
// (`tools::schedule_asked`), passed the same narrow way: the exact `on`, to
// the second route, whose chat can be made to call a function.
fn schedule_asked_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::tools::schedule_asked::ENVIRONMENT, "on"))
}

// A plain question about the person's reminders calls list_reminders
// (`tools::reminders_asked`), passed the same narrow way: the exact `on`, to
// the second route, whose chat can be made to call a function.
fn reminders_asked_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::tools::reminders_asked::ENVIRONMENT, "on"))
}

// A plain ask for a light scene or a light show, or a plain question about
// the lamp itself, calls its skill (`tools::skill_asked`), passed the same narrow way: the exact `on`, to the
// second route, whose chat can be made to call a function.
fn skill_asked_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::tools::skill_asked::ENVIRONMENT, "on"))
}

// A plain ask for an installed skill by its name calls it in round 1, in
// code (`skill_named`, #6772), passed the same narrow way: the exact `on`,
// to the second route alone.
fn skill_named_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::skill_named::ENVIRONMENT, "on"))
}

// A skill the heard words named, its owner heard saying it, is kept as
// their spoken ask, so its task's first yes may be asked in quiet hours
// (`told_when_asked`, #7180): the exact `on`, to the second route, whose
// named call it is.
fn told_when_asked_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::told_when_asked::ENVIRONMENT, "on"))
}

// A line naming an agent for the work is handed to it in code as round 1
// (`agent_tasks::NAMED_AGENT_TAKES_LINE_ENVIRONMENT`, #7269): the exact
// `on`, to the second route, whose catch of named agents it is.
fn named_agent_takes_line_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::agent_tasks::NAMED_AGENT_TAKES_LINE_ENVIRONMENT, "on"))
}

// The last hour of what the lamp did, and why, kept in memory
// (`did_history::ENVIRONMENT`, #7757): the exact `on`, to the second route,
// whose look-up reads it.
fn did_keep_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::did_history::ENVIRONMENT, "on"))
}

// Each turn the memory keeps sent to the account's history
// (`history_send::ENVIRONMENT`, #7771): the exact `on`, to the second route,
// whose memory writer hands the turns on.
fn history_send_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::history_send::ENVIRONMENT, "on"))
}

// The ring's own faces told on `lamp/did` (#7757, `did_ring::ENVIRONMENT`):
// the exact `on`, to the two workers that show them, the ring and the
// privacy indicator; the voice itself reads it for the asleep face. No other
// worker gets it.
fn did_ring_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "ring" | "privacy") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::did_ring::ENVIRONMENT, "on"))
}

// A final line that is a running app's trigger is told to that app
// (`app_triggers::ENVIRONMENT`, #7415 piece 6): the exact `on`, to the second
// route, whose spoken line it is.
fn app_triggers_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::app_triggers::ENVIRONMENT, "on"))
}

// A running app's tools offered to the model (`app_tools::ENVIRONMENT`,
// #8406): the exact `on`, to the second route, which declares its
// functions at each request.
fn app_tools_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::app_tools::ENVIRONMENT, "on"))
}

// The installed apps' help is offered to the model as `app_help`
// (`app_help::ENVIRONMENT`, #7415): the exact `on`, to the second route,
// whose chat can be made to call a function.
fn app_help_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::app_help::ENVIRONMENT, "on"))
}

// The installed apps by name and what each does (`app_known::ENVIRONMENT`,
// the owner's ask of 30 Nov): the exact `on`, to the second route, whose
// speech to text and app tools' section read them.
fn app_known_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::app_known::ENVIRONMENT, "on"))
}

// The failed calls a turn's record carries (`turn_ledger`, #8726) are told
// in the second route's worker, which sends them to the coordinator: the exact
// `on`, to the second route alone.
fn doctor_turns_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::turn_ledger::ENVIRONMENT, "on"))
}

// A plain ask to make a skill calls make_skill (`tools::make_skill_asked`,
// #6835), passed the same narrow way: the exact `on`, to the second route,
// whose chat can be made to call a function.
fn make_skill_asked_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::tools::make_skill_asked::ENVIRONMENT, "on"))
}

// The clock's switch (#830), passed the same narrow way: the exact `on`, to
// the two workers that tell the time and judge the night. Cleared, it never
// reached them, so a lamp whose clock was not set took its saved 22:00 as
// night by day (Ten on #1158).
fn kernel_clock_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::local_time::KERNEL_CLOCK_ENVIRONMENT, "on"))
}

// This home's near bar (#753), to the two routes' workers, which judge a
// call with it: the exact `on`.
fn near_calibrated_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::attention::NEAR_CALIBRATED_ENVIRONMENT, "on"))
}

// A known face's held gap (#2176 row 5b), to the one route whose memory
// scope holds it: the second's, the exact `on`.
fn face_gap_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::memory_scope::GAP_ENVIRONMENT, "on"))
}

// Who is at the desk (#9372), to the one route whose face cache feeds it
// (`at_desk::saw`, from `FaceCache::replace_marked`): the exact `on`.
fn desk_owner_hold_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::at_desk::ENVIRONMENT, "on"))
}

// The owner turned away (#9374), to the same route: its late look latches
// the keep there (`at_desk::owner_away`). The exact `on`.
fn owner_away_keep_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::at_desk::OWNER_AWAY_ENVIRONMENT, "on"))
}

// The sticky plan's no-face hold (T1), to the one route whose memory scope
// holds it: the second's, the exact `on`.
fn face_no_face_hold_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::memory_scope::NO_FACE_HOLD_ENVIRONMENT, "on"))
}

// The sticky plan's T9 (`LAMP_CARRIED_JOURNAL`), to the second route only,
// whose worker journals; the exact `on`.
fn carried_journal_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on"))).then_some((
        crate::second_provider::worker::CARRIED_JOURNAL_ENVIRONMENT,
        "on",
    ))
}

// The session person (`LAMP_SESSION_PERSON`), to the second route only,
// whose memory scope keeps it; the exact `on`.
fn session_person_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on"))).then_some((
        crate::second_provider::worker::SESSION_PERSON_ENVIRONMENT,
        "on",
    ))
}

// The sticky plan's voice part (the eyes' held mark), to both routes that
// read the eyes' known file for memory and the owner's checks, the exact
// `on`.
fn face_sticky_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "provider" | "second") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::known_faces::STICKY_ENVIRONMENT, "on"))
}

// The echo evidence's skip (#705), to the one worker that runs it: capture.
fn quiet_evidence_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "capture" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::quiet_pace::EVIDENCE_ENVIRONMENT, "on"))
}

// The capture loop's wait (#705), to the capture worker only.
fn capture_wait_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "capture" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::quiet_pace::CAPTURE_WAIT_ENVIRONMENT, "on"))
}

// A reopen's wait for the speaker's clock (#7224), to the capture worker
// only.
fn unstarted_frame_drop_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "capture" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::unstarted_frames::ENVIRONMENT, "on"))
}

// A capture stall after a cut keeps the voice (#9069), to the capture and
// speaker workers only.
fn stall_keeps_voice_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (matches!(role, "capture" | "speaker") && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::stall_keeps_voice::ENVIRONMENT, "on"))
}

// The per-stage minute line, to the one worker it times: capture.
fn capture_stages_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "capture" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::stage_cost::ENVIRONMENT, "on"))
}

// The detector's input (#828), to the one worker that runs it: capture,
// and only the exact `linear` or `linear-gated`.
fn vad_input_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    let value =
        crate::activity::DetectorInput::parse(value.and_then(std::ffi::OsStr::to_str)).value()?;
    (role == "capture").then_some((crate::activity::INPUT_ENVIRONMENT, value))
}

// The bus folder (`LAMP_BUS_ROOT`), to the capture and the speaker worker only, as set and only
// when an absolute path: `--microphone-device bus:mic1` and `--speaker-device bus:speaker1` open
// the bus there, and a worker without it opened `/run/lampos-bus`, never the folder beside
// lamp-sim.
fn bus_root_worker_environment(
    role: &str,
    value: Option<std::ffi::OsString>,
) -> Option<(&'static str, std::ffi::OsString)> {
    value
        .filter(|path| matches!(role, "capture" | "speaker") && Path::new(path).is_absolute())
        .map(|path| (lamp_bus::ROOT_VARIABLE, path))
}

// The capture worker's cores (#705), to capture only, as set: the worker
// parses it, and says so when it is not a cpu list.
fn capture_cores_worker_environment(
    role: &str,
    value: Option<std::ffi::OsString>,
) -> Option<(&'static str, std::ffi::OsString)> {
    value
        .filter(|_| role == "capture")
        .map(|value| (crate::capture_cores::ENVIRONMENT, value))
}

// The typed name's file (#806), to the two workers that build the model's
// instruction: the Live provider and the second route. A path, not `on`:
// passed only when absolute. Cleared, it never reached them, and the name
// was never told (Fourth on #1323).
fn person_name_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, std::ffi::OsString)> {
    value
        .filter(|path| matches!(role, "provider" | "second") && Path::new(path).is_absolute())
        .map(|path| (crate::person::ENVIRONMENT, path.to_owned()))
}

// The typed name told only to the owner's line (#2602), to the same two
// workers as the name's file: only the exact value `on`.
fn person_name_owner_only_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    value
        .filter(|value| matches!(role, "provider" | "second") && *value == "on")
        .map(|_| (crate::person::OWNER_ONLY_ENVIRONMENT, "on"))
}

// Only faces of people at the desk counted as people at the lamp (the a0ae
// name-forget report, 2 Nov), to the two workers that count the eyes' faces:
// both routes' busy room and typed name, the second's name by default,
// carries and keeps. Only the exact value `on`.
fn faces_at_desk_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    value
        .filter(|value| matches!(role, "provider" | "second") && *value == "on")
        .map(|_| (crate::known_faces::AT_DESK_ENVIRONMENT, "on"))
}

// The lamp's own lines in the owner's scope (#9373), to the one route whose
// memory scope keeps them: the second's. Only the exact value `on`.
fn lamp_lines_owner_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::lamp_lines_owner::ENVIRONMENT, "on"))
}

// The owner's line told what the app's Connectors linked (#5523), to both
// routes' workers, which tell it beside the owner's line. Only the exact
// value `on`.
fn services_told_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    value
        .filter(|value| matches!(role, "provider" | "second") && *value == "on")
        .map(|_| (crate::services_told::ENVIRONMENT, "on"))
}

// The file of task news already told (#2762), to the two workers that read
// it as the coordinator does: the second route's text news
// (`task_news::ForTexts::for_tasks`) and both routes' task tools
// (`agent_tasks::run`). A path, passed only when absolute; cleared, a set
// file was the coordinator's alone and the workers kept the default.
fn tasks_told_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, std::ffi::OsString)> {
    value
        .filter(|path| matches!(role, "provider" | "second") && Path::new(path).is_absolute())
        .map(|path| (crate::task_news::TOLD_ENVIRONMENT, path.to_owned()))
}

// The say socket set for the voice (`LAMP_SAY_SOCKET`), to the two workers
// whose task tools ask the 20 s line on it as a client
// (`hand_wait::check_once`, `say::socket_path`, #8510): the same socket the
// coordinator binds. A path, passed only when absolute; unset, the workers
// keep the default, as the coordinator does.
fn say_socket_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, std::ffi::OsString)> {
    value
        .filter(|path| matches!(role, "provider" | "second") && Path::new(path).is_absolute())
        .map(|path| (crate::say::SOCKET_ENVIRONMENT, path.to_owned()))
}

// The voice unit's credentials (`LoadCredential=`, systemd's
// `CREDENTIALS_DIRECTORY`), to the one worker that reads them: the second
// route's, for OpenRouter's and DeepSeek's keys. A path, passed only when
// absolute; the keys themselves never travel in an environment.
fn credentials_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, std::ffi::OsString)> {
    value
        .filter(|path| role == "second" && Path::new(path).is_absolute())
        .map(|path| (crate::second_config::CREDENTIALS_ENV, path.to_owned()))
}

// The second route's Gemini endpoint and voice, its key terms and the
// lamp's place (#1712), and whether it listens for the names the lamp knows
// (#753), and whether a named ask is a hand-over (#1722, read by `serve`
// there), to its worker only, as set: the worker checks them, and says so.
fn second_route_worker_environment(
    role: &str,
    var: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Vec<(&'static str, std::ffi::OsString)> {
    [
        crate::second_config::GEMINI_BASE_URL_ENV,
        crate::second_config::DEEPSEEK_BASE_URL_ENV,
        crate::second_config::SPEECH_BASE_URL_ENV,
        crate::second_config::LISTENING_BASE_URL_ENV,
        // A test lamp's address for the person's own ElevenLabs voice (#8394).
        lamp_msgs::own_voice::ENVIRONMENT,
        // A desktop-only switch (never in a product unit): plain loopback
        // addresses for the two addresses above, checked by the worker.
        crate::second_config::LOOPBACK_SERVICES_ENV,
        crate::second_config::SPEECH_MODEL_ENV,
        crate::second_config::KEY_TERMS_ENV,
        // The owner's language (#4473): the worker's speech and character.
        crate::language::FILE_ENVIRONMENT,
        // The region file (#6414): a lamp in China waits longer for a first round.
        crate::second_provider::REGION_FILE_ENVIRONMENT,
        crate::second_provider::NAME_SECOND_SIGN_ENVIRONMENT,
        crate::second_provider::NAME_SAID_TO_A_PERSON_ENVIRONMENT,
        crate::second_provider::NAME_SIGN_TIED_ENVIRONMENT,
        // A line said_to_me held is no reply to the lamp's news (#8383).
        crate::second_provider::NEWS_REPLY_HEEDS_HELD_ENVIRONMENT,
        crate::second_provider::NAME_FACE_OR_WORDS_ENVIRONMENT,
        // A call is "Hey Lamp" at a line's start (the product owner, 26 Nov).
        crate::second_provider::NAME_HEY_ONLY_ENVIRONMENT,
        // One simple rule: "Hey Lamp" and 20 s renewing (the product owner,
        // 27 Nov).
        crate::second_provider::SIMPLE_CALL_ENVIRONMENT,
        // A call heard that no line took: the next line is its question.
        crate::second_provider::HEARD_CALL_TAKES_NEXT_ENVIRONMENT,
        // A line let out only as the conversation going on may be declined
        // (#9697 goal 2; not in the product unit).
        crate::second_provider::GOING_ON_MAY_DECLINE_ENVIRONMENT,
        // And such a line begun over the lamp's answer too (#9697; not in
        // the product unit).
        crate::second_provider::GOING_ON_CUT_IN_MAY_DECLINE_ENVIRONMENT,
        // And a held line answering such a line's cut words in its place
        // (#9697; not in the product unit).
        crate::second_provider::GOING_ON_CARRY_MAY_DECLINE_ENVIRONMENT,
        // The words beside the hearing at a line's start, counted (#9697).
        crate::second_provider::name_rule::ENVIRONMENT,
        crate::second_provider::name_rule::BARS_ENVIRONMENT,
        crate::second_provider::name_rule::MORE_ENVIRONMENT,
        crate::second_provider::name_rule::LATE_ENVIRONMENT,
        crate::name_bright::QUIET_ENVIRONMENT,
        crate::second_provider::name_words::ENVIRONMENT,
        // The lamp's own news gets the conversation's 20 s (the same day).
        crate::second_provider::ONE_REPLY_WINDOW_ENVIRONMENT,
        // Short replies carry in a conversation (#8772).
        crate::second_provider::SHORT_REPLIES_CARRY_ENVIRONMENT,
        crate::second_provider::NAME_NOT_ANOTHERS_ENVIRONMENT,
        // "Hey, Lynn. …" keeps a sure hearing in a busy room (the owner's
        // first rule, 25 Nov 2026).
        crate::second_provider::NAME_GREETED_STAND_IN_ENVIRONMENT,
        // "Mom, …" is said to a mother, not a call (26 Nov 2026).
        crate::attention::MOM_NOT_THE_NAME_ENVIRONMENT,
        // A sure start past a word said to a person, the same rule.
        crate::second_provider::NAME_SURE_OVER_A_PERSON_WORD_ENVIRONMENT,
        crate::second_provider::NAME_STAYS_ENVIRONMENT,
        // A repeat of the line before's end is no call by its text (#3923).
        crate::second_provider::NAME_REPEAT_NOT_A_CALL_ENVIRONMENT,
        // "One," as the lamp's name, and a retry no reply (#4710).
        crate::attention::ONE_AS_LAMP_ENVIRONMENT,
        // The name at a line's start dated from its usual start (#4226).
        crate::second_provider::NAME_START_USUAL_ENVIRONMENT,
        // The conversation's windows measured to a line's start (#4594).
        crate::second_provider::WINDOW_FROM_START_ENVIRONMENT,
        crate::local_time::PLACE_ENVIRONMENT,
        crate::second_provider::net::weather::ENVIRONMENT,
        // The weather's second lookup of a name that won't open (#7593).
        crate::second_provider::net::DOH_ENVIRONMENT,
        // The weather's backup forecast, off unless `on` (#7593).
        crate::second_provider::net::weather::met::ENVIRONMENT,
        crate::second_provider::PREPARED_ENVIRONMENT,
        // A line cut at a thinking pause keeps its answer back (#4449).
        crate::pause_join::ENVIRONMENT,
        crate::second_provider::OPEN_NAME_ENVIRONMENT,
        crate::second_provider::NAME_CARRIES_ENVIRONMENT,
        // The name alone gets a look by day, not a reply (#9784).
        crate::second_provider::NAME_ALONE_LOOKS_ENVIRONMENT,
        // The name after any greeting is the name alone (#9995).
        crate::second_provider::NAME_ALONE_GREETED_ENVIRONMENT,
        // A call's heard words past the name judged as words (#8073).
        crate::second_provider::CALL_WORDS_OVER_WAIT_ENVIRONMENT,
        crate::second_provider::FIRST_SECONDS_QUIET_ENVIRONMENT,
        lamp_msgs::NameHeard::NEAR_ENVIRONMENT,
        // The name said as a sentence of its own, with the near hearing (#5277).
        crate::second_provider::NAME_AS_A_SENTENCE_ENVIRONMENT,
        // A wordless call only on a sure hearing (#5385).
        crate::second_provider::wordless_call::ENVIRONMENT,
        // A plain light or volume ask done at the usage limit (#7346).
        crate::second_provider::limit_local::ENVIRONMENT,
        crate::second_provider::OWN_ECHO_ENVIRONMENT,
        // #8570's three: a yes said again after a done yes, the room's hits
        // never as the asker's, and a cut-in's last words kept as the person's.
        crate::remember::heard::DONE_YES_AGAIN_ENVIRONMENT,
        crate::remember::HITS_ROOM_NOT_ASKER_ENVIRONMENT,
        // Each memory lookup journalled, its words salted hashes (#9390).
        crate::remember::LOOKUP_DEBUG_ENVIRONMENT,
        crate::remember::LOOKUP_SALT_ENVIRONMENT,
        // A turn's hits tell the same scope's journal of the week (#9390).
        crate::remember::HITS_JOURNAL_ENVIRONMENT,
        // And what was told over the keep window, and recall before a
        // don't-know about their life (#9390, F1).
        crate::remember::HITS_TOLD_ENVIRONMENT,
        // And a told line's times counted from its own day (8 Dec).
        crate::remember::TOLD_SAID_DAY_ENVIRONMENT,
        // And a line the search ranked told without a shared word (8 Dec).
        crate::remember::TOLD_RANKED_ENVIRONMENT,
        // And the asker's own private line told back to them (8 Dec).
        crate::remember::TOLD_OWN_PRIVATE_ENVIRONMENT,
        // And a noticed thing told only in its ranked place (10 Dec).
        crate::remember::NOTICED_IN_RANK_ENVIRONMENT,
        // And of two told lines on one thing, the later one holds (10 Dec).
        crate::remember::TOLD_LATER_HOLDS_ENVIRONMENT,
        // The bound of the turn's memory searches, a number of ms the
        // worker reads (Jade, 7 Dec: a 180-day store's searches past 60 ms).
        crate::remember::HITS_WITHIN_MS_ENVIRONMENT,
        // And their own search fused, its meaning bounded (#9771).
        crate::remember::HITS_MEANING_ENVIRONMENT,
        crate::remember::HITS_MEANING_MS_ENVIRONMENT,
        // And their lines only meaning found told in free places (#9388).
        crate::remember::TOLD_MEANING_ENVIRONMENT,
        // Stemmed recall and told lines, the conversation going on left out
        // (#9390, F2).
        crate::remember::RECALL_STEM_ENVIRONMENT,
        // An unplaced asker is the sole enrolled owner (Leo, 9 Nov).
        crate::remember::sole_owner::ENVIRONMENT,
        // The told search by the words that name something (#9390 focus).
        crate::remember::LOOKUP_FOCUS_ENVIRONMENT,
        // A finished exchange waits briefly for a busy context (#9674).
        crate::remember::EXCHANGE_WAIT_ENVIRONMENT,
        // And a fresh session before the sources bound (#9797).
        crate::remember::RENEW_BEFORE_BOUND_ENVIRONMENT,
        // Nor is an unplaced asker asked their name or face (#9695).
        crate::remember::unplaced_no_ask::ENVIRONMENT,
        // And an overall ask ("how has my week been?") as its span's lines.
        crate::remember::OVERALL_SPAN_ENVIRONMENT,
        // Their own told search asks 20 places, the extra ones last (#9388).
        crate::remember::HITS_PLACES_20_ENVIRONMENT,
        // And an ask about the asker told their own summary (#9774).
        crate::remember::ABOUT_ME_TOLD_ENVIRONMENT,
        // Only for an ask about them as a whole, beside the search.
        crate::remember::ABOUT_ME_NARROW_ENVIRONMENT,
        crate::second_provider::OWN_ECHO_CUT_END_ENVIRONMENT,
        // A done write answered in a later request's place (#8570, S8).
        crate::remember::heard::DONE_IN_PLACE_ENVIRONMENT,
        crate::second_provider::FACE_NAME_ENVIRONMENT,
        crate::second_provider::STT_WARM_ENVIRONMENT,
        // Read by the speech-to-text stream in this worker (#2527): without
        // it here the worker never saw the switch (lamp-c0a4's A/B).
        crate::second_provider::net::PAUSE_CHAT_ENVIRONMENT,
        // Its third pause offer (#9658); the coordinator reads it too.
        crate::coordinator::early_finalize::SOON_ENVIRONMENT,
        crate::second_provider::net::QUIET_HELD_ENVIRONMENT,
        crate::second_provider::FIRST_WORDS_ENVIRONMENT,
        crate::second_provider::CHAT_WARM_ENVIRONMENT,
        crate::second_provider::net::CHAT_KEPT_ENVIRONMENT,
        // The day's thinking counted in this worker (#7347): numbers only.
        crate::day_tally::SWITCH,
        crate::second_provider::CHAT_SECOND_TRY_ENVIRONMENT,
        crate::second_provider::STAGE_CLOCKS_ENVIRONMENT,
        crate::second_provider::SPEECH_WARM_ENVIRONMENT,
        crate::second_provider::SPEECH_WARM_SOON_ENVIRONMENT,
        crate::second_provider::SPEECH_SOCKET_ENVIRONMENT,
        crate::second_provider::SPEECH_SOCKET_MODEL_ENVIRONMENT,
        // Read by the second worker's services (#2882).
        crate::second_provider::RELAY_ROUTES_ENVIRONMENT,
        // Listening asks for the stop words as key terms too (#5076).
        crate::stop_words::KEYTERM_ENVIRONMENT,
        crate::second_provider::STEADY_FIRST_ENVIRONMENT,
        crate::second_provider::MEMORY_FIRST_ENVIRONMENT,
        crate::second_provider::net::CHAT_GZIP_ENVIRONMENT,
        crate::second_provider::QUIET_GOING_ON_SAME_ONE_ENVIRONMENT,
        crate::second_provider::FEW_TOOLS_ENVIRONMENT,
        // Functions offered only while they apply (#6218).
        crate::second_provider::worker::WHILE_THEY_APPLY_ENVIRONMENT,
        crate::second_provider::SAID_ONCE_ENVIRONMENT,
        crate::second_provider::SAY_WITH_CALL_ENVIRONMENT,
        // A timer or reminder whose length or time was not heard is asked (#8182).
        lamp_actions::schedule::ASKS_HOW_LONG_SWITCH,
        // A plain keep answered at once, with no second round (C59).
        crate::keep_at_once::ENVIRONMENT,
        // A claimed action no call made is never said as it is (#5215).
        crate::action_claim::ENVIRONMENT,
        // And one worded its own way (#5215).
        crate::action_claim::WORDED_ENVIRONMENT,
        // A made skill with code not on is never said to be on (#7270).
        crate::made_not_on::ENVIRONMENT,
        // And a light act told as under way (#7285).
        crate::action_claim::DOING_ENVIRONMENT,
        // And a made skill said removed, off or on (#7683).
        crate::action_claim::SKILL_ENVIRONMENT,
        // A keep claimed anywhere in a reply, read whole (#7878).
        crate::remember::WHOLE_ENVIRONMENT,
        // And a wellbeing nudge said stopped, snoozed or off (#7878).
        crate::action_claim::NUDGE_ENVIRONMENT,
        // A live figure said with no lookup behind it (#7605).
        crate::live_fact::ENVIRONMENT,
        crate::second_provider::CHECKING_LINE_ENVIRONMENT,
        // A slow recall, desk time or reminder-list turn says a short line (#9784).
        crate::second_provider::RECALL_LINE_ENVIRONMENT,
        // A plain due reminder said as a fixed line (#9784).
        crate::second_provider::REMINDER_SAID_FIXED_ENVIRONMENT,
        crate::second_provider::SPEECH_TAGS_ENVIRONMENT,
        // A light or volume turn answered with the call's own line (#2877).
        crate::second_provider::SHORT_DONE_ENVIRONMENT,
        // An empty answer to a line said by name asked again (#3704).
        crate::second_provider::NO_WORDS_AGAIN_ENVIRONMENT,
        // A wordless cut-in that ended the answer asks a short question.
        crate::cut_in_wordless::ENVIRONMENT,
        // Or, in a busy room or soon after another, picks the answer up again.
        crate::cut_in_wordless::RESUMES_ENVIRONMENT,
        // A cut-in's prompt journaled, a debug switch (#6218).
        crate::cut_in_prompt_log::ENVIRONMENT,
        // An empty answer to the lamp's own question asked again (Queue #4710).
        crate::second_provider::ANSWER_ASK_AGAIN_ENVIRONMENT,
        // An ask cut by a line let out that only declines is answered (#5961).
        crate::second_provider::CUT_ASK_ANSWERED_ENVIRONMENT,
        // An ask left on its holding line is not told to later turns.
        crate::second_provider::LATE_ANSWER_LET_GO_ENVIRONMENT,
        crate::second_provider::NAMED_ALWAYS_ENVIRONMENT,
        crate::remember::HITS_ENVIRONMENT,
        // A don't-know about the person recalls their kept things first (C57).
        crate::dont_know::ENVIRONMENT,
        // A don't-know the hits miss runs the recall tool's recall (#9390).
        crate::dont_know::RECALL_TOOL_ENVIRONMENT,
        // That recall's bound, a number of ms or `hits` the worker reads.
        crate::dont_know::WITHIN_MS_ENVIRONMENT,
        // A keep the round after it doubts is taken back for their yes (C37).
        crate::remember::doubted::UNDOES_ENVIRONMENT,
        // A keep with a near spelling of a heard word asks first (C37).
        crate::remember::heard::NEAR_ENVIRONMENT,
        // An unsure line is not kept, and nothing is asked (#7739).
        crate::remember::doubted::UNSURE_ENVIRONMENT,
        // A guest's room lines are kept marked as a guest's (#8639).
        crate::remember::guest::ENVIRONMENT,
        // A remember that kept nothing gives its line back to the journal.
        crate::tools::REFUSED_KEEP_ENVIRONMENT,
        crate::second_provider::SKILL_LOOK_ENVIRONMENT,
        crate::second_provider::GOING_ON_NOT_OWN_ENVIRONMENT,
        // Untied talk keeps no conversation going (#3882).
        crate::untied_going_on::ENVIRONMENT,
        // With `held`, a grace after the lamp's answer (#5124).
        crate::untied_going_on::GRACE_ENVIRONMENT,
        // With `held`, the caller's face seen speaking (#5124).
        crate::untied_going_on::CALLER_SPEAKING_ENVIRONMENT,
        // A skill made by this worker's own chat (Fourteen's proposal on #4710),
        // the only maker since 3 Nov.
        crate::made_skill::ENVIRONMENT,
        // The walk Lamp leads by voice (#8871): its order and its try and
        // make evidence are the worker's too.
        crate::onboarding::walk_v2::ENVIRONMENT,
        // A recurring thing for the lamp to do told a skill, and listening
        // for a make's words (lamp-9adf, 17 Nov).
        crate::skill_recurring::ENVIRONMENT,
        crate::skill_named::SPEECH_ENVIRONMENT,
        crate::second_provider::net::key_terms::SKILL_ENVIRONMENT,
        // A make it didn't make handed to the lamp's agent (#6059's proposal).
        crate::make_skill_agent::ENVIRONMENT,
        // With the lamp's skill-creator guide given to that agent (13 Nov).
        crate::make_skill_agent::GUIDE_ENVIRONMENT,
        // With the make on the one run path (#7245).
        crate::make_skill_agent::ONE_PATH_ENVIRONMENT,
        // A make while another is made waits its turn (#7679).
        crate::make_queue::ENVIRONMENT,
        // Every make straight to that agent (#7245).
        crate::make_skill_local::AGENT_FIRST_ENVIRONMENT,
        // A web watch on OpenClaw made the middle form's watch (#9798).
        crate::make_skill_local::WATCH_ON_OPENCLAW_ENVIRONMENT,
        // Only a quick reaction made by DeepSeek, any other by the agent (#6811).
        crate::made_skill::REACTIONS_ENVIRONMENT,
        // An agent make past a minute runs on, told when ready (#6811).
        crate::long_make::ENVIRONMENT,
        crate::make_no_cannot::ENVIRONMENT,
        // What a skill on the lamp already does offered, not made (#7747).
        crate::make_core_offer::ENVIRONMENT,
        // A live read or a hard ask handed to the lamp's agent (17 Nov).
        crate::agent_asks::SERVICES_ENVIRONMENT,
        crate::agent_asks::HARD_ENVIRONMENT,
        crate::second_provider::BUSY_CALLED_STRICT_ENVIRONMENT,
        // A remark about the lamp held in a busy room (#4175).
        crate::remark_about_it::ENVIRONMENT,
        // An answer that may open the talk further (#5194).
        crate::opens_further::ENVIRONMENT,
        crate::second_provider::TURNED_SPEAKING_ENVIRONMENT,
        crate::second_provider::JOIN_CUT_WORDS_ENVIRONMENT,
        crate::second_provider::JOIN_SAME_VOICE_ENVIRONMENT,
        crate::second_provider::CARRY_LONG_ENVIRONMENT,
        // Read by the second worker, which tells the coordinator (#3026).
        crate::unfinished_words::ENVIRONMENT,
        // Read by the second route's same-voice check (#2602).
        crate::same_voice::CALLER_ONLY_ENVIRONMENT,
        crate::second_provider::BUSY_ENDS_SOONER_ENVIRONMENT,
        crate::second_provider::SAME_SPEAKER_CARRIES_ENVIRONMENT,
        crate::second_provider::TURNED_FACE_SPEAKS_ENVIRONMENT,
        crate::second_provider::TWO_FACES_HELD_ENVIRONMENT,
        crate::second_provider::PERSON_SCOPE_SEEN_ENVIRONMENT,
        crate::second_provider::CONVERSATION_CARRIES_ENVIRONMENT,
        // A skill's yes carried from its say-back's end (#7148).
        crate::second_provider::SKILL_YES_CARRY_ENVIRONMENT,
        // The face last named, the same track alone in view, carries (C63(b)).
        crate::second_provider::CONVERSATION_CARRIES_OWN_TRACK_ENVIRONMENT,
        crate::second_provider::CONVERSATION_CARRIED_SAVES_ENVIRONMENT,
        // A carried line read and kept as its person's (9 Nov, #5842).
        crate::second_provider::CONVERSATION_CARRIED_MEMORY_ENVIRONMENT,
        // A 0-word line answering words seen said, in their scope (S1, 10 Nov).
        crate::second_provider::HELD_WORDS_SEEN_ENVIRONMENT,
        crate::second_provider::CONVERSATION_CARRIES_PAST_SILENT_ENVIRONMENT,
        crate::second_provider::CONVERSATION_ROOM_LINES_TOLD_ENVIRONMENT,
        crate::second_provider::CONVERSATION_LAMP_LINES_TOLD_ENVIRONMENT,
        crate::second_provider::CARRIED_LINES_KEEP_TALK_ENVIRONMENT,
        // An earlier turn's calls told with its words (lamp build 9699).
        crate::second_provider::HISTORY_KEEPS_CALLS_ENVIRONMENT,
        // The exchanges a stored running note holds told in it alone (#6218).
        crate::second_provider::HISTORY_AFTER_NOTE_ENVIRONMENT,
        // A recent exchange told once, as history, not again (#6218).
        crate::second_provider::HISTORY_SAID_ONCE_ENVIRONMENT,
        // What a forget removes reaches the account's history (#7771).
        crate::history_forget::ENVIRONMENT,
        crate::second_provider::PERSON_SCOPE_ONE_FACE_ENVIRONMENT,
        // A one-face line read as its person's, forgets refused (#5522).
        crate::second_provider::PERSON_SCOPE_ONE_FACE_READS_ENVIRONMENT,
        // A narrowed line named for its reply by the one-face count (5 Nov).
        crate::second_provider::NAME_ONE_FACE_ENVIRONMENT,
        // A quiet keep theirs on their one face in view, no mouth (17 Nov).
        crate::keep_quietly::ONE_FACE_ENVIRONMENT,
        // A one-face forget or correction runs on the yes, no mouth (#8570).
        crate::second_provider::ONE_FACE_FORGETS_ON_YES_ENVIRONMENT,
        // A one-face line's reminder reads are its person's (lamp-29e7).
        crate::tools::schedule_whose::ONE_FACE_ENVIRONMENT,
        // Read by the second worker for the reply's owner-by-default (#3884).
        crate::person::BY_DEFAULT_ENVIRONMENT,
        crate::remember::FORGET_ASKED_ENVIRONMENT,
        crate::second_provider::WRITTEN_WAIT_ENVIRONMENT,
        crate::second_provider::CUE_AFTER_ENVIRONMENT,
        crate::second_provider::LOOK_NOTE_ENVIRONMENT,
        crate::second_provider::LOOK_WALK_ENVIRONMENT,
        // A look is told what was asked and told of it, and kept with its
        // question in the asker's scope.
        crate::look_told::TOLD_ENVIRONMENT,
        crate::look_told::KEPT_ENVIRONMENT,
        crate::look_told::ABOUT_ENVIRONMENT,
        // Nothing after "Let me look." is said before the picture.
        crate::look_first::ENVIRONMENT,
        crate::second_provider::NOT_FOR_ME_WORDS_ENVIRONMENT,
        // A line the model declines says nothing and carries no
        // conversation (#3945).
        crate::second_provider::DECLINE_SILENT_ENVIRONMENT,
        // Inside a live back-and-forth the doubt goes to the person (#7332).
        crate::second_provider::BUSY_FOLLOW_UP_RENEWS_ENVIRONMENT,
        crate::second_provider::BUSY_NO_FACE_RENEWS_ENVIRONMENT,
        // With no face seen, the caller's follow-up only in their own voice.
        crate::second_provider::NO_FACE_FOLLOW_UP_BY_VOICE_ENVIRONMENT,
        // Held desk talk makes a busy room (#7332).
        crate::second_provider::ROOM_HELD_TALK_ENVIRONMENT,
        crate::speaking_faces::ENVIRONMENT,
        crate::speaking_faces::EYES_ENVIRONMENT,
        crate::speaking_faces::READ_LOOKS_ENVIRONMENT,
        crate::said_to_me::ENVIRONMENT,
        crate::said_to_me::NAME_IN_LINE_ENVIRONMENT,
        // Only the first quick reply to the lamp's question skips its look (#8395).
        crate::said_to_me::ASKED_LOOKS,
        // In a conversation no camera sign holds a line alone (the product
        // owner's rules, 25 Nov 2026).
        crate::said_to_me::FOLLOW_UPS,
        // Only after the lamp's answer: a line over it has no print.
        crate::said_to_me::FOLLOW_UPS_AFTER_THE_ANSWER,
        crate::agent_tasks::NAMED_ASK_ENVIRONMENT,
        // New work asked right after the lamp's news is handed over (#8701).
        crate::agent_tasks::AFTER_NEWS_ENVIRONMENT,
        // Work behind earlier work said so at its hand-over, and a repeat
        // of it joined, never queued twice (#8966).
        crate::agent_tasks::BEHIND_ENVIRONMENT,
        // A line asking to remember the person's face, with their name,
        // calls remember_my_face (the owner's try on lamp-4ace, 23 Oct).
        crate::known_faces::ASKED_ENVIRONMENT,
        // A refused face request is told the face record as it stands, and a
        // held face forget lasts through a spelling question (#5141).
        crate::known_faces::RECORD_TOLD_ENVIRONMENT,
        // A known face giving another name calls remember_my_face, which
        // asks before renaming (#5485).
        crate::known_faces::RENAME_ASKED_ENVIRONMENT,
        // A face rename's yes judged by its guards, and held for (#5485).
        crate::known_faces::RENAME_YES_ENVIRONMENT,
        // The owner's name kept on the paths that lost it on lamp-74ff (#7331).
        crate::known_faces::NAME_LEARN_FIX_ENVIRONMENT,
        // A new face past setup kept with nothing asked (the first builder 18:50).
        crate::known_faces::FACE_NO_ASK_ENVIRONMENT,
        // A new face's save past the face question on a known file kept
        // only for a face the eyes know (#7704).
        crate::known_faces::FACE_SAVE_KNOWN_ONLY_ENVIRONMENT,
        // A question whether the lamp knows them is no face save (lamp-74ff, 19 Nov).
        crate::known_faces::FACE_QUESTION_NOT_ASK_ENVIRONMENT,
        // Whether the eyes mark a name held, not matched (#7933's mark).
        crate::known_faces::FACE_STICKY_ENVIRONMENT,
        // The model's decline of the walk's name ask (#7876).
        crate::onboarding::learn_later::ENVIRONMENT,
        // The owner's face linked to the typed name by their own words (#7501).
        crate::owner_link::ENVIRONMENT,
        // A held rename's short yes, with it (#7419).
        crate::second_provider::RENAME_SHORT_YES_ENVIRONMENT,
        crate::second_config::FLUX_ENV,
        crate::second_config::OWN_KEYS_ENV,
        // The owner's place for a question that needs one, and cleared
        // with the owner's forget everything (#4333).
        crate::owner_place::ENVIRONMENT,
        // The owner's chosen voice and character words (#5394).
        lamp_msgs::chosen_voice::ENVIRONMENT,
        // Words of self-harm answered with care and the care line (#7689).
        crate::care_line::ENVIRONMENT,
        crate::care_line::REGION_ENVIRONMENT,
        crate::care_line::FILE_ENVIRONMENT,
        crate::second_provider::net::key_terms::ENVIRONMENT,
        // Each turn told the light as `light/state` says it now (lamp-52e6,
        // 4 Nov: "what colour is the light?" guessed "White").
        crate::light_told::ENVIRONMENT,
        // A photo from the owner's app carried to their next line (#7659).
        crate::attachments::ENVIRONMENT,
        // The core loop (#9152): each line's verdict beside the policy's
        // decision on it, each turn told the room from `world/state`, and
        // goals set by voice on `goals/set`.
        crate::policy_ask::ENVIRONMENT,
        crate::world_told::ENVIRONMENT,
        crate::policy_goals::ENVIRONMENT,
    ]
    .into_iter()
    .filter(|_| role == "second")
    .filter_map(|name| var(name).map(|value| (name, value)))
    .collect()
}

// The unplug switch (#1674), passed the same narrow way: the exact `on`, to
// the ring only, which draws the asleep picture and says its receipt.
fn unplug_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "ring" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((lamp_body::unplug::ENVIRONMENT, "on"))
}

// The shutdown switch (#3697), the same narrow way: the exact `on`, to the
// ring only, which shows the warning while the primary button is held.
fn shutdown_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "ring" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((lamp_msgs::SHUTDOWN_SWITCH, "on"))
}

// The reset pinhole's short press (docs/setup.md), the same narrow way: the
// exact `on`, to the ring only, which shows its cue while the pinhole is held.
fn setup_press_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "ring" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((lamp_msgs::SETUP_PRESS_SWITCH, "on"))
}

// The night's asleep face (#3748), the same narrow way: the exact `on`, to
// the ring only, which eases its resting face into it.
fn night_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "ring" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::ring_night::ENVIRONMENT, "on"))
}

// An update on the ring (#7516), the same narrow way: the exact `on`, to
// the ring only, which shapes its resting face while a build comes.
fn ring_update_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "ring" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::ring_update::ENVIRONMENT, "on"))
}

// The same default-off walk switch reaches the ring as exact `on` only.
// A fresh or restarted physical writer then stays blank until the owner's
// first explicit hold/release handshake, before ordinary authority can paint.
fn ring_capture_barrier_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "ring" && value == Some(std::ffi::OsStr::new("on")))
        .then_some((crate::onboarding::walk_v2::ENVIRONMENT, "on"))
}

// Resting through sounds at night (#1672, #4285), the same narrow way: the
// exact `on`, to the second route only, which holds back its answer to the
// lamp's name alone while Expression says the night's sleep rests so.
fn rest_through_sounds_worker_environment(
    role: &str,
    value: Option<&std::ffi::OsStr>,
) -> Option<(&'static str, &'static str)> {
    (role == "second" && value == Some(std::ffi::OsStr::new("on"))).then_some((
        crate::second_provider::REST_THROUGH_SOUNDS_ENVIRONMENT,
        "on",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #7402: a serve whose own binary was removed under it reads
    /// `current_exe()` as `<path> (deleted)` (the same rule as lamp-update's
    /// `own.rs`) and refuses to start, naming the path; a binary that is
    /// there, or only has "deleted" elsewhere in its path, starts as before.
    #[test]
    fn a_removed_own_binary_is_read_from_its_deleted_suffix_and_refused() {
        let gone = Path::new("/opt/lampos/builds/abc/lamp-voice (deleted)");
        assert_eq!(
            removed_binary(gone),
            Some(Path::new("/opt/lampos/builds/abc/lamp-voice"))
        );
        let said = refuse_removed_binary(gone).unwrap_err();
        assert_eq!(said.kind(), io::ErrorKind::NotFound);
        assert_eq!(
            said.to_string(),
            "its own binary /opt/lampos/builds/abc/lamp-voice was removed while it ran: it cannot start its workers; start lamp-voice again from an installed build"
        );
        for there in [
            "/opt/lampos/builds/abc/lamp-voice",
            "/opt/lampos/builds/(deleted)/lamp-voice",
            "/opt/lampos/builds/abc/lamp-voice (deleted) ",
        ] {
            assert_eq!(removed_binary(Path::new(there)), None, "{there}");
            refuse_removed_binary(Path::new(there)).unwrap();
        }
    }

    /// #7402: a spawn that fails names its program, keeping the error's kind.
    #[test]
    fn a_failed_spawn_names_its_program() {
        let missing = "/nonexistent/lamp-voice-7402";
        let error = spawn_named(&mut Command::new(missing)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(
            error.to_string().starts_with(&format!("spawn {missing}: ")),
            "{error}"
        );
    }

    #[test]
    fn the_audio_workers_get_the_sound_session_only_when_devices_are_named() {
        use std::ffi::OsString;
        let voice_environment = || {
            [
                ("XDG_RUNTIME_DIR", "/run/user/1000"),
                ("PULSE_SERVER", "unix:/run/user/1000/pulse/native"),
                ("PIPEWIRE_RUNTIME_DIR", "/run/user/1000"),
                ("FOO_TOKEN", "not-for-a-worker"),
                ("LAMP_BUS", "on"),
            ]
            .into_iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
        };
        for role in ["capture", "speaker"] {
            // Named devices: the three sound-session names reach the worker, nothing else of the voice's.
            let given = sound_session_worker_environment(role, true, voice_environment());
            let names: Vec<_> = given
                .iter()
                .map(|(name, _)| name.to_str().unwrap())
                .collect();
            assert_eq!(
                names,
                ["XDG_RUNTIME_DIR", "PULSE_SERVER", "PIPEWIRE_RUNTIME_DIR"],
                "{role}"
            );
            // A product unit names none: its workers stay exactly as they were.
            assert!(
                sound_session_worker_environment(role, false, voice_environment()).is_empty(),
                "{role}"
            );
        }
        // And only the two workers that open a sound device.
        for role in ["provider", "second", "controls"] {
            assert!(
                sound_session_worker_environment(role, true, voice_environment()).is_empty(),
                "{role}"
            );
        }
    }

    /// The ledger's re-fence (#5560) reaches both routes, the switch only as
    /// the exact `on`, with the delivery directory; no other worker gets
    /// either.
    #[test]
    fn the_ledger_refence_reaches_both_routes_with_its_directory_only_when_on() {
        use std::ffi::OsStr;
        let dir = Some(OsStr::new("/var/lib/lamp-voice/delivery"));
        let given = (
            "LAMP_SCHEDULE_DELIVERY_DIR",
            "/var/lib/lamp-voice/delivery".into(),
        );
        for role in ["provider", "second"] {
            assert_eq!(
                ledger_refence_worker_environment(role, Some(OsStr::new("on")), dir),
                vec![("LAMP_LEDGER_REFENCE", "on".into()), given.clone()]
            );
            for off in [None, Some("ON"), Some("1"), Some("")] {
                assert_eq!(
                    ledger_refence_worker_environment(role, off.map(OsStr::new), dir),
                    vec![given.clone()]
                );
            }
        }
        assert!(
            ledger_refence_worker_environment("capture", Some(OsStr::new("on")), dir).is_empty()
        );
    }

    /// lamp-52e6, 27 Oct 17:16:43 (#3697): Controls stopped under a running
    /// voice; the wait's new privacy worker ended at once, its sockets gone
    /// before its exit could be read, and the voice's connect found `No
    /// such file or directory` and exited 1. That ENOENT is now the
    /// worker's clean end, an unreadable switch the wait reads again; a
    /// worker still running keeps the error, and a crash stays a crash.
    #[test]
    fn a_peer_gone_at_startup_is_told_as_the_workers_own_end() {
        let gone = || io::Error::from(io::ErrorKind::NotFound);
        let ended = |command: &str| {
            let directory = SessionDirectory::create().unwrap();
            let (mut worker, peer) = Worker::command_fixture(&directory.path, "privacy", command);
            drop(peer);
            let error = worker.ended_or(gone());
            let _ = worker.shutdown();
            drop(worker);
            let _ = fs::remove_dir_all(&directory.path);
            error
        };
        let clean = ended("sleep 0.03; exit 0");
        assert!(Worker::ended_cleanly(&clean), "{clean}");
        let error = crate::service_privacy_controls::started(Err(clean))
            .err()
            .unwrap();
        assert!(crate::service_privacy::is_unavailable(&*error), "{error}");
        let crashed = ended("sleep 0.03; exit 101");
        assert!(!Worker::ended_cleanly(&crashed), "{crashed}");
        assert!(crashed.to_string().contains("worker exited"), "{crashed}");
        let running = ended("sleep 5");
        assert_eq!(running.kind(), io::ErrorKind::NotFound, "{running}");
    }

    /// #1712: the Gemini endpoint and voice go to the second route's worker
    /// only.
    #[test]
    fn the_second_routes_settings_reach_only_its_worker() {
        let var = |name: &str| {
            (name == crate::second_config::SPEECH_MODEL_ENV)
                .then(|| std::ffi::OsString::from("gemini-3.8-flash-lite-tts"))
        };
        assert_eq!(
            second_route_worker_environment("second", var),
            [(
                crate::second_config::SPEECH_MODEL_ENV,
                std::ffi::OsString::from("gemini-3.8-flash-lite-tts")
            )]
        );
        assert!(second_route_worker_environment("provider", var).is_empty());
        assert!(second_route_worker_environment("second", |_| None).is_empty());
    }

    /// #753: whether the second route listens for the names the lamp knows
    /// goes to its worker only.
    #[test]
    fn the_known_names_switch_reaches_only_the_second_route() {
        for name in [
            crate::second_provider::NAME_SECOND_SIGN_ENVIRONMENT,
            crate::second_provider::NAME_SAID_TO_A_PERSON_ENVIRONMENT,
            crate::second_provider::NAME_SIGN_TIED_ENVIRONMENT,
            crate::second_provider::NEWS_REPLY_HEEDS_HELD_ENVIRONMENT,
            crate::second_provider::NAME_FACE_OR_WORDS_ENVIRONMENT,
            crate::second_provider::NAME_HEY_ONLY_ENVIRONMENT,
            crate::second_provider::SIMPLE_CALL_ENVIRONMENT,
            crate::second_provider::HEARD_CALL_TAKES_NEXT_ENVIRONMENT,
            crate::second_provider::GOING_ON_MAY_DECLINE_ENVIRONMENT,
            crate::second_provider::GOING_ON_CUT_IN_MAY_DECLINE_ENVIRONMENT,
            crate::second_provider::GOING_ON_CARRY_MAY_DECLINE_ENVIRONMENT,
            crate::second_provider::name_rule::ENVIRONMENT,
            crate::second_provider::name_rule::BARS_ENVIRONMENT,
            crate::second_provider::name_rule::MORE_ENVIRONMENT,
            crate::second_provider::name_rule::LATE_ENVIRONMENT,
            crate::name_bright::QUIET_ENVIRONMENT,
            crate::second_provider::name_words::ENVIRONMENT,
            crate::second_provider::ONE_REPLY_WINDOW_ENVIRONMENT,
            crate::second_provider::SHORT_REPLIES_CARRY_ENVIRONMENT,
            crate::second_provider::NAME_NOT_ANOTHERS_ENVIRONMENT,
            crate::second_provider::NAME_GREETED_STAND_IN_ENVIRONMENT,
            crate::attention::MOM_NOT_THE_NAME_ENVIRONMENT,
            crate::second_provider::NAME_SURE_OVER_A_PERSON_WORD_ENVIRONMENT,
            crate::second_provider::NAME_STAYS_ENVIRONMENT,
            crate::second_provider::NAME_REPEAT_NOT_A_CALL_ENVIRONMENT,
            crate::attention::ONE_AS_LAMP_ENVIRONMENT,
            crate::second_provider::NAME_START_USUAL_ENVIRONMENT,
            crate::second_provider::WINDOW_FROM_START_ENVIRONMENT,
            crate::second_provider::net::key_terms::ENVIRONMENT,
            crate::second_config::FLUX_ENV,
            crate::second_config::OWN_KEYS_ENV,
            crate::second_provider::STEADY_FIRST_ENVIRONMENT,
            crate::second_provider::MEMORY_FIRST_ENVIRONMENT,
            crate::second_provider::net::CHAT_GZIP_ENVIRONMENT,
            crate::second_provider::QUIET_GOING_ON_SAME_ONE_ENVIRONMENT,
            crate::second_provider::FEW_TOOLS_ENVIRONMENT,
            crate::second_provider::worker::WHILE_THEY_APPLY_ENVIRONMENT,
            crate::second_provider::SAID_ONCE_ENVIRONMENT,
            crate::second_provider::SAY_WITH_CALL_ENVIRONMENT,
            lamp_actions::schedule::ASKS_HOW_LONG_SWITCH,
            crate::keep_at_once::ENVIRONMENT,
            crate::action_claim::ENVIRONMENT,
            crate::action_claim::WORDED_ENVIRONMENT,
            crate::made_not_on::ENVIRONMENT,
            crate::action_claim::DOING_ENVIRONMENT,
            crate::action_claim::SKILL_ENVIRONMENT,
            crate::remember::WHOLE_ENVIRONMENT,
            crate::action_claim::NUDGE_ENVIRONMENT,
            crate::live_fact::ENVIRONMENT,
            crate::second_provider::CHECKING_LINE_ENVIRONMENT,
            crate::second_provider::RECALL_LINE_ENVIRONMENT,
            crate::second_provider::REMINDER_SAID_FIXED_ENVIRONMENT,
            crate::second_provider::SPEECH_TAGS_ENVIRONMENT,
            crate::second_provider::SHORT_DONE_ENVIRONMENT,
            crate::second_provider::NO_WORDS_AGAIN_ENVIRONMENT,
            crate::cut_in_wordless::ENVIRONMENT,
            crate::cut_in_wordless::RESUMES_ENVIRONMENT,
            crate::cut_in_prompt_log::ENVIRONMENT,
            crate::second_provider::ANSWER_ASK_AGAIN_ENVIRONMENT,
            crate::second_provider::CUT_ASK_ANSWERED_ENVIRONMENT,
            crate::second_provider::LATE_ANSWER_LET_GO_ENVIRONMENT,
            crate::second_provider::NAMED_ALWAYS_ENVIRONMENT,
            crate::dont_know::ENVIRONMENT,
            crate::dont_know::RECALL_TOOL_ENVIRONMENT,
            crate::dont_know::WITHIN_MS_ENVIRONMENT,
            crate::remember::doubted::UNDOES_ENVIRONMENT,
            crate::remember::heard::NEAR_ENVIRONMENT,
            crate::remember::doubted::UNSURE_ENVIRONMENT,
            crate::remember::guest::ENVIRONMENT,
            crate::tools::REFUSED_KEEP_ENVIRONMENT,
            crate::second_provider::SKILL_LOOK_ENVIRONMENT,
            crate::second_provider::GOING_ON_NOT_OWN_ENVIRONMENT,
            crate::untied_going_on::ENVIRONMENT,
            crate::untied_going_on::GRACE_ENVIRONMENT,
            crate::untied_going_on::CALLER_SPEAKING_ENVIRONMENT,
            crate::made_skill::ENVIRONMENT,
            crate::onboarding::walk_v2::ENVIRONMENT,
            crate::skill_recurring::ENVIRONMENT,
            crate::skill_named::SPEECH_ENVIRONMENT,
            crate::second_provider::net::key_terms::SKILL_ENVIRONMENT,
            crate::make_skill_agent::ENVIRONMENT,
            crate::make_skill_agent::GUIDE_ENVIRONMENT,
            crate::make_skill_agent::ONE_PATH_ENVIRONMENT,
            crate::make_queue::ENVIRONMENT,
            crate::made_skill::REACTIONS_ENVIRONMENT,
            crate::long_make::ENVIRONMENT,
            crate::make_no_cannot::ENVIRONMENT,
            crate::make_core_offer::ENVIRONMENT,
            crate::agent_asks::SERVICES_ENVIRONMENT,
            crate::agent_asks::HARD_ENVIRONMENT,
            crate::second_provider::BUSY_CALLED_STRICT_ENVIRONMENT,
            crate::remark_about_it::ENVIRONMENT,
            crate::opens_further::ENVIRONMENT,
            crate::second_provider::TURNED_SPEAKING_ENVIRONMENT,
            crate::second_provider::JOIN_CUT_WORDS_ENVIRONMENT,
            crate::second_provider::JOIN_SAME_VOICE_ENVIRONMENT,
            crate::second_provider::CARRY_LONG_ENVIRONMENT,
            crate::unfinished_words::ENVIRONMENT,
            crate::same_voice::CALLER_ONLY_ENVIRONMENT,
            crate::second_provider::WRITTEN_WAIT_ENVIRONMENT,
            crate::second_provider::CUE_AFTER_ENVIRONMENT,
            crate::pause_join::ENVIRONMENT,
            crate::second_provider::OPEN_NAME_ENVIRONMENT,
            crate::second_provider::NAME_CARRIES_ENVIRONMENT,
            crate::second_provider::NAME_ALONE_LOOKS_ENVIRONMENT,
            crate::second_provider::NAME_ALONE_GREETED_ENVIRONMENT,
            crate::second_provider::CALL_WORDS_OVER_WAIT_ENVIRONMENT,
            crate::second_provider::FIRST_SECONDS_QUIET_ENVIRONMENT,
            lamp_msgs::NameHeard::NEAR_ENVIRONMENT,
            crate::second_provider::NAME_AS_A_SENTENCE_ENVIRONMENT,
            crate::second_provider::wordless_call::ENVIRONMENT,
            crate::second_provider::limit_local::ENVIRONMENT,
            crate::second_provider::OWN_ECHO_ENVIRONMENT,
            crate::remember::heard::DONE_YES_AGAIN_ENVIRONMENT,
            crate::remember::HITS_ROOM_NOT_ASKER_ENVIRONMENT,
            crate::remember::LOOKUP_DEBUG_ENVIRONMENT,
            crate::remember::LOOKUP_SALT_ENVIRONMENT,
            crate::remember::HITS_JOURNAL_ENVIRONMENT,
            crate::remember::HITS_TOLD_ENVIRONMENT,
            crate::remember::TOLD_SAID_DAY_ENVIRONMENT,
            crate::remember::TOLD_RANKED_ENVIRONMENT,
            crate::remember::TOLD_OWN_PRIVATE_ENVIRONMENT,
            crate::remember::NOTICED_IN_RANK_ENVIRONMENT,
            crate::remember::TOLD_LATER_HOLDS_ENVIRONMENT,
            crate::remember::HITS_WITHIN_MS_ENVIRONMENT,
            crate::remember::HITS_MEANING_ENVIRONMENT,
            crate::remember::HITS_MEANING_MS_ENVIRONMENT,
            crate::remember::TOLD_MEANING_ENVIRONMENT,
            crate::remember::RECALL_STEM_ENVIRONMENT,
            crate::remember::sole_owner::ENVIRONMENT,
            crate::remember::LOOKUP_FOCUS_ENVIRONMENT,
            crate::remember::EXCHANGE_WAIT_ENVIRONMENT,
            crate::remember::RENEW_BEFORE_BOUND_ENVIRONMENT,
            crate::remember::unplaced_no_ask::ENVIRONMENT,
            crate::remember::OVERALL_SPAN_ENVIRONMENT,
            crate::remember::HITS_PLACES_20_ENVIRONMENT,
            crate::remember::ABOUT_ME_TOLD_ENVIRONMENT,
            crate::remember::ABOUT_ME_NARROW_ENVIRONMENT,
            crate::second_provider::OWN_ECHO_CUT_END_ENVIRONMENT,
            crate::remember::heard::DONE_IN_PLACE_ENVIRONMENT,
            crate::second_provider::FACE_NAME_ENVIRONMENT,
            crate::second_provider::BUSY_ENDS_SOONER_ENVIRONMENT,
            crate::second_provider::SAME_SPEAKER_CARRIES_ENVIRONMENT,
            crate::second_provider::TURNED_FACE_SPEAKS_ENVIRONMENT,
            crate::second_provider::TWO_FACES_HELD_ENVIRONMENT,
            crate::second_provider::PERSON_SCOPE_SEEN_ENVIRONMENT,
            crate::second_provider::CONVERSATION_CARRIES_ENVIRONMENT,
            crate::second_provider::SKILL_YES_CARRY_ENVIRONMENT,
            crate::second_provider::CONVERSATION_CARRIES_OWN_TRACK_ENVIRONMENT,
            crate::second_provider::CONVERSATION_CARRIED_SAVES_ENVIRONMENT,
            crate::second_provider::CONVERSATION_CARRIED_MEMORY_ENVIRONMENT,
            crate::second_provider::HELD_WORDS_SEEN_ENVIRONMENT,
            crate::second_provider::CONVERSATION_CARRIES_PAST_SILENT_ENVIRONMENT,
            crate::second_provider::CONVERSATION_ROOM_LINES_TOLD_ENVIRONMENT,
            crate::second_provider::CONVERSATION_LAMP_LINES_TOLD_ENVIRONMENT,
            crate::second_provider::CARRIED_LINES_KEEP_TALK_ENVIRONMENT,
            crate::second_provider::HISTORY_KEEPS_CALLS_ENVIRONMENT,
            crate::second_provider::HISTORY_AFTER_NOTE_ENVIRONMENT,
            crate::second_provider::HISTORY_SAID_ONCE_ENVIRONMENT,
            crate::second_provider::PERSON_SCOPE_ONE_FACE_ENVIRONMENT,
            crate::second_provider::PERSON_SCOPE_ONE_FACE_READS_ENVIRONMENT,
            crate::second_provider::NAME_ONE_FACE_ENVIRONMENT,
            crate::keep_quietly::ONE_FACE_ENVIRONMENT,
            crate::second_provider::ONE_FACE_FORGETS_ON_YES_ENVIRONMENT,
            crate::tools::schedule_whose::ONE_FACE_ENVIRONMENT,
            crate::person::BY_DEFAULT_ENVIRONMENT,
            crate::second_provider::LOOK_NOTE_ENVIRONMENT,
            crate::second_provider::LOOK_WALK_ENVIRONMENT,
            crate::look_told::TOLD_ENVIRONMENT,
            crate::look_told::KEPT_ENVIRONMENT,
            crate::look_told::ABOUT_ENVIRONMENT,
            crate::look_first::ENVIRONMENT,
            crate::second_provider::NOT_FOR_ME_WORDS_ENVIRONMENT,
            crate::second_provider::DECLINE_SILENT_ENVIRONMENT,
            crate::second_provider::BUSY_FOLLOW_UP_RENEWS_ENVIRONMENT,
            crate::second_provider::BUSY_NO_FACE_RENEWS_ENVIRONMENT,
            crate::second_provider::NO_FACE_FOLLOW_UP_BY_VOICE_ENVIRONMENT,
            crate::second_provider::ROOM_HELD_TALK_ENVIRONMENT,
            crate::speaking_faces::ENVIRONMENT,
            crate::speaking_faces::EYES_ENVIRONMENT,
            crate::speaking_faces::READ_LOOKS_ENVIRONMENT,
            crate::said_to_me::ENVIRONMENT,
            crate::said_to_me::NAME_IN_LINE_ENVIRONMENT,
            crate::said_to_me::ASKED_LOOKS,
            crate::said_to_me::FOLLOW_UPS,
            crate::said_to_me::FOLLOW_UPS_AFTER_THE_ANSWER,
            crate::agent_tasks::NAMED_ASK_ENVIRONMENT,
            crate::agent_tasks::AFTER_NEWS_ENVIRONMENT,
            crate::agent_tasks::BEHIND_ENVIRONMENT,
            crate::known_faces::ASKED_ENVIRONMENT,
            crate::known_faces::RECORD_TOLD_ENVIRONMENT,
            crate::known_faces::RENAME_ASKED_ENVIRONMENT,
            crate::known_faces::RENAME_YES_ENVIRONMENT,
            crate::known_faces::NAME_LEARN_FIX_ENVIRONMENT,
            crate::known_faces::FACE_NO_ASK_ENVIRONMENT,
            crate::known_faces::FACE_SAVE_KNOWN_ONLY_ENVIRONMENT,
            crate::known_faces::FACE_QUESTION_NOT_ASK_ENVIRONMENT,
            crate::known_faces::FACE_STICKY_ENVIRONMENT,
            crate::onboarding::learn_later::ENVIRONMENT,
            crate::owner_link::ENVIRONMENT,
            crate::second_provider::RENAME_SHORT_YES_ENVIRONMENT,
            crate::light_told::ENVIRONMENT,
            crate::history_forget::ENVIRONMENT,
            crate::attachments::ENVIRONMENT,
            crate::policy_ask::ENVIRONMENT,
            crate::world_told::ENVIRONMENT,
            crate::policy_goals::ENVIRONMENT,
        ] {
            let var = |asked: &str| (asked == name).then(|| std::ffi::OsString::from("on"));
            assert_eq!(
                second_route_worker_environment("second", var),
                [(name, std::ffi::OsString::from("on"))]
            );
            for role in ["provider", "capture", "speaker"] {
                assert!(
                    second_route_worker_environment(role, var).is_empty(),
                    "{role}"
                );
            }
        }
    }

    /// The reviewer on #2365: with only `LAMP_TASKS_NAMED_ASK=on` set, the
    /// started second worker gets it, since `serve` reads it there; no other
    /// worker does.
    #[test]
    fn the_named_ask_switch_alone_reaches_the_started_second_worker() {
        use std::os::unix::fs::PermissionsExt;
        let home = SessionDirectory::create().unwrap();
        let script = home.path.join("worker.sh");
        std::fs::write(&script, "#!/bin/sh\n/usr/bin/env > \"$3/env-$2.txt\"\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let only = |name: &str| {
            (name == crate::agent_tasks::NAMED_ASK_ENVIRONMENT)
                .then(|| std::ffi::OsString::from("on"))
        };
        let boot = new_boot().unwrap();
        for (role, expected) in [
            ("second", true),
            ("provider", false),
            ("capture", false),
            ("speaker", false),
        ] {
            let status = status_of_fresh(&mut worker_command(
                &script,
                &home.path,
                role,
                (boot, boot),
                &[],
                only,
            ));
            assert!(status.success(), "{role}");
            let written =
                std::fs::read_to_string(home.path.join(format!("env-{role}.txt"))).unwrap();
            assert_eq!(
                written
                    .lines()
                    .any(|line| line == "LAMP_TASKS_NAMED_ASK=on"),
                expected,
                "{role}"
            );
        }
    }

    /// #2510: on lamp-06c1 `LAMP_MEMORY_REPLACES` never reached a worker,
    /// so `replaces` was never offered. Each switch below, alone, reaches a
    /// started worker of its routes and no other.
    #[test]
    fn the_memory_switches_alone_reach_the_started_routes() {
        use std::os::unix::fs::PermissionsExt;
        let home = SessionDirectory::create().unwrap();
        let script = home.path.join("worker.sh");
        std::fs::write(&script, "#!/bin/sh\n/usr/bin/env > \"$3/env-$2.txt\"\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let boot = new_boot().unwrap();
        for (name, routes) in [
            (
                crate::remember::REPLACES_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::remember::FORGET_ASKS_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::remember::dates::ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::remember::dates::TOLD_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                lamp_msgs::known::ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::same_voice::CALLER_ONLY_ENVIRONMENT,
                ["second"].as_slice(),
            ),
            (
                crate::made_skill::READS_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::made_skill::WRITES_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::skill_task_yes::ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::skill_about::ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::skill_about::PRESENT_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::made_skill::SCRIPTS_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::made_skill::AGENT_SERVICES_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::made_skill::CODE_AT_ONCE_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                lamp_services::task_no_yes::ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::upload_agent::ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::skill_task_yes::NET_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::skill_task_yes::GATEWAY_NET_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::upload_agent::SECRETS_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::made_skill::LOOSE_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::made_skill::SAID_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::made_skill::ASKS_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::made_skill::OFF_SAID_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::made_skill::UNRELATED_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::made_skill::NOTES_ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
            (
                crate::make_no_asks::ENVIRONMENT,
                ["provider", "second"].as_slice(),
            ),
        ] {
            let only = |asked: &str| (asked == name).then(|| std::ffi::OsString::from("on"));
            for role in ["second", "provider", "capture", "speaker"] {
                let status = status_of_fresh(&mut worker_command(
                    &script,
                    &home.path,
                    role,
                    (boot, boot),
                    &[],
                    only,
                ));
                assert!(status.success(), "{name} {role}");
                let written =
                    std::fs::read_to_string(home.path.join(format!("env-{role}.txt"))).unwrap();
                assert_eq!(
                    written.lines().any(|line| line == format!("{name}=on")),
                    routes.contains(&role),
                    "{name} {role}"
                );
            }
        }
    }

    /// The told file of task news goes to the provider and second workers
    /// only, and only as an absolute path (#2762).
    #[test]
    fn the_told_file_reaches_only_the_workers_that_tell_task_news() {
        let absolute = std::ffi::OsStr::new("/var/lib/lampOS/voice/tasks-told");
        for role in ["provider", "second"] {
            assert_eq!(
                tasks_told_worker_environment(role, Some(absolute)),
                Some((crate::task_news::TOLD_ENVIRONMENT, absolute.to_owned()))
            );
            assert_eq!(tasks_told_worker_environment(role, None), None);
            for unfit in ["tasks-told", "", "on"] {
                assert_eq!(
                    tasks_told_worker_environment(role, Some(std::ffi::OsStr::new(unfit))),
                    None,
                    "{unfit:?}"
                );
            }
        }
        for role in [
            "capture", "speaker", "denoise", "echo", "ring", "camera", "privacy",
        ] {
            assert_eq!(
                tasks_told_worker_environment(role, Some(absolute)),
                None,
                "{role}"
            );
        }
    }

    /// The say socket goes to the provider and second workers only, and
    /// only as an absolute path (#8510): their task tools ask the 20 s line
    /// on the coordinator's own socket.
    #[test]
    fn the_say_socket_reaches_only_the_workers_that_ask_the_waiting_line() {
        let absolute = std::ffi::OsStr::new("/run/lampOS/voice/say.sock");
        for role in ["provider", "second"] {
            assert_eq!(
                say_socket_worker_environment(role, Some(absolute)),
                Some((crate::say::SOCKET_ENVIRONMENT, absolute.to_owned()))
            );
            assert_eq!(say_socket_worker_environment(role, None), None);
            for unfit in ["say.sock", "", "on"] {
                assert_eq!(
                    say_socket_worker_environment(role, Some(std::ffi::OsStr::new(unfit))),
                    None,
                    "{unfit:?}"
                );
            }
        }
        for role in [
            "capture", "speaker", "denoise", "echo", "ring", "camera", "privacy",
        ] {
            assert_eq!(
                say_socket_worker_environment(role, Some(absolute)),
                None,
                "{role}"
            );
        }
    }

    /// The voice unit's credentials' directory goes to the second route's
    /// worker only, and only as an absolute path.
    #[test]
    fn the_units_credentials_reach_only_the_second_route() {
        let absolute = std::ffi::OsStr::new("/run/credentials/lamp-voice.service");
        assert_eq!(
            credentials_worker_environment("second", Some(absolute)),
            Some(("CREDENTIALS_DIRECTORY", absolute.to_owned()))
        );
        assert_eq!(credentials_worker_environment("second", None), None);
        assert_eq!(
            credentials_worker_environment("second", Some(std::ffi::OsStr::new("run/x"))),
            None
        );
        for role in [
            "provider", "capture", "speaker", "privacy", "ring", "camera", "unknown",
        ] {
            assert_eq!(
                credentials_worker_environment(role, Some(absolute)),
                None,
                "{role}"
            );
        }
    }

    /// #9389: a rich note's cap reaches the second route alone, only as a
    /// whole number; the worker clamps it. The Live route keeps 1,200.
    #[test]
    fn a_rich_notes_cap_reaches_the_second_route_only_as_a_number() {
        let given = |role: &str, value: &str| {
            memory_note_bytes_worker_environment(role, Some(std::ffi::OsStr::new(value)))
        };
        assert_eq!(
            given("second", "16384"),
            Some((crate::remember::NOTE_BYTES_ENVIRONMENT, "16384".into()))
        );
        assert_eq!(memory_note_bytes_worker_environment("second", None), None);
        for unfit in ["", "16 KB", "+4096", "-1", "4k"] {
            assert_eq!(given("second", unfit), None, "{unfit:?}");
        }
        for role in [
            "provider", "capture", "speaker", "ring", "camera", "privacy",
        ] {
            assert_eq!(given(role, "16384"), None, "{role}");
        }
    }

    /// #753: this home's near bar reaches the two routes' workers, which
    /// judge a call with it, and only as the exact `on`.
    #[test]
    fn the_near_bars_switch_reaches_the_two_routes_only() {
        let on = Some(std::ffi::OsStr::new("on"));
        for role in ["provider", "second"] {
            assert_eq!(
                near_calibrated_worker_environment(role, on),
                Some((crate::attention::NEAR_CALIBRATED_ENVIRONMENT, "on")),
                "{role}"
            );
        }
        for role in ["capture", "speaker"] {
            assert_eq!(near_calibrated_worker_environment(role, on), None, "{role}");
        }
        for off in [
            None,
            Some(std::ffi::OsStr::new("ON")),
            Some(std::ffi::OsStr::new("")),
        ] {
            assert_eq!(near_calibrated_worker_environment("provider", off), None);
        }
    }

    /// #7767: `LAMP_NOTICING_BY_DEFAULT` reaches the Live and second routes'
    /// workers, only as the exact `on`: their desk-noticing functions read it
    /// in their own process (lamp-06c1, 26 Nov: the second worker lacked it).
    #[test]
    fn noticing_by_default_reaches_both_voice_routes_only_as_on() {
        let boot = new_boot().unwrap();
        for role in [
            "provider", "second", "capture", "speaker", "ring", "camera", "privacy",
        ] {
            for value in ["on", "ON", "on ", "1", ""] {
                let command = worker_command(
                    Path::new("/bin/true"),
                    Path::new("/"),
                    role,
                    (boot, boot),
                    &[],
                    |name| {
                        (name == lamp_msgs::consent::NOTICING_BY_DEFAULT)
                            .then(|| std::ffi::OsString::from(value))
                    },
                );
                let given: Vec<_> = command
                    .get_envs()
                    .filter(|(key, _)| *key == lamp_msgs::consent::NOTICING_BY_DEFAULT)
                    .map(|(_, given)| given.map(|given| given.to_owned()))
                    .collect();
                let expected = if matches!(role, "provider" | "second") && value == "on" {
                    vec![Some(std::ffi::OsString::from("on"))]
                } else {
                    Vec::new()
                };
                assert_eq!(given, expected, "role {role}, value {value:?}");
            }
        }
    }

    /// #5611: the stall ride reaches the privacy worker and the second route
    /// only, and only as the exact `on`, in a real child's cleared
    /// environment.
    #[test]
    fn the_stall_ride_reaches_only_the_privacy_worker_and_the_second_route() {
        use std::ffi::OsStr;
        for role in [
            "privacy", "second", "provider", "capture", "speaker", "ring", "camera", "unknown",
        ] {
            for value in [
                None,
                Some(OsStr::new("on")),
                Some(OsStr::new("ON")),
                Some(OsStr::new("on ")),
                Some(OsStr::new("1")),
                Some(OsStr::new("")),
            ] {
                let output = Command::new("/usr/bin/env")
                    .env("LAMP_TEST_UNRELATED", "synthetic")
                    .env_clear()
                    .envs(rides_stall_worker_environment(role, value))
                    .output()
                    .unwrap();
                assert!(output.status.success());
                let expected =
                    if matches!(role, "privacy" | "second") && value == Some(OsStr::new("on")) {
                        "LAMP_PRIVACY_RIDES_STALL=on\n"
                    } else {
                        ""
                    };
                assert_eq!(
                    output.stdout,
                    expected.as_bytes(),
                    "role {role}, value {value:?}"
                );
            }
        }
    }

    /// #9142: telling a late reading reaches the privacy worker only, and
    /// only as the exact `on`, in a real child's cleared environment.
    #[test]
    fn the_late_told_switch_reaches_only_the_privacy_worker() {
        use std::ffi::OsStr;
        for role in [
            "privacy", "second", "provider", "capture", "speaker", "ring", "camera", "unknown",
        ] {
            for value in [
                None,
                Some(OsStr::new("on")),
                Some(OsStr::new("ON")),
                Some(OsStr::new("on ")),
                Some(OsStr::new("1")),
                Some(OsStr::new("")),
            ] {
                let output = Command::new("/usr/bin/env")
                    .env("LAMP_TEST_UNRELATED", "synthetic")
                    .env_clear()
                    .envs(late_told_worker_environment(role, value))
                    .output()
                    .unwrap();
                assert!(output.status.success());
                let expected = if role == "privacy" && value == Some(OsStr::new("on")) {
                    "LAMP_PRIVACY_LATE_TOLD=on\n"
                } else {
                    ""
                };
                assert_eq!(
                    output.stdout,
                    expected.as_bytes(),
                    "role {role}, value {value:?}"
                );
            }
        }
    }

    #[test]
    fn ring_capture_barrier_passes_only_exact_on_to_the_actual_worker_command() {
        use std::{ffi::OsString, os::unix::ffi::OsStringExt};

        let boot = new_boot().unwrap();
        let name = crate::onboarding::walk_v2::ENVIRONMENT;
        for value in [
            None,
            Some(OsString::from("on")),
            Some(OsString::from("off")),
            Some(OsString::from("ON")),
            Some(OsString::from("true")),
            Some(OsString::from("1")),
            Some(OsString::from("on ")),
            Some(OsString::from("")),
            Some(OsString::from_vec(vec![0xff])),
        ] {
            let expected = (value.as_deref() == Some(std::ffi::OsStr::new("on")))
                .then_some(std::ffi::OsStr::new("on"));
            let command = worker_command(
                Path::new("/bin/true"),
                Path::new("/run/lampos-voice"),
                "ring",
                (boot, boot),
                &[],
                |asked| (asked == name).then(|| value.clone()).flatten(),
            );
            let got = command
                .get_envs()
                .find(|(key, _)| *key == name)
                .and_then(|(_, value)| value);
            assert_eq!(got, expected);
            for role in [
                "provider", "second", "capture", "speaker", "denoise", "echo", "camera", "privacy",
                "unknown",
            ] {
                // Existing provider/second propagation is independently
                // unchanged; this new helper grants no additional role.
                assert_eq!(
                    ring_capture_barrier_worker_environment(role, value.as_deref()),
                    None
                );
            }
        }
    }

    #[test]
    fn cleared_worker_environment_passes_only_the_exact_voice_route_opt_in() {
        use std::{ffi::OsString, os::unix::ffi::OsStringExt};

        let values = [
            None,
            Some(OsString::from("on")),
            Some(OsString::from("ON")),
            Some(OsString::from("true")),
            Some(OsString::from("1")),
            Some(OsString::from("off")),
            Some(OsString::from("")),
            Some(OsString::from("on ")),
            Some(OsString::from_vec(vec![0xff])),
        ];
        for role in [
            "provider", "second", "capture", "speaker", "denoise", "echo", "unknown",
        ] {
            for value in &values {
                for (pass, name, roles) in [
                    (
                        memory_days_worker_environment as fn(_, _) -> _,
                        "LAMP_MEMORY_DAYS",
                        ["provider", "second"].as_slice(),
                    ),
                    // Each worker's own scheduling reaches every listed
                    // worker, and no other (#1608).
                    (
                        scheduling_worker_environment,
                        "LAMP_WORKER_SCHEDULING",
                        ["provider", "second", "capture", "speaker"].as_slice(),
                    ),
                    // A made skill's reads reach both routes (#5303).
                    (
                        skill_reads_worker_environment,
                        "LAMP_SKILL_READS",
                        ["provider", "second"].as_slice(),
                    ),
                    // The second route's scoped context reaches it alone.
                    (
                        second_scoped_context_worker_environment,
                        "LAMP_SECOND_SCOPED_CONTEXT",
                        ["second"].as_slice(),
                    ),
                    // Resting through sounds at night reaches the second
                    // route alone (#4285).
                    (
                        rest_through_sounds_worker_environment,
                        "LAMP_REST_THROUGH_SOUNDS",
                        ["second"].as_slice(),
                    ),
                    // Rules reach both routes too (twelve-P2).
                    (
                        memory_rules_worker_environment,
                        "LAMP_MEMORY_RULES",
                        ["provider", "second"].as_slice(),
                    ),
                    // The open threads (#1693 (3)) reach both routes, as the
                    // Days store does (twelve-P2).
                    (
                        memory_threads_worker_environment,
                        "LAMP_MEMORY_THREADS",
                        ["provider", "second"].as_slice(),
                    ),
                    // The dated events (#1693) reach both routes too.
                    (
                        memory_events_worker_environment,
                        "LAMP_MEMORY_EVENTS",
                        ["provider", "second"].as_slice(),
                    ),
                    // So does forgetting everything (#1693).
                    (
                        memory_forget_all_worker_environment,
                        "LAMP_MEMORY_FORGET_ALL",
                        ["provider", "second"].as_slice(),
                    ),
                    // So does recall's second version (#2176).
                    (
                        memory_recall_v2_worker_environment,
                        "LAMP_MEMORY_RECALL_V2",
                        ["provider", "second"].as_slice(),
                    ),
                    // And the Tiers-ideas fields (3 Nov plan).
                    (
                        memory_newer_first_worker_environment,
                        "LAMP_MEMORY_NEWER_FIRST",
                        ["provider", "second"].as_slice(),
                    ),
                    (
                        memory_strength_worker_environment,
                        "LAMP_MEMORY_STRENGTH",
                        ["provider", "second"].as_slice(),
                    ),
                    // Meaning search (#9388).
                    (
                        memory_semantic_worker_environment,
                        "LAMP_MEMORY_SEMANTIC",
                        ["provider", "second"].as_slice(),
                    ),
                    // Recall fused in the memory (#9681).
                    (
                        memory_recall_fused_worker_environment,
                        "LAMP_MEMORY_RECALL_FUSED",
                        ["provider", "second"].as_slice(),
                    ),
                    (
                        memory_day_lines_no_word_worker_environment,
                        "LAMP_MEMORY_DAY_LINES_NO_WORD",
                        ["provider", "second"].as_slice(),
                    ),
                    (
                        memory_profile_worker_environment,
                        "LAMP_MEMORY_PROFILE",
                        ["provider", "second"].as_slice(),
                    ),
                    // A rich session note (#9389): both routes.
                    (
                        memory_note_rich_worker_environment,
                        "LAMP_MEMORY_NOTE_RICH",
                        ["provider", "second"].as_slice(),
                    ),
                    // A person's habits in their note (#9425): both routes.
                    (
                        memory_note_habits_worker_environment,
                        "LAMP_MEMORY_NOTE_HABITS",
                        ["provider", "second"].as_slice(),
                    ),
                    // Its nightly summary (#9395): both routes.
                    (
                        memory_note_nightly_summary_worker_environment,
                        "LAMP_MEMORY_NOTE_NIGHTLY_SUMMARY",
                        ["provider", "second"].as_slice(),
                    ),
                    // A person's role: the second route alone.
                    (
                        memory_role_worker_environment,
                        "LAMP_MEMORY_ROLE",
                        ["second"].as_slice(),
                    ),
                    // Service records: the second route alone.
                    (
                        service_records_worker_environment,
                        "LAMP_SERVICE_RECORDS",
                        ["second"].as_slice(),
                    ),
                    // Told them: the second route alone too.
                    (
                        service_records_told_worker_environment,
                        "LAMP_SERVICE_RECORDS_TOLD",
                        ["second"].as_slice(),
                    ),
                    // Service contacts: the second route alone.
                    (
                        service_contacts_worker_environment,
                        "LAMP_SERVICE_CONTACTS",
                        ["second"].as_slice(),
                    ),
                    // Redo from a record: the second route alone.
                    (
                        service_redo_worker_environment,
                        "LAMP_SERVICE_REDO",
                        ["second"].as_slice(),
                    ),
                    // Harness task rows: the second route alone.
                    (
                        service_records_tasks_worker_environment,
                        "LAMP_SERVICE_RECORDS_TASKS",
                        ["second"].as_slice(),
                    ),
                    // Reminder rows: the second route alone.
                    (
                        service_records_reminders_worker_environment,
                        "LAMP_SERVICE_RECORDS_REMINDERS",
                        ["second"].as_slice(),
                    ),
                    // Linked records told: the second route alone.
                    (
                        service_records_linked_told_worker_environment,
                        "LAMP_SERVICE_RECORDS_LINKED_TOLD",
                        ["second"].as_slice(),
                    ),
                    // A record's source fetched: the second route alone.
                    (
                        service_records_source_worker_environment,
                        "LAMP_SERVICE_RECORDS_SOURCE",
                        ["second"].as_slice(),
                    ),
                    // Agent rows: the second route alone.
                    (
                        service_records_agent_worker_environment,
                        "LAMP_SERVICE_RECORDS_AGENT",
                        ["second"].as_slice(),
                    ),
                    // A computer's daily notes count: the second route alone.
                    (
                        service_records_sdk_worker_environment,
                        "LAMP_SERVICE_RECORDS_SDK",
                        ["second"].as_slice(),
                    ),
                    // A read's event ids kept: the second route alone.
                    (
                        service_read_ids_worker_environment,
                        "LAMP_SERVICE_READ_IDS_KEPT",
                        ["second"].as_slice(),
                    ),
                    // So does keeping a fact as heard (#2176).
                    (
                        memory_keep_heard_worker_environment,
                        "LAMP_MEMORY_KEEP_HEARD",
                        ["provider", "second"].as_slice(),
                    ),
                    // And #8570 S8's number fold and recall fit.
                    (
                        memory_numbers_recall_fit_worker_environment,
                        "LAMP_MEMORY_NUMBERS_RECALL_FIT",
                        ["provider", "second"].as_slice(),
                    ),
                    // Plain facts kept quietly: the second route alone.
                    (
                        keep_quietly_worker_environment,
                        "LAMP_KEEP_QUIETLY",
                        ["second"].as_slice(),
                    ),
                    // An app's live context lines: the second route alone.
                    (
                        app_memory_worker_environment,
                        "LAMP_APP_MEMORY",
                        ["second"].as_slice(),
                    ),
                    // A remember of what is kept already (#2176).
                    (
                        memory_remember_once_worker_environment,
                        "LAMP_MEMORY_REMEMBER_ONCE",
                        ["provider", "second"].as_slice(),
                    ),
                    // A correction replacing a kept thing (#2510).
                    (
                        memory_replaces_worker_environment,
                        "LAMP_MEMORY_REPLACES",
                        ["provider", "second"].as_slice(),
                    ),
                    // A forget that found nothing asks about a near kept thing.
                    (
                        memory_forget_asks_worker_environment,
                        "LAMP_MEMORY_FORGET_ASKS",
                        ["provider", "second"].as_slice(),
                    ),
                    // Memory keyed on the eyes' stable id (#2176).
                    (
                        memory_stable_id_worker_environment,
                        "LAMP_MEMORY_STABLE_ID",
                        ["provider", "second"].as_slice(),
                    ),
                    // The room's early words, the Live route alone (#2176).
                    (
                        memory_early_words_worker_environment,
                        "LAMP_MEMORY_EARLY_WORDS",
                        ["provider"].as_slice(),
                    ),
                    // The caller's own early lines, the second route alone (#2176).
                    (
                        memory_follows_face_worker_environment,
                        "LAMP_MEMORY_FOLLOWS_FACE",
                        ["second"].as_slice(),
                    ),
                    // And forgetting by what it is about (#2176).
                    (
                        memory_forget_about_worker_environment,
                        "LAMP_MEMORY_FORGET_ABOUT",
                        ["provider", "second"].as_slice(),
                    ),
                    // And "forget that" right after a keep (C88).
                    (
                        memory_forget_just_kept_worker_environment,
                        "LAMP_MEMORY_FORGET_JUST_KEPT",
                        ["provider", "second"].as_slice(),
                    ),
                    // And a forget of a keep refused earlier (#9695).
                    (
                        memory_forget_never_kept_worker_environment,
                        "LAMP_MEMORY_FORGET_NEVER_KEPT",
                        ["provider", "second"].as_slice(),
                    ),
                    // The room's kept things as someone's (#2176): both routes.
                    (
                        memory_room_not_asker_worker_environment,
                        "LAMP_MEMORY_ROOM_NOT_ASKER",
                        ["provider", "second"].as_slice(),
                    ),
                    // Nothing about a person kept while nobody is known: both.
                    (
                        memory_personal_needs_face_worker_environment,
                        "LAMP_MEMORY_PERSONAL_NEEDS_FACE",
                        ["provider", "second"].as_slice(),
                    ),
                    // The room's lines about a person after a forget of
                    // everything (#2849): both routes.
                    (
                        memory_room_after_forget_worker_environment,
                        "LAMP_MEMORY_ROOM_AFTER_FORGET",
                        ["provider", "second"].as_slice(),
                    ),
                    // An exchange linked to what its turn used (#2176): both.
                    (
                        memory_link_used_worker_environment,
                        "LAMP_MEMORY_LINK_USED",
                        ["provider", "second"].as_slice(),
                    ),
                    // Who said a room line, the second route alone (#2849).
                    (
                        memory_room_speaker_worker_environment,
                        "LAMP_MEMORY_ROOM_SPEAKER",
                        ["second"].as_slice(),
                    ),
                    // A plain ask to keep something calls remember: the
                    // second route alone.
                    (
                        memory_keep_asked_worker_environment,
                        "LAMP_MEMORY_KEEP_ASKED",
                        ["second"].as_slice(),
                    ),
                    // A plain ask for a timer or a reminder calls the
                    // schedule: the second route alone.
                    (
                        schedule_asked_worker_environment,
                        "LAMP_SCHEDULE_ASKED",
                        ["second"].as_slice(),
                    ),
                    // A plain question about the person's reminders calls
                    // list_reminders: the second route alone.
                    (
                        reminders_asked_worker_environment,
                        "LAMP_REMINDERS_ASKED",
                        ["second"].as_slice(),
                    ),
                    // A plain ask for a light scene or a light show calls
                    // its skill: the second route alone.
                    (
                        skill_asked_worker_environment,
                        "LAMP_SKILL_ASKED",
                        ["second"].as_slice(),
                    ),
                    // A plain ask for a skill by its name calls it in code:
                    // the second route alone.
                    (
                        skill_named_worker_environment,
                        "LAMP_SKILL_NAMED",
                        ["second"].as_slice(),
                    ),
                    // Its owner's spoken ask of a named skill kept: the
                    // second route alone (#7180).
                    (
                        told_when_asked_worker_environment,
                        "LAMP_TOLD_WHEN_ASKED",
                        ["second"].as_slice(),
                    ),
                    // A line naming an agent for the work handed to it in
                    // code: the second route alone (#7269).
                    (
                        named_agent_takes_line_worker_environment,
                        "LAMP_NAMED_AGENT_TAKES_LINE",
                        ["second"].as_slice(),
                    ),
                    // The last hour of what the lamp did, kept: the second
                    // route alone (#7757).
                    (
                        did_keep_worker_environment,
                        "LAMP_DID_KEEP",
                        ["second"].as_slice(),
                    ),
                    // Each kept turn sent to the account's history: the
                    // second route alone (#7771).
                    (
                        history_send_worker_environment,
                        "LAMP_HISTORY_SEND",
                        ["second"].as_slice(),
                    ),
                    // The ring's own faces told on lamp/did: the ring and
                    // privacy workers (#7757).
                    (
                        did_ring_worker_environment,
                        "LAMP_DID_RING",
                        ["ring", "privacy"].as_slice(),
                    ),
                    // A final line that is a running app's trigger told to
                    // it: the second route alone (#7415 piece 6).
                    (
                        app_triggers_worker_environment,
                        "LAMP_APP_TRIGGERS",
                        ["second"].as_slice(),
                    ),
                    // A running app's tools offered to the model: the
                    // second route alone (#8406).
                    (
                        app_tools_worker_environment,
                        "LAMP_APP_TOOLS",
                        ["second"].as_slice(),
                    ),
                    // The installed apps' help offered as app_help: the
                    // second route alone (#7415).
                    (
                        app_help_worker_environment,
                        "LAMP_APP_HELP",
                        ["second"].as_slice(),
                    ),
                    // The installed apps by name and what each does: the
                    // second route alone (the owner's ask of 30 Nov).
                    (
                        app_known_worker_environment,
                        "LAMP_APP_KNOWN",
                        ["second"].as_slice(),
                    ),
                    // The failed calls of a turn, for its record (#8726): the
                    // second route alone.
                    (
                        doctor_turns_worker_environment,
                        "LAMP_DOCTOR_TURNS",
                        ["second"].as_slice(),
                    ),
                    // A plain ask to make a skill calls make_skill: the
                    // second route alone (#6835).
                    (
                        make_skill_asked_worker_environment,
                        "LAMP_MAKE_SKILL_ASKED",
                        ["second"].as_slice(),
                    ),
                    // The observation pass, the route with a model (#1693 (2)).
                    (
                        memory_observe_worker_environment,
                        "LAMP_MEMORY_OBSERVE",
                        ["second"].as_slice(),
                    ),
                    // Each fold of the running summary observed too (#9399).
                    (
                        memory_observe_folds_worker_environment,
                        "LAMP_MEMORY_OBSERVE_FOLDS",
                        ["second"].as_slice(),
                    ),
                    // The conversation's running summary, the route with a
                    // model (#1693's long-conversation plan, step 3).
                    (
                        conversation_summary_worker_environment,
                        "LAMP_CONVERSATION_SUMMARY",
                        ["second"].as_slice(),
                    ),
                    // The note asked again after a quiet, the second route's
                    // (#1693 (1)).
                    (
                        memory_reopen_quiet_worker_environment,
                        "LAMP_MEMORY_REOPEN_QUIET",
                        ["second"].as_slice(),
                    ),
                    // The clock's switch, the two that tell the time.
                    (
                        kernel_clock_worker_environment,
                        "LAMP_KERNEL_CLOCK",
                        ["provider", "second"].as_slice(),
                    ),
                    // The echo evidence's skip, the capture worker's.
                    (
                        quiet_evidence_worker_environment,
                        "LAMP_QUIET_EVIDENCE",
                        ["capture"].as_slice(),
                    ),
                    // The capture loop's wait, the capture worker's.
                    (
                        capture_wait_worker_environment,
                        "LAMP_CAPTURE_WAIT",
                        ["capture"].as_slice(),
                    ),
                    // A reopen's wait for the clock, the capture worker's.
                    (
                        unstarted_frame_drop_worker_environment,
                        "LAMP_VOICE_UNSTARTED_FRAME_DROP",
                        ["capture"].as_slice(),
                    ),
                    // A stall after a cut keeps the voice (#9069), the
                    // capture and speaker workers'.
                    (
                        stall_keeps_voice_worker_environment,
                        "LAMP_VOICE_STALL_KEEPS_VOICE",
                        ["capture", "speaker"].as_slice(),
                    ),
                    // The per-stage line, the capture worker's.
                    (
                        capture_stages_worker_environment,
                        "LAMP_CAPTURE_STAGES",
                        ["capture"].as_slice(),
                    ),
                ] {
                    // Observe an actual child's environment without changing this
                    // test process's environment or exposing any inherited values.
                    let output = Command::new("/usr/bin/env")
                        .env("LAMP_TEST_UNRELATED", "synthetic")
                        .env_clear()
                        .envs(pass(role, value.as_deref()))
                        .output()
                        .unwrap();
                    assert!(output.status.success());
                    let expected = if roles.contains(&role)
                        && value.as_deref() == Some(std::ffi::OsStr::new("on"))
                    {
                        format!("{name}=on\n")
                    } else {
                        String::new()
                    };
                    assert_eq!(
                        output.stdout,
                        expected.as_bytes(),
                        "role {role}, value {value:?}"
                    );
                }
            }
        }
    }

    /// The bus folder reaches the capture and the speaker worker only, and only as an absolute path.
    #[test]
    fn the_bus_root_reaches_capture_and_speaker_only_as_an_absolute_path() {
        use std::ffi::OsString;
        for role in BUS_ROOT_ROLES {
            for (value, passes) in [
                (Some("/x/bus"), true),
                (Some("x/bus"), false),
                (Some(""), false),
                (None, false),
            ] {
                let got = bus_root_worker_environment(role, value.map(OsString::from));
                let expected = (passes && matches!(role, "capture" | "speaker"))
                    .then(|| ("LAMP_BUS_ROOT", OsString::from("/x/bus")));
                assert_eq!(got, expected, "role {role}, value {value:?}");
            }
        }
    }

    /// Started through `worker_command`, the capture and the speaker worker have
    /// `LAMP_BUS_ROOT` and no other worker does.
    #[test]
    fn the_bus_root_is_in_the_started_capture_and_speaker_workers_environment_alone() {
        use std::os::unix::fs::PermissionsExt;
        let home = SessionDirectory::create().unwrap();
        let script = home.path.join("worker.sh");
        std::fs::write(&script, "#!/bin/sh\n/usr/bin/env > \"$3/env-$2.txt\"\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let only =
            |name: &str| (name == "LAMP_BUS_ROOT").then(|| std::ffi::OsString::from("/x/bus"));
        let boot = new_boot().unwrap();
        for role in BUS_ROOT_ROLES {
            let status = status_of_fresh(&mut worker_command(
                &script,
                &home.path,
                role,
                (boot, boot),
                &[],
                only,
            ));
            assert!(status.success(), "{role}");
            let written =
                std::fs::read_to_string(home.path.join(format!("env-{role}.txt"))).unwrap();
            assert_eq!(
                written.lines().any(|line| line == "LAMP_BUS_ROOT=/x/bus"),
                matches!(role, "capture" | "speaker"),
                "{role}"
            );
        }
    }

    const BUS_ROOT_ROLES: [&str; 10] = [
        "capture", "provider", "second", "speaker", "ring", "camera", "denoise", "echo", "privacy",
        "unknown",
    ];

    /// The detector's input (#828) goes to the capture worker only, and only
    /// as one of its two exact values.
    #[test]
    fn the_detector_input_reaches_capture_only_as_an_exact_value() {
        for role in ["capture", "provider", "second", "speaker", "ring", "camera"] {
            for (value, passed) in [
                ("linear", Some("linear")),
                ("linear-gated", Some("linear-gated")),
                ("on", None),
                ("Linear", None),
                ("linear-gated ", None),
            ] {
                let got = vad_input_worker_environment(role, Some(std::ffi::OsStr::new(value)));
                let expected = passed
                    .filter(|_| role == "capture")
                    .map(|passed| ("LAMP_VAD_INPUT", passed));
                assert_eq!(got, expected, "role {role}, value {value:?}");
            }
            assert_eq!(vad_input_worker_environment(role, None), None);
        }
    }

    /// The typed name's file goes to the provider and second workers only,
    /// and only as an absolute path (#806, Fourth on #1323).
    #[test]
    fn the_typed_names_file_reaches_only_the_workers_that_tell_the_model() {
        let absolute = std::ffi::OsStr::new("/etc/lampOS/person/name");
        for role in ["provider", "second"] {
            assert_eq!(
                person_name_worker_environment(role, Some(absolute)),
                Some((crate::person::ENVIRONMENT, absolute.to_owned()))
            );
            assert_eq!(person_name_worker_environment(role, None), None);
            for unfit in ["person/name", "", "on"] {
                assert_eq!(
                    person_name_worker_environment(role, Some(std::ffi::OsStr::new(unfit))),
                    None,
                    "{unfit:?}"
                );
            }
        }
        for role in [
            "capture", "speaker", "denoise", "echo", "privacy", "unknown",
        ] {
            assert_eq!(
                person_name_worker_environment(role, Some(absolute)),
                None,
                "{role}"
            );
        }
    }

    /// #2602: the owner-only switch goes to the provider and second workers
    /// only, and only as `on`.
    #[test]
    fn the_owner_only_switch_reaches_only_the_workers_that_tell_the_model() {
        let on = std::ffi::OsStr::new("on");
        for role in ["provider", "second"] {
            assert_eq!(
                person_name_owner_only_worker_environment(role, Some(on)),
                Some((crate::person::OWNER_ONLY_ENVIRONMENT, "on"))
            );
            assert_eq!(person_name_owner_only_worker_environment(role, None), None);
            for unfit in ["off", "", "ON", "on "] {
                assert_eq!(
                    person_name_owner_only_worker_environment(
                        role,
                        Some(std::ffi::OsStr::new(unfit))
                    ),
                    None,
                    "{unfit:?}"
                );
            }
        }
        for role in ["capture", "speaker", "ring", "camera", "privacy"] {
            assert_eq!(
                person_name_owner_only_worker_environment(role, Some(on)),
                None,
                "{role}"
            );
        }
    }

    /// #5523: what the app linked is told by both routes' workers, so the
    /// switch goes to the provider and second workers only, and only as `on`.
    #[test]
    fn the_services_told_switch_reaches_both_routes_alone() {
        let on = std::ffi::OsStr::new("on");
        for role in ["provider", "second"] {
            assert_eq!(
                services_told_worker_environment(role, Some(on)),
                Some((crate::services_told::ENVIRONMENT, "on"))
            );
            assert_eq!(services_told_worker_environment(role, None), None);
            for unfit in ["off", "", "ON", "on "] {
                assert_eq!(
                    services_told_worker_environment(role, Some(std::ffi::OsStr::new(unfit))),
                    None,
                    "{unfit:?}"
                );
            }
        }
        for role in ["capture", "speaker", "ring", "camera", "privacy"] {
            assert_eq!(
                services_told_worker_environment(role, Some(on)),
                None,
                "{role}"
            );
        }
    }

    /// The a0ae name-forget report (2 Nov): the at-desk switch goes to the
    /// provider and second workers only, and only as `on`.
    #[test]
    fn the_at_desk_switch_reaches_only_the_workers_that_count_faces() {
        let on = std::ffi::OsStr::new("on");
        for role in ["provider", "second"] {
            assert_eq!(
                faces_at_desk_worker_environment(role, Some(on)),
                Some((crate::known_faces::AT_DESK_ENVIRONMENT, "on"))
            );
            assert_eq!(faces_at_desk_worker_environment(role, None), None);
            for unfit in ["off", "", "ON", "on "] {
                assert_eq!(
                    faces_at_desk_worker_environment(role, Some(std::ffi::OsStr::new(unfit))),
                    None,
                    "{unfit:?}"
                );
            }
        }
        for role in ["capture", "speaker", "ring", "camera", "privacy"] {
            assert_eq!(
                faces_at_desk_worker_environment(role, Some(on)),
                None,
                "{role}"
            );
        }
    }

    /// The reviewer on #1158: the switches reach a worker through the real
    /// command it is started with. A script in the worker's place writes
    /// the environment it got: the provider has the memory's two switches,
    /// the clock and the typed name's file, the second route the memory's
    /// days, the clock, the name's file (#1323) and its scoped context
    /// (#1839), both task news's told file (#2762), capture the quiet
    /// evidence switch (#1285) and the detector's input (#828), and the ring
    /// the unplug switch (#1674, the reviewer on #1699), the shutdown's
    /// (#3697) and the night's asleep face (#3748). With every other variable set to a secret,
    /// nothing else reaches any of them but the shell's own.
    #[test]
    fn a_started_worker_gets_its_roles_switches_and_nothing_else() {
        use std::os::unix::fs::PermissionsExt;
        let home = SessionDirectory::create().unwrap();
        let script = home.path.join("worker.sh");
        std::fs::write(&script, "#!/bin/sh\n/usr/bin/env > \"$3/env-$2.txt\"\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        // Every variable the voice has is set: the three switches `on`, and
        // anything else to a secret, so nothing the command reads besides
        // them can pass unseen (the reviewer on #1295).
        let on = |name: &str| {
            Some(std::ffi::OsString::from(
                if [
                    "LAMP_MEMORY_DAYS",
                    crate::rules::ENVIRONMENT,
                    crate::remember::FORGET_ALL_ENVIRONMENT,
                    crate::remember::ROOM_NOT_ASKER_ENVIRONMENT,
                    crate::remember::ROOM_AFTER_FORGET_ENVIRONMENT,
                    crate::remember::needs_face::ENVIRONMENT,
                    crate::remember::FORGET_ABOUT_ENVIRONMENT,
                    crate::remember::FORGET_JUST_KEPT_ENVIRONMENT,
                    crate::remember::never_kept::ENVIRONMENT,
                    crate::remember::JOURNAL_RESUMES_ENVIRONMENT,
                    crate::remember::LINK_USED_ENVIRONMENT,
                    crate::remember::ROOM_SPEAKER_ENVIRONMENT,
                    crate::remember::asked::ENVIRONMENT,
                    crate::tools::schedule_asked::ENVIRONMENT,
                    crate::tools::reminders_asked::ENVIRONMENT,
                    crate::tools::skill_asked::ENVIRONMENT,
                    crate::skill_named::ENVIRONMENT,
                    crate::told_when_asked::ENVIRONMENT,
                    crate::agent_tasks::NAMED_AGENT_TAKES_LINE_ENVIRONMENT,
                    crate::did_history::ENVIRONMENT,
                    crate::history_send::ENVIRONMENT,
                    crate::did_ring::ENVIRONMENT,
                    crate::app_triggers::ENVIRONMENT,
                    crate::app_tools::ENVIRONMENT,
                    crate::app_help::ENVIRONMENT,
                    crate::app_known::ENVIRONMENT,
                    crate::tools::make_skill_asked::ENVIRONMENT,
                    crate::remember::THREADS_ENVIRONMENT,
                    crate::remember::EVENTS_ENVIRONMENT,
                    crate::remember::OBSERVE_ENVIRONMENT,
                    crate::remember::OBSERVE_FOLDS_ENVIRONMENT,
                    crate::conversation_summary::ENVIRONMENT,
                    crate::second_provider::worker::REOPEN_QUIET_ENVIRONMENT,
                    crate::nightly::ENVIRONMENT,
                    crate::nightly::CHAPTERS_ENVIRONMENT,
                    crate::remember::RECALL_V2_ENVIRONMENT,
                    crate::remember::NEWER_FIRST_ENVIRONMENT,
                    crate::remember::DAY_LINES_NO_WORD_ENVIRONMENT,
                    crate::remember::STRENGTH_ENVIRONMENT,
                    crate::remember::SEMANTIC_ENVIRONMENT,
                    crate::remember::RECALL_FUSED_ENVIRONMENT,
                    crate::remember::PROFILE_ENVIRONMENT,
                    crate::remember::NOTE_RICH_ENVIRONMENT,
                    crate::remember::NOTE_HABITS_ENVIRONMENT,
                    crate::remember::NOTE_NIGHTLY_SUMMARY_ENVIRONMENT,
                    crate::remember::role::ENVIRONMENT,
                    crate::service_records::ENVIRONMENT,
                    crate::service_records::told::ENVIRONMENT,
                    crate::service_contacts::ENVIRONMENT,
                    crate::service_records::redo::ENVIRONMENT,
                    crate::service_records::task_rows::ENVIRONMENT,
                    crate::service_records::reminder_rows::ENVIRONMENT,
                    crate::service_records::source::ENVIRONMENT,
                    crate::service_records::agent_rows::ENVIRONMENT,
                    crate::service_records::sdk_counts::ENVIRONMENT,
                    crate::service_records::told::LINKED_ENVIRONMENT,
                    crate::service_read_ids::ENVIRONMENT,
                    crate::remember::heard::ENVIRONMENT,
                    crate::remember::NUMBERS_RECALL_FIT_ENVIRONMENT,
                    crate::keep_quietly::ENVIRONMENT,
                    crate::remember::REMEMBER_ONCE_ENVIRONMENT,
                    crate::remember::REPLACES_ENVIRONMENT,
                    crate::remember::FORGET_ASKS_ENVIRONMENT,
                    crate::remember::dates::ENVIRONMENT,
                    crate::remember::dates::TOLD_ENVIRONMENT,
                    lamp_msgs::known::ENVIRONMENT,
                    crate::early_words::ENVIRONMENT,
                    crate::follows_face::ENVIRONMENT,
                    crate::reminders::REFENCE_VARIABLE,
                    crate::local_time::KERNEL_CLOCK_ENVIRONMENT,
                    crate::quiet_pace::EVIDENCE_ENVIRONMENT,
                    crate::second_provider::net::key_terms::ENVIRONMENT,
                    crate::second_config::FLUX_ENV,
                    crate::light_told::ENVIRONMENT,
                    crate::policy_ask::ENVIRONMENT,
                    crate::world_told::ENVIRONMENT,
                    crate::policy_goals::ENVIRONMENT,
                    crate::history_forget::ENVIRONMENT,
                    crate::services_told::ENVIRONMENT,
                    crate::attention::NEAR_CALIBRATED_ENVIRONMENT,
                    crate::memory_scope::GAP_ENVIRONMENT,
                    crate::at_desk::ENVIRONMENT,
                    crate::at_desk::OWNER_AWAY_ENVIRONMENT,
                    crate::memory_scope::NO_FACE_HOLD_ENVIRONMENT,
                    crate::known_faces::STICKY_ENVIRONMENT,
                    crate::second_provider::worker::CARRIED_JOURNAL_ENVIRONMENT,
                    crate::second_provider::worker::SESSION_PERSON_ENVIRONMENT,
                    crate::second_provider::worker::SCOPED_CONTEXT_ENVIRONMENT,
                    lamp_body::unplug::ENVIRONMENT,
                    lamp_msgs::SHUTDOWN_SWITCH,
                    lamp_msgs::SETUP_PRESS_SWITCH,
                    crate::ring_night::ENVIRONMENT,
                    crate::ring_update::ENVIRONMENT,
                    crate::second_provider::REST_THROUGH_SOUNDS_ENVIRONMENT,
                    crate::person::OWNER_ONLY_ENVIRONMENT,
                    crate::known_faces::AT_DESK_ENVIRONMENT,
                    crate::lamp_lines_owner::ENVIRONMENT,
                    crate::attachments::ENVIRONMENT,
                ]
                .contains(&name)
                {
                    "on"
                } else if name == crate::reminders::LEDGER_VARIABLE {
                    "/var/lib/lampOS/voice/delivery"
                } else if name == crate::activity::INPUT_ENVIRONMENT {
                    "linear"
                } else if name == crate::capture_cores::ENVIRONMENT {
                    "6-7"
                } else if name == crate::remember::NOTE_BYTES_ENVIRONMENT {
                    "4096"
                } else if name == crate::remember::HITS_WITHIN_MS_ENVIRONMENT {
                    "150"
                } else if name == crate::remember::HITS_MEANING_MS_ENVIRONMENT {
                    "250"
                } else if name == crate::dont_know::WITHIN_MS_ENVIRONMENT {
                    "400"
                } else if name == crate::remember::NOTE_ABOUT_MOST_ENVIRONMENT {
                    "640"
                } else if name == crate::person::ENVIRONMENT {
                    "/etc/lampOS/person/name"
                } else if name == crate::language::FILE_ENVIRONMENT {
                    "/etc/lampOS/setup/language"
                } else if name == crate::second_provider::REGION_FILE_ENVIRONMENT {
                    "/var/lib/lampos-cloud/region"
                } else if name == crate::task_news::TOLD_ENVIRONMENT {
                    "/var/lib/lampOS/voice/tasks-told"
                } else if name == crate::second_config::CREDENTIALS_ENV {
                    "/run/credentials/lamp-voice.service"
                } else if name == crate::second_config::GEMINI_BASE_URL_ENV {
                    "https://relay.example.invalid/v1beta"
                } else if name == crate::second_config::DEEPSEEK_BASE_URL_ENV {
                    "https://relay.example.invalid/deepseek"
                } else if name == crate::second_config::SPEECH_BASE_URL_ENV
                    || name == crate::second_config::LISTENING_BASE_URL_ENV
                {
                    "https://near.example.invalid/ai"
                } else if name == lamp_msgs::own_voice::ENVIRONMENT {
                    "https://relay.example.invalid/api/v1/ai"
                } else if name == crate::second_config::LOOPBACK_SERVICES_ENV {
                    "on"
                } else if name == crate::second_config::SPEECH_MODEL_ENV {
                    "gemini-3.8-flash-lite-tts"
                } else if name == crate::second_provider::SPEECH_SOCKET_MODEL_ENVIRONMENT {
                    "eleven_flash_v2_5"
                } else if name == crate::second_config::KEY_TERMS_ENV {
                    "Hanoi"
                } else if name == crate::local_time::PLACE_ENVIRONMENT {
                    "Hanoi, Vietnam"
                } else if name == crate::second_provider::net::weather::ENVIRONMENT
                    || name == crate::second_provider::net::DOH_ENVIRONMENT
                    || name == crate::second_provider::net::weather::met::ENVIRONMENT
                    || name == crate::second_provider::NAME_SECOND_SIGN_ENVIRONMENT
                    || name == crate::second_provider::NAME_SAID_TO_A_PERSON_ENVIRONMENT
                    || name == crate::second_provider::NAME_SIGN_TIED_ENVIRONMENT
                    || name == crate::second_provider::NEWS_REPLY_HEEDS_HELD_ENVIRONMENT
                    || name == crate::second_provider::NAME_FACE_OR_WORDS_ENVIRONMENT
                    || name == crate::second_provider::NAME_HEY_ONLY_ENVIRONMENT
                    || name == crate::second_provider::SIMPLE_CALL_ENVIRONMENT
                    || name == crate::second_provider::HEARD_CALL_TAKES_NEXT_ENVIRONMENT
                    || name == crate::second_provider::GOING_ON_MAY_DECLINE_ENVIRONMENT
                    || name == crate::second_provider::GOING_ON_CUT_IN_MAY_DECLINE_ENVIRONMENT
                    || name == crate::second_provider::GOING_ON_CARRY_MAY_DECLINE_ENVIRONMENT
                    || name == crate::second_provider::name_rule::ENVIRONMENT
                    || name == crate::second_provider::name_rule::BARS_ENVIRONMENT
                    || name == crate::second_provider::name_rule::MORE_ENVIRONMENT
                    || name == crate::second_provider::name_rule::LATE_ENVIRONMENT
                    || name == crate::name_bright::QUIET_ENVIRONMENT
                    || name == crate::second_provider::name_words::ENVIRONMENT
                    || name == crate::second_provider::ONE_REPLY_WINDOW_ENVIRONMENT
                    || name == crate::second_provider::SHORT_REPLIES_CARRY_ENVIRONMENT
                    || name == crate::second_provider::NAME_NOT_ANOTHERS_ENVIRONMENT
                    || name == crate::second_provider::NAME_GREETED_STAND_IN_ENVIRONMENT
                    || name == crate::attention::MOM_NOT_THE_NAME_ENVIRONMENT
                    || name == crate::second_provider::NAME_SURE_OVER_A_PERSON_WORD_ENVIRONMENT
                    || name == crate::second_provider::NAME_STAYS_ENVIRONMENT
                    || name == crate::second_provider::NAME_REPEAT_NOT_A_CALL_ENVIRONMENT
                    || name == crate::attention::ONE_AS_LAMP_ENVIRONMENT
                    || name == crate::second_provider::NAME_START_USUAL_ENVIRONMENT
                    || name == crate::second_provider::WINDOW_FROM_START_ENVIRONMENT
                    || name == crate::second_provider::PREPARED_ENVIRONMENT
                    || name == crate::second_provider::STT_WARM_ENVIRONMENT
                    || name == crate::second_provider::net::PAUSE_CHAT_ENVIRONMENT
                    || name == crate::second_provider::net::QUIET_HELD_ENVIRONMENT
                    || name == crate::second_provider::CHAT_WARM_ENVIRONMENT
                    || name == crate::second_provider::net::CHAT_KEPT_ENVIRONMENT
                    || name == crate::day_tally::SWITCH
                    || name == crate::second_provider::CHAT_SECOND_TRY_ENVIRONMENT
                    || name == crate::second_provider::STAGE_CLOCKS_ENVIRONMENT
                    || name == crate::second_provider::SPEECH_WARM_ENVIRONMENT
                    || name == crate::second_provider::SPEECH_WARM_SOON_ENVIRONMENT
                    || name == crate::second_provider::SPEECH_SOCKET_ENVIRONMENT
                    || name == crate::second_provider::RELAY_ROUTES_ENVIRONMENT
                    || name == crate::stop_words::KEYTERM_ENVIRONMENT
                    || name == crate::second_provider::STEADY_FIRST_ENVIRONMENT
                    || name == crate::second_provider::MEMORY_FIRST_ENVIRONMENT
                    || name == crate::second_provider::net::CHAT_GZIP_ENVIRONMENT
                    || name == crate::second_provider::QUIET_GOING_ON_SAME_ONE_ENVIRONMENT
                    || name == crate::second_provider::FEW_TOOLS_ENVIRONMENT
                    || name == crate::second_provider::worker::WHILE_THEY_APPLY_ENVIRONMENT
                    || name == crate::second_provider::SAID_ONCE_ENVIRONMENT
                    || name == crate::second_provider::SAY_WITH_CALL_ENVIRONMENT
                    || name == lamp_actions::schedule::ASKS_HOW_LONG_SWITCH
                    || name == crate::keep_at_once::ENVIRONMENT
                    || name == crate::action_claim::ENVIRONMENT
                    || name == crate::action_claim::WORDED_ENVIRONMENT
                    || name == crate::made_not_on::ENVIRONMENT
                    || name == crate::action_claim::DOING_ENVIRONMENT
                    || name == crate::action_claim::SKILL_ENVIRONMENT
                    || name == crate::remember::WHOLE_ENVIRONMENT
                    || name == crate::action_claim::NUDGE_ENVIRONMENT
                    || name == crate::live_fact::ENVIRONMENT
                    || name == crate::second_provider::CHECKING_LINE_ENVIRONMENT
                    || name == crate::second_provider::RECALL_LINE_ENVIRONMENT
                    || name == crate::second_provider::REMINDER_SAID_FIXED_ENVIRONMENT
                    || name == crate::second_provider::SPEECH_TAGS_ENVIRONMENT
                    || name == crate::second_provider::SHORT_DONE_ENVIRONMENT
                    || name == crate::second_provider::NO_WORDS_AGAIN_ENVIRONMENT
                    || name == crate::cut_in_wordless::ENVIRONMENT
                    || name == crate::cut_in_wordless::RESUMES_ENVIRONMENT
                    || name == crate::cut_in_prompt_log::ENVIRONMENT
                    || name == crate::second_provider::ANSWER_ASK_AGAIN_ENVIRONMENT
                    || name == crate::second_provider::CUT_ASK_ANSWERED_ENVIRONMENT
                    || name == crate::second_provider::LATE_ANSWER_LET_GO_ENVIRONMENT
                    || name == crate::second_provider::NAMED_ALWAYS_ENVIRONMENT
                    || name == crate::remember::HITS_ENVIRONMENT
                    || name == crate::dont_know::ENVIRONMENT
                    || name == crate::dont_know::RECALL_TOOL_ENVIRONMENT
                    || name == crate::remember::doubted::UNDOES_ENVIRONMENT
                    || name == crate::remember::heard::NEAR_ENVIRONMENT
                    || name == crate::remember::doubted::UNSURE_ENVIRONMENT
                    || name == crate::remember::guest::ENVIRONMENT
                    || name == crate::tools::REFUSED_KEEP_ENVIRONMENT
                    || name == crate::second_provider::SKILL_LOOK_ENVIRONMENT
                    || name == crate::second_provider::GOING_ON_NOT_OWN_ENVIRONMENT
                    || name == crate::untied_going_on::ENVIRONMENT
                    || name == crate::untied_going_on::GRACE_ENVIRONMENT
                    || name == crate::untied_going_on::CALLER_SPEAKING_ENVIRONMENT
                    || name == crate::made_skill::ENVIRONMENT
                    || name == crate::onboarding::walk_v2::ENVIRONMENT
                    || name == crate::skill_recurring::ENVIRONMENT
                    || name == crate::skill_named::SPEECH_ENVIRONMENT
                    || name == crate::second_provider::net::key_terms::SKILL_ENVIRONMENT
                    || name == crate::make_skill_agent::ENVIRONMENT
                    || name == crate::make_skill_agent::GUIDE_ENVIRONMENT
                    || name == crate::make_skill_agent::ONE_PATH_ENVIRONMENT
                    || name == crate::make_queue::ENVIRONMENT
                    || name == crate::make_skill_local::AGENT_FIRST_ENVIRONMENT
                    || name == crate::make_skill_local::WATCH_ON_OPENCLAW_ENVIRONMENT
                    || name == crate::made_skill::REACTIONS_ENVIRONMENT
                    || name == crate::long_make::ENVIRONMENT
                    || name == crate::make_no_cannot::ENVIRONMENT
                    || name == crate::make_core_offer::ENVIRONMENT
                    || name == crate::agent_asks::SERVICES_ENVIRONMENT
                    || name == crate::agent_asks::HARD_ENVIRONMENT
                    || name == crate::second_provider::BUSY_CALLED_STRICT_ENVIRONMENT
                    || name == crate::remark_about_it::ENVIRONMENT
                    || name == crate::opens_further::ENVIRONMENT
                    || name == crate::second_provider::TURNED_SPEAKING_ENVIRONMENT
                    || name == crate::second_provider::JOIN_CUT_WORDS_ENVIRONMENT
                    || name == crate::second_provider::JOIN_SAME_VOICE_ENVIRONMENT
                    || name == crate::second_provider::CARRY_LONG_ENVIRONMENT
                    || name == crate::unfinished_words::ENVIRONMENT
                    || name == crate::same_voice::CALLER_ONLY_ENVIRONMENT
                    || name == crate::second_provider::WRITTEN_WAIT_ENVIRONMENT
                    || name == crate::second_provider::CUE_AFTER_ENVIRONMENT
                    || name == crate::pause_join::ENVIRONMENT
                    || name == crate::second_provider::OPEN_NAME_ENVIRONMENT
                    || name == crate::second_provider::NAME_CARRIES_ENVIRONMENT
                    || name == crate::second_provider::NAME_ALONE_LOOKS_ENVIRONMENT
                    || name == crate::second_provider::NAME_ALONE_GREETED_ENVIRONMENT
                    || name == crate::second_provider::CALL_WORDS_OVER_WAIT_ENVIRONMENT
                    || name == crate::second_provider::FIRST_SECONDS_QUIET_ENVIRONMENT
                    || name == lamp_msgs::NameHeard::NEAR_ENVIRONMENT
                    || name == crate::second_provider::NAME_AS_A_SENTENCE_ENVIRONMENT
                    || name == crate::second_provider::wordless_call::ENVIRONMENT
                    || name == crate::second_provider::limit_local::ENVIRONMENT
                    || name == crate::second_provider::OWN_ECHO_ENVIRONMENT
                    || name == crate::remember::heard::DONE_YES_AGAIN_ENVIRONMENT
                    || name == crate::remember::HITS_ROOM_NOT_ASKER_ENVIRONMENT
                    || name == crate::remember::LOOKUP_DEBUG_ENVIRONMENT
                    || name == crate::remember::LOOKUP_SALT_ENVIRONMENT
                    || name == crate::remember::HITS_JOURNAL_ENVIRONMENT
                    || name == crate::remember::HITS_TOLD_ENVIRONMENT
                    || name == crate::remember::HITS_MEANING_ENVIRONMENT
                    || name == crate::remember::TOLD_MEANING_ENVIRONMENT
                    || name == crate::remember::TOLD_SAID_DAY_ENVIRONMENT
                    || name == crate::remember::NOTICED_IN_RANK_ENVIRONMENT
                    || name == crate::remember::TOLD_LATER_HOLDS_ENVIRONMENT
                    || name == crate::remember::RECALL_STEM_ENVIRONMENT
                    || name == crate::remember::sole_owner::ENVIRONMENT
                    || name == crate::remember::LOOKUP_FOCUS_ENVIRONMENT
                    || name == crate::remember::EXCHANGE_WAIT_ENVIRONMENT
                    || name == crate::remember::RENEW_BEFORE_BOUND_ENVIRONMENT
                    || name == crate::remember::unplaced_no_ask::ENVIRONMENT
                    || name == crate::remember::TOLD_RANKED_ENVIRONMENT
                    || name == crate::remember::TOLD_OWN_PRIVATE_ENVIRONMENT
                    || name == crate::remember::OVERALL_SPAN_ENVIRONMENT
                    || name == crate::remember::HITS_PLACES_20_ENVIRONMENT
                    || name == crate::remember::ABOUT_ME_TOLD_ENVIRONMENT
                    || name == crate::remember::ABOUT_ME_NARROW_ENVIRONMENT
                    || name == crate::second_provider::OWN_ECHO_CUT_END_ENVIRONMENT
                    || name == crate::remember::heard::DONE_IN_PLACE_ENVIRONMENT
                    || name == crate::second_provider::FACE_NAME_ENVIRONMENT
                    || name == crate::second_provider::BUSY_ENDS_SOONER_ENVIRONMENT
                    || name == crate::second_provider::SAME_SPEAKER_CARRIES_ENVIRONMENT
                    || name == crate::second_provider::TURNED_FACE_SPEAKS_ENVIRONMENT
                    || name == crate::second_provider::TWO_FACES_HELD_ENVIRONMENT
                    || name == crate::second_provider::PERSON_SCOPE_SEEN_ENVIRONMENT
                    || name == crate::second_provider::CONVERSATION_CARRIES_ENVIRONMENT
                    || name == crate::second_provider::SKILL_YES_CARRY_ENVIRONMENT
                    || name == crate::second_provider::CONVERSATION_CARRIES_OWN_TRACK_ENVIRONMENT
                    || name == crate::second_provider::CONVERSATION_CARRIED_SAVES_ENVIRONMENT
                    || name == crate::second_provider::CONVERSATION_CARRIED_MEMORY_ENVIRONMENT
                    || name == crate::second_provider::HELD_WORDS_SEEN_ENVIRONMENT
                    || name == crate::second_provider::CONVERSATION_CARRIES_PAST_SILENT_ENVIRONMENT
                    || name == crate::second_provider::CONVERSATION_ROOM_LINES_TOLD_ENVIRONMENT
                    || name == crate::second_provider::CONVERSATION_LAMP_LINES_TOLD_ENVIRONMENT
                    || name == crate::second_provider::CARRIED_LINES_KEEP_TALK_ENVIRONMENT
                    || name == crate::second_provider::HISTORY_KEEPS_CALLS_ENVIRONMENT
                    || name == crate::second_provider::HISTORY_AFTER_NOTE_ENVIRONMENT
                    || name == crate::second_provider::HISTORY_SAID_ONCE_ENVIRONMENT
                    || name == crate::second_provider::PERSON_SCOPE_ONE_FACE_ENVIRONMENT
                    || name == crate::second_provider::PERSON_SCOPE_ONE_FACE_READS_ENVIRONMENT
                    || name == crate::second_provider::NAME_ONE_FACE_ENVIRONMENT
                    || name == crate::keep_quietly::ONE_FACE_ENVIRONMENT
                    || name == crate::second_provider::ONE_FACE_FORGETS_ON_YES_ENVIRONMENT
                    || name == crate::tools::schedule_whose::ONE_FACE_ENVIRONMENT
                    || name == crate::person::BY_DEFAULT_ENVIRONMENT
                    || name == crate::second_provider::LOOK_NOTE_ENVIRONMENT
                    || name == crate::second_provider::LOOK_WALK_ENVIRONMENT
                    || name == crate::look_told::TOLD_ENVIRONMENT
                    || name == crate::look_told::KEPT_ENVIRONMENT
                    || name == crate::look_told::ABOUT_ENVIRONMENT
                    || name == crate::look_first::ENVIRONMENT
                    || name == crate::second_provider::NOT_FOR_ME_WORDS_ENVIRONMENT
                    || name == crate::second_provider::DECLINE_SILENT_ENVIRONMENT
                    || name == crate::second_provider::BUSY_FOLLOW_UP_RENEWS_ENVIRONMENT
                    || name == crate::second_provider::BUSY_NO_FACE_RENEWS_ENVIRONMENT
                    || name == crate::second_provider::NO_FACE_FOLLOW_UP_BY_VOICE_ENVIRONMENT
                    || name == crate::second_provider::ROOM_HELD_TALK_ENVIRONMENT
                    || name == crate::speaking_faces::ENVIRONMENT
                    || name == crate::speaking_faces::EYES_ENVIRONMENT
                    || name == crate::speaking_faces::READ_LOOKS_ENVIRONMENT
                    || name == crate::said_to_me::ENVIRONMENT
                    || name == crate::said_to_me::NAME_IN_LINE_ENVIRONMENT
                    || name == crate::said_to_me::ASKED_LOOKS
                    || name == crate::said_to_me::FOLLOW_UPS
                    || name == crate::said_to_me::FOLLOW_UPS_AFTER_THE_ANSWER
                    || name == crate::agent_tasks::NAMED_ASK_ENVIRONMENT
                    || name == crate::agent_tasks::AFTER_NEWS_ENVIRONMENT
                    || name == crate::agent_tasks::BEHIND_ENVIRONMENT
                    || name == crate::known_faces::ASKED_ENVIRONMENT
                    || name == crate::known_faces::RECORD_TOLD_ENVIRONMENT
                    || name == crate::known_faces::RENAME_ASKED_ENVIRONMENT
                    || name == crate::known_faces::RENAME_YES_ENVIRONMENT
                    || name == crate::known_faces::NAME_LEARN_FIX_ENVIRONMENT
                    || name == crate::known_faces::FACE_NO_ASK_ENVIRONMENT
                    || name == crate::known_faces::FACE_SAVE_KNOWN_ONLY_ENVIRONMENT
                    || name == crate::known_faces::FACE_QUESTION_NOT_ASK_ENVIRONMENT
                    || name == crate::known_faces::FACE_STICKY_ENVIRONMENT
                    || name == crate::onboarding::learn_later::ENVIRONMENT
                    || name == crate::owner_link::ENVIRONMENT
                    || name == crate::second_provider::RENAME_SHORT_YES_ENVIRONMENT
                    || name == crate::coordinator::early_finalize::SOON_ENVIRONMENT
                    || name == crate::second_config::OWN_KEYS_ENV
                    || name == crate::owner_place::ENVIRONMENT
                    || name == lamp_msgs::chosen_voice::ENVIRONMENT
                {
                    "on"
                } else if name == crate::remember::FORGET_ASKED_ENVIRONMENT {
                    "off"
                } else if name == crate::second_provider::FIRST_WORDS_ENVIRONMENT {
                    "4"
                } else if name == crate::care_line::ENVIRONMENT {
                    "on"
                } else if name == crate::care_line::REGION_ENVIRONMENT {
                    "VN"
                } else if name == crate::care_line::FILE_ENVIRONMENT {
                    "/etc/lampOS/voice/care-lines.json"
                } else {
                    "a-secret"
                },
            ))
        };
        // What the child has that the command did not give it: the shell's
        // own, and the stall and code-lock switches this test process may have.
        let stalls: Vec<String> = crate::stalls::passed_on()
            .into_iter()
            .chain(crate::code_lock::passed_on())
            .map(|(name, value)| format!("{name}={}", value.to_string_lossy()))
            .collect();
        // A failure says only the names it got, never their values: a
        // runner's tokens must not reach a CI log (the reviewer on #1311).
        let names = |lines: &[String]| -> Vec<String> {
            lines
                .iter()
                .map(|line| line.split('=').next().unwrap_or_default().to_owned())
                .collect()
        };
        let given = |written: &str| -> Vec<String> {
            let mut lines: Vec<String> = written
                .lines()
                .filter(|line| {
                    let name = line.split('=').next().unwrap_or_default();
                    !["PWD", "OLDPWD", "SHLVL", "_"].contains(&name)
                        && !stalls.iter().any(|stall| stall == line)
                })
                .map(str::to_owned)
                .collect();
            lines.sort_unstable();
            lines
        };
        let boot = new_boot().unwrap();
        for (role, expected) in [
            (
                "provider",
                vec![
                    "LAMP_ATTENTION_NEAR_CALIBRATED=on",
                    "LAMP_FACES_AT_DESK_ONLY=on",
                    "LAMP_FACE_STICKY=on",
                    "LAMP_KEEP_DATES=on",
                    "LAMP_KERNEL_CLOCK=on",
                    "LAMP_LEDGER_REFENCE=on",
                    "LAMP_MEMORY_DAYS=on",
                    "LAMP_MEMORY_DAY_LINES_NO_WORD=on",
                    "LAMP_MEMORY_EARLY_WORDS=on",
                    "LAMP_MEMORY_EVENTS=on",
                    "LAMP_MEMORY_FORGET_ABOUT=on",
                    "LAMP_MEMORY_FORGET_ALL=on",
                    "LAMP_MEMORY_FORGET_ASKS=on",
                    "LAMP_MEMORY_FORGET_JUST_KEPT=on",
                    "LAMP_MEMORY_FORGET_NEVER_KEPT=on",
                    "LAMP_MEMORY_JOURNAL_RESUMES=on",
                    "LAMP_MEMORY_KEEP_HEARD=on",
                    "LAMP_MEMORY_LINK_USED=on",
                    "LAMP_MEMORY_NEWER_FIRST=on",
                    "LAMP_MEMORY_NIGHTLY=on",
                    "LAMP_MEMORY_NOTE_HABITS=on",
                    "LAMP_MEMORY_NOTE_NIGHTLY_SUMMARY=on",
                    "LAMP_MEMORY_NOTE_RICH=on",
                    "LAMP_MEMORY_NUMBERS_RECALL_FIT=on",
                    "LAMP_MEMORY_PERSONAL_NEEDS_FACE=on",
                    "LAMP_MEMORY_PROFILE=on",
                    "LAMP_MEMORY_RECALL_FUSED=on",
                    "LAMP_MEMORY_RECALL_V2=on",
                    "LAMP_MEMORY_REMEMBER_ONCE=on",
                    "LAMP_MEMORY_REPLACES=on",
                    "LAMP_MEMORY_ROOM_AFTER_FORGET=on",
                    "LAMP_MEMORY_ROOM_NOT_ASKER=on",
                    "LAMP_MEMORY_RULES=on",
                    "LAMP_MEMORY_SEMANTIC=on",
                    "LAMP_MEMORY_STABLE_ID=on",
                    "LAMP_MEMORY_STRENGTH=on",
                    "LAMP_MEMORY_THREADS=on",
                    "LAMP_MEMORY_WEEKLY_CHAPTERS=on",
                    "LAMP_PERSON_NAME=/etc/lampOS/person/name",
                    "LAMP_PERSON_NAME_OWNER_ONLY=on",
                    "LAMP_SCHEDULE_DELIVERY_DIR=/var/lib/lampOS/voice/delivery",
                    "LAMP_SERVICES_TOLD=on",
                    "LAMP_TASKS_TOLD=/var/lib/lampOS/voice/tasks-told",
                    "LAMP_TOLD_DATES=on",
                ],
            ),
            (
                "second",
                vec![
                    "CREDENTIALS_DIRECTORY=/run/credentials/lamp-voice.service",
                    "LAMP_ACTION_CLAIM_CHECKED=on",
                    "LAMP_ACTION_CLAIM_DOING=on",
                    "LAMP_ACTION_CLAIM_WORDED=on",
                    "LAMP_ANSWER_ASK_AGAIN=on",
                    "LAMP_APP_HELP=on",
                    "LAMP_APP_KNOWN=on",
                    "LAMP_APP_TOOLS=on",
                    "LAMP_APP_TRIGGERS=on",
                    "LAMP_ASKED_LOOKS=on",
                    "LAMP_ATTACHMENTS=on",
                    "LAMP_ATTENTION_NEAR_CALIBRATED=on",
                    "LAMP_BUSY_CALLED_STRICT=on",
                    "LAMP_BUSY_ENDS_SOONER=on",
                    "LAMP_BUSY_FOLLOW_UP_RENEWS=on",
                    "LAMP_BUSY_NO_FACE_RENEWS=on",
                    "LAMP_CALL_WORDS_OVER_WAIT=on",
                    "LAMP_CARE_LINE=on",
                    "LAMP_CARE_LINES_FILE=/etc/lampOS/voice/care-lines.json",
                    "LAMP_CARE_REGION=VN",
                    "LAMP_CARRIED_JOURNAL=on",
                    "LAMP_CARRIED_LINES_KEEP_TALK=on",
                    "LAMP_CARRY_UNANSWERED_SOUND=on",
                    "LAMP_CHOSEN_VOICE=on",
                    "LAMP_CONVERSATION_CARRIED_MEMORY=on",
                    "LAMP_CONVERSATION_CARRIED_SAVES=on",
                    "LAMP_CONVERSATION_CARRIES=on",
                    "LAMP_CONVERSATION_CARRIES_OWN_TRACK=on",
                    "LAMP_CONVERSATION_CARRIES_PAST_SILENT=on",
                    "LAMP_CONVERSATION_LAMP_LINES_TOLD=on",
                    "LAMP_CONVERSATION_ROOM_LINES_TOLD=on",
                    "LAMP_CONVERSATION_SUMMARY=on",
                    "LAMP_CUT_ASK_ANSWERED=on",
                    "LAMP_CUT_IN_PROMPT_LOG=on",
                    "LAMP_CUT_IN_WORDLESS_ASKS=on",
                    "LAMP_CUT_IN_WORDLESS_RESUMES=on",
                    "LAMP_DECLINE_SILENT=on",
                    "LAMP_DESK_OWNER_HOLD=on",
                    "LAMP_DID_KEEP=on",
                    "LAMP_ENDPOINT_PAUSE_JOIN=on",
                    "LAMP_EYES_SPEAKING=on",
                    "LAMP_FACES_AT_DESK_ONLY=on",
                    "LAMP_FACE_GAP_HOLD=on",
                    "LAMP_FACE_LEARN_LATER=on",
                    "LAMP_FACE_NO_ASK=on",
                    "LAMP_FACE_NO_FACE_HOLD=on",
                    "LAMP_FACE_QUESTION_NOT_ASK=on",
                    "LAMP_FACE_SAVE_KNOWN_ONLY=on",
                    "LAMP_FACE_STICKY=on",
                    "LAMP_FIRST_SECONDS_QUIET=on",
                    "LAMP_FOLLOW_UPS=on",
                    "LAMP_FOLLOW_UPS_AFTER_THE_ANSWER=on",
                    "LAMP_FORGET_ASKED=off",
                    "LAMP_GOING_ON_CARRY_MAY_DECLINE=on",
                    "LAMP_GOING_ON_CUT_IN_MAY_DECLINE=on",
                    "LAMP_GOING_ON_MAY_DECLINE=on",
                    "LAMP_GOING_ON_NOT_OWN=on",
                    "LAMP_HARD_ASKS_TO_AGENT=on",
                    "LAMP_HEARD_CALL_TAKES_NEXT_LINE=on",
                    "LAMP_HELD_WORDS_SEEN=on",
                    "LAMP_HISTORY_AFTER_NOTE=on",
                    "LAMP_HISTORY_FORGET=on",
                    "LAMP_HISTORY_KEEPS_CALLS=on",
                    "LAMP_HISTORY_SAID_ONCE=on",
                    "LAMP_HISTORY_SEND=on",
                    "LAMP_JOIN_CUT_WORDS=on",
                    "LAMP_JOIN_SAME_VOICE=on",
                    "LAMP_KEEP_ANSWERS_AT_ONCE=on",
                    "LAMP_KEEP_CLAIM_WHOLE=on",
                    "LAMP_KEEP_DATES=on",
                    "LAMP_KEEP_QUIETLY=on",
                    "LAMP_KEEP_QUIETLY_ONE_FACE=on",
                    "LAMP_KERNEL_CLOCK=on",
                    "LAMP_LAMP_LINES_OWNER=on",
                    "LAMP_LANGUAGE_FILE=/etc/lampOS/setup/language",
                    "LAMP_LATE_ANSWER_LET_GO=on",
                    "LAMP_LEDGER_REFENCE=on",
                    "LAMP_LIGHT_TOLD=on",
                    "LAMP_LIMIT_LOCAL_ASKS=on",
                    "LAMP_LIVE_FACT_CHECKED=on",
                    "LAMP_LOOK_ASKED_ABOUT=on",
                    "LAMP_LOOK_BEFORE_WORDS=on",
                    "LAMP_LOOK_KEPT_WITH_ASK=on",
                    "LAMP_LOOK_TOLD=on",
                    "LAMP_MADE_NOT_ON_TOLD=on",
                    "LAMP_MAKE_AGENT_FIRST=on",
                    "LAMP_MAKE_AGENT_GUIDE=on",
                    "LAMP_MAKE_AGENT_ONE_PATH=on",
                    "LAMP_MAKE_CORE_OFFER=on",
                    "LAMP_MAKE_MAY_RUN_ON=on",
                    "LAMP_MAKE_NO_CANNOT=on",
                    "LAMP_MAKE_QUEUE=on",
                    "LAMP_MAKE_REACTIONS_ONLY_DEEPSEEK=on",
                    "LAMP_MAKE_SKILL=on",
                    "LAMP_MAKE_SKILL_AGENT=on",
                    "LAMP_MAKE_SKILL_ASKED=on",
                    "LAMP_MAKE_WATCH_ON_OPENCLAW=on",
                    "LAMP_MEMORY_ABOUT_ME_NARROW=on",
                    "LAMP_MEMORY_ABOUT_ME_TOLD=on",
                    "LAMP_MEMORY_ASK_NEAR_HEARD=on",
                    "LAMP_MEMORY_DAYS=on",
                    "LAMP_MEMORY_DAY_LINES_NO_WORD=on",
                    "LAMP_MEMORY_DONE_IN_PLACE=on",
                    "LAMP_MEMORY_DONE_YES_AGAIN=on",
                    "LAMP_MEMORY_DONT_KNOW_RECALLS=on",
                    "LAMP_MEMORY_DONT_KNOW_RECALL_TOOL=on",
                    "LAMP_MEMORY_DONT_KNOW_WITHIN_MS=400",
                    "LAMP_MEMORY_DOUBT_UNDOES=on",
                    "LAMP_MEMORY_EVENTS=on",
                    "LAMP_MEMORY_EXCHANGE_WAIT=on",
                    "LAMP_MEMORY_FOLLOWS_FACE=on",
                    "LAMP_MEMORY_FORGET_ABOUT=on",
                    "LAMP_MEMORY_FORGET_ALL=on",
                    "LAMP_MEMORY_FORGET_ASKS=on",
                    "LAMP_MEMORY_FORGET_JUST_KEPT=on",
                    "LAMP_MEMORY_FORGET_NEVER_KEPT=on",
                    "LAMP_MEMORY_GUEST_MARKED=on",
                    "LAMP_MEMORY_HITS_JOURNAL=on",
                    "LAMP_MEMORY_HITS_MEANING=on",
                    "LAMP_MEMORY_HITS_MEANING_MS=250",
                    "LAMP_MEMORY_HITS_PLACES_20=on",
                    "LAMP_MEMORY_HITS_ROOM_NOT_ASKER=on",
                    "LAMP_MEMORY_HITS_TOLD=on",
                    "LAMP_MEMORY_HITS_WITHIN_MS=150",
                    "LAMP_MEMORY_JOURNAL_RESUMES=on",
                    "LAMP_MEMORY_KEEP_ASKED=on",
                    "LAMP_MEMORY_KEEP_HEARD=on",
                    "LAMP_MEMORY_LINK_USED=on",
                    "LAMP_MEMORY_LOOKUP_DEBUG=on",
                    "LAMP_MEMORY_LOOKUP_FOCUS=on",
                    "LAMP_MEMORY_LOOKUP_SALT=on",
                    "LAMP_MEMORY_NEWER_FIRST=on",
                    "LAMP_MEMORY_NIGHTLY=on",
                    "LAMP_MEMORY_NOTE_ABOUT_MOST=640",
                    "LAMP_MEMORY_NOTE_BYTES=4096",
                    "LAMP_MEMORY_NOTE_HABITS=on",
                    "LAMP_MEMORY_NOTE_NIGHTLY_SUMMARY=on",
                    "LAMP_MEMORY_NOTE_RICH=on",
                    "LAMP_MEMORY_NOTICED_IN_RANK=on",
                    "LAMP_MEMORY_NUMBERS_RECALL_FIT=on",
                    "LAMP_MEMORY_OBSERVE=on",
                    "LAMP_MEMORY_OBSERVE_FOLDS=on",
                    "LAMP_MEMORY_OVERALL_SPAN=on",
                    "LAMP_MEMORY_PERSONAL_NEEDS_FACE=on",
                    "LAMP_MEMORY_PROFILE=on",
                    "LAMP_MEMORY_RECALL_FUSED=on",
                    "LAMP_MEMORY_RECALL_STEM=on",
                    "LAMP_MEMORY_RECALL_V2=on",
                    "LAMP_MEMORY_REMEMBER_ONCE=on",
                    "LAMP_MEMORY_RENEW_BEFORE_BOUND=on",
                    "LAMP_MEMORY_REOPEN_QUIET=on",
                    "LAMP_MEMORY_REPLACES=on",
                    "LAMP_MEMORY_ROLE=on",
                    "LAMP_MEMORY_ROOM_AFTER_FORGET=on",
                    "LAMP_MEMORY_ROOM_NOT_ASKER=on",
                    "LAMP_MEMORY_ROOM_SPEAKER=on",
                    "LAMP_MEMORY_RULES=on",
                    "LAMP_MEMORY_SEMANTIC=on",
                    "LAMP_MEMORY_STABLE_ID=on",
                    "LAMP_MEMORY_STRENGTH=on",
                    "LAMP_MEMORY_THREADS=on",
                    "LAMP_MEMORY_TOLD_LATER_HOLDS=on",
                    "LAMP_MEMORY_TOLD_MEANING=on",
                    "LAMP_MEMORY_TOLD_OWN_PRIVATE=on",
                    "LAMP_MEMORY_TOLD_RANKED=on",
                    "LAMP_MEMORY_TOLD_SAID_DAY=on",
                    "LAMP_MEMORY_UNPLACED_NO_ASK=on",
                    "LAMP_MEMORY_UNPLACED_SOLE_OWNER=on",
                    "LAMP_MEMORY_UNSURE_NOT_KEPT=on",
                    "LAMP_MEMORY_WEEKLY_CHAPTERS=on",
                    "LAMP_MOM_NOT_THE_NAME=on",
                    "LAMP_NAMED_AGENT_TAKES_LINE=on",
                    "LAMP_NAMED_ALWAYS=on",
                    "LAMP_NAMES_RECORD_TOLD=on",
                    "LAMP_NAMES_RENAME_ASKED=on",
                    "LAMP_NAMES_RENAME_YES=on",
                    "LAMP_NAME_ALONE_GREETED=on",
                    "LAMP_NAME_ALONE_LOOKS=on",
                    "LAMP_NAME_AS_A_SENTENCE=on",
                    "LAMP_NAME_FACE_OR_WORDS=on",
                    "LAMP_NAME_GREETED_STAND_IN=on",
                    "LAMP_NAME_HEY_ONLY=on",
                    "LAMP_NAME_LEARN_FIX=on",
                    "LAMP_NAME_NEAR=on",
                    "LAMP_NAME_NOT_ANOTHERS=on",
                    "LAMP_NAME_QUIET=on",
                    "LAMP_NAME_REPEAT_NOT_A_CALL=on",
                    "LAMP_NAME_SAID_TO_A_PERSON=on",
                    "LAMP_NAME_SECOND_SIGN=on",
                    "LAMP_NAME_SIGN_TIED=on",
                    "LAMP_NAME_START_USUAL=on",
                    "LAMP_NAME_STAYS_IN_ITS_LINE=on",
                    "LAMP_NAME_SURE_OVER_A_PERSON_WORD=on",
                    "LAMP_NAME_WORDLESS_BAR=on",
                    "LAMP_NAME_WORDS=on",
                    "LAMP_NAME_WORDS_BARS=on",
                    "LAMP_NAME_WORDS_LATE=on",
                    "LAMP_NAME_WORDS_MORE=on",
                    "LAMP_NAME_WORDS_SHADOW=on",
                    "LAMP_NEWS_REPLY_HEEDS_HELD=on",
                    "LAMP_NOT_FOR_ME_WORDS=on",
                    "LAMP_NO_FACE_FOLLOW_UP_BY_VOICE=on",
                    "LAMP_NO_WORDS_AGAIN=on",
                    "LAMP_NUDGE_CLAIM_CHECKED=on",
                    "LAMP_ONBOARDING_WALK_V2=on",
                    "LAMP_ONE_AS_LAMP=on",
                    "LAMP_ONE_FACE_FORGETS_ON_YES=on",
                    "LAMP_ONE_FACE_REMINDERS=on",
                    "LAMP_ONE_REPLY_WINDOW=on",
                    "LAMP_OPENS_FURTHER=on",
                    "LAMP_OWNER_AWAY_KEEP=on",
                    "LAMP_OWNER_LINK=on",
                    "LAMP_OWNER_PLACE=on",
                    "LAMP_OWN_ELEVENLABS_URL=https://relay.example.invalid/api/v1/ai",
                    "LAMP_OWN_KEYS=on",
                    "LAMP_PERSON_NAME=/etc/lampOS/person/name",
                    "LAMP_PERSON_NAME_BY_DEFAULT=on",
                    "LAMP_PERSON_NAME_OWNER_ONLY=on",
                    "LAMP_PERSON_SCOPE_ONE_FACE=on",
                    "LAMP_PERSON_SCOPE_ONE_FACE_READS=on",
                    "LAMP_PERSON_SCOPE_SEEN=on",
                    "LAMP_PLACE=Hanoi, Vietnam",
                    "LAMP_QUIET_GOING_ON_SAME_ONE=on",
                    "LAMP_RECALL_CHECKING_LINE=on",
                    "LAMP_REFUSED_KEEP_KEEPS_EXCHANGE=on",
                    "LAMP_REGION_FILE=/var/lib/lampos-cloud/region",
                    "LAMP_RELAY_ROUTES=on",
                    "LAMP_REMARK_ABOUT_IT=on",
                    "LAMP_REMINDERS_ASKED=on",
                    "LAMP_REMINDER_SAID_FIXED=on",
                    "LAMP_RENAME_SHORT_YES=on",
                    "LAMP_REST_THROUGH_SOUNDS=on",
                    "LAMP_ROOM_HELD_TALK=on",
                    "LAMP_SAID_TO_ME=on",
                    "LAMP_SAID_TO_ME_NAME_IN_LINE=on",
                    "LAMP_SAME_SPEAKER_CARRIES=on",
                    "LAMP_SAME_VOICE_CALLER_ONLY=on",
                    "LAMP_SCHEDULE_ASKED=on",
                    "LAMP_SCHEDULE_DELIVERY_DIR=/var/lib/lampOS/voice/delivery",
                    "LAMP_SECOND_CHAT_GZIP=on",
                    "LAMP_SECOND_CHAT_KEPT=on",
                    "LAMP_SECOND_CHAT_SECOND_TRY=on",
                    "LAMP_SECOND_CHAT_WARM=on",
                    "LAMP_SECOND_CHECKING_LINE=on",
                    "LAMP_SECOND_CUE_AFTER_MS=on",
                    "LAMP_SECOND_DEEPSEEK_BASE_URL=https://relay.example.invalid/deepseek",
                    "LAMP_SECOND_FACE_NAME=on",
                    "LAMP_SECOND_FEW_TOOLS=on",
                    "LAMP_SECOND_FIRST_WORDS=4",
                    "LAMP_SECOND_FLUX=on",
                    "LAMP_SECOND_GEMINI_BASE_URL=https://relay.example.invalid/v1beta",
                    "LAMP_SECOND_KEY_TERMS=Hanoi",
                    "LAMP_SECOND_KNOWN_NAMES=on",
                    "LAMP_SECOND_LISTENING_BASE_URL=https://near.example.invalid/ai",
                    "LAMP_SECOND_LOOK_NOTE=on",
                    "LAMP_SECOND_LOOK_WALK=on",
                    "LAMP_SECOND_MEMORY_FIRST=on",
                    "LAMP_SECOND_MEMORY_HITS=on",
                    "LAMP_SECOND_NAME_CARRIES=on",
                    "LAMP_SECOND_NAME_ONE_FACE=on",
                    "LAMP_SECOND_OPEN_NAME=on",
                    "LAMP_SECOND_OWN_ECHO=on",
                    "LAMP_SECOND_OWN_ECHO_CUT_END=on",
                    "LAMP_SECOND_PAUSE_CHAT=on",
                    "LAMP_SECOND_PAUSE_OFFER_SOON=on",
                    "LAMP_SECOND_PREPARED=on",
                    "LAMP_SECOND_QUIET_HELD=on",
                    "LAMP_SECOND_REMEMBER_ASKED=on",
                    "LAMP_SECOND_SAID_ONCE=on",
                    "LAMP_SECOND_SAY_WITH_CALL=on",
                    "LAMP_SECOND_SCOPED_CONTEXT=on",
                    "LAMP_SECOND_SKILL_LOOK=on",
                    "LAMP_SECOND_SPEAKING_FACE=on",
                    "LAMP_SECOND_SPEECH_BASE_URL=https://near.example.invalid/ai",
                    "LAMP_SECOND_SPEECH_MODEL=gemini-3.8-flash-lite-tts",
                    "LAMP_SECOND_SPEECH_SOCKET=on",
                    "LAMP_SECOND_SPEECH_SOCKET_MODEL=eleven_flash_v2_5",
                    "LAMP_SECOND_SPEECH_TAGS=on",
                    "LAMP_SECOND_SPEECH_WARM=on",
                    "LAMP_SECOND_SPEECH_WARM_SOON=on",
                    "LAMP_SECOND_STAGE_CLOCKS=on",
                    "LAMP_SECOND_STEADY_FIRST=on",
                    "LAMP_SECOND_STT_WARM=on",
                    "LAMP_SECOND_UNFINISHED_WAIT=on",
                    "LAMP_SECOND_WEATHER=on",
                    "LAMP_SECOND_WHILE_THEY_APPLY=on",
                    "LAMP_SECOND_WRITTEN_WAIT=on",
                    "LAMP_SERVICES_TOLD=on",
                    "LAMP_SERVICES_TO_AGENT=on",
                    "LAMP_SERVICE_CONTACTS=on",
                    "LAMP_SERVICE_READ_IDS_KEPT=on",
                    "LAMP_SERVICE_RECORDS=on",
                    "LAMP_SERVICE_RECORDS_AGENT=on",
                    "LAMP_SERVICE_RECORDS_LINKED_TOLD=on",
                    "LAMP_SERVICE_RECORDS_REMINDERS=on",
                    "LAMP_SERVICE_RECORDS_SDK=on",
                    "LAMP_SERVICE_RECORDS_SOURCE=on",
                    "LAMP_SERVICE_RECORDS_TASKS=on",
                    "LAMP_SERVICE_RECORDS_TOLD=on",
                    "LAMP_SERVICE_REDO=on",
                    "LAMP_SESSION_PERSON=on",
                    "LAMP_SHORT_DONE=on",
                    "LAMP_SHORT_REPLIES_CARRY=on",
                    "LAMP_SIMPLE_CALL=on",
                    "LAMP_SKILL_ASKED=on",
                    "LAMP_SKILL_ASK_SPEECH=on",
                    "LAMP_SKILL_CLAIM_CHECKED=on",
                    "LAMP_SKILL_KEYTERM=on",
                    "LAMP_SKILL_NAMED=on",
                    "LAMP_SKILL_RECURRING_TOLD=on",
                    "LAMP_SKILL_YES_CARRY=on",
                    "LAMP_SPEAKING_READ_LOOKS=on",
                    "LAMP_STOP_WORDS_KEYTERM=on",
                    "LAMP_TASKS_AFTER_NEWS=on",
                    "LAMP_TASKS_BEHIND=on",
                    "LAMP_TASKS_NAMED_ASK=on",
                    "LAMP_TASKS_TOLD=/var/lib/lampOS/voice/tasks-told",
                    "LAMP_TIMER_ASKS_HOW_LONG=on",
                    "LAMP_TOLD_DATES=on",
                    "LAMP_TOLD_WHEN_ASKED=on",
                    "LAMP_TURNED_FACE_SPEAKS=on",
                    "LAMP_TURNED_SPEAKING=on",
                    "LAMP_TWO_FACES_HELD=on",
                    "LAMP_UNTIED_ANSWER_GRACE=on",
                    "LAMP_UNTIED_CALLER_SPEAKING=on",
                    "LAMP_UNTIED_GOING_ON=on",
                    "LAMP_VOICE_ASK_POLICY=on",
                    "LAMP_VOICE_DAY_TALLY=on",
                    "LAMP_VOICE_GOALS=on",
                    "LAMP_VOICE_LOOPBACK_SERVICES=on",
                    "LAMP_VOICE_WORLD_CONTEXT=on",
                    "LAMP_WEATHER_BACKUP=on",
                    "LAMP_WEATHER_DOH=on",
                    "LAMP_WINDOW_FROM_START=on",
                ],
            ),
            (
                "capture",
                vec![
                    "LAMP_CAPTURE_CORES=6-7",
                    "LAMP_QUIET_EVIDENCE=on",
                    "LAMP_VAD_INPUT=linear",
                ],
            ),
            (
                "ring",
                vec![
                    "LAMP_DID_RING=on",
                    "LAMP_NIGHT_ASLEEP_FACE=on",
                    "LAMP_ONBOARDING_WALK_V2=on",
                    "LAMP_RESET_OPENS_SETUP=on",
                    "LAMP_RING_UPDATE=on",
                    "LAMP_SHUTDOWN=on",
                    "LAMP_UNPLUG=on",
                ],
            ),
            ("speaker", vec![]),
        ] {
            let status = status_of_fresh(&mut worker_command(
                &script,
                &home.path,
                role,
                (boot, boot),
                &[],
                on,
            ));
            assert!(status.success(), "{role}");
            let written =
                std::fs::read_to_string(home.path.join(format!("env-{role}.txt"))).unwrap();
            let got = given(&written);
            assert!(got == expected, "{role}: the child got {:?}", names(&got));
        }
        let status = status_of_fresh(&mut worker_command(
            &script,
            &home.path,
            "provider",
            (boot, boot),
            &[],
            |_| None,
        ));
        assert!(status.success());
        let written = std::fs::read_to_string(home.path.join("env-provider.txt")).unwrap();
        let got = given(&written);
        assert!(got.is_empty(), "the child got {:?}", names(&got));
    }

    /// A recall's weekly chapters run in the route's own worker, so both
    /// switches it needs reach the two routes, each as `on` alone: a unit's
    /// `LAMP_MEMORY_WEEKLY_CHAPTERS=on` cleared on the way would leave the
    /// worker's `nightly::chapters_on` false.
    #[test]
    fn the_routes_are_given_weekly_chapters_and_the_nightly_switch() {
        let boot = new_boot().unwrap();
        let given = |role: &str, nightly: Option<&str>, chapters: Option<&str>| {
            let command = worker_command(
                Path::new("/bin/true"),
                Path::new("/run/lampos-voice"),
                role,
                (boot, boot),
                &[],
                |name| match name {
                    crate::nightly::ENVIRONMENT => nightly.map(std::ffi::OsString::from),
                    crate::nightly::CHAPTERS_ENVIRONMENT => chapters.map(std::ffi::OsString::from),
                    _ => None,
                },
            );
            let mut got: Vec<String> = command
                .get_envs()
                .filter(|(name, _)| {
                    *name == crate::nightly::ENVIRONMENT
                        || *name == crate::nightly::CHAPTERS_ENVIRONMENT
                })
                .map(|(name, value)| {
                    format!(
                        "{}={}",
                        name.to_string_lossy(),
                        value
                            .map(|v| v.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    )
                })
                .collect();
            got.sort();
            got
        };
        for role in ["provider", "second"] {
            assert_eq!(
                given(role, Some("on"), Some("on")),
                ["LAMP_MEMORY_NIGHTLY=on", "LAMP_MEMORY_WEEKLY_CHAPTERS=on"],
                "{role}"
            );
            assert_eq!(
                given(role, Some("off"), Some("on")),
                ["LAMP_MEMORY_WEEKLY_CHAPTERS=on"],
                "{role}"
            );
            for chapters in [None, Some("off"), Some("On"), Some("1")] {
                assert_eq!(
                    given(role, Some("on"), chapters),
                    ["LAMP_MEMORY_NIGHTLY=on"],
                    "{role} {chapters:?}"
                );
            }
        }
        for role in ["capture", "speaker", "ring", "privacy", "camera"] {
            assert!(given(role, Some("on"), Some("on")).is_empty(), "{role}");
        }
    }

    /// The private room reaches the workers that act on it, and only as `on`:
    /// a switch set in the unit and cleared on the way would change nothing.
    #[test]
    fn the_routes_are_given_the_private_room() {
        use std::os::unix::fs::PermissionsExt;
        let home = SessionDirectory::create().unwrap();
        let script = home.path.join("worker.sh");
        std::fs::write(&script, "#!/bin/sh\n/usr/bin/env > \"$3/env-$2.txt\"\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let boot = new_boot().unwrap();
        let given = |role: &str, value: &'static str| -> bool {
            let status = status_of_fresh(&mut worker_command(
                &script,
                &home.path,
                role,
                (boot, boot),
                &[],
                |name| (name == crate::person::PRIVATE_ROOM_ENVIRONMENT).then(|| value.into()),
            ));
            assert!(status.success(), "{role}");
            std::fs::read_to_string(home.path.join(format!("env-{role}.txt")))
                .unwrap()
                .lines()
                .any(|line| line == "LAMP_PRIVATE_ROOM=on")
        };
        assert!(given("second", "on"));
        assert!(given("provider", "on"));
        assert!(!given("ring", "on"));
        assert!(!given("second", "off"));
    }

    /// The setup walk's file reaches the second worker, and only it: a held
    /// setup face save dropped there lets the walk go at once. Without it,
    /// lamp-52e6 journalled the drop at 08:02:39 and the step closed only
    /// when the 45 s hold ran out at 08:03:14 (Fifth's row 6 on 10441, #5139).
    #[test]
    fn the_second_worker_is_given_the_setup_walks_file() {
        use std::os::unix::fs::PermissionsExt;
        let home = SessionDirectory::create().unwrap();
        let script = home.path.join("worker.sh");
        std::fs::write(&script, "#!/bin/sh\n/usr/bin/env > \"$3/env-$2.txt\"\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let boot = new_boot().unwrap();
        let walk = "/var/lib/lamp-voice/onboarding.json";
        let given = |role: &str,
                     switch: &'static str,
                     file: &'static str,
                     nudge: Option<&'static str>|
         -> Vec<String> {
            let status = status_of_fresh(&mut worker_command(
                &script,
                &home.path,
                role,
                (boot, boot),
                &[],
                |name| {
                    if name == crate::onboarding::ENVIRONMENT {
                        Some(switch.into())
                    } else if name == crate::onboarding::FILE_ENVIRONMENT {
                        Some(file.into())
                    } else if name == crate::onboarding::NUDGE_ENVIRONMENT {
                        nudge.map(Into::into)
                    } else {
                        None
                    }
                },
            ));
            assert!(status.success(), "{role}");
            std::fs::read_to_string(home.path.join(format!("env-{role}.txt")))
                .unwrap()
                .lines()
                .filter(|line| line.starts_with("LAMP_ONBOARDING"))
                .map(str::to_owned)
                .collect()
        };
        let mut got = given("second", "on", walk, None);
        got.sort_unstable();
        assert_eq!(
            got,
            [
                "LAMP_ONBOARDING=on".to_owned(),
                format!("LAMP_ONBOARDING_FILE={walk}")
            ]
        );
        for role in ["provider", "privacy", "ring", "speaker"] {
            assert!(given(role, "on", walk, None).is_empty(), "{role}");
        }
        assert!(given("second", "off", walk, None).is_empty(), "off");
        assert!(
            given("second", "on", "onboarding.json", None).is_empty(),
            "relative"
        );
        assert!(given("second", "on", "", None).is_empty(), "empty");
        // The nudge, the exact `on` only, and only with the walk (#5580 row 2).
        let mut got = given("second", "on", walk, Some("on"));
        got.sort_unstable();
        assert_eq!(
            got,
            [
                "LAMP_ONBOARDING=on".to_owned(),
                format!("LAMP_ONBOARDING_FILE={walk}"),
                "LAMP_ONBOARDING_NUDGE=on".to_owned(),
            ]
        );
        assert_eq!(given("second", "on", walk, Some("yes")).len(), 2, "not on");
        assert_eq!(
            given("second", "off", walk, Some("on")),
            ["LAMP_ONBOARDING_NUDGE=on".to_owned()],
            "the nudge alone"
        );
        assert!(
            given("provider", "on", walk, Some("on")).is_empty(),
            "provider"
        );
    }

    /// `LAMP_PRIVACY_CONTROLS=no-slide`: the privacy worker's environment is
    /// cleared, so a started worker learns the route from its arguments,
    /// exactly as the voice's own command line reads them back, and never
    /// from the switch, which does not reach it.
    #[test]
    fn a_started_privacy_worker_learns_no_slide_from_its_arguments_only() {
        use crate::privacy_bus::{Route, worker_arguments, worker_route};
        use std::os::unix::fs::PermissionsExt;
        let home = SessionDirectory::create().unwrap();
        let script = home.path.join("worker.sh");
        std::fs::write(
            &script,
            "#!/bin/sh\ndir=\"$3\"\nshift 5\nprintf '%s\\n' \"$@\" > \"$dir/args.txt\"\n/usr/bin/env > \"$dir/env.txt\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let root = Path::new("/run/lampos-bus");
        let extra = worker_arguments(Some((root, Route::NoSlide))).unwrap();
        let extra: Vec<&str> = extra.iter().map(String::as_str).collect();
        let boot = new_boot().unwrap();
        let status = status_of_fresh(&mut worker_command(
            &script,
            &home.path,
            "privacy",
            (boot, boot),
            &extra,
            |name| (name == crate::privacy_bus::ENVIRONMENT).then(|| "no-slide".into()),
        ));
        assert!(status.success());
        let given: Vec<String> = std::fs::read_to_string(home.path.join("args.txt"))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(given, ["--controls-root", "/run/lampos-bus", "--no-slide"]);
        assert_eq!(
            worker_route(&given).unwrap(),
            (root.into(), Route::NoSlide, false)
        );
        let environment = std::fs::read_to_string(home.path.join("env.txt")).unwrap();
        assert!(!environment.contains(crate::privacy_bus::ENVIRONMENT));
    }

    fn child_worker(directory: &SessionDirectory, script: &str) -> Worker {
        let parent = new_boot().unwrap();
        let boot = new_boot().unwrap();
        let channels = WorkerChannels::bind(&directory.path, "probe", parent, boot, false).unwrap();
        let child = Command::new("sh")
            .args(["-c", script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Worker {
            channels,
            child,
            boot,
            role: "probe".into(),
            diagnostic_start: None,
            ring_resources: None,
            renewal_stall: RenewalStall::default(),
            #[cfg(test)]
            on_stop: None,
            #[cfg(test)]
            after_terminate: None,
        }
    }

    #[test]
    fn shutdown_reports_an_already_exited_nonzero_child() {
        let directory = SessionDirectory::create().unwrap();
        let mut worker = child_worker(&directory, "exit 23");
        // Reap explicitly here to make the pre-existing-exit case deterministic.
        assert_eq!(worker.child.wait().unwrap().code(), Some(23));
        let error = worker.shutdown().unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Other);
        assert!(error.to_string().contains("exited abnormally"));
        assert_eq!(worker.child.try_wait().unwrap().unwrap().code(), Some(23));
    }

    #[test]
    fn signal_only_termination_leaves_reaping_to_final_shutdown() {
        use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
        let directory = SessionDirectory::create().unwrap();
        let mut worker = child_worker(&directory, "exec sleep 60");
        let pid = Pid::from_raw(worker.child.id().try_into().unwrap()).unwrap();
        worker.request_termination().unwrap();
        // WNOWAIT is evidence that the signal-only call did not wait/reap.
        // Replacing it with terminate_and_reap makes waitid fail with ECHILD.
        let deadline = Instant::now() + Duration::from_secs(2);
        let observed = loop {
            let state = waitid(
                WaitId::Pid(pid),
                WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT,
            )
            .unwrap();
            if let Some(state) = state {
                break state;
            }
            assert!(Instant::now() < deadline, "owned child did not exit");
            std::thread::sleep(Duration::from_millis(1));
        };
        assert!(observed.terminating_signal().is_some());
        assert!(
            worker.shutdown().is_err(),
            "forced termination stays a failure"
        );
        assert!(
            worker.try_exit().unwrap().is_some(),
            "final cleanup reaped it"
        );
    }

    #[test]
    fn shutdown_kills_and_reaps_a_hung_child_but_never_reports_success() {
        let directory = SessionDirectory::create().unwrap();
        // exec leaves one owned child, not a shell with an orphaned sleep process.
        let mut worker = child_worker(&directory, "exec sleep 60");
        let started = Instant::now();
        let error = worker.shutdown().unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(error.to_string().contains("forced termination required"));
        assert!(error.to_string().contains("reaped with"));
        assert!(!worker.child.try_wait().unwrap().unwrap().success());
        // This is observed test behavior with slack, not a hard OS deadline claim.
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}

#[cfg(test)]
pub(crate) mod ring_startup_tests;

#[cfg(test)]
mod switch_census_tests;
