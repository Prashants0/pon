// Daemon: after the edit (removing both `use X as T;` and `impl Copy for T {}` together),
// `tovi check` / `tovi run` in the daemon still accepts and runs the invalid use-after-move in `main`.
// Right (tovi --no-daemon and rustc 2024): error[use-after-move] / E0382.
// Root cause: `Engine::update_owned` calls `affects(&self.sigs, &old_items[o])` AFTER deleting
// removed `Sig::Use`/`Sig::Alias`/`Sig::Impl` entries from `self.sigs`, so `collect_user_types`
// cannot resolve `T -> X` and its `sigs.find("T")` fallback returns `any_user = true` with `T`.
// (Also leaves stale release binary bytes if `use X as T;` and `impl Drop for T` are removed together.)
#[derive(Clone)]
struct X(i32);
use X as T;
impl Copy for T {}
fn main() {
    let x = X(1);
    let a = x;
    let b = x;
    println!("{} {}", a.0, b.0);
}
