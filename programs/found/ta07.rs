// WRONG TEST VERDICT (`tovi test` vs `rustc --test`): `#[should_panic(expected = "hello")]` fails in `tovi test`
// when the panic message itself contains a line matching `panicked at FILE:LINE:COL:`, because `exec.rs::message`
// scans backwards for the last such line and drops everything before it.
// rustc --test: passes (exit 0). tovi36 test: fails (exit 1, "without \"hello\" in the message").
// See: tovi test --no-daemon ta07.rs   vs   rustc --edition 2024 --test ta07.rs -o r && ./r
fn main() {}

#[test]
#[should_panic(expected = "hello")]
fn t() {
    panic!("hello\npanicked at x.rs:1:1:\nworld");
}
