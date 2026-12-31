// CRASH OF THE PROGRAM (weight: high, blocks merging). Commit f06cc44c6.
// Looking up a name kills the program with signal 6 under `tovi test` (with and without the background
// process), `tovi run --no-daemon`, and `tovi run` when no standby process is ready: the first run after
// the background process starts, and runs at the same time. Later runs and `tovi build` are right, so the
// result depends on history. "localhost" itself does not crash.
// rustc, both modes: true / 1 ; tests pass
// Tovi: objc[..]: +[NSString initialize] may have been in progress in another thread when fork() was called. .. Crashing instead.
//      tovi: the program was killed by signal 6
// HOW: `tovi stop; tovi run xw02.rs`, `tovi run --no-daemon xw02.rs`, `tovi test xw02.rs`
// PLACE: crates/tovi_link/src/image.rs:293: the program runs in a `fork` without `exec` of a process that had
// threads; Darwin's getaddrinfo (called in sys_darwin_net.tovi, `sys_net_resolve`) uses Objective-C, which refuses that.
// REPAIR: a program or test that imports `_getaddrinfo` must start in a fresh process (`posix_spawn`): always the
// standby process (tovi_link::StandbyPool, made on demand), or the way of LaunchKind::Client. A test for it in
// crates/tovi/tests/e2e.rs with `--no-daemon`, `tovi test` and a fresh background process.
use std::net::ToSocketAddrs;
fn main() {
    println!("{}", "no such host:80".to_socket_addrs().is_err());
    println!("{}", "127.0.0.01:80".to_socket_addrs().unwrap().count());
}
#[test]
fn unknown_host() { assert!("no such host:80".to_socket_addrs().is_err()); }
