// rustc --edition=2024 (debug and -O): exits 0, prints `fixed`.
// Tovi (debug and --release): exit 1, `error[wrong-lifetime]: this must work for references of any lifetime; ...`
// (not `error[unsupported]`). Also rejects `fn(fn(&'static str) -> usize) -> usize` coerced to `fn(fn(&str) -> usize) -> usize`
// with `expected fn(fn(&str) -> usize) -> usize, found fn(fn(&str) -> usize) -> usize`.
// Place: crates/tovi_front/src/flow/generic.rs:556 (`agrees` fails on `fn(&str) -> &'static str` -> `for<'a> fn(&'a str) -> &'a str`)
// and crates/tovi_front/src/check.rs:319 (nested fn-pointer subtype coercion).
fn fixed(_s: &str) -> &'static str { "fixed" }
fn main() {
    let p: fn(&str) -> &'static str = fixed;
    let q: for<'a> fn(&'a str) -> &'a str = p;
    let s = String::from("local");
    println!("{}", q(&s));
}
