// Fault (Medium where pidfd_open is not allowed or not there: kernel before 5.3, strict containers): the background process stands still
// while a program runs. `pon run lx06.rs & sleep 1; pon check other.rs`: the check takes 7 s instead of 2 ms, and a program whose
// caller has left (Ctrl-C) is not ended. `pon test` even gives a WRONG result: a test that
// passes but prints more than 64 KB (30000 short lines) is `FAILED .. killed by signal 14`, with and without the background process.
// Place: crates/pon/src/daemon.rs `if !self.queue.watch_exit(pid) { self.exited(pid); }`: on the Mac false means "over already",
// in sys_linux.rs also "pidfd_open failed", and then `exited` waits. Try it: systemd-run --uid=$(id -u) --pipe -p SystemCallFilter=~pidfd_open
fn main() { std::thread::sleep(std::time::Duration::from_secs(8)); println!("woke"); }
