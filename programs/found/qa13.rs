// ACCEPTED, rustc refuses (macro expansion ignores `1` and any tokens following): two units where one expression belongs. Tovi prints "a1".
macro_rules! m { () => { { print!("a"); } 1 } }
fn main() { let x = { m!() }; println!("{x}"); }
