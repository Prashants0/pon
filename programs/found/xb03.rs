// Wrong accept: io::Error::new and io::Error::other (io.tovi) bound `S: Into<Box<dyn Error>>`
// without `Send + Sync`, so Tovi accepts plain `Box<dyn Error>` and non-Send/Sync error types
// (e.g. holding `Rc<i32>`) in both debug and --release. rustc --edition 2024 refuses with E0277.
use std::error::Error as StdError;
use std::fmt;
use std::io::{Error, ErrorKind};
use std::rc::Rc;

#[derive(Debug)]
struct RcErr(Rc<i32>);
impl fmt::Display for RcErr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "rc({})", self.0) }
}
impl StdError for RcErr {}

fn main() {
    let e1 = Error::new(ErrorKind::Other, RcErr(Rc::new(5)));
    let b: Box<dyn StdError> = Box::new(RcErr(Rc::new(6)));
    let e2 = Error::other(b);
    println!("{} {}", e1, e2);
}
