// Both debug and release: rustc rejects E0597 (local &String passed to `type S = &'static str`), Pon accepts because quick walk skips alias `'static`; pon55 does it too.
type S = &'static str;
fn take(s: S) -> usize { s.len() }
fn main() { let s = String::from("hi"); println!("{}", take(&s)); }
