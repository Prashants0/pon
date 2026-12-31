// rustc --edition=2024 prints (1, 2, 3, 4, 5, 6, 7). Tovi internal-error.
fn main(){let f=|a:i32,b:i32,c:i32,d:i32,e:i32,f:i32,g:i32|(a,b,c,d,e,f,g);println!("{:?}",f(1,2,3,4,5,6,7));}
