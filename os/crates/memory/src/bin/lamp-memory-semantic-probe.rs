//! Times meaning search's local model (#9388) on the machine it runs on:
//! the cold load, each line's embedding, the memory the model adds and its
//! files' sizes. The model is found and checked as lamp-memory finds it
//! (`LAMP_MEMORY_SEMANTIC_MODEL`, `_MODEL_SHA256`, `_TOKENIZER_SHA256`).
//! Prints numbers only, never a line's words. Development only.
use pai_memory::semantic::{self, local};
use std::{env, fs, path::Path, process::ExitCode, time::Instant};

const USAGE: &str = "usage: lamp-memory-semantic-probe ENTRIES_FILE [QUERIES_FILE]\n\
One line a kept thing (and a question), as the voice would send them. With the\n\
model's directory and SHA-256s in LAMP_MEMORY_SEMANTIC_MODEL,\n\
LAMP_MEMORY_SEMANTIC_MODEL_SHA256 and LAMP_MEMORY_SEMANTIC_TOKENIZER_SHA256.";

/// This process's resident and peak memory in KiB, from Linux's
/// /proc/self/status; none elsewhere.
fn rss() -> String {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .map(|rest| rest.trim().trim_end_matches(" kB").to_owned())
            .unwrap_or_else(|| "na".into())
    };
    format!("rss_kb={} peak_kb={}", field("VmRSS:"), field("VmHWM:"))
}

fn timings(model: &local::Model, file: &str, what: &str) -> Result<(), String> {
    let text = fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
    let mut ms: Vec<f64> = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let start = Instant::now();
        model.embed(line)?;
        ms.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    if ms.is_empty() {
        return Err(format!("{file}: no lines"));
    }
    ms.sort_by(f64::total_cmp);
    let at = |q: f64| ms[((ms.len() - 1) as f64 * q).round() as usize];
    println!(
        "{what} lines={} embed_ms p50={:.1} p90={:.1} max={:.1}",
        ms.len(),
        at(0.5),
        at(0.9),
        at(1.0)
    );
    Ok(())
}

fn run(args: &[String]) -> Result<(), String> {
    let get = |key: &str| pai_env::var(key).map_err(|_| format!("{key} is not set"));
    let dir = get(semantic::MODEL)?;
    let dir = Path::new(&dir);
    let size = |name: &str| fs::metadata(dir.join(name)).map(|m| m.len()).unwrap_or(0);
    println!(
        "model_bytes={} tokenizer_bytes={} tokens={} before {}",
        size(local::MODEL_FILE),
        size(local::TOKENIZER_FILE),
        local::TOKENS,
        rss()
    );
    let start = Instant::now();
    let model = local::Model::open(
        dir,
        &get(semantic::MODEL_SHA256)?,
        &get(semantic::TOKENIZER_SHA256)?,
    )?;
    let load = start.elapsed().as_secs_f64() * 1000.0;
    let width = model.embed("width")?.len();
    println!("load_ms={load:.0} width={width} after_load {}", rss());
    timings(&model, &args[0], "entries")?;
    if let Some(queries) = args.get(1) {
        timings(&model, queries, "queries")?;
    }
    println!("end {}", rss());
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.len() > 2 || args[0].starts_with('-') {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("lamp-memory-semantic-probe: {why}");
            ExitCode::FAILURE
        }
    }
}
