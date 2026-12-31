// ACCEPTED, rustc refuses (E0425, cannot find value `x`): a free name of the macro takes the caller's local when that
// one is bound in a nested pattern, by another macro, or is a parameter of a function the macro makes. Tovi prints "1 1 34".
macro_rules! free { () => { x } }
macro_rules! keep { ($n:ident, $v:expr) => { let $n = $v; } }
macro_rules! mk { ($f:ident, $e:expr) => { fn $f(x: i32) -> i32 { x * 10 + $e } } }
mk!(f, x);
fn main() {
    { let ((x, _), _) = ((1, 2), 3); print!("{} ", free!()); }
    { keep!(x, 1); print!("{} ", free!()); }
    println!("{}", f(3) + 1);
}
