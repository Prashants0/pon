// MEDIUM (needless refusal): inner `fn S()` in apart==true block shadows outer `struct S` in type position (error[unknown-type]: S is a function, not a type); rustc prints "6 2". crates/tovi_front/src/modules.rs:135
struct S {
    x: i32,
}
fn f() -> i32 {
    fn S() -> i32 {
        1
    }
    let s: S = S { x: 5 };
    S() + s.x
}
fn g() -> i32 {
    fn S() -> i32 {
        2
    }
    S()
}
fn main() {
    println!("{} {}", f(), g());
}
