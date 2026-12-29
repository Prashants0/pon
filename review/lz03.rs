// Fault (Low): "Not a directory" (os error 20) is reported as "No such file or directory" (os error 2).
// Place: crates/pon_front/src/sys_linux.pon:701 sys_fork_spawn: `if err == 2 || err == 20 { continue; }` also for a name with `/`,
//        and `code` stays 2 at the end; the same `code = 2` in sys_launch (changed PATH). New for `current_dir`: 95027e09 was right.
// Cure: with a `/` in the name give back the error as it is; in the search keep the last error (13 wins over it).
// How to see it: on Linux, `pon run lz03.rs` beside rustc.
// Expected (rustc, Linux): 20 20 20 20 20.  Got: 20 2 2 2 2.  95027e09: 20 20 20 2 2.  (On the Mac rustc and Pon both say 20 20 20 2 2.)
use std::process::Command;
fn main() {
    println!("{:?}", Command::new("/etc/passwd/x").status().map_err(|e| e.raw_os_error()).err());
    println!("{:?}", Command::new("/etc/passwd/x").current_dir("/").status().map_err(|e| e.raw_os_error()).err());
    println!("{:?}", Command::new("passwd/x").current_dir("/etc").status().map_err(|e| e.raw_os_error()).err());
    println!("{:?}", Command::new("nothing").env("PATH", "/bin:/etc/passwd").status().map_err(|e| e.raw_os_error()).err());
    println!("{:?}", Command::new("nothing").env("PATH", "/bin:/etc/passwd").current_dir("/").status().map_err(|e| e.raw_os_error()).err());
}
