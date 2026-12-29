// Both debug and release: rustc rejects missing enum variant B (E0432), Pon accepts.
mod a{pub enum E{A}} fn main(){use a::E::B;}
