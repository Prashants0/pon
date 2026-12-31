// Fault (Low, valid Rust refused, not new: tovi67 has it too): a value of which a part was moved may stand in a `match` with only `_`
// for the moved part. With one arm Tovi accepts it; with a guard or a second arm it says error[use-after-move].
// rustc: "a1 guard" and "a1 other".  Tovi: `v`, or a part of it, was moved before this
struct D(i32);
fn f(k: i32) { let v = (D(1), D(2)); let (a, _) = v; print!("a{} ", a.0); match v { (_, _) if k == 0 => println!("guard"), _ => println!("other") } }
fn main() { f(0); f(1); }
