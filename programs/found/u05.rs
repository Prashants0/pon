// NEW as an opportunity, old as a fault: a fault in a .tovi file of the library is thrown away when the compiler is built.
// See: write `let zz: i32 = true;` at the start of BTreeMap::first_key_value in collections.tovi, `cargo build --release`:
// exit 0, no message. This program then gets error[endless-types]: `a function of the library` needs itself again ..
// Take the `{` away instead: exit 0 again, and the program is told to write a `use` that it has.
// pre::generate() knows both (`std_fallbacks`; `scan_parts` has the error) and build.rs prints nothing.
use std::collections::BTreeMap;
fn main() {
    let mut m: BTreeMap<i32, i32> = BTreeMap::new();
    m.insert(1, 2);
    println!("{:?}", m.first_key_value());
}
