// Wrong accept (use-after-free at runtime in debug and --release): rustc rejects E0597, Tovi accepts and prints clobbered freed memory ("AAAA...").
// Cause: `traits.rs::ask`/`projected` do not record the matched `impl` in `uses`/`indirect_uses`, and `Sig::Fn`/`Sig::Alias`/`Sig::Trait` `is_quiet` + `kept_by` ignore `Type::Assoc`, so `may_demand` returns false and flow checking is skipped (adding `let _k = s.as_str();` makes Tovi reject it). Same for `<S as Tr>::A`, `T::A`, trait methods (`S.store`), `impl Tr<A = &'static str>`, `<It as Iterator>::Item`, and `<D as Deref>::Target`.
// Repro: `tovi check --no-daemon kn01.rs` (succeeds) and `tovi run --no-daemon kn01.rs` (prints `r="AAAA..."`).
trait Tr { type A; }
struct S;
impl Tr for S { type A = &'static str; }
fn store(dst: &mut <S as Tr>::A, src: <S as Tr>::A) { *dst = src; }
fn main() {
    let mut r = "ok";
    {
        let s = String::from("boom_freed_string_1234567890");
        store(&mut r, &s);
    }
    let _clobber = String::from("AAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    println!("r={:?}", r);
}
