// HIGH | WRONG RESULT (hygiene break): prints `10` instead of rustc's `1` (inner `impl`/`mod`/`trait` in fn advances `self.item`, resetting context numbering) | crates/tovi_front/src/macros.rs:222-224,512-527
fn main() {
    let y = 1;
    macro_rules! make { () => { let y = 10; } }
    macro_rules! read { () => { y } }
    make!();
    struct S;
    impl S { fn dummy() {} }
    println!("{}", read!());
}
