// rustc -O: compiles and prints "11223344556677ff 0"; Tovi --release: prints "4242424242424242 0" (dangling stack pointer); debug: both panic at runtime.
fn f<const N: u8>() -> &'static u64 { &((N - 1) as u64 + 0x1122334455667700) }
fn rec(d: i32) -> &'static u64 { if d == 0 { f::<0>() } else { rec(d - 1) } }
fn stomp(d: i32) -> u64 {
    let a = [0x4242424242424242u64; 64];
    if d == 0 { a[32] } else { a[0] ^ stomp(d - 1) }
}
fn main() {
    let r = rec(3);
    let s = stomp(5);
    println!("{:x} {:x}", *r, s);
}
