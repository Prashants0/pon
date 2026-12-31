// rustc (edition 2024, debug & -O): compile error (reached the recursion limit while instantiating `f::<...>`)
// tovi65 (debug & --release): hangs indefinitely until killed / OOM (endless closure monomorphization bypasses made_for depth/node checks and complete() has no bound)
fn f<T: Copy>(n: i32, x: T) {
    if n > 0 {
        f(n - 1, move || x);
    }
}

fn main() {
    f(0, 1);
}
