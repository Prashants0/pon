// rustc (debug & -O): compiles and prints "8 9"; Tovi (debug & --release): accepts and prints what `stomp` left on the stack: a method borrows a value that lasts for ever and whose type may own memory, without a written `&`; it stays on the stack (f5c7a651 too).
struct P { a: Option<String>, b: [i64; 3] }
impl P { fn n(&self) -> &i64 { &self.b[1] } }
fn f(d: i32) -> &'static i64 { if d > 0 { return f(d - 1) } P { a: None, b: [7, 8, 9] }.n() }
fn g(d: i32) -> &'static i64 { if d > 0 { return g(d - 1) } match [(5i64, None::<String>), (9, None)].last() { Some(p) => &p.0, None => &0 } }
fn stomp(d: i32) -> u64 {
    let a = [0x4242424242424242u64; 64];
    if d == 0 { a[32] } else { a[0] ^ stomp(d - 1) }
}
fn main() {
    let (x, y) = (f(3), g(3));
    let s = stomp(6);
    if s == 1 { println!("{:?}", P { a: None, b: [0; 3] }.a); }
    println!("{x} {y}");
}
