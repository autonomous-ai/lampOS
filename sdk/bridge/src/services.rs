//! The services a client may call: each the lamp's own socket, asked as its
//! own program asks it. Every path is the one the lamp's units name, under
//! a runtime folder (`/run` on a lamp). What the program answers is the
//! response, an `error` of its own included. When the bridge itself cannot
//! get an answer (a socket that is not there, `no such socket`; no reply in
//! time; a request it cannot send) the call fails: the client is told a
//! `serviceCallFailure` with why, so every client raises it plainly.
//!
//! `think/fast` is a thin call too: one JSON line, `{"prompt", "system"?, "persona"?}`,
//! to pai-tasks' think socket (`/run/pai-tasks/think.sock` unless the
//! bridge is told another), answered `{"text"}` or `{"error"}` as it comes.
//! The bridge never looks for a key, token or relay itself: the lamp side
//! adds the lamp's own credential. `think/slow` is [`crate::slow`]'s.
//!
//! `skills/check`, `skills/push`, `skills/list` and `skills/remove` put a
//! skill folder on the lamp through the skills' manage helper, in developer
//! mode: [`crate::skills`]'s.
use serde_json::{Map, Value, json};
use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixDatagram, UnixStream},
    time::Instant,
};

/// What a socket that is not there answers.
pub const NO_SUCH_SOCKET: &str = "no such socket";
/// Why `memory/call` fails, for now.
pub const MEMORY_CLOSED: &str = "memory isn't open to the kit yet";

/// The skill name a say goes under unless the caller gives another.
const SAY_SKILL: &str = "bridge";
/// How long a say may wait to be begun unless the caller says: the voice
/// refuses a say without it, and 30 s is pai-control's (`SAY_EXPIRES_MS`).
const SAY_EXPIRES_MS: u64 = 30_000;
/// The voice's own longest (`say::LONGEST_EXPIRY_MS`).
const SAY_LONGEST_EXPIRY_MS: u64 = 3_600_000;
/// The fields with which the voice refuses `exact` (`say::parse_from`):
/// with any of them, or with no `text`, a say gets no `exact` it was not
/// given.
const NOT_WITH_EXACT: [&str; 7] = [
    "exact", "cache", "made", "turn", "listen", "stream", "task_yes",
];
/// How long past its expiry a say may take to be played out.
const SAY_PLAYS_WITHIN: Duration = Duration::from_secs(300);
/// How long a socket may take to accept a connection.
const CONNECT_WITHIN: Duration = Duration::from_secs(2);
/// How long a datagram may wait for room in the body's queue: a body that
/// stopped reading fails the call, never holds it.
const DATAGRAM_WITHIN: Duration = Duration::from_secs(1);
/// How long a one-line call may take to answer: an eyes' remember takes up
/// to about 6 s, a tool's call about 1.5 s.
const LINE_WITHIN: Duration = Duration::from_secs(30);
/// How long `think/fast` may take: the model answers in about a second.
const THINK_FAST_WITHIN: Duration = Duration::from_secs(30);
/// `robot/socket`'s wait for reply lines unless the caller says, and its most.
const SOCKET_WITHIN_MS: u64 = 5_000;
const SOCKET_LONGEST_MS: u64 = 600_000;
/// The most reply lines `robot/socket` returns, and bytes any reply may be.
const MOST_LINES: u64 = 1_000;
const MOST_REPLY_BYTES: u64 = 1024 * 1024;
/// The largest `tools.json` read (the voice takes 64 KiB).
const MOST_TOOLS_BYTES: u64 = 1024 * 1024;
/// Where the lamp's sockets are.
#[derive(Clone, Debug)]
pub struct Sockets {
    /// The voice's say socket.
    pub say: PathBuf,
    /// The body's datagram sockets.
    pub mood: PathBuf,
    pub gaze: PathBuf,
    /// The executive's folder and the skills' folder: each `call.sock` and
    /// `tools.json`.
    pub actions: PathBuf,
    pub skills: PathBuf,
    pub schedule: PathBuf,
    /// pai-memory's socket: not asked yet ([`MEMORY_CLOSED`]).
    pub memory: PathBuf,
    /// The eyes' who socket.
    pub who: PathBuf,
    /// The tasks part's folder: `request.sock`.
    pub tasks: PathBuf,
    /// pai-tasks' think socket, `think/fast`'s.
    pub think_fast: PathBuf,
    /// The eyes' folder for `camera/image`'s file, `camera.jpg`: the frame
    /// `camera/jpeg` sends (`crate::camera_topic`).
    pub camera_image: PathBuf,
    /// Root's skills manage helper (`pai-skills-manage.socket`): the kit's
    /// skills ([`crate::skills`]).
    pub skills_manage: PathBuf,
}

