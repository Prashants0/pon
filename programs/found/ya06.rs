// tovi-layout e4fd65e28. `tovi check` ends with an internal error (exit 2) after 3.3 s; the version before the branch (80f274413) says ok in 0.04 s.
// Expected (rustc): prints "Err(5) Ok(Ok(..(1, 2)..))". Got (Tovi): "internal compiler error: panicked at crates/tovi_front/src/lower/text.rs:1164:48:
// index out of bounds: the len is 0 but the index is 0". (Linux ARM64.)
// Cause: crates/tovi_front/src/layout.rs. The shape of a Result, Option or tuple is not kept, and `shape` asks for each part several times: `piece`,
// `alike` (`layout`, `scalars`) and `is_odd` (`scalars`), each of which makes the shapes of everything inside again. So the time is
// multiplied by about 2.6 with each level (10 levels: 4 ms before, 83 ms now). When MAX_STEPS is reached, `arrange` gives None, and
// `Lower::shape` takes an empty shape for it, whose `ways` `show_way` then indexes. Each shape should be made once.
type R0 = (u64, u64);
type R1 = Result<R0, u64>;
type R2 = Result<R1, u64>;
type R3 = Result<R2, u64>;
type R4 = Result<R3, u64>;
type R5 = Result<R4, u64>;
type R6 = Result<R5, u64>;
type R7 = Result<R6, u64>;
type R8 = Result<R7, u64>;
type R9 = Result<R8, u64>;
type R10 = Result<R9, u64>;
type R11 = Result<R10, u64>;
type R12 = Result<R11, u64>;
type R13 = Result<R12, u64>;
type R14 = Result<R13, u64>;
fn f(x: u64) -> R14 { if x == 0 { Err(5) } else { Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok((x, 2))))))))))))))) } }
fn main() { println!("{:?} {:?}", f(0), f(1)); }
