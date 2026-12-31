// Fault (High, NEW with 48bf5cc9: right in tovi67): when a branch takes an array apart and LEAVES (return, continue, break, panic!),
// the array is dropped backwards on the other way too, where nobody touched it. Debug and --release.
// Also with `match`, with the array inside a tuple or enum, in closures, and when it is assigned again.
// Place: crates/tovi_front/src/lower/choose.rs split_choice -> set_plan: the plan stays in `drops` after the branch that diverged.
// rustc drops a value whole, forwards, where nothing can have been moved out of it.
// Cure: put the plans back (as `drops` itself) when a branch ends dead; join the plans only of the ways that arrive.
// rustc and tovi67: "end 1 2 3" and "0 1 2 | 10 11 12 | ".  Tovi: "end 3 2 1" and "2 1 0 | 12 11 10 | ".
struct D(i32);
impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } }
fn f(k: bool) {
    let a = [D(1), D(2), D(3)];
    if k { let [_, x, _] = a; print!("{}", x.0); return; }
    print!("end ");
}
fn main() {
    f(false);
    println!();
    for i in [0, 10] {
        { let a = [D(i), D(i + 1), D(i + 2)]; if i == 5 { let [_, _x, _] = a; continue; } }
        print!("| ");
    }
    println!();
}
