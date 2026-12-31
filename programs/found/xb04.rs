// Valid Rust refused: std.tovi implements From<E>, From<String>, and From<&str> for Box<dyn Error>
// but omits From<Cow<'_>> for Box<dyn Error>, so io::Error::new / io::Error::other reject
// `Cow` values (e.g. from `String::from_utf8_lossy` or `Path::to_string_lossy`).
// rustc --edition 2024 (debug and -O) compiles and runs; Tovi rejects with error[missing-trait].
use std::io::{Error, ErrorKind};

fn main() {
    let c = String::from_utf8_lossy(b"cow_msg");
    let e = Error::new(ErrorKind::Other, c);
    println!("disp={} dbg={:?}", e, e);
}
