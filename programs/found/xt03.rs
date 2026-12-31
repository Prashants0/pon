// medium: other result; new functions | crates/tovi_front/src/io.tovi BufRead for VecDeque::consume, IoRead for VecDeque
// Rest of xs25: Rust uses `drain(..n)`; if nothing is left, that sets the head to 0. Tovi leaves the head behind the last element read. Repair: `if self.len == 0 { self.head = 0 }`.
// rustc: consume ([9], [1])
// rustc: read ([9], [1])
// rustc: read_exact ([9], [1])
// rustc: read_to_end ([9], [1])
// Tovi 135b11480: consume ([9, 1], [])
// Tovi 135b11480: read ([9, 1], [])
// Tovi 135b11480: read_exact ([9, 1], [])
// Tovi 135b11480: read_to_end ([9, 1], [])
use std::{collections::VecDeque, io::{BufRead, Read}};
fn show(n: &str, mut d: VecDeque<u8>) { d.push_back(1); d.push_front(9); println!("{n} {:?}", d.as_slices()); }
fn main() {
    let mut d = VecDeque::with_capacity(8); d.extend([1, 2, 3]); d.consume(3); show("consume", d);
    let mut d = VecDeque::with_capacity(8); d.extend([1, 2, 3]); let mut b = [0; 3]; let _ = d.read(&mut b); show("read", d);
    let mut d = VecDeque::with_capacity(8); d.extend([1, 2, 3]); d.read_exact(&mut b).unwrap(); show("read_exact", d);
    let mut d = VecDeque::with_capacity(8); d.extend([1, 2, 3]); d.read_to_end(&mut Vec::new()).unwrap(); show("read_to_end", d);
}
