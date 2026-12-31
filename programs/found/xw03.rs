// WRONG REFUSAL, very common (weight: high, blocks merging). Commit f06cc44c6.
// `&mut TcpStream` is no `Read`/`Write`, and `&mut Incoming` no `Iterator`, for generic functions and types:
// `BufReader::new(&mut stream)`, `BufWriter::new(&mut stream)`, `f(&mut stream)` with `R: Read`,
// `Read::by_ref(&mut stream).take(5)`, `it(&mut listener.incoming())`. The same with `File` works.
// rustc, both modes: hello / 5
// Tovi: error[missing-trait]: `&mut TcpStream` does not implement `Read` (and `io::Write`);
//      `by_ref` gives `move-out-of-reference`, which is a wrong text as well
// PLACE: crates/tovi_front/src/instance.rs:16 `NET = 1 << 29` is the same bit as `REF_TAG = 1 << 29` in
// crates/tovi_front/src/pre.rs:621. `PreLib::impls_of` (pre.rs:563) takes the key of `&mut TcpStream`
// (REF_MUT_TAG | number with NET) for one of a `&X`, falls back to the impls for `&T`, and never sees those for `&mut T`.
// Also `TcpStream` and `&TcpStream` have one key.
// REPAIR: a bit for NET that no tag uses (1 << 27, or move the tags) and a `const _: () = assert!(NET & (REF_TAG | REF_MUT_TAG) == 0)`.
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::net::*;
fn say<W: Write>(mut w: W) -> io::Result<()> { w.write_all(b"hello\n") }
fn main() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
    let (mut s, _) = l.accept().unwrap();
    say(&mut c).unwrap();
    { let mut w = BufWriter::new(&mut c); w.write_all(b"12345\n").unwrap(); w.flush().unwrap(); }
    let mut r = BufReader::new(&mut s);
    let mut t = String::new();
    r.read_line(&mut t).unwrap();
    print!("{t}");
    t.clear();
    r.read_line(&mut t).unwrap();
    println!("{}", t.trim_end().len());
}
