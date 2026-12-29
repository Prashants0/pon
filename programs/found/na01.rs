// Wrong accept, rustc E0716, const initializer passing a mutable temporary to a const fn (changed, hunt 52463085068).
const X: &i32 = id(&mut 3);
const fn id(x: &i32) -> &i32 { x }
fn main() { println!("{X}"); }
