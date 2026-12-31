// What always fails in what never runs: rustc says so for a reference to a value made of constants alone, as `println!` takes it.
fn main() {
    if false {
        println!("{}", 0i32 << 77);
    }
}
