//! Huffman coding and run-length packing with a bit writer and reader.
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::fmt::Write;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tree { Leaf { byte: u8, weight: usize }, Fork { weight: usize, low: u8, children: Box<[Tree; 2]> } }
impl Tree {
    fn weight(&self) -> usize { match *self { Tree::Leaf { weight, .. } | Tree::Fork { weight, .. } => weight } }
    fn low(&self) -> u8 { match self { Tree::Leaf { byte, .. } => *byte, Tree::Fork { low, .. } => *low } }
    fn codes(&self, prefix: Code, out: &mut HashMap<u8, Code>) {
        match self {
            Tree::Leaf { byte, .. } => { out.insert(*byte, prefix); }
            Tree::Fork { children, .. } => for (bit, child) in children.iter().enumerate() { child.codes(prefix.push(bit as u32), out); },
        }
    }
}
impl Ord for Tree { fn cmp(&self, o: &Self) -> Ordering { o.weight().cmp(&self.weight()).then(o.low().cmp(&self.low())) } }
impl PartialOrd for Tree { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Code { bits: u32, len: u8 }
impl Code { fn push(self, bit: u32) -> Code { Code { bits: self.bits << 1 | bit, len: self.len + 1 } } }

#[derive(Default)]
struct BitWriter { bytes: Vec<u8>, used: u8 }
impl BitWriter {
    fn put(&mut self, code: Code) {
        for i in (0..code.len).rev() {
            if self.used % 8 == 0 { self.bytes.push(0); self.used = 0; }
            *self.bytes.last_mut().unwrap() |= ((code.bits >> i & 1) as u8) << (7 - self.used);
            self.used += 1;
        }
    }
}
fn bits(bytes: &[u8]) -> impl Iterator<Item = usize> + '_ { bytes.iter().flat_map(|b| (0..8).rev().map(move |i| (b >> i & 1) as usize)) }

struct Packed { tree: Tree, len: usize, bytes: Vec<u8> }

fn pack(data: &[u8]) -> Option<Packed> {
    let mut counts = [0usize; 256];
    for &b in data { counts[usize::from(b)] += 1; }
    let mut heap: BinaryHeap<Tree> = (0u8..=255).zip(counts).filter(|(_, n)| *n > 0).map(|(byte, weight)| Tree::Leaf { byte, weight }).collect();
    while heap.len() > 1 {
        let (a, b) = (heap.pop()?, heap.pop()?);
        heap.push(Tree::Fork { weight: a.weight() + b.weight(), low: a.low().min(b.low()), children: Box::new([a, b]) });
    }
    let tree = heap.into_iter().next()?;
    let mut codes = HashMap::with_capacity(64);
    tree.codes(Code::default(), &mut codes);
    let mut w = BitWriter::default();
    data.iter().for_each(|b| w.put(codes[b]));
    Some(Packed { tree, len: data.len(), bytes: w.bytes })
}
fn unpack(p: &Packed) -> Vec<u8> {
    let mut out = Vec::with_capacity(p.len);
    let mut at = &p.tree;
    let mut stream = bits(&p.bytes);
    while out.len() < p.len {
        match at {
            Tree::Leaf { byte, .. } => { out.push(*byte); at = &p.tree; }
            Tree::Fork { children, .. } => at = &children[stream.next().expect("stream ended early")],
        }
    }
    out
}

fn run_length(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let n = 1 + std::iter::from_fn(|| chars.next_if_eq(&c)).count();
        if n > 1 { write!(out, "{n}{c}").unwrap(); } else { out.push(c); }
    }
    out
}
fn run_expand(text: &str) -> String {
    let mut n = 0;
    text.chars().fold(String::new(), |mut s, c| { match c.to_digit(10) { Some(d) => n = n * 10 + d as usize, None => { s.extend([c].repeat(n.max(1))); n = 0; } } s })
}

fn main() {
    let texts = ["abracadabra", "she sells sea shells by the sea shore, the shells she sells are surely seashells", "aaaa", "Ünïcödé"];
    for t in texts {
        let p = pack(t.as_bytes()).unwrap();
        assert_eq!(String::from_utf8(unpack(&p)).as_deref(), Ok(t));
        println!("{:>3} -> {:>3} bytes, {:.1}% {}", t.len(), p.bytes.len(), 100.0 * p.bytes.len() as f32 / t.len() as f32, p.bytes.iter().take(6).map(|b| format!("{b:02x}")).collect::<Vec<_>>().concat());
    }
    let p = pack(b"abracadabra").unwrap();
    let mut codes = HashMap::new();
    p.tree.codes(Code::default(), &mut codes);
    let mut table: Vec<(char, String)> = codes.iter().map(|(b, c)| (*b as char, format!("{:0w$b}", c.bits, w = c.len as usize))).collect();
    table.sort_by(|a, b| a.1.len().cmp(&b.1.len()).then_with(|| a.cmp(b)));
    println!("{table:?}");
    println!("{}", pack(&[]).is_none());
    let r = run_length("WWWWBBBWWWWWWWWWWWWé éé");
    println!("{r} {}", run_expand(&r));
}
