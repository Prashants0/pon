// rustc --edition=2024 (debug and -O): prints `5`.
// Tovi (debug and --release): exit 1, `error[type-mismatch]: expected \`fn(&str) -> usize\`, found \`fn(&str) -> usize\``.
// Place: crates/tovi_front/src/types.rs:1145 (`new_lives` encodes HRTB bits into fn-ptr identity; no subtype coercion to `'static`, and `show` omits lifetimes).
fn call_with_static(f: fn(&'static str) -> usize) -> usize { f("hello") }
fn any_str(s: &str) -> usize { s.len() }
fn main() {
    let f: fn(&str) -> usize = any_str;
    println!("{}", call_with_static(f));
}
