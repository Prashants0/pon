// Both debug and release: rustc rejects importing an inherent method (E0432), Tovi accepts.
mod a{pub struct S; impl S{pub fn f(){}}} fn main(){use a::S::f;}
