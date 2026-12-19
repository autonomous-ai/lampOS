//! Offline copies and private verification for the one-time product rename.
pub mod accounts;
pub(crate) mod admission;
pub use admission::updater_only;
pub mod catalog;
pub mod copy;
pub mod fence;
pub mod graph;
pub mod host;
pub mod inventory;
pub mod job;
pub mod people;
pub mod program_links;
pub(crate) mod scope;
mod setting_paths;
pub mod settings_links;
pub(crate) mod stock_parent;
pub mod transaction;
mod writers;
