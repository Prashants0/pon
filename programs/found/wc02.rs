// Fault (CRITICAL, NEW with 48bf5cc9: right in tovi67): freed memory is read, and values are dropped too early or never.
// A pattern takes apart an array that is the FIRST field of a struct or tuple; then that field is assigned: the whole struct is dropped,
// its other fields too, and they stay in use. At the end they are not dropped (entry back to `What::Value(field, type of the field)`). Debug and --release.
// Also when the pattern is in a branch that did not run: then the other fields are never dropped.
// Place: crates/tovi_front/src/lower/own.rs:143 drop_planned: looks for a plan with the same PLACE; the first field has the place of the whole.
// Cure: compare the type too (or the size). When a part is assigned, follow the plan of the part and make only that part whole again:
// with the array as the second field nothing is freed wrongly, but the new array is dropped backwards ("5 4", rustc "4 5").
// rustc and tovi67: "1 2 3 | nnnnnnnnnn 7 " then "4 5 6 7 " .  Tovi: "1 2 3 7 | zzzzzzzzzz 7 " then "4 5 6 ".
struct D(i32);
impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } }
struct S { a: [D; 3], name: String, d: D }
fn main() {
    let mut s = S { a: [D(1), D(2), D(3)], name: "n".repeat(10), d: D(7) };
    let [x, ..] = s.a;
    drop(x);
    s.a = [D(4), D(5), D(6)];
    let other = "z".repeat(10);
    println!("| {} {} ", s.name, s.d.0);
    drop(other);
}
