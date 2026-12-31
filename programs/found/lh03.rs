// HIGH (wrong accept in debug & --release): built-in trait methods (`clone`, `to_string`, `to_owned`) are treated as inherent by `builtin_receiver`/`is_own_op` (`of_a_trait(m.name)`) and skip `has_two` on method calls; rustc rejects E0034 (`multiple applicable items in scope`), tovi accepts and prints 5 (same for `Vec::clone`, `String::to_string`, `&str` `to_owned`/`to_string`, `(&i32).clone`/`to_string`). crates/tovi_front/src/check/call.rs:793,841
trait Ext {
    fn clone(&self) -> i32 {
        99
    }
}
impl Ext for i32 {}
fn main() {
    println!("{}", 5i32.clone());
}
