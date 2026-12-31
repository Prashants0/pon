// Fault (Low): the repair of ye04 (01f182ab) is right only for readers that fill every request. `read_to_end` and
// `read_to_string` ask for other sizes than Rust when a read is short, so a BufReader under `take` keeps another number of
// bytes and the inner reader stands elsewhere. In a grid of 234 cases 9 differ now, 2 did before (8c621ecf). The bytes read are right.
// Place: crates/tovi_front/src/io.tovi:305, `Read::read_to_end`. Sizes measured with rustc for a reader of 7 bytes a time:
// 32, 32, 64, 57, 50, ..; Tovi: 32, 25, 18, 11, 4, 32, ... The first read of Rust goes into 32 bytes of its own (when the
// vector has less than 32 free), only then the vector grows; so 32 are asked for twice and the vector has 64.
// How to see it: tovi run --no-daemon yg02.rs      (debug and --release)
// expected (rustc): 33 0 36 / [32, 32, 64, 57, 50, 46]       got: 33 7 43 / [32, 25, 18, 11, 4, 32]
use std::io::{self, BufReader, Cursor, Read};

struct R(usize, Vec<usize>);
impl Read for R {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.1.push(b.len());
        let n = self.0.min(7).min(b.len());
        self.0 -= n;
        Ok(n)
    }
}

fn main() {
    let mut b = BufReader::with_capacity(8, Cursor::new(vec![65u8; 100]));
    b.read_exact(&mut [0u8; 3]).unwrap();
    let mut v = Vec::new();
    let n = b.by_ref().take(33).read_to_end(&mut v).unwrap();
    println!("{n} {} {}", b.buffer().len(), b.get_ref().position());

    let mut r = R(32, vec![]);
    r.read_to_end(&mut Vec::new()).unwrap();
    println!("{:?}", r.1);
}
