// HIGH (wrong accept): compile-time-known overflow / div-by-zero / OOB index via local `let` variable accepted by tovi (debug & --release); rustc denies by default (arithmetic_overflow / unconditional_panic). crates/tovi_front/src/certain.rs:58-92
fn f() -> u8 {
    let x = 255u8;
    x + 1
}
fn main() {
    if false {
        println!("{}", f());
    }
}
