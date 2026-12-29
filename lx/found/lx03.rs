// Fault (Low, Linux only, all modes): a script without `#!` does not start if it is found through a PATH that the command changes.
// rustc prints `Ok("from script\n")` (it uses execvp, which then takes /bin/sh); Pon prints `Err(Uncategorized)`, os error 8.
// The base is right on the Mac. Place: crates/pon_front/src/sys_linux.pon, `sys_launch`: posix_spawnp of glibc has no such step.
use std::process::Command;
fn main() {
    std::fs::write("lx03-script", "echo from script\n").unwrap(); Command::new("chmod").arg("755").arg("lx03-script").status().unwrap();
    println!("{:?}", Command::new("lx03-script").env("PATH", ".:/usr/bin:/bin").output().map(|o| String::from_utf8(o.stdout).unwrap()).map_err(|e| e.kind()));
    std::fs::remove_file("lx03-script").unwrap();
}
