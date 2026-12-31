// Both debug and release: rustc prints 1, Tovi prints 2 through the glob-imported module.
struct M; impl M{fn f(){println!("1")}} mod b{pub mod M{pub fn f(){println!("2")}}} use b::*; fn main(){M::f()}
