// Fault (Medium): under `pon run` with the daemon a program, and what it starts, has no terminal and has the umask and
// the limits of the daemon, not of the shell that called. So ssh, sudo, less or an editor cannot ask the user anything,
// and files get more rights than the user's umask allows. (Older than Command, but Command makes it easy to meet.)
// Place: crates/pon/src/sys.rs:89 (setsid), crates/pon/src/exec.rs (only descriptors, folder, arguments, environment
// go to the daemon)
// How to see it, in a terminal: pon stop; (cd /; pon run any.rs); umask 027; ulimit -n 200; pon run yb03.rs
// expected (rustc, and pon run --no-daemon): "tty ok\n0027\n200\n"
// got: "0022\n1048576\n", stderr "sh: /dev/tty: Device not configured\n"
use std::process::Command;
fn main() {
    let o = Command::new("sh").arg("-c").arg("echo >/dev/tty && echo tty ok; umask; ulimit -n").output().unwrap();
    println!("{:?} {:?}", String::from_utf8(o.stdout), String::from_utf8(o.stderr));
}
