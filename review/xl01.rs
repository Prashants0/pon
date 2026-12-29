// Fault (Critical, old, ALL computers, debug): wrong numbers without a word after `{ print!("{}", a 128-bit integer); .. }` in the middle of an expression.
// Place: crates/pon_front/src/check.rs:4072 (`print`): a plain `{}` of u128/i128 is lowered to several blocks (it is no `is_single`, see lower/text.rs `simple`),
//        but `heavy` is not set for it (`t < STRUCT` is true for them). So the flag CF is missing, and lower.rs `hold`/`keep` leave what was evaluated
//        before as a value (Held::Now) that a later block uses. The rule of pon_ir ("only by .. instructions .. of the SAME block") is broken.
//        ARM64 (gen.rs) gives the register of such a value away at the end of the block; a debug build of Pon stops with "values left over after block 1".
//        The repair f666426bd (own stack slots for such values in x64/gen.rs) hides it on x86-64 only. --release is right.
// Cure: in check.rs:4072 `self.heavy |= is_128_ty(t) || !(spec.is_plain() ..)`. Then the slots of f666426bd are not needed any more.
//        And let debug builds and tests check the rule for every function that is lowered (a check is in S/multi/xl/ir_check.diff):
//        Of 266 constructs tried in 5 places only the plain print of a 128-bit integer breaks it. The files of programs/ and found/ are
//        only looked through in part (the search was cut off by its time limit), so this is no proof that there is no other place.
// How to see it: `pon run xl01.rs` on the Mac.
// Expected (rustc): "77 77 77 3081", "77 1000 9 77 1001 9 77 1002 9", "77 1010".  Got (pon72, also pon68): "77 77 77 138", "77 9 9 77 9 9 77 9 9", "77 14".
#[inline(never)]
fn id(x: u32) -> u32 { x }
fn sum(w: u128) -> u32 {
    let mut r = 0;
    let mut j = 0;
    while j < 3 { r += id(1000 + j) + { print!("{} ", w); id(4) * id(5) + id(6) }; j += 1; }
    r
}
fn show(w: u128) {
    let mut j = 0;
    while j < 3 { print!("{} {} ", id(1000 + j), { print!("{} ", w); id(4) + id(5) }); j += 1; }
    println!();
}
fn straight(w: u128) -> u32 { let k = id(3); let z = id(1000) + { print!("{} ", w); id(4) + id(k) }; z + k }
fn main() {
    println!("{}", sum(77));
    show(77);
    println!("{}", straight(77));
}
