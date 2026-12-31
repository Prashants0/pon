// Tovi does not end (stopped after 10 s; the time doubles with each level). Not of the commit about Send and Sync:
// tovi40 does the same. `N<Option<T>>` instead of `N<(T, T)>` gives the right error[too-deep] at once.
// Right (rustc 2024): E0320, overflow while adding drop-check rules for `N<u8>`.
struct N<T> { v: T, k: Option<Box<N<(T, T)>>> }
fn f(x: N<u8>) {}
fn main() {}
