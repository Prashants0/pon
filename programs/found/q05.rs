// rustc --edition=2024 prints ne then true, each on its own line. Tovi omits ne.
struct B(i32); impl PartialEq for B {fn eq(&self,o:&B)->bool{self.0==o.0} fn ne(&self,o:&B)->bool{println!("ne"); self.0!=o.0}} fn main(){println!("{}",B(1)!=B(2));}
