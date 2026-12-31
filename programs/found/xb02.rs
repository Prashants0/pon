// Silent wrong result: `impl Error for IoError {}` (io.tovi) does not override `source(&self)`
// to delegate to the wrapped custom error (`self.custom`). For `io::Error::new` wrapping an
// error with a `source()`, rustc --edition 2024 (debug and -O) returns `Some("inner")`, while
// Tovi returns `None`.
use std::error::Error as StdError;
use std::fmt;
use std::io::{Error, ErrorKind};

#[derive(Debug)]
struct Inner;
impl fmt::Display for Inner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("inner") }
}
impl StdError for Inner {}

#[derive(Debug)]
struct Outer(Inner);
impl fmt::Display for Outer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("outer") }
}
impl StdError for Outer {
    fn source(&self) -> Option<&(dyn StdError + 'static)> { Some(&self.0) }
}

fn main() {
    let e = Error::new(ErrorKind::Other, Outer(Inner));
    println!("src={:?}", e.source().map(|s| s.to_string()));
}