impl Sockets {
    /// Each where the product's units put it, under `run` (`/run` on a lamp).
    pub fn under(run: &Path) -> Self {
        Self {
            say: run.join("pai-say/say.sock"),
            mood: run.join("pai-body/mood.sock"),
            gaze: run.join("pai-body/gaze.sock"),
            actions: run.join("pai-actions"),
            skills: run.join("pai-skills"),
            schedule: run.join("pai-schedule/call.sock"),
            memory: run.join("pai-memory/memory.sock"),
            who: run.join("pai-eyes/who.sock"),
            tasks: run.join("pai-tasks"),
            think_fast: run.join("pai-tasks/think.sock"),
            camera_image: run.join(crate::camera_topic::FOLDER),
            skills_manage: run.join("pai-skills-manage/manage.sock"),
        }
    }

    /// The stream sockets `robot/socket` may reach: those the kit's own
    /// services call (voice/say, actions/call, skills/call, schedule/call,
    /// eyes/who, tasks/call, think/fast), each as its line protocol is. No
    /// other socket: the helpers that restart the lamp or change its Wi-Fi,
    /// keys, settings, apps or skills are root's, never the kit's.
    pub fn streams(&self) -> [PathBuf; 7] {
        [
            self.say.clone(),
            self.actions.join("call.sock"),
            self.skills.join("call.sock"),
            self.schedule.clone(),
            self.who.clone(),
            self.tasks.join("request.sock"),
            self.think_fast.clone(),
        ]
    }
}

