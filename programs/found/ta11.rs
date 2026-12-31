// REFUSED VALID RUST (common in tests): `#[cfg(test)] mod a` is falsely rejected as `error[private]` when non-test
// `main()` happens to have an unrelated local variable named `a`, because `scan.rs::known_to_tests` scans non-test
// tokens for the bare word `a` and restricts `mod a`'s visibility to itself.
// rustc --edition 2024 & rustc --test: pass. tovi36: error[private]: `a` is private.
// See: tovi check ta11.rs   vs   rustc --edition 2024 ta11.rs -o r && ./r
#[cfg(test)]
mod a {
    pub fn h() -> i32 { 1 }
}

fn main() {
    let a = 5;
    println!("{a}");
}

#[test]
fn t() {
    assert_eq!(a::h(), 1);
}
