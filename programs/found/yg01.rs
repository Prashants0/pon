// Fault (Medium): `write!` into a BufWriter whose text fills the empty buffer exactly stays in the buffer; Rust hands a piece
// that is as long as the buffer to the writer at once. So the writer is called later than in Rust (never, if the program ends
// with `process::exit`, abort or a panic), and an error of the writer comes from another call: `write!` says Ok where Rust
// says Err. Debug and --release. New with 53c1d067 (8c621ecf is right).
// Place: crates/tovi_front/src/lower/text.rs, `write_at_once`, FastWrite::BufWriter: `fits` is `new_len <= cap`; Rust buffers a
// piece only if piece < room, or piece < capacity after the flush. Enough: `new_len < cap`, the slow way does the rest right.
// How to see it: tovi run --no-daemon yg01.rs
// expected (rustc): Err(Other) 1 0 / 1 0 / hello         got: Ok(()) 0 5 / 0 5 / (nothing)
use std::cell::Cell;
use std::io::{self, BufWriter, Write};
use std::rc::Rc;

struct W(Rc<Cell<u32>>, bool);
impl Write for W {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.set(self.0.get() + 1);
        if self.1 { Err(io::Error::other("full")) } else { Ok(b.len()) }
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

fn main() {
    let calls = Rc::new(Cell::new(0));
    let mut b = BufWriter::with_capacity(5, W(calls.clone(), true));
    let r = write!(b, "hello").map_err(|e| e.kind());
    println!("{r:?} {} {}", calls.get(), b.buffer().len());

    let calls = Rc::new(Cell::new(0));
    let mut b = BufWriter::with_capacity(5, W(calls.clone(), false));
    write!(b, "{}", 12345).unwrap();
    println!("{} {}", calls.get(), b.buffer().len());

    let mut o = BufWriter::with_capacity(6, io::stdout());
    write!(o, "hello\n").unwrap();
    std::process::exit(0);
}
