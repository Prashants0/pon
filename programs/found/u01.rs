// NEW, cost (not output). engine.rs `let changed = !self.pure_safe || !now_pure_safe;`: while a file is not "pure safe",
// EVERY change of a declaration lowers and compiles the whole file and all library copies again.
// Not safe is any file with an own `Cell`, `Iter`, `Range`, `Rc`, `Box`, `args`, `input` .. or an `impl` for a library type.
// See: `tovi check u01.rs`, add `fn extra(a: i32) -> i32 { a + 1 }` at the end, `tovi check u01.rs` again; compare the
// instructions of the background process with a copy in which `Cell` is called `Cel`.
// p04 with such a struct: 1.5 M instructions before the change, 44 M now; collections/hash_map.rs: 14 M, now 552 M.
use std::collections::{BTreeMap, HashMap};
#[derive(Debug, Clone, PartialEq)]
struct Cell { row: i32, col: i32 }
fn main() {
    let mut m: BTreeMap<i32, Vec<Cell>> = BTreeMap::new();
    m.entry(1).or_default().push(Cell { row: 1, col: 2 });
    let mut h: HashMap<String, i32> = HashMap::new();
    *h.entry("a".to_string()).or_insert(0) += 1;
    println!("{m:?} {h:?}");
}
