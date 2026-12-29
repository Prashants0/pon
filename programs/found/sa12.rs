// Discarding a borrow of the slice returned by Index<Range> overflows the compiler stack.
fn main(){let v=vec![1,2,3];let r=0..2;let _=&v[r];}
