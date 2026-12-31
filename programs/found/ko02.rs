// Wrong accept (use-after-free in debug & --release): rustc refuses E0276 (`impl has stricter requirements than trait`), tovi2d accepts and prints clobbered freed memory (`r="DDDD..."`).
// Cause: flow/formed.rs:101,127 passes `n` with `own: true` into `self.bound(b, n, 0)`; in flow/regions.rs:356 (`named`), `l >= BOUND && n.own => NOBODY` fires before `declared_by_bound`, turning `for<'a>` into `NOBODY` so `equate([ALWAYS], [NOBODY])` is a no-op.
use std::cell::Cell;

trait Foo<'a> {
    fn put(&self, s: &'a str);
}
struct Slot<'x>(&'x Cell<&'static str>);
impl<'x> Foo<'static> for Slot<'x> {
    fn put(&self, s: &'static str) {
        self.0.set(s);
    }
}
trait Tr {
    fn f<T: Foo<'static>>(&self, t: T);
}
struct S;
impl Tr for S {
    fn f<T>(&self, t: T)
    where
        for<'a> T: Foo<'a>,
    {
        let local = String::from("boom_freed_string_1234567890");
        t.put(&local);
    }
}
fn call<U: Tr, T: Foo<'static>>(u: &U, t: T) {
    u.f(t);
}
fn main() {
    let cell = Cell::new("ok");
    call(&S, Slot(&cell));
    let _clobber = String::from("DDDDDDDDDDDDDDDDDDDDDDDDDDDD");
    println!("r={:?}", cell.get());
}
