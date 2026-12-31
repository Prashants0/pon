// HIGH (needless refusal): trait declared inside another function breaks outer trait method dispatch in main() with error[unknown-name]; rustc prints 1. crates/tovi_front/src/check/call.rs:582 & crates/tovi_front/src/lib.rs:233
trait Outer {
    fn ping(self) -> i32;
}
impl Outer for &i32 {
    fn ping(self) -> i32 {
        1
    }
}
fn other() {
    trait Inner {
        fn ping(self) -> i32;
    }
    impl Inner for i32 {
        fn ping(self) -> i32 {
            2
        }
    }
}
fn main() {
    println!("{}", 5i32.ping());
}
