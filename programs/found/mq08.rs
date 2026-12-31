// MEDIUM | UNBOUNDED TIME/MEMORY (HANG): ambiguous nested repetition `$($(a)+)+` blows up exponentially in `Rule::fits` without state/step limit | crates/tovi_front/src/macros/rules.rs:545-596
macro_rules! bomb {
    ($($(a)+)+ b) => { 1 };
    ($($t:tt)*) => { 2 };
}
fn main() {
    println!("{}", bomb!(a a a a a a a a a a a a a a a a a a a a a a a a a a a a c));
}
