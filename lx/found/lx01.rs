// Fault (Medium, Linux only, all modes): `cbrt` gives another last digit than rustc: f64 for 2089 of 4126 inputs, f32 for 436.
// rustc prints `0.4641588833612779 1.709975946676697`; Pon prints 0.464158883361278 for the first.
// The base (3550dca3, Mac) is right. Place: crates/pon_ir/src/lib.rs, `CFn::Cbrt => "cbrt"`: glibc's cbrt is not rounded correctly,
// and Rust brings its own. All other functions agreed on 160 000 inputs, see lx/t/math.rs on work-lx.
fn main() { println!("{} {}", 0.1f64.cbrt(), 5.0f64.cbrt()); let x = 0.4117825686931014f64; println!("{:x}", x.cbrt().to_bits()); }
