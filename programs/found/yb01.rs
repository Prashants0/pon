// Fault (High): a program started with `Command` inherits "SIGPIPE is ignored" from the Tovi program. Rust gives the
// child the usual SIGPIPE again, so `yes | head` ends silently and `kill -PIPE $$` ends the shell.
// Place: crates/tovi_front/src/sys_darwin.tovi:397 (sys_spawn / sys_launch: no posix_spawnattr); the runtime ignores
// SIGPIPE in crates/tovi_codegen/src/runtime.rs:70. Rust: posix_spawnattr_setsigdefault(SIGPIPE), an empty signal mask,
// flags POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSIGMASK.
// How to see it: tovi build yb01.rs -o p && ./p     (debug, --release and `tovi run` are the same)
// expected (rustc): "y\ndone\n" with an empty stderr, then "signal: 13 (SIGPIPE)"
// got: stderr "yes: stdout: Broken pipe\n", then "exit status: 0"
use std::process::Command;
fn main() {
    let o = Command::new("sh").arg("-c").arg("yes | head -1; echo done").output().unwrap();
    println!("{:?} {:?}", String::from_utf8(o.stdout), String::from_utf8(o.stderr));
    println!("{}", Command::new("sh").arg("-c").arg("kill -PIPE $$; exit 0").status().unwrap());
}
