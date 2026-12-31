// WRONG RESULT (silent), rare. A doc comment in macro input is the tokens # [doc = ".."]; Tovi drops it.
// rustc prints "3" (2 token trees for the comment, 1 for x), Tovi "2".
macro_rules! c { () => { 0 }; ($h:tt $($t:tt)*) => { 1 + c!($($t)*) } }
fn main() {
    println!("{}", c!(/** a */ x));
}
