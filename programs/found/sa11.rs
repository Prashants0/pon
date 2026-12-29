// 15532cb0 stack overflows in check/build: parentheses send the range to scalar indexing.
fn main(){let v=vec![1,2];let a=1; let b=9;let _=&v[(a..b)];}
