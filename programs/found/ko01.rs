// Wrong accept (use-after-free in debug & --release): rustc refuses E0308 (`method not compatible with trait`), tovi2d accepts and prints clobbered freed memory (`r="ZZZZ..."`).
// Cause: flow/formed.rs:101,127 passes `n` with `own: true` into `self.bound(b, n, 0)`; in flow/regions.rs:356 (`named`), `l >= BOUND && n.own => NOBODY` fires before `l >= BOUND && n.calls`, turning all `for<'a, 'b>` lifetimes in `want` into `NOBODY` so `agrees` silently ignores them. Same for `impl for<'a, 'b> Fn(...)`.
trait Tr {
    fn f<F: for<'a, 'b> Fn(&'a str, &'b str) -> &'b str>(&self, p: F);
}
struct S;
impl Tr for S {
    fn f<F: for<'a, 'b> Fn(&'a str, &'b str) -> &'a str>(&self, p: F) {
        let s1 = String::from("long_lived_string_1234567890");
        let r: &str;
        {
            let s2 = String::from("boom_freed_string_1234567890");
            r = p(&s1, &s2);
        }
        let _clobber = String::from("ZZZZZZZZZZZZZZZZZZZZZZZZZZZZ");
        println!("r={:?}", r);
    }
}
fn call<T: Tr>(t: &T) {
    t.f(|_x, y| y);
}
fn main() {
    call(&S);
}
