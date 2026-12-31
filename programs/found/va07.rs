// Wrong accept: io::Error::new<S: Into<String>> (io.tovi) accepts custom types implementing From<T> for String
// that do not implement std::error::Error. rustc --edition 2024 refuses with E0277.
use std::io::{Error, ErrorKind};
struct MyMsg;
impl From<MyMsg> for String {
    fn from(_: MyMsg) -> String { String::from("hello") }
}
fn main() {
    let e = Error::new(ErrorKind::Other, MyMsg);
    println!("{}", e);
}
