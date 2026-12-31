// Both debug and release: rustc rejects E0597 (`Option<S<'_>>::unwrap_or_default` when `Default` is only for `S<'static>`), Tovi accepts; tovi55 does it too.
struct S<'a>(&'a str);
impl Default for S<'static> { fn default() -> Self { S("hi") } }
fn main() {
    let s = String::from("lo");
    let opt: Option<S<'_>> = Some(S(&s));
    let _ = opt.unwrap_or_default();
}
