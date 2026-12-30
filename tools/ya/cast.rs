#[derive(Debug,Clone,Copy,PartialEq,Eq,PartialOrd,Ord)]
enum E { X=-123,Y=0,Z=99 }
#[inline(never)] fn check(x:usize)->bool {(x as usize)>isize::MAX as usize}
fn main(){let mut v=[E::Z,E::X,E::Y];v.sort();for x in v {println!("{:?} {} {:?}",x,x as i32,Some(Some(x)));}println!("{}",check(usize::MAX));}
