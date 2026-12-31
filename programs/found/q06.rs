// rustc --edition=2024 prints ne then false, each on its own line. Tovi omits ne.
struct B(i32); impl PartialEq for B {fn eq(&self,o:&B)->bool{self.0==o.0} fn ne(&self,o:&B)->bool{println!("ne"); self.0!=o.0}} fn main(){println!("{}",vec![B(1)]==vec![B(2)]);}
