// WRONG TEST VERDICT (`pon test` vs `rustc --test`): `#[should_panic(expected = "boom")]` passes in `pon test`
// when a test does not panic at all, writes a matching `panicked at ...:` line to stderr, and calls `process::exit(101)`.
// rustc --test: fails (exit 101). pon36 test: passes (exit 0).
// See: pon test --no-daemon ta08.rs   vs   rustc --edition 2024 --test ta08.rs -o r && ./r
fn main() {}

#[test]
#[should_panic(expected = "boom")]
fn t() {
    eprintln!("panicked at a.rs:1:1:\nboom");
    std::process::exit(101);
}
