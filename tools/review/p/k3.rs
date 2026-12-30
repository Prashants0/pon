// what mem::discriminant is of niches
fn main() { println!("{} {}", std::mem::discriminant(&Some(true)) == std::mem::discriminant(&Some(false)), std::mem::discriminant(&Some('a')) == std::mem::discriminant(&None)); }
