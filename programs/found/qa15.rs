// ACCEPTED, rustc refuses (expected `,` following `match` arm): a call with { } as an arm needs its comma. Tovi prints "1".
macro_rules! m { () => { { 1 } } }
fn main() { println!("{}", match 1 { 1 => m!{} _ => 3 }); }
