// rustc --edition=2024 accepts, exits 0 without output. Tovi ICE in flow.rs:408.
#[derive(Debug)] struct B(i32); impl PartialEq<i32> for B {fn eq(&self,o:&i32)->bool{self.0==*o}} fn main(){let b=B(5);let x=5i32;assert_eq!(b,x);}
