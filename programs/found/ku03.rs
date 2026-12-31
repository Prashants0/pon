// HIGH (needless refusal): sibling blocks importing traits with same method name refused with error[ambiguous-method]; rustc prints "m1 m2". crates/tovi_front/src/check/call.rs:584
mod m1 {
    pub trait Greet {
        fn greet(&self) -> &'static str;
    }
    impl Greet for i32 {
        fn greet(&self) -> &'static str {
            "m1"
        }
    }
}
mod m2 {
    pub trait Greet {
        fn greet(&self) -> &'static str;
    }
    impl Greet for i32 {
        fn greet(&self) -> &'static str {
            "m2"
        }
    }
}
fn main() {
    let x = 1i32;
    let a = {
        use m1::Greet;
        x.greet()
    };
    let b = {
        use m2::Greet;
        x.greet()
    };
    println!("{} {}", a, b);
}
