// Daemon: WRONG YES after the edit (`trait A: Send` becomes `trait A`): `u` and `v` are not checked again,
// so `check` says ok and `build` (debug and --release) makes a program, although `dyn B` is no longer Send.
// Right (tovi --no-daemon and rustc 2024): `dyn B` cannot be sent between threads (E0277, and E0308 in `v`).
// The same with Sync and `&dyn B`, with `Vec<Box<dyn B>>` in a field, with a closure that keeps a `dyn B`,
// with `impl<T: Send + ?Sized> N for T` found for `dyn B`, and with a change in the middle (`trait B: A` becomes
// `trait B` below a `trait C: B`). It is right if the `dyn` is of `A` itself, and for `T: B`.
// Root cause: `Types::asked_for` goes through the supertraits without `used`, so `uses` of `u` has `B`, not `A`.
// Its callers are `auto_answer` and the turning of one object into another in check.rs.
// (`object_traits`, which answers for other traits, does it right.)
fn send<T: Send>(_: T) {}
trait A: Send {}
trait B: A {}
impl A for i32 {}
impl B for i32 {}
fn u(x: Box<dyn B>) { send(x) }
fn v(x: Box<dyn B>) -> Box<dyn B + Send> { x }
fn main() {
    u(Box::new(1));
    v(Box::new(2));
    println!("end");
}
