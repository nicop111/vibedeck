//! Everything vibedeck knows and does, without any UI.

pub mod agents;
pub mod cmd;
pub mod config;
pub mod coverage;
pub mod db;
pub mod disk;
pub mod git;
pub mod hashes;
pub mod instructions;
pub mod just;
pub mod migrate;
pub mod notes;
pub mod progress;
pub mod project;
pub mod release;
pub mod rewrite;
pub mod roadmap;
pub mod scaffold;
pub mod secrets;
pub mod tech;
pub mod term;

pub use anyhow::{Error, Result};
