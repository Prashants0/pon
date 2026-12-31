// WRONG REFUSE: array-to-element-pointer cast in `crates/tovi_front/src/check.rs:2011`
// rejects 2D arrays (`&[[i32; 2]; 2] as *const [i32; 2]`) because `elem` is itself
// an Array (`tt.kind(elem) != Some(Kind::Array)` is false), and rejects
// `let q: *const i32 = &b as *const _;` because `!is_unknown(elem)` eagerly
// unifies `_` with `[i32; 2]`.
// Compare: rustc --edition 2024 accepts (prints `1 10`); tovi refuses.
fn main() {
    let a = [[1i32; 2]; 2];
    let p = &a as *const [i32; 2];
    let b = [10i32, 20];
    let q: *const i32 = &b as *const _;
    println!("{} {}", unsafe { (*p)[0] }, unsafe { *q });
}
