// Rust 2024 prints 1. Tovi cfb9d5e prints 9 in both modes.
// An import in a nested block shadows the closure in the enclosing block.
mod m { pub fn f() -> i32 { 1 } }
fn main() {
    let f = || 9;
    {
        use m::f;
        println!("{}", f());
    }
}
