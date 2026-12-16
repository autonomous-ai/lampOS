//! Updates: a lamp keeps its lampOS current by itself (docs/updates.md).
//!
//! [`manifest`] is what a build is and its signature; [`publish`] makes
//! one where it is built; [`fetch`] reads a channel; [`unit`] reads and
//! changes a part's unit; [`quiet`] says when the voice may be switched;
//! [`judge`] whether a part is well after it; [`records`] is what is kept;
//! [`world`] is systemd, the bus, the disk and the clock behind traits;
//! [`product_skills`] is the product's skill folders a build carries;
//! [`round`] is one round of an update, with all of them; and [`own`] is
//! lamp-update switching itself, and putting itself back; [`models`] the
//! models a build carries; [`apply`] the settings and tmpfiles it carries,
//! written by `lamp-update-apply`; [`switches`] the product's switches,
//! and a kept file that turns one off.
#[cfg(test)]
#[path = "../../test-support/repo_file.rs"]
pub(crate) mod repo_file;

pub mod added;
pub mod agent_ns;
pub mod app_check;
pub mod apply;
pub mod auto;
pub mod cdn_feed;
pub mod check_units;
pub mod claude_install;
pub mod codex_install;
pub mod companion;
mod regular_file;
// Default-off product integration; kit lifecycle implementation lives under dev/.
#[path = "../../../../sdk/product/lifecycle.rs"]
pub mod developer;
pub mod engines;
pub mod fetch;
pub mod first_update;
pub mod fixed_copy;
pub mod gateway_keeper;
pub mod gemini_install;
pub mod grok_install;
pub mod harness_install;
mod head_touch;
pub mod heat;
pub mod hermes_gateway;
pub mod hermes_install;
pub mod hermes_schedule;
pub mod image;
pub mod install;
pub mod judge;
pub mod manifest;
pub mod migration;
pub mod models;
pub mod openclaw_install;
pub mod opencode_install;
pub mod own;
pub mod preinstall;
pub mod private_stores;
pub mod product_skills;
pub mod publish;
pub mod quiet;
pub mod records;
pub mod reset_hold;
pub mod rollout;
pub mod round;
pub mod sdk_tree;
mod sdk_unit;
mod setup_lifecycle;
pub mod status;
pub mod switches;
pub mod tap_install;
pub mod unit;
pub mod update_now;
pub mod walk;
pub mod world;
pub mod writer_files;
pub(crate) mod writer_plan;
pub mod writer_preimages;
pub mod writer_ready;
pub mod writer_refresh;
pub mod writer_settings;
pub mod writer_swap;
pub mod writer_unit;

pub use round::{Config, Outcome, World, round};

/// The installed updater and its recovery unit keep their original bus
/// contract across a product rename, including during the updater-only climb.
pub const UPDATE_BUS_VARIABLE: &str = "LAMP_BUS_ROOT";
/// The updater must reach the old product before the switch and after put-back.
pub const UPDATE_BUS_ROOT: &str = "/run/lampos-bus";
