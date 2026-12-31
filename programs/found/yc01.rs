// Fault (Low): under `tovi run` with the daemon a program that starts no other program has no terminal: it runs outside
// the caller's session, so /dev/tty cannot be opened (asking for a password, reading keys while stdin is a pipe).
// The rest of yb03; programs that use Command run in the client and are right.
// Place: crates/tovi/src/exec.rs, `execute`: only an import of posix_spawnp (or limits) sends the program to the client.
// How to see it, in a terminal: tovi run yc01.rs
// expected (rustc, the built file, tovi run --no-daemon): Ok(())
// got: Err("Device not configured (os error 6)")
fn main() {
    println!("{:?}", std::fs::File::open("/dev/tty").map(|_| ()).map_err(|e| e.to_string()));
}
