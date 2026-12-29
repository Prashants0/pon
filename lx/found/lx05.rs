// Fault (High for systems with glibc before 2.33: Debian 11, Ubuntu 20.04, RHEL/AlmaLinux 8), a compiler built there:
// `pon run` and `pon test` refuse EVERY program, also this one: `error[link-failed]: libc/libm has no stat`.
// `pon build` of this one works, but a file that uses fs::metadata, Path::exists or is_dir says "version `GLIBC_2.33' not found",
// with exp/ln/powf 2.29, with hypot 2.35 (also on RHEL/AlmaLinux 9, glibc 2.34). rustc's programs run on all of them.
// Place: crates/pon_link/src/image_linux.rs `imports` looks up all names at once and stops at the first missing one;
// crates/pon_link/src/elf.rs has the fixed versions.
fn main() { println!("hello"); }
