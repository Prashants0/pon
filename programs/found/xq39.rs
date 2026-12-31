// What always fails, where a pattern of `if let` or `match` takes a tuple apart.
fn main() {
    if let (x, _) = (255u8, 1) { println!("{}", x + 1) }
    let y = match (1u8, 2) { (a, b) => a << (b + 6) };
    println!("{y}");
}
