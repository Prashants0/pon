//! Lays out compiled functions as a signed Mach-O file or as runnable memory.
//!
//! `layout` decides where everything goes and applies relocations; `macho`
//! wraps the result in a file, `image` puts it in executable memory.
mod elf;
pub mod fd;
#[cfg_attr(target_os = "linux", path = "image_linux.rs")]
#[cfg_attr(windows, path = "image_windows.rs")]
mod image;
mod layout;
mod macho;
mod pe;
pub mod sha256;

pub use elf::{elf_arm64, elf_arm64_unversioned, elf_x64};
pub use image::{wait, Exit, Image, Standby, StandbyPool, Stdio};
#[cfg(unix)]
pub use image::{append_limits, prepare_limits, standby_main, REPORT_FD};
#[cfg(windows)]
pub use image::{clean, kill, process};
pub use macho::{macho, macho_with_names};
pub use pe::pe_x64;

/// Link `p` into an executable for `platform`. `shims`: `pon_codegen::shims_for(platform)`.
pub fn link(
    p: &pon_ir::Program, names: Option<&[String]>, platform: pon_ir::Platform, shims: &[(pon_ir::Import, pon_ir::CompiledFn)],
) -> Result<Vec<u8>, String> {
    match platform {
        pon_ir::Platform::MacArm64 => match names {
            Some(names) => macho_with_names(p, names),
            None => macho(p),
        },
        pon_ir::Platform::LinuxArm64 => elf_arm64(p),
        pon_ir::Platform::LinuxX64 => elf_x64(p),
        pon_ir::Platform::WinX64 => pe_x64(p, shims),
        other => Err(format!("linking for target `{}` is not implemented yet", other.triple())),
    }
}
