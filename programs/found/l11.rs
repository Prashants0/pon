// a: WRONG REFUSAL by the background process, and it stays. Steps, all on one file:
//    tovi check F -> ok;  write `f(f(1u8))` instead of `f(f(1))`, tovi check F -> error (right);  write this text again, tovi check F ->
//    error[endless-types]: `twice` needs itself again for ever larger types. Also with `run` and `test`; only `tovi stop` helps; --no-daemon is right.
//    Happens for every error (type, borrow, missing field) inside of any generic function, also `fn show<T: Debug>(x: T)`; not for errors in its callers.
// rustc 1.100.1: prints `3`
fn twice(f: impl Fn(i32) -> i32) -> i32 { f(f(1)) }
fn main() { println!("{}", twice(|x| x + 1)); }
