// Both debug and release: rustc accepts, Tovi reports ambiguous for a type and a value from separate globs.
mod a{pub const X:i32=1;} mod b{pub type X=i32;} use a::*;use b::*;fn main(){let _=X;}
