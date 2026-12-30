// pon-layout 98626ee4d. A silent wrong bool, --release only (seen on macOS ARM64 and Linux ARM64). Ordinary types: `Result<String, bool>`.
// Expected (rustc, both modes, and Pon debug): `Err(true)` as the last word of each line. Got (Pon --release): `Err(false)` each time.
// Cause: the bool lies on a word of the String that is a Usize. crates/pon_front/src/layout.rs:521 puts `Bool` into `Shape::odd`
// (the list of the part), but where it is stored it is a `U8` (layout.rs:602 lists it so, as something overlaps it). So
// `IrFn::mixes` has Bool and not U8. lower/tag.rs then writes all scalars, the byte as the last one, and `store_if` changes the
// Usize there by halves: it reads the Usize back. That load passes over the store of the U8 (pon_opt mem.rs:324, `Write::hits`),
// finds the Usize before it, and writes that over the bool.
// With U8 in the mask the result is right. ya08.rs is the same with the two types the other way round: U8 is there, Bool is not.
#[inline(never)]
fn set(p: &mut Result<String, bool>, x: Result<String, bool>) { *p = x }
#[inline(never)]
fn swap(p: &mut Result<&'static str, bool>, x: Result<&'static str, bool>) -> Result<&'static str, bool> { std::mem::replace(p, x) }
fn main() {
    // Through lists, so that they are not made parts of `main`.
    type Text = Result<String, bool>; type Word = Result<&'static str, bool>;
    let sets: [fn(&mut Text, Text); 2] = [set, |_, _| {}];
    let swaps: [fn(&mut Word, Word) -> Word; 2] = [swap, |_, x| x];
    let mut a = [Ok("a".to_string()), Err(false)];
    for (i, r) in a.iter_mut().enumerate() { sets[i / 2](r, Err(true)); println!("{r:?}"); }
    let mut b = [Ok("b"), Err(false)];
    for (i, r) in b.iter_mut().enumerate() { let old = swaps[i / 2](r, Err(true)); println!("{old:?} {r:?}"); }
}
