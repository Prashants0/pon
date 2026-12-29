// WRONG: a width or precision given at run time above 65535 must panic: "Formatting argument out of range" (exit code 101).
// Pon prints 70000 digits and goes on (exit code 0), debug and --release. Old fault of `{:.p$}` and `{:w$}`; `{:.p$e}` has it too.
// See: pon run b01.pon | wc -c     rustc --edition 2024 b01.rs && ./b01
// Repair: one check in lower/text.rs where How.wide / How.exact are taken (value > 65535 => PanicBytes), for all kinds of holes.
fn main() {
    let p = std::env::args().count() + 69999;
    println!("{:.p$e}", 1.5);
}
