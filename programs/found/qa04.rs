// WRONG RESULT (silent): the next arm is taken where rustc takes the first. rustc prints "1 1 1 1 1", Tovi "2 2 2 2 2".
// Place: macros.rs fragment(): the parser stops early, the rest does not match, and commits() is asked only when nothing was read.
// The other way round rustc prints 2 and Tovi 1 for: p!(..=3) and a stmt fragment with { 1 } + 2.
macro_rules! e { ($x:expr) => { 1 }; ($($t:tt)*) => { 2 } }
macro_rules! t { ($x:ty) => { 1 }; ($($t:tt)*) => { 2 } }
macro_rules! h { ($x:path) => { 1 }; ($($t:tt)*) => { 2 } }
macro_rules! p { ($x:pat) => { 1 }; ($($t:tt)*) => { 2 } }
fn main() { println!("{} {} {} {} {}", e!(&raw const x), e!(_ | 1), t!(Vec::<i32>::new()), h!(Vec::<i32>::new()), p!(x..y)); }
