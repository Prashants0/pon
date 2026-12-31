// WRONG BEHAVIOR (`tovi test` vs `rustc --test`): `#[cfg(test)] mod t { impl Drop for super::S { .. } }` bypasses scan.rs's
// test-only `Drop` guard (which looks up `super::S` in `s.names`). In `tovi test`, non-test `f()` silently skips `Drop::drop`
// for `S`, so `run` fails ("it did not panic"), whereas `rustc --test` runs `Drop::drop` and passes.
// See: tovi test --no-daemon ta02.rs   vs   rustc --edition 2024 --test ta02.rs -o r && ./r
struct S;

#[cfg(test)]
mod t {
    impl Drop for super::S {
        fn drop(&mut self) {
            panic!("dropped");
        }
    }
}

fn f() {
    let _s = S;
}

fn main() {
    f();
}

#[test]
#[should_panic(expected = "dropped")]
fn run() {
    f();
}
