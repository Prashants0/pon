// HIGH wrong result, near xt13/xt14. rustc 2024 debug and -O print 0 1 ... 11.
// Tovi debug and --release print 10 0 1 ... 9 11. The parent also clones roots first.
// crates/tovi_front/src/collections.tovi:223 clone_tree clones the node before
// its children. For observable Clone impls visit child 0, then key 0 and value 0,
// then child 1, etc., including the final child. Keep the key-value association.
use std::collections::BTreeMap;
struct V(i32);
impl Clone for V {fn clone(&self)->Self{print!("{} ",self.0); V(self.0)}}
fn main(){let mut m=BTreeMap::new();for i in 0..12 {m.insert(i,V(i));}drop(m.clone());println!();}
