// Daemon: after the edit (`type T = X`) `main` never calls `X`'s `Drop::drop` (prints only "end",
// skips Drop in debug and --release, stale release binary, and `tovi test` falsely caches a panicking test).
// Right (tovi --no-daemon and rustc 2024): prints "end" then "drop 5".
// Root cause: `Sigs::affects_beyond` ignores `Sig::Alias` (`type T = ...`), while `record_written` expands it.
// Same root cause also accepts use-after-move when `type T = X; impl Copy for T {}` changes to `type T = Y;`.
struct X(i32);
struct Y(i32);
type T = X;
impl Drop for T {
    fn drop(&mut self) { println!("drop {}", self.0); }
}
fn main() {
    let _x = X(5);
    println!("end");
}