impl Default for Sockets {
    fn default() -> Self {
        Self::under(Path::new("/run"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    VoiceSay,
    BodyMood,
    BodyGaze,
    ActionsCall,
    ActionsTools,
    SkillsCall,
    SkillsTools,
    ScheduleCall,
    MemoryCall,
    EyesWho,
    TasksCall,
    ThinkFast,
    ThinkSlow,
    LampSocket,
    AppsDeploy,
    AppsStart,
    AppsStop,
    AppsRemove,
    AppsList,
    AppsLogs,
    SkillsCheck,
    SkillsPush,
    SkillsList,
    SkillsRemove,
}

impl Service {
    /// Every service, in the order of their ids from 1.
    pub const ALL: [Self; 24] = [
        Self::VoiceSay,
        Self::BodyMood,
        Self::BodyGaze,
        Self::ActionsCall,
        Self::ActionsTools,
        Self::SkillsCall,
        Self::SkillsTools,
        Self::ScheduleCall,
        Self::MemoryCall,
        Self::EyesWho,
        Self::TasksCall,
        Self::ThinkFast,
        Self::ThinkSlow,
        Self::LampSocket,
        Self::AppsDeploy,
        Self::AppsStart,
        Self::AppsStop,
        Self::AppsRemove,
        Self::AppsList,
        Self::AppsLogs,
        Self::SkillsCheck,
        Self::SkillsPush,
        Self::SkillsList,
        Self::SkillsRemove,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::VoiceSay => "voice/say",
            Self::BodyMood => "body/mood",
            Self::BodyGaze => "body/gaze",
            Self::ActionsCall => "actions/call",
            Self::ActionsTools => "actions/tools",
            Self::SkillsCall => "skills/call",
            Self::SkillsTools => "skills/tools",
            Self::ScheduleCall => "schedule/call",
            Self::MemoryCall => "memory/call",
            Self::EyesWho => "eyes/who",
            Self::TasksCall => "tasks/call",
            Self::ThinkFast => "think/fast",
            Self::ThinkSlow => "think/slow",
            Self::LampSocket => "robot/socket",
            Self::AppsDeploy => "apps/deploy",
            Self::AppsStart => "apps/start",
            Self::AppsStop => "apps/stop",
            Self::AppsRemove => "apps/remove",
            Self::AppsList => "apps/list",
            Self::AppsLogs => "apps/logs",
            Self::SkillsCheck => "skills/check",
            Self::SkillsPush => "skills/push",
            Self::SkillsList => "skills/list",
            Self::SkillsRemove => "skills/remove",
        }
    }

    /// A deployed app's service, which `crate::apps` answers.
    pub fn is_app(self) -> bool {
        matches!(
            self,
            Self::AppsDeploy
                | Self::AppsStart
                | Self::AppsStop
                | Self::AppsRemove
                | Self::AppsList
                | Self::AppsLogs
        )
    }

    pub fn id(self) -> u32 {
        Self::ALL
            .iter()
            .position(|service| *service == self)
            .map_or(0, |index| index as u32 + 1)
    }

    pub fn of_id(id: u32) -> Option<Self> {
        let index = usize::try_from(id).ok()?.checked_sub(1)?;
        Self::ALL.get(index).copied()
    }
}

/// Call `service` with `request`, a JSON object. `Ok` is the program's own
/// reply, a response even when it carries an `error` of its own (a say the
/// voice refused, a tool that could not run). `Err` is the bridge failing
/// the call (no socket, no reply in time, a request it cannot send), which
/// the client is told as a `serviceCallFailure`.
pub(crate) async fn call(
    service: Service,
    shared: &std::sync::Arc<crate::Shared>,
    request: Map<String, Value>,
) -> Result<Value, String> {
    let sockets = &shared.config.sockets;
    let skills = &shared.config.skills;
    match service {
        Service::VoiceSay => say(&sockets.say, request).await,
        Service::BodyMood => datagram(&sockets.mood, &Value::Object(request)).await,
        Service::BodyGaze => datagram(&sockets.gaze, &Value::Object(request)).await,
        Service::ActionsCall => tool_call(&sockets.actions, request).await,
        Service::ActionsTools => tools(&sockets.actions).await,
        Service::SkillsCall => tool_call(&sockets.skills, request).await,
        Service::SkillsTools => tools(&sockets.skills).await,
        Service::ScheduleCall => {
            one_line(&sockets.schedule, &Value::Object(request), LINE_WITHIN).await
        }
        // Not for this cut: pai-memory's socket is its own user's alone
        // (0600), and a developer-mode way in comes later.
        Service::MemoryCall => Err(MEMORY_CLOSED.to_owned()),
        Service::EyesWho => eyes_who(shared.config.bus.root(), request, LINE_WITHIN).await,
        Service::TasksCall => {
            one_line(
                &sockets.tasks.join("request.sock"),
                &Value::Object(request),
                LINE_WITHIN,
            )
            .await
        }
        // `{"prompt", "system"?, "persona"?}` -> `{"text"}`, or `{"error"}`.
        Service::ThinkFast => {
            one_line(
                &sockets.think_fast,
                &Value::Object(request),
                THINK_FAST_WITHIN,
            )
            .await
        }
        // Admission returns task_id and store; progress and final words are
        // correlated on the separate think/slow/events channel.
        Service::ThinkSlow => crate::slow::service(shared, Value::Object(request)).await,
        Service::LampSocket => any_socket(sockets, &request).await,
        // A skill folder put on the lamp, while the kit is on.
        Service::SkillsCheck => crate::skills::check(skills, &request).await,
        Service::SkillsPush => crate::skills::push(skills, &sockets.skills_manage, &request).await,
        Service::SkillsList => crate::skills::list(&sockets.skills_manage).await,
        Service::SkillsRemove => crate::skills::remove(&sockets.skills_manage, &request).await,
        // Answered by `crate::apps`, which holds the apps.
        Service::AppsDeploy
        | Service::AppsStart
        | Service::AppsStop
        | Service::AppsRemove
        | Service::AppsList
        | Service::AppsLogs => Err("an apps service is the bridge's own".into()),
    }
}

/// Why a socket could not be reached.
fn unreached(path: &Path, fault: &io::Error) -> String {
    match fault.kind() {
        io::ErrorKind::NotFound => NO_SUCH_SOCKET.to_owned(),
        io::ErrorKind::PermissionDenied => format!("permission denied: {}", path.display()),
        io::ErrorKind::ConnectionRefused => format!("nobody answers on {}", path.display()),
        _ => format!("{}: {fault}", path.display()),
    }
}

/// A reply that is not JSON, as the failure says it: its start only.
fn not_json(reply: &str) -> String {
    let start: String = reply.chars().take(200).collect();
    format!("the reply is not JSON: {start}")
}

type Reader = BufReader<tokio::io::Take<UnixStream>>;

/// A new connection to `path` with `line` sent on it, a line end added if
/// it has none, read from then on.
async fn send_line(path: &Path, line: &[u8]) -> Result<Reader, String> {
    let mut stream = match tokio::time::timeout(CONNECT_WITHIN, UnixStream::connect(path)).await {
        Ok(Ok(stream)) => stream,
        Ok(Err(fault)) => return Err(unreached(path, &fault)),
        Err(_) => {
            return Err(format!(
                "{} took no connection within {} s",
                path.display(),
                CONNECT_WITHIN.as_secs()
            ));
        }
    };
    let mut sent = line.to_vec();
    if !sent.ends_with(b"\n") {
        sent.push(b'\n');
    }
    stream
        .write_all(&sent)
        .await
        .map_err(|fault| format!("writing to {}: {fault}", path.display()))?;
    // One byte past the most, so a reply over it is told from one that ends
    // at it.
    Ok(BufReader::new(stream.take(MOST_REPLY_BYTES + 1)))
}

/// The next reply line without its line end, or `None` once the other side
/// has closed. A reply over [`MOST_REPLY_BYTES`] in all is an error, never
/// a line cut short taken for a whole one.
async fn next_line(reader: &mut Reader) -> io::Result<Option<String>> {
    let mut line = Vec::new();
    let read = reader.read_until(b'\n', &mut line).await?;
    if reader.get_ref().limit() == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the reply is over {MOST_REPLY_BYTES} bytes"),
        ));
    }
    if read == 0 {
        return Ok(None);
    }
    while line
        .last()
        .is_some_and(|byte| matches!(byte, b'\n' | b'\r'))
    {
        line.pop();
    }
    Ok(Some(String::from_utf8_lossy(&line).into_owned()))
}

