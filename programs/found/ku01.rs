// CRITICAL (wrong result): block-scoped trait leaks out of its block when apart==false; rustc prints 1, tovi prints 2 (debug & --release). crates/tovi_front/src/check/call.rs:582 & crates/tovi_front/src/lib.rs:226-231
trait Outer {
    fn ping(self) -> i32;
}
impl Outer for &i32 {
    fn ping(self) -> i32 {
        1
    }
}
fn main() {
    {
        trait Inner {
            fn ping(self) -> i32;
        }
        impl Inner for i32 {
            fn ping(self) -> i32 {
                2
            }
        }
        let _ = 5i32.ping();
    }
    println!("{}", 5i32.ping());
}
