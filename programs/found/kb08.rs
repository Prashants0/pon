// Both debug and release: rustc rejects the private tuple constructor (E0423), Tovi accepts with a space after ::.
mod a{pub struct S(i32);fn f(){crate:: S(1);}} use a::S; fn main(){}