/// One JSON line to `path`, and its one reply line, as JSON.
pub(crate) async fn one_line(
    path: &Path,
    request: &Value,
    within: Duration,
) -> Result<Value, String> {
    let line = request.to_string().into_bytes();
    let asked = async {
        let mut reader = send_line(path, &line).await?;
        match next_line(&mut reader).await {
            Ok(Some(reply)) => serde_json::from_str(&reply).map_err(|_| not_json(&reply)),
            Ok(None) => Err("the socket closed with no reply".to_owned()),
            Err(fault) => Err(format!("reading the reply: {fault}")),
        }
    };
    tokio::time::timeout(within, asked)
        .await
        .unwrap_or_else(|_| Err(format!("no reply within {} ms", within.as_millis())))
}

/// `eyes/who`: `request` asked of the eyes on the bus at `root`, as
/// `pai-bridge.service` (the bus's private `eyes/who`, which takes the kit
/// while Connect SDK is on; #10152, no longer their who socket), and their
/// answer, within `within`. On a blocking thread: a call waits on its own
/// reply socket.
async fn eyes_who(
    root: &Path,
    request: Map<String, Value>,
    within: Duration,
) -> Result<Value, String> {
    let root = root.to_path_buf();
    let asked = tokio::task::spawn_blocking(move || {
        pai_ipc::eyes_who::ask(&root, EYES_WHO_SOURCE, &Value::Object(request), within)
    })
    .await
    .map_err(|_| "the ask of the eyes was lost".to_owned())?;
    asked.map_err(|error| match error.kind() {
        io::ErrorKind::TimedOut => format!("no reply within {} ms", within.as_millis()),
        io::ErrorKind::NotConnected
        | io::ErrorKind::NotFound
        | io::ErrorKind::ConnectionRefused => "the eyes are not on the bus".to_owned(),
        _ => format!("asking the eyes on the bus: {error}"),
    })
}

