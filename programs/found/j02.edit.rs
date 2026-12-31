// Daemon: after the edit (`use X as T`) `main` still skips `X`'s `Drop::drop` (prints only "end"
// in debug and --release, stale release binary). Right (tovi --no-daemon and rustc 2024): "end\ndrop 5".
// Root cause: `Sigs::affects_beyond` for `Sig::Use` follows transitive `Sig::Use` names,
// but not `Sig::Alias` (`type A = T`) chains between the `use` and `impl Drop for A`.
struct X(i32);
struct Y(i32);
use X as T;
type A = T;
impl Drop for A {
    fn drop(&mut self) { println!("drop {}", self.0); }
}
fn main() {
    let _x = X(5);
    println!("end");
}
