// WRONG TEXT. stringify! with a fragment or a repeated token beside punctuation. rustc prints, Tovi prints:
//   x : u8        x: u8            (`:` before $t; same for < $t > :: b, x : & $t)
//   a, ., b       a, . , b         ($($a),* over a.b; every operator in the input)
//   x.y (x)       x.y(x)           ($a.$b($a))
// Place: macros/builtins.rs, tight(): rustc keeps the spacing each token had where it was written, also when its neighbour changed.
macro_rules! field { ($t:ty) => { println!("{}", stringify!(x: $t)); } }
macro_rules! list { ($($a:tt)*) => { println!("{}", stringify!($($a),*)); } }
macro_rules! call { ($a:ident, $b:ident) => { println!("{}", stringify!($a.$b($a))); } }
fn main() { field!(u8); list!(a.b); call!(x, y); }
