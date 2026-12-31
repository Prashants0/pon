// Rust rejects E0119. Tovi31 prints A in both modes. Also without alias and in either declaration order.
struct X<T>(T);type A<T>=X<T>;impl<T> std::fmt::Display for &A<T> {fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{write!(f,"A")}}impl std::fmt::Display for X<u8> {fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{write!(f,"B")}}
fn main(){println!("{}",&X(2u8));}
