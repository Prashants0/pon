// rustc --edition=2024 (debug and -O): exits 0, prints "ok".
// Tovi (debug and --release): crashes with SIGSEGV (signal 11) in std.tovi sort_by_cached_key:1538 (memcpy from null base with step::<()>()=1).
fn main() {
    let mut v = vec![()];
    v.sort_by_cached_key(|_| 0);
    println!("ok");
}
