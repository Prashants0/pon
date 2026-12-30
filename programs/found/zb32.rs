fn main() {
    let a = std::fmt::from_fn(|f| { print!("!"); f.write_str("x") });
    println!("a{a}b");
}
