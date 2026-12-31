// Both debug and release: rustc rejects duplicate names for a variant and module (E0255), Tovi accepts.
mod a { pub enum E { A } } mod A {} use a::E::A; fn main(){}
