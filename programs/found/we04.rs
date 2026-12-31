// Fault (Medium, only the order, NEW with tovi-boxes2: 4126ab8c was right): an array is taken apart by a pattern that does NOT fit.
// When the test of a variant fails, rustc counts what the pattern would have moved out of that variant as gone,
// so the array goes away in pieces on that way too, the last first, although nothing was moved.
// Place: crates/tovi_front/src/lower/choose.rs choose: split_choice only for the row that fits (4126ab8c did it before the test).
// Cure: also cut where a test of a variant fails, for the names of the rows with that test.
// Every simple form has it: let-else with return, continue, break, `None?`; `if let` and `match` whose other way ends; also in a tuple or parameter.
// rustc and 4126ab8c: "3 1 | 3 1 | 0 6 5 | ".  Tovi: "1 3 | 1 3 | 0 5 6 | ".
struct D(i32);
impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } }
fn a3() -> [Option<D>; 3] { [Some(D(1)), None, Some(D(3))] }
fn g() { for _ in 0..1 { let v = a3(); let [_, Some(y), _] = v else { continue }; print!("{} ", y.0); } print!("| "); }
fn h() { let mut v = a3(); let [_, Some(y), _] = v else { print_end(); return }; v = [None, None, None]; print!("{} ", y.0); }
fn print_end() {}
enum E { A(D), B(D) }
fn k(n: i32) { let mut v = [E::A(D(5)), E::A(D(6))]; if n == 0 { print!("0 "); let [E::B(x), _] = v else { return }; print!("{}", x.0); } v = [E::B(D(7)), E::B(D(8))]; }
fn main() { g(); h(); print!("| "); k(0); println!("| "); }
