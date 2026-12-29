fn f(n: i32) -> impl FnMut() -> i32 {
    move || n
}
fn main() {
    println!("{}", f(3)());
}
