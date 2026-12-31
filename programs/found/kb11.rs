// Both debug and release: rustc rejects importing a trait method (E0658), Tovi accepts.
mod a{pub trait T{fn f(&self);}} fn main(){use a::T::f;}
