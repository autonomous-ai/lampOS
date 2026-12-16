//! `pai-services [--enable] [--store DIR] [--run DIR] [--run-calls]`: the person's linked
//! services, on the admin socket (`<run>/admin.sock`, pai-cloud only) and
//! the voice's tools folder (`<run>/tools/`, pai-voice only). Off unless
//! `PAI_SERVICES=on` (a drop-in on its unit, as in pai-cloud's and the
//! voice's) or `--enable`: off, it opens no socket and exits at once, so its
//! unit stays inactive. `pai-services --pdf-text` is the service's own
//! child for one PDF's text (`mail::pdf`), never started by hand.
//! `pai-services mcp` is the lamp's agent's MCP server over stdio
//! (`mcp_server`, `PAI_AGENT_SERVICES`), started by Hermes in a skill's
//! run: it holds no service token and reaches the services only through
//! pai-control's control socket with the run's one-run token.
//! `--run-calls` keeps the last 64 calls across all skill runs, no
//! content, for the voice's `run_calls_since` (`run_calls`, the linked-service memory plan,
//! slice 4); off without it.
use pai_services::{
    ENVIRONMENT, SKILL_READS_ENVIRONMENT,
    mail::{self, Gmail},
    mcp_server,
    net::Https,
    on,
    refresh::Backend,
    run_calls, serve, skill_secrets, skill_writes, store, tools,
};
use std::{
    fs, io,
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
};

const USAGE: &str = "usage: pai-services [--enable] [--store DIR] [--run DIR] [--run-calls] (PAI_SERVICES=on is --enable)";

fn say(line: &str) {
    eprintln!("pai-services: {line}");
}

/// A socket at `path`, a stale one removed first, then opened to its
/// group (`lampos`, the unit's): the peer check tells the asker apart.
fn bind(path: &Path) -> io::Result<UnixListener> {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o660))?;
    Ok(listener)
}

fn main() -> ExitCode {
    // A PDF attachment's parse, in a child of the service (`mail::pdf`):
    // nothing else of the service is started.
    if std::env::args().nth(1).as_deref() == Some(mail::pdf::CHILD_ARG) {
        return mail::pdf::child();
    }
    // The lamp's agent's MCP server, on standard input and output.
    if std::env::args().nth(1).as_deref() == Some(mcp_server::ARG) {
        if std::env::args().nth(2).is_some() {
            say(
                "usage: pai-services mcp (PAI_CONTROL_SOCKET and PAI_CONTROL_TOKEN, a skill run's)",
            );
            return ExitCode::from(2);
        }
        let link = mcp_server::Link::from_environment();
        return match mcp_server::serve(&link, io::stdin().lock(), io::stdout().lock()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                say(&format!("mcp: {}", error.kind()));
                ExitCode::FAILURE
            }
        };
    }
    let mut enable = on(pai_env::var(ENVIRONMENT).ok().as_deref());
    let mut store = PathBuf::from(store::DIR);
    let mut run = PathBuf::from("/run/pai-services");
    let mut run_calls_on = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--enable" => enable = true,
            run_calls::FLAG => run_calls_on = true,
            "--store" | "--run" => {
                let Some(value) = args.next() else {
                    say(USAGE);
                    return ExitCode::from(2);
                };
                if arg == "--store" {
                    store = value.into();
                } else {
                    run = value.into();
                }
            }
            _ => {
                say(USAGE);
                return ExitCode::from(2);
            }
        }
    }
    if !enable {
        say("off: PAI_SERVICES=on or --enable starts it; no socket opened");
        return ExitCode::SUCCESS;
    }
    // The backend, for refresh only, as pai-cloud reads it.
    let backend = std::env::var_os("CREDENTIALS_DIRECTORY")
        .map(PathBuf::from)
        .and_then(|credentials| Backend::load(&credentials));
    if backend.is_none() {
        say("no backend link: OAuth links are used until they expire, never renewed");
    }
    // A made skill's reads (#5288): pai-skills may call, for service_read.
    let skill_reads = on(pai_env::var(SKILL_READS_ENVIRONMENT).ok().as_deref());
    if skill_reads {
        say("a made skill's reads on: pai-skills may read, never write");
    }
    // A made skill's approved write (#6066): pai-skills may send it.
    let skill_writes = on(pai_env::var(skill_writes::ENVIRONMENT).ok().as_deref());
    if skill_writes {
        say("a made skill's writes on: pai-skills may send each write the owner said yes to");
    }
    // A skill's run on the lamp's Hermes (#6432): pai-control may call, for
    // a read or a write prepared, under the run's grants.
    say("a skill run's services on: pai-control may read, or prepare a write for a spoken yes");
    // An uploaded skill's keys given in the app (PAI_SKILL_SECRETS):
    // kept here, and asked for by pai-tasks for a run.
    let skill_secrets = skill_secrets::on(pai_env::var(skill_secrets::ENVIRONMENT).ok().as_deref());
    if skill_secrets {
        say("a skill's keys on: kept from the app, given to its run by pai-tasks alone");
    }
    // The last 64 calls across all skill runs, no content, for the voice
    // (slice 4).
    if run_calls_on {
        say("skill runs' calls kept: the last 64 across all runs, no content, for the voice alone");
    }
    let services = serve::Services::new(store::Store(store), Https, Gmail, backend)
        .with_skill_reads(skill_reads)
        .with_skill_writes(skill_writes)
        .with_skill_secrets(skill_secrets)
        .with_run_calls(run_calls_on);
    let tools_dir = run.join("tools");
    let opened = (|| -> io::Result<(UnixListener, UnixListener)> {
        fs::create_dir_all(&tools_dir)?;
        fs::set_permissions(&tools_dir, fs::Permissions::from_mode(0o755))?;
        let admin = bind(&run.join("admin.sock"))?;
        let calls = bind(&tools_dir.join(tools::CALL_SOCKET))?;
        tools::write(&tools_dir)?;
        Ok((admin, calls))
    })();
    let (admin, calls) = match opened {
        Ok(listeners) => listeners,
        Err(error) => {
            say(&format!("its sockets could not be opened: {error}"));
            return ExitCode::FAILURE;
        }
    };
    let services = Arc::new(services);
    say(&format!("serving {}", run.display()));
    let admin_services = services.clone();
    std::thread::spawn(move || serve::serve(admin, admin_services, serve::Door::Admin));
    serve::serve(calls, services, serve::Door::Tools);
    ExitCode::FAILURE
}
