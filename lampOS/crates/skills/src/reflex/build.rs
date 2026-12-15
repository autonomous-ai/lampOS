//! Compile the core skills into the process that owns each clock. Only
//! numeric literals reach generated Rust. File names, events and keys
//! come from this closed list, never from a downloaded skill.
use std::{env, fs, path::PathBuf};

pub fn main() {
    let host = env::var("CARGO_PKG_NAME").unwrap();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let compile = |name: &str, event: &str, keys: &[(&str, &str)]| {
        let path = format!("../skills/src/reflex/{name}/skill.toml");
        println!("cargo:rerun-if-changed={path}");
        let mut items = fs::read_to_string(path)
            .unwrap()
            .parse::<toml::Table>()
            .unwrap();
        assert_eq!(
            items
                .remove("on")
                .and_then(|v| v.as_str().map(str::to_owned))
                .as_deref(),
            Some(event),
            "{name}"
        );
        let mut code = String::new();
        for &(key, ty) in keys {
            let value = items
                .remove(key)
                .unwrap_or_else(|| panic!("{name}: missing {key}"));
            let literal = match value {
                toml::Value::Integer(n) if n > 0 && ty == "u64" => n.to_string(),
                toml::Value::Float(x) if x.is_finite() && x > 0. && ty != "u64" => format!("{x:?}"),
                _ => panic!("{name}: invalid {key}"),
            };
            code.push_str(&format!(
                "pub const {}: {ty} = {literal};\n",
                key.to_ascii_uppercase()
            ));
        }
        assert!(items.is_empty(), "{name}: unknown skill keys {items:?}");
        fs::write(out.join(format!("{name}.rs")), code).unwrap();
    };
    match host.as_str() {
        "lamp-voice" => {
            compile(
                "asleep",
                "muted",
                &[
                    ("after_ms", "u64"),
                    ("fade_ms", "u64"),
                    ("breath_ms", "u64"),
                ],
            );
            compile(
                "eye",
                "resting",
                &[
                    ("notice_after_us", "u64"),
                    ("blink_us", "u64"),
                    ("blink_low", "f32"),
                    ("look_dim_strong", "f32"),
                ],
            );
            compile(
                "thinking",
                "thinking_or_declined",
                &[
                    ("period_s", "f32"),
                    ("tail", "f32"),
                    ("close_share", "f32"),
                    ("reopen_share", "f32"),
                    ("let_go_us", "u64"),
                ],
            );
        }
        "lamp-expression" => {
            compile(
                "attention",
                "thinking_or_pause",
                &[("min_pause_gap_us", "u64")],
            );
            compile(
                "idle",
                "idle_or_wake",
                &[("ring_hour_us", "u64"), ("ring_breath_us", "u64")],
            );
            compile(
                "playout",
                "playout_or_interrupt",
                &[
                    ("stress_step", "f32"),
                    ("nod_spacing_us", "u64"),
                    ("sway_share", "f64"),
                ],
            );
        }
        "lamp-ring" => {
            compile(
                "waking",
                "power_on",
                &[
                    ("top_share", "f32"),
                    ("closed_half", "f32"),
                    ("edge", "f32"),
                ],
            );
        }
        _ => unreachable!(),
    }
}
