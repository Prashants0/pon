// Both debug and release: rustc rejects a glob on a struct (E0432), Tovi accepts.
mod a{pub struct S;} fn main(){use a::S::*;}
