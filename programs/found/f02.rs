// WRONG RESULT (silent). The guard "could capture a caller local" does not see caller names bound deeper than one
// level in a pattern, so $e means the macro's own x. rustc prints "11" five times, Tovi "20" five times.
// Place: macros.rs, Expander::walk collects caller names only at depth 0 of a pattern.
macro_rules! add { ($e:expr) => { match 10 { x => $e + x } } }
struct P { a: Option<i32> }
fn par((((x, _), _), _): (((i32, i32), i32), i32)) -> i32 { add!(x) }
fn main() {
    { let ((x, _), _) = ((1, 2), 3); println!("{}", add!(x)); }
    for (_, (x, _)) in [(0, (1, 2))] { println!("{}", add!(x)); }
    println!("{}", (|((x, _), _): ((i32, i32), i32)| add!(x))(((1, 2), 3)));
    if let P { a: Some(x) } = (P { a: Some(1) }) { println!("{}", add!(x)); }
    println!("{}", par((((1, 2), 3), 4)));
}
