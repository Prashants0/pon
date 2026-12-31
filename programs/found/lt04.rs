// rustc (edition 2024, debug & -O): prints 99
// tovi65 (debug & --release): error[missing-trait]: `&unknown` does not implement `Tr` (traits.rs:593 may_fit rejects `&?0` for `impl Tr for &str`)
trait Tr {
    fn go(&self) -> i32;
}

impl Tr for &str {
    fn go(&self) -> i32 {
        99
    }
}

fn call<'a, T: ?Sized>(x: &'a T) -> i32
where
    &'a T: Tr,
{
    x.go()
}

fn main() {
    println!("{}", call("hi"));
}
