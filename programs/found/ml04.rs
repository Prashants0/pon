// MEDIUM (wrong accept under `pon test` vs `rustc --test`): `#[cfg(test)] trait B` collides with `trait A` in `ordinary()`, which `rustc --test` rejects with E0034 (`multiple applicable items in scope`) while `pon test` accepts and passes `t`. crates/pon_front/src/check/call.rs:599 & crates/pon_front/tests/changed.rs:137
trait A {
    fn f(&self) -> i32;
}
impl A for i32 {
    fn f(&self) -> i32 {
        1
    }
}
#[cfg(test)]
trait B {
    fn f(&self) -> i32;
}
#[cfg(test)]
impl B for i32 {
    fn f(&self) -> i32 {
        2
    }
}
fn ordinary() -> i32 {
    5i32.f()
}
#[test]
fn t() {
    assert_eq!(ordinary(), 1);
}
fn main() {
    println!("{}", ordinary());
}
