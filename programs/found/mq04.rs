// HIGH | WRONG ACCEPT: `+` repetition in transcriber accepted when variable repeats 0 times (prints `0`); rustc rejects (`this must repeat at least once`) | crates/tovi_front/src/macros/rules.rs:648-660
macro_rules! m {
    ($($a:expr),*) => { 0 $(+ $a)+ };
}
fn main() {
    println!("{}", m!());
}
