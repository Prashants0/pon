// HIGH (needless refusal of ordinary valid Rust): nested statement macro without trailing `;` inside outer macro is parsed as an expression (error[misplaced-let] / error[syntax]); rustc prints 42 (debug & -O). crates/tovi_front/src/macros.rs:285 & crates/tovi_front/src/parse/group.rs:163
macro_rules! inner {
    ($v:expr) => {
        let a = $v;
        println!("{}", a);
    };
}
macro_rules! outer {
    ($v:expr) => {
        inner!($v)
    };
}
fn main() {
    outer!(42);
}
