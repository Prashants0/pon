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
pub use image::{limits_of, wait, Exit, Image, Standby, StandbyPool, Stdio};
#[cfg(unix)]
pub use image::{append_limits, prepare_limits, standby_main, REPORT_FD};
#[cfg(windows)]
pub use image::{clean, home, kill, may_stay, process, start_alone, sweep, took, Home};
pub use macho::{macho, macho_with_names};
pub use pe::{pe_arm64, pe_x64};

/// Link `p` into an executable for `platform`. `shims`: `tovi_codegen::shims_for(platform)`.
pub fn link(
    p: &tovi_ir::Program, names: Option<&[String]>, platform: tovi_ir::Platform, shims: &[(tovi_ir::Import, tovi_ir::CompiledFn)],
) -> Result<Vec<u8>, String> {
    match platform {
        tovi_ir::Platform::MacArm64 | tovi_ir::Platform::MacX64 => macho::macho_for(p, names, platform),
        tovi_ir::Platform::LinuxArm64 => elf_arm64(p),
        tovi_ir::Platform::LinuxX64 => elf_x64(p),
        tovi_ir::Platform::WinX64 => pe_x64(p, shims),
        tovi_ir::Platform::WinArm64 => pe_arm64(p, shims),
    }
}
