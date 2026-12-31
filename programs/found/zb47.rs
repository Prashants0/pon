// 5d7d86ac1. Known remaining issue. rustc 1.100.1 prints Err(Error),
// Tovi prints Ok(()) in both modes. Unlike handwritten Debug (zb43),
// lower/text.rs derived Debug combines the field and separator.
// Forward the punctuation as distinct writes and propagate failure.
use std::fmt::{self, Write};
struct W;
impl Write for W {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if s == ": " { Err(fmt::Error) } else { Ok(()) }
    }
}
#[derive(Debug)]
struct A {
    n: u8,
}
fn main() {
    println!("{:?}", write!(W, "{:#?}", A { n: 1 }));
}
