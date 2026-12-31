// rustc --edition=2024 (debug and -O): exits 0, prints "ok".
// Tovi (debug and --release): crashes with SIGSEGV (signal 11) in std.tovi split_sort:1608 (memcpy to null base with step::<()>()=1).
fn main() {
    let mut v = vec![(); 17];
    let mut k = 100i32;
    v.sort_by_key(|_| { k -= 1; k % 5 });
    println!("ok");
}