/// The bridge's name as it asks the eyes on the bus.
const EYES_WHO_SOURCE: &str = "bridge";

/// `voice/say`: the caller's fields over `{"skill":"bridge"}`, with the
/// voice's required `expires_in_ms` when none is given, and `text` said
/// exactly as written (`"exact": true`, pai-control's default for a
/// computer) unless the caller says `exact` itself: an exact line is
/// rendered straight to speech, no model, and waits only while the lamp
/// speaks, someone talks with it, an answer or a reminder is owed. The
/// voice's `begun` line is passed over and its outcome line returned, a
/// refusal included.
async fn say(path: &Path, request: Map<String, Value>) -> Result<Value, String> {
    let mut line = Map::new();
    line.insert("skill".into(), json!(SAY_SKILL));
    line.extend(request);
    line.entry("expires_in_ms")
        .or_insert_with(|| json!(SAY_EXPIRES_MS));
    if line.contains_key("text") && !NOT_WITH_EXACT.iter().any(|field| line.contains_key(*field)) {
        line.insert("exact".into(), json!(true));
    }
    let expires = line
        .get("expires_in_ms")
        .and_then(Value::as_u64)
        .unwrap_or(SAY_EXPIRES_MS)
        .min(SAY_LONGEST_EXPIRY_MS);
    let within = Duration::from_millis(expires) + SAY_PLAYS_WITHIN;
    let line = Value::Object(line).to_string().into_bytes();
    let asked = async {
        let mut reader = send_line(path, &line).await?;
        loop {
            match next_line(&mut reader).await {
                Ok(Some(text)) => {
                    let answer: Value = serde_json::from_str(&text).map_err(|_| not_json(&text))?;
                    if answer.get("outcome").is_some() {
                        return Ok(answer);
                    }
                }
                Ok(None) => return Err("the voice closed the connection with no outcome".into()),
                Err(fault) => return Err(format!("reading the voice's answer: {fault}")),
            }
        }
    };
    tokio::time::timeout(within, asked)
        .await
        .unwrap_or_else(|_| Err(format!("no outcome within {} s", within.as_secs())))
}

/// `body/mood`, `body/gaze`: the request as one datagram.
async fn datagram(path: &Path, request: &Value) -> Result<Value, String> {
    let bytes = request.to_string().into_bytes();
    let socket = UnixDatagram::unbound().map_err(|fault| format!("a datagram socket: {fault}"))?;
    match tokio::time::timeout(DATAGRAM_WITHIN, socket.send_to(&bytes, path)).await {
        Ok(Ok(_)) => Ok(json!({"sent": true})),
        Ok(Err(fault)) => Err(unreached(path, &fault)),
        Err(_) => Err(format!(
            "{} took no datagram within {} ms: its queue is full",
            path.display(),
            DATAGRAM_WITHIN.as_millis()
        )),
    }
}

/// `actions/call`, `skills/call`: `{"op":"call","name":…,"args":…}`, the
/// caller's fields as given, `op` and `args` filled in when left out.
async fn tool_call(folder: &Path, request: Map<String, Value>) -> Result<Value, String> {
    let mut line = Map::new();
    line.insert("op".into(), json!("call"));
    line.extend(request);
    line.entry("args").or_insert_with(|| json!({}));
    one_line(&folder.join("call.sock"), &Value::Object(line), LINE_WITHIN).await
}

/// `actions/tools`, `skills/tools`: the folder's `tools.json`.
async fn tools(folder: &Path) -> Result<Value, String> {
    let path = folder.join("tools.json");
    let read = tokio::task::spawn_blocking(move || -> io::Result<Vec<u8>> {
        let file = std::fs::File::open(&path)?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(
            &mut std::io::Read::take(file, MOST_TOOLS_BYTES + 1),
            &mut bytes,
        )?;
        if bytes.len() as u64 > MOST_TOOLS_BYTES {
            return Err(io::Error::other("tools.json is over 1 MiB"));
        }
        Ok(bytes)
    })
    .await;
    match read {
        Ok(Ok(bytes)) => {
            serde_json::from_slice(&bytes).map_err(|_| "tools.json is not JSON".to_owned())
        }
        Ok(Err(fault)) if fault.kind() == io::ErrorKind::NotFound => Err("no such file".to_owned()),
        Ok(Err(fault)) => Err(format!("tools.json: {fault}")),
        Err(_) => Err("tools.json could not be read".to_owned()),
    }
}

