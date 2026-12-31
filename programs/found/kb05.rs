// Both debug and release: rustc rejects the duplicate type name M (E0255), Tovi accepts.
struct M; mod b{pub mod M{}} use b::M; fn main(){}
