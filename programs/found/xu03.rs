// MEDIUM wrong write sequence, near xt15. rustc 2024 debug and -O call
// write_str three times (opening quote, y, closing quote). Tovi debug and
// --release make one call for the entire quoted text. A writer can observe or
// fail individual calls. Also occurs without the width.
// crates/tovi_front/src/lower/text.rs:942-950, std.tovi fmt_piece: keep Debug
// string boundaries, passing quotes, plain runs and escapes to the writer
// separately as Rust does, and propagate errors before later pieces.
use std::fmt::Write;
struct W;
impl Write for W {
 fn write_str(&mut self,s:&str)->std::fmt::Result {println!("{s:?}");Ok(())}
}
fn main(){write!(W,"{:5?}","y").unwrap();}
