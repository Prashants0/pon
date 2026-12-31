// MEDIUM, WRONG PLACE OF A PANIC, both modes; older than d7084603 (tovi42 and tovi48 have it too). Exit code 101 and text agree.
// Tovi counts the line of a panic inside a closure from the first line of the function around it: 3:22 instead of 9:22.
// Place: Lower::pos (tovi_front/src/lower.rs) gives lines relative to the function; closures never get the function's own line added.
// Plain operators and guarded library methods (div_ceil, ilog2 ..) alike.
fn one(x: i32) -> i32 { x }

fn main() {
    let a = one(7);
    let f = |b: i32| a / b;
    println!("{}", f(one(0)));
}
