// What always fails, behind a name that a pattern of a `match` gives the value.
fn main() {
    let x = match 255u8 { x => x + 1 };
    println!("{x}");
}
