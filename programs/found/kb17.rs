// Both debug and release: rustc prints 2147483647, Tovi reports unknown-constant for MAX through a type alias.
mod a{pub type T=i32;} use a::T; fn main(){println!("{}",T::MAX)}
