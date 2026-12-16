//! How the lamp is. See `docs/health.md`.
//!
//! Each part publishes a `Diagnostic` on the `diagnostics` stream once
//! a second. This crate combines the latest reports into a single
//! view of the lamp's health so readers can see both the overall
//! state and the part responsible for it.
//!
//! - [`parts`]: every part's newest report, and how they become one
//!   `Health`. Arithmetic, and nothing else.
//! - [`board`]: the board's own numbers, read from the system's files, and
//!   the board's own report: when a number is too high.
//! - [`heat`]: how hot the board is for the work that can wait, ok, warm
//!   or hot with hysteresis, published as `board/heat` (#7879).
//! - [`reach`]: whether the internet answers while the voice's link is
//!   down, so a relay outage is not taken for no internet (#830).
//! - [`serve`]: the loop that listens on the bus and publishes
//!   `robot/health`, `board/state` and `board/heat`.
//! - [`show`]: what `pai-health` prints for a person, and the status it
//!   ends with.

// Nothing in this library prints. What the loop has to say about itself
// leaves it as a `serve::Note` and what a person is shown as text, and the
// program prints both.
#![deny(clippy::print_stderr, clippy::print_stdout, clippy::dbg_macro)]

pub mod board;
pub mod heat;
pub mod parts;
pub mod reach;
pub mod serve;
pub mod show;
