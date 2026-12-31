// Valid Rust that Tovi refuses, small matters around Send and Sync. rustc 2024 accepts it all.
// 1. `impl N for dyn A` beside `impl<T: Send + ?Sized> N for T`: error[conflicting-impls]. `dyn A` is known not to be
//    Send. (`bounds_can_hold` takes each auto trait as possible, which is right only for an open type.)
// 2. `iter::Empty<T>` is Send and Sync for every T, and `StdinLock` is Sync.
// 3. `type D = dyn A + Send;` with `Box<D>`: error[unsized-value], and its text leaves out `+ Send`
//    (the refusal itself is older than this commit: `type D = dyn A;` does the same).
// 4. A bound on an associated type inside of the brackets, `T: H<O: Send>`: error[syntax]
//    (older, for every trait; `where T::O: Send` works).
// 5. `if c { x } else { y }` with a `Box<dyn A + Send>` first and a `Box<dyn A>` second: error[type-mismatch].
// 6. `send(panic!())`: error[unknown-type].
use std::rc::Rc;
trait A {}
trait N {}
impl<T: Send + ?Sized> N for T {}
impl N for dyn A {}
fn send<T: Send>(_: T) {}
fn sync<T: Sync>(_: &T) {}
type D = dyn A + Send;
fn three(x: Box<D>) { send(x) }
trait H { type O; }
fn four<T: H<O: Send>>(x: T::O) { send(x) }
fn five(x: Box<dyn A + Send>, y: Box<dyn A>, c: bool) { let _z = if c { x } else { y }; }
fn six() { send(panic!()) }
fn main() {
    send(std::iter::empty::<Rc<i32>>());
    sync(&std::io::stdin().lock());
}
