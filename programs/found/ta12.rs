// REFUSED VALID RUST (common in tests): `#[cfg(test)] use std::collections::HashSet;` is rejected with
// `error[unsupported]` whenever the word `HashSet` appears inside a plain string literal in non-test code,
// because `scan.rs::known_to_tests` scans inside string tokens too.
// rustc --edition 2024 & rustc --test: pass. tovi36: error[unsupported].
// See: tovi check ta12.rs   vs   rustc --edition 2024 ta12.rs -o r && ./r
#[cfg(test)]
use std::collections::HashSet;

fn main() {
    println!("HashSet");
}

#[test]
fn t() {
    let mut s = HashSet::new();
    s.insert(1);
    assert!(s.contains(&1));
}
