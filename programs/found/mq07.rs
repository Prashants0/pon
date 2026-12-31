// MEDIUM | WRONG PANIC PLACE: macro parens `($e)` (including `dbg!`) overwrite `$e`'s panic place (`6:13` instead of rustc's `7:9`) | crates/tovi_front/src/parse.rs:1316-1320, crates/tovi_front/src/macros/builtins.rs:76
macro_rules! p { ($e:expr) => { ($e) } }
fn main() {
    let n = std::env::args().count() as u8;
    let x: u8 = 254 + n;
    let _ = p!(
        x + n
    );
}
