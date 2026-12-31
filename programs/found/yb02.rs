// Fault (High): Ctrl-C at `tovi run` (with the daemon) ends the program, but not what it started: the child goes on
// without a parent. As a built file, and with `tovi run --no-daemon`, the terminal's SIGINT reaches both.
// Place: crates/tovi/src/sys.rs:89 (setsid of the daemon), crates/tovi/src/exec.rs: the program runs in the daemon's
// session, not in the client's process group; only the program itself is killed.
// How to see it: in a terminal, `tovi run yb02.rs`, Ctrl-C, then `ps -A | grep 'sleep 47'`
// (without a terminal: start the client in a process group of its own, then kill(-group, SIGINT))
// expected (rustc, --no-daemon): no `sleep 47` left      got: `sleep 47` is still there, its parent is process 1
// Way out: run programs that import posix_spawnp from the client, as --no-daemon does (repairs yb03 too).
use std::process::Command;
fn main() {
    let mut c = Command::new("sleep").arg("47").spawn().unwrap();
    println!("started");
    println!("{:?}", c.wait());
}
