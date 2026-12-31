// d: the fix puts `.clone()` into the pattern (`let [x.clone(), y] = a`), a syntax error.
// rustc 1.100.1: refuses: error[E0382]: use of partially moved value: `a`
// Tovi: exit 1: error[use-after-move]: `a`, or a part of it, was moved before this; borrow it there with `&`, or use `.clone()`
// Place: flow: the place of the move is the binding, not the value.
fn main() {
    let a = [String::new(), String::new()];
    let [x, y] = a;
    println!("{x}{y}{}", a[0]);
}
