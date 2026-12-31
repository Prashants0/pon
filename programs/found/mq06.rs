// MEDIUM | WRONG PANIC PLACE: `$a:ident + $b:ident` panics at arg `x` (`8:9`) instead of rustc's call site (`7:13`); `marks::is_mixed` sees `FILE` on both ends | crates/tovi_front/src/marks.rs:91, crates/tovi_front/src/lower.rs:668
macro_rules! add { ($a:ident, $b:ident) => { $a + $b } }
fn main() {
    let n = std::env::args().count() as u8;
    let x: u8 = 254 + n;
    let y: u8 = n;
    let _ = add!(
        x,
        y
    );
}
