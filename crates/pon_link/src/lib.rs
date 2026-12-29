//! Lays out compiled functions as a signed Mach-O file or as runnable memory.
//!
//! `layout` decides where everything goes and applies relocations; `macho`
//! wraps the result in a file, `image` puts it in executable memory.
mod image;
mod layout;
mod macho;
pub mod sha256;

pub use image::{standby_main, wait, Exit, Image, Standby, StandbyPool, Stdio};
pub use macho::{macho, macho_with_names};
