use std::collections::HashMap;
#[derive(Clone,Copy,Debug,Hash,PartialEq,Eq,PartialOrd,Ord)]
enum E { A(u16), B{flag:bool,num:u64,k:u8}, C(char), D, F(u32,u16), G }
const C:E=E::B{flag:false,num:0xffffffffffffffff,k:255};
static S:[E;6]=[E::A(65535),C,E::C('𐐀'),E::D,E::F(4294967295,0),E::G];
#[inline(never)]
fn pass<T>(p:Option<Result<T,E>>)->Option<Result<T,E>> {p}
#[inline(never)]
fn touch(e:&mut E){
 match e { E::B{flag,num,k}=>{*flag=!*flag;*num=num.wrapping_add(1);*k=2;}, E::C(c)=>*c='\u{10ffff}', E::A(n)=>*n=513, E::F(a,b)=>{*a=0;*b=65282;}, _=>{} }
}
fn main(){
 let mut v=S.to_vec();let mut m=HashMap::new();
 for i in 0..6usize {m.insert(S[i],i);touch(&mut v[i]);}
 v.sort();
 for e in &S {println!("{:?} {:?}",e,m.get(e));}
 println!("{:?}",v);
 let mut a=None;let mut b=Some(Ok(C));
 for i in 0..31usize {
  std::mem::swap(&mut a,&mut b);
  let f=|x:E|if i%3==1 {Some(Err(x))}else if i%3==2{None}else{Some(Ok(x))};
  let old=std::mem::replace(&mut a,pass(f(v[i%6])));
  if let Some(Ok(ref mut x))=a {touch(x);}
  println!("{:?} {:?} {:?}",a,b,old);
  let Some(r)=b.take() else {continue};println!("{:?}",r);
 }
}
