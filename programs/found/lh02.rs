// CRITICAL (wrong accept, use-after-free in debug & --release): `Vec::extract_if` returns `ExtractIf<'_, T, F>` whose `Drop` copies elements and writes length to the borrowed `Vec` (`std.tovi:3208`) after `v` is freed; rustc rejects E0597 (`v` does not live long enough), tovi accepts. crates/tovi_front/src/flow/generic.rs:34
fn main() {
    let mut ex;
    let mut v = vec![1i32, 2, 3, 4];
    ex = v.extract_if(.., |x| *x % 2 == 0);
    let _ = ex.next();
}
