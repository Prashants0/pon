#[derive(Debug)] struct D(u32);
impl Drop for D {fn drop(&mut self){println!("drop {}",self.0);}}
#[derive(Debug)] enum E{A(String,D),B(D,D,bool),C,Other(Box<D>)}
#[inline(never)] fn make(i:u32)->Option<E>{match i%5{0=>None,1=>Some(E::A("x".to_string(),D(i))),2=>Some(E::B(D(i),D(i+20),false)),3=>Some(E::C),_=>Some(E::Other(Box::new(D(i))))}}
fn main(){
 let mut v=Vec::new();
 for i in 0..15u32{v.push(make(i));}
 for i in 0..15usize{
  let e=std::mem::replace(&mut v[i],make((i+1) as u32));
  println!("{:?}",e);
  if let Some(E::B(d,_,_))=e{println!("taken {}",d.0);}
 }
 while let Some(x)=v.pop(){println!("pop {:?}",x);}
 let _x=make(2);let _y=make(4);panic!("end")
}
