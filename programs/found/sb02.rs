// LOW, REFUSES VALID RUST, new with d7084603 (tovi42 accepts it). rustc prints 1e39: `concat!` only joins the text, so the
// range of f32 does not matter. Tovi: error[macro]: in `concat!`: this number does not fit in `f32` (exit 1).
// Place: macros/builtins.rs literal(): the suffix f32 is no longer taken off before parse_float. 1e400 was refused before too.
fn main() { println!("{}", concat!(1e39f32)); }
