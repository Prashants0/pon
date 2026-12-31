// Rust prints A. tovi31 rejects not-printable in both modes. expand_alias stops after 16 steps.
struct X;type A0=X;type A1=A0;type A2=A1;type A3=A2;type A4=A3;type A5=A4;type A6=A5;type A7=A6;type A8=A7;type A9=A8;type A10=A9;type A11=A10;type A12=A11;type A13=A12;type A14=A13;type A15=A14;type A16=A15;type A17=A16;impl std::fmt::Display for A17 {fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{write!(f,"A")}}
fn main(){println!("{}",X);}
