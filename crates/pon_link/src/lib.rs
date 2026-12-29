//! Lays out compiled functions as a signed Mach-O file or as runnable memory.
//!
//! `layout` decides where everything goes and applies relocations; `macho`
//! wraps the result in a file, `image` puts it in executable memory.
mod image;
mod layout;
mod macho;
pub mod sha256;

pub use image::{append_limits, prepare_limits, standby_main, wait, Exit, Image, Standby, StandbyPool, Stdio, REPORT_FD};
pub use macho::{macho, macho_with_names};

/// Link `p` into an executable for `platform`.
pub fn link(p: &pon_ir::Program, names: Option<&[String]>, platform: pon_ir::Platform) -> Result<Vec<u8>, String> {
    match platform {
        pon_ir::Platform::MacArm64 => match names {
            Some(names) => macho_with_names(p, names),
            None => macho(p),
        },
        other => Err(format!("linking for target `{}` is not implemented yet", other.triple())),
    }
}
