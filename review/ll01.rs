// Fault (Low, old, only glibc older than 2.24, such as CentOS 7): a program that cannot be started is no error there;
// `status()` is Ok with code 127.
// Place: crates/pon_front/src/sys_linux.pon:865 sys_launch: posix_spawn(p) of glibc < 2.24 does not tell of a failed exec.
//   std (library/std/src/sys/process/unix/unix.rs) asks for glibc >= 2.24 and forks otherwise.
// Cure: without posix_spawn_file_actions_addchdir_np (glibc < 2.29) take sys_fork_spawn always, not only for `current_dir`.
// How to see it: docker run -v $PWD:/b centos:7 /b/ll01
// Expected (rustc): Some(2) Some(2).  Got: None Some(2).
use std::process::Command;
fn main() {
    println!("{:?}", Command::new("/nonexistent/x").status().map_err(|e| e.raw_os_error()).err().flatten());
    println!("{:?}", Command::new("/nonexistent/x").current_dir("/").status().map_err(|e| e.raw_os_error()).err().flatten());
}
