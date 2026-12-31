// CRITICAL (wrong result): block-scoped `use m::Inner;` leaks out of its block to the whole enclosing fn; rustc prints 1, tovi prints 2 (debug & --release). crates/tovi_front/src/check/call.rs:584,589
mod m {
    pub trait Inner {
        fn ping(self) -> i32;
    }
    impl Inner for i32 {
        fn ping(self) -> i32 {
            2
        }
    }
}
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
        use m::Inner;
        let _ = 5i32.ping();
    }
    println!("{}", 5i32.ping());
}
