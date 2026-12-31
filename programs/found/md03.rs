// rustc --edition=2024: error[E0603]: constant `N` is private.
// Tovi before step 1 of the files: accepted.
mod a { const N: usize = 2; } struct S([i32; a::N]); fn main() {}
