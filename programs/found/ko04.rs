// Wrong accept (use-after-free in debug & --release): rustc refuses E0597 (`s` does not live long enough), tovi2d accepts and prints clobbered freed memory (`r="FFFF..."`).
// Cause: flow/generic.rs:647 (`by_hand()` checks `d.elem >= STRUCT` without calling `self.tt.vars.settle(d.elem)`, skipping `Vec`/`Array`/`Slice` elements whenever `d.elem` is a type variable `VAR + k < STRUCT`). Same for `Vec::clone`, `[S] == [S]`, `&[S] == &[S]`, `Vec < Vec`, `Debug` on `Vec<S>`, and `assert_eq!`.
use std::cell::Cell;

trait Ever: 'static {
    fn as_static(&self) -> &'static str;
}
impl Ever for &'static str {
    fn as_static(&self) -> &'static str {
        self
    }
}
struct S<'c, T>(T, &'c Cell<&'static str>);
impl<'c, T: Ever + PartialEq> PartialEq for S<'c, T> {
    fn eq(&self, _o: &Self) -> bool {
        self.1.set(self.0.as_static());
        true
    }
}
fn main() {
    let cell = Cell::new("ok");
    {
        let s = String::from("boom_freed_string_1234567890");
        let a = vec![S(s.as_str(), &cell)];
        let b = vec![S("x", &cell)];
        let _ = a == b;
    }
    let _clobber = String::from("FFFFFFFFFFFFFFFFFFFFFFFFFFFF");
    println!("r={:?}", cell.get());
}
