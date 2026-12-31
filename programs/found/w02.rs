// rustc --edition=2024 (debug and -O): exits 0, prints "ok".
// Tovi (debug and --release): stack overflow (SIGSEGV, signal 11) in std.tovi split_sort:1634 (local `x: T` in every recursive frame).
fn main() {
    let mut v: Vec<[u8; 524288]> = (0..128usize).map(|i| {
        let mut a = [0u8; 524288];
        let k = if i < 64 { if i % 2 == 0 { i + 1 } else { 64 + i } } else { 2 * (i - 63) };
        a[0] = k as u8;
        a
    }).collect();
    v.sort_by_key(|a| a[0]);
    println!("ok");
}
