// tovi-layout e4fd65e28. `None` turns into `Some`, debug and --release, Linux x64 seen.
// Expected (rustc): "None None 0". Got (Tovi): "None Some(A(P { x: 0, b: true })) 1".
// Cause: crates/tovi_front/src/lower/tag.rs, `uncover`. E is mixed (u32 and f32 at byte 0) but not `kept`, so Option<E> is in
// locals. None of the Option is the number 4 in the byte of `P::b`. `uncover(Option<E>)` has only one variant with scalars, so
// `several` is false and it calls `uncover(E)` with `cond` None. There `is_way(A)` is "none of the numbers of B and C", which
// the 4 of the outer None fulfils too. Then `store_if` loads all scalars of P with P's own types: the bool comes out of the wider
// local as `!= 0`, so 1 is written over the 4. The outer variant must be part of the condition, or the byte with the
// tag must be written as `shape.tag`.
#[derive(Debug, Clone, Copy)]
struct P { x: u32, b: bool }
#[derive(Debug, Clone, Copy)]
enum E { A(P), B(f32), C }
fn none(n: usize) -> Option<E> { match n { 1 => None, 2 => Some(E::A(P { x: 5, b: true })), 3 => Some(E::B(1.5)), _ => Some(E::C) } }
fn main() {
    let a = none(std::env::args().count());
    let v = vec![a];
    println!("{a:?} {:?} {}", v[0], v.iter().flatten().count());
}
