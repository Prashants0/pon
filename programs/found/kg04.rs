// Both debug and release: rustc rejects E0597 (local &String passed to `where 'a: 'static`), Tovi accepts because quick walk skips lifetime-only `where` bounds; tovi55 does it too.
fn f<'a>(_a: &'a str) where 'a: 'static {}
fn main() { let s = String::from("hi"); f(&s); }
