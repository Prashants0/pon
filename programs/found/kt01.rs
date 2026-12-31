// rustc (debug & -O): compiles and prints "77 78 5"; Tovi (debug & --release): accepts and prints what `stomp` left on the stack: a `ref` pattern on a value that lasts for ever gets its place on the stack (f5c7a651 too).
#[derive(Clone, Copy)]
struct Q { a: i64, b: i64 }
const K: Q = Q { a: 5, b: 6 };
fn a(d: i32) -> &'static i64 { if d > 0 { return a(d - 1) } let ref x = 77i64; x }
fn b(d: i32) -> &'static i64 { if d > 0 { return b(d - 1) } match Some(78i64) { Some(ref x) => x, None => &0 } }
fn c(d: i32) -> &'static i64 { if d > 0 { return c(d - 1) } let Q { ref a, .. } = K; a }
fn stomp(d: i32) -> u64 {
    let a = [0x4242424242424242u64; 64];
    if d == 0 { a[32] } else { a[0] ^ stomp(d - 1) }
}
fn main() {
    let (x, y, z) = (a(3), b(3), c(3));
    let s = stomp(6);
    if s == 1 { println!("{}", K.b); }
    println!("{x} {y} {z}");
}