fn matches_stream(requested: &Path, configured: &Path) -> bool {
    if requested.as_os_str() == configured.as_os_str() {
        return true;
    }
    // Never normalize separators, dot components, or arbitrary --run overrides.
    fn suffix(path: &Path) -> Option<&str> {
        path.to_str()?.strip_prefix("/run/")
    }
    let (Some(asked), Some(actual)) = (suffix(requested), suffix(configured)) else {
        return false;
    };
    [("lampos-", "pai-"), ("pai-", "lampos-")].iter().any(|(a, b)| {
        matches!((asked.strip_prefix(a), actual.strip_prefix(b)), (Some(x), Some(y)) if x == y)
    })
}

/// `robot/socket`: `line` (a JSON value, or a string sent as it is) to one of
/// the kit's stream sockets ([`Sockets::streams`], named exactly: any other
/// path is refused before anything connects), and every reply line until it
/// closes, `lines` lines came (1,000 at most) or `timeout_ms` passed (5 s
/// unless given, 10 min at most). Each line as JSON, or as a string when it
/// is not JSON. A wait that runs out with no line fails the call; one that
/// runs out after some says `"timed_out": true` with them. A reply over
/// 1 MiB in all fails it.
async fn any_socket(sockets: &Sockets, request: &Map<String, Value>) -> Result<Value, String> {
    let Some(path) = request.get("path").and_then(Value::as_str) else {
        return Err("path is the socket's absolute path".into());
    };
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err("path is the socket's absolute path".into());
    }
    let streams = sockets.streams();
    // Resolve a release-old spelling only to an exact, configured stream.
    // Always dial the configured path, never a path supplied by a client.
    let Some(path) = streams.iter().find(|stream| matches_stream(path, stream)) else {
        let named: Vec<String> = streams
            .iter()
            .map(|stream| stream.display().to_string())
            .collect();
        return Err(format!(
            "{}: robot/socket reaches only the kit's sockets: {}",
            path.display(),
            named.join(", ")
        ));
    };
    let line = match request.get("line") {
        Some(Value::String(text)) => text.clone().into_bytes(),
        Some(value) => value.to_string().into_bytes(),
        None => return Err("line is what to send: JSON, or a string sent as it is".into()),
    };
    let within = Duration::from_millis(
        request
            .get("timeout_ms")
            .and_then(Value::as_u64)
            .unwrap_or(SOCKET_WITHIN_MS)
            .clamp(1, SOCKET_LONGEST_MS),
    );
    let most = request
        .get("lines")
        .and_then(Value::as_u64)
        .unwrap_or(MOST_LINES)
        .clamp(1, MOST_LINES);
    let until = Instant::now() + within;
    let mut reader = match tokio::time::timeout_at(until, send_line(path, &line)).await {
        Ok(reader) => reader?,
        Err(_) => return Err(format!("no connection within {} ms", within.as_millis())),
    };
    let mut lines = Vec::new();
    let mut timed_out = false;
    while (lines.len() as u64) < most {
        match tokio::time::timeout_at(until, next_line(&mut reader)).await {
            Ok(Ok(Some(text))) => {
                lines.push(serde_json::from_str(&text).unwrap_or(Value::String(text)));
            }
            Ok(Ok(None)) => break,
            // A reply over the most, or a read that broke: what came is not
            // the whole of it.
            Ok(Err(fault)) => return Err(format!("reading the reply: {fault}")),
            Err(_) => {
                if lines.is_empty() {
                    return Err(format!("no reply line within {} ms", within.as_millis()));
                }
                timed_out = true;
                break;
            }
        }
    }
    let mut answer = json!({"lines": lines});
    if timed_out {
        answer["timed_out"] = json!(true);
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_service_has_one_id_and_the_names_are_the_designs() {
        for (index, service) in Service::ALL.iter().enumerate() {
            assert_eq!(service.id(), index as u32 + 1);
            assert_eq!(Service::of_id(service.id()), Some(*service));
        }
        assert_eq!(Service::of_id(0), None);
        assert_eq!(Service::of_id(Service::ALL.len() as u32 + 1), None);
        let names: Vec<&str> = Service::ALL.iter().map(|service| service.name()).collect();
        assert_eq!(
            names,
            [
                "voice/say",
                "body/mood",
                "body/gaze",
                "actions/call",
                "actions/tools",
                "skills/call",
                "skills/tools",
                "schedule/call",
                "memory/call",
                "eyes/who",
                "tasks/call",
                "think/fast",
                "think/slow",
                "robot/socket",
                "apps/deploy",
                "apps/start",
                "apps/stop",
                "apps/remove",
                "apps/list",
                "apps/logs",
                "skills/check",
                "skills/push",
                "skills/list",
                "skills/remove",
            ]
        );
    }

    /// `eyes/who` is asked of the eyes on the bus, the request as the
    /// call's body and their answer as it is; eyes not there, or not
    /// answering in time, fail the call, said.
    #[test]
    fn eyes_who_is_asked_on_the_bus() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let root = pai_ipc::eyes_who::test_root();
        let eyes = pai_ipc::eyes_who::fake_eyes_by(&root, "pai-bridge.service", 2, |asked| {
            (asked != &serde_json::json!({"who": true}))
                .then(|| serde_json::json!({"people": ["Lan"]}))
        });
        let mut request = Map::new();
        request.insert("list".into(), Value::Bool(true));
        assert_eq!(
            runtime
                .block_on(eyes_who(&root, request, Duration::from_secs(2)))
                .unwrap(),
            serde_json::json!({"people": ["Lan"]})
        );
        // Held, never answered: the call's own bound.
        let mut request = Map::new();
        request.insert("who".into(), Value::Bool(true));
        assert_eq!(
            runtime.block_on(eyes_who(&root, request.clone(), Duration::from_millis(150))),
            Err("no reply within 150 ms".to_owned())
        );
        assert_eq!(
            eyes.join().unwrap(),
            [
                serde_json::json!({"list": true}),
                serde_json::json!({"who": true})
            ]
        );
        assert_eq!(
            runtime.block_on(eyes_who(
                &root.join("gone"),
                request,
                Duration::from_millis(150)
            )),
            Err("the eyes are not on the bus".to_owned())
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn old_socket_names_resolve_only_to_the_configured_product_stream() {
        let actual = Path::new("/run/pai-schedule/call.sock");
        let old = Path::new("/run").join(format!("{}schedule/call.sock", "lampos-"));
        assert!(matches_stream(&old, actual));
        assert!(matches_stream(actual, &old));
        for bad in [
            "/run/pai-schedule/./call.sock",
            "/run/pai-schedule/../pai-skills/call.sock",
            "/run/pai-schedule//call.sock",
            "/tmp/pai-schedule/call.sock",
        ] {
            assert!(!matches_stream(Path::new(bad), &old));
        }
    }

    #[test]
    fn the_sockets_are_where_the_product_units_put_them() {
        let sockets = Sockets::default();
        assert_eq!(sockets.say, Path::new("/run/pai-say/say.sock"));
        assert_eq!(sockets.mood, Path::new("/run/pai-body/mood.sock"));
        assert_eq!(sockets.gaze, Path::new("/run/pai-body/gaze.sock"));
        assert_eq!(
            sockets.actions.join("call.sock"),
            Path::new("/run/pai-actions/call.sock")
        );
        assert_eq!(
            sockets.skills.join("tools.json"),
            Path::new("/run/pai-skills/tools.json")
        );
        assert_eq!(sockets.schedule, Path::new("/run/pai-schedule/call.sock"));
        assert_eq!(sockets.memory, Path::new("/run/pai-memory/memory.sock"));
        assert_eq!(sockets.who, Path::new("/run/pai-eyes/who.sock"));
        assert_eq!(
            sockets.tasks.join("request.sock"),
            Path::new("/run/pai-tasks/request.sock")
        );
        assert_eq!(sockets.think_fast, Path::new("/run/pai-tasks/think.sock"));
        assert_eq!(sockets.camera_image, Path::new("/run/pai-eyes-image"));
        assert_eq!(
            sockets.skills_manage,
            Path::new("/run/pai-skills-manage/manage.sock")
        );
    }
}
