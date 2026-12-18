//! persistence: `.eqd` documents, atomic writes and path resolution

pub mod atomic;
pub mod eqd;
pub mod path;

pub use atomic::write_atomic;
pub use eqd::{EqdError, Loaded, SCHEMA_VERSION, escape, load, parse, render, save, unescape};
pub use path::Paths;
