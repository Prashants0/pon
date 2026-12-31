// Both debug and release: rustc rejects re-exporting a privately imported variant (E0364), Tovi accepts.
mod a{pub enum E{X}} use a::E::X; pub use X as Y; fn main(){}
