// WRONG RESULT (silent). Names a macro binds in a match arm or a closure are not renamed; the caller's
// name in $e is captured. rustc prints "11 11 12 12", Tovi "20 20 20 20".
// See it: tovi run f01.rs. Place: macros.rs, Emit::emit renames only `let NAME` and `for NAME in`.
macro_rules! add { ($e:expr) => { match 10 { x => $e + x } } }
macro_rules! outer { ($v:expr) => { match $v { x => add!(x) } } }
macro_rules! cadd { ($e:expr) => { (|x: i32| $e + x)(10) } }
macro_rules! couter { ($v:expr) => { (|x: i32| cadd!(x))($v) } }
macro_rules! mident { ($n:ident) => { match 10 { x => $n + x } } }
macro_rules! cident { ($n:ident) => { (|x: i32| $n + x)(10) } }
macro_rules! viam { ($v:expr) => { match $v { x => mident!(x) } } }
macro_rules! viac { ($v:expr) => { match $v { x => cident!(x) } } }
fn main() {
    println!("{} {} {} {}", outer!(1), couter!(1), viam!(2), viac!(2));
}
