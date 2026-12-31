// HIGH wrong accept introduced by f53e1c3b3. rustc edition 2024 debug and -O
// reject with E0599. Tovi debug and --release print [2]. Also d.to_front(1)
// is callable and prints [2, 1] whereas rustc rejects it.
// crates/tovi_front/src/collections.tovi:1816,1860. Preserve method visibility
// when preparing library signatures and exclude private helpers from user
// method lookup (check/call.rs:553). Alternatively make them private free
// functions only reachable from the library. Audit skip, join and to_back too.
fn main(){
 let mut d=std::collections::VecDeque::from([1,2]);
 d.pass_by(1);
 println!("{d:?}");
}
