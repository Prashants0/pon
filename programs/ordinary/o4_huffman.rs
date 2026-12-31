// Huffman coding: a tree in boxes built with a heap, a code table, bit packing and decoding back.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::fmt;

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tree {
    Leaf(u8),
    Node(Box<Tree>, Box<Tree>),
}

#[derive(Debug, PartialEq)]
enum HuffError {
    Empty,
    UnknownByte(u8),
    Truncated { decoded: usize, expected: usize },
}

impl fmt::Display for HuffError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HuffError::Empty => f.write_str("there is nothing to build a code from"),
            HuffError::UnknownByte(b) => write!(f, "the byte {b:#04x} has no code"),
            HuffError::Truncated { decoded, expected } => write!(f, "the bits end after {decoded} of {expected} symbols"),
        }
    }
}

#[derive(Default)]
struct BitWriter {
    bytes: Vec<u8>,
    used: u8,
}

impl BitWriter {
    fn push(&mut self, bit: bool) {
        if self.used == 0 {
            self.bytes.push(0);
        }
        if bit {
            *self.bytes.last_mut().unwrap() |= 0x80 >> self.used;
        }
        self.used = (self.used + 1) % 8;
    }
    fn bit_len(&self) -> usize {
        if self.used == 0 { self.bytes.len() * 8 } else { (self.bytes.len() - 1) * 8 + self.used as usize }
    }
}

fn bits(bytes: &[u8]) -> impl Iterator<Item = bool> + '_ {
    bytes.iter().flat_map(|&byte| (0..8).map(move |i| byte & (0x80 >> i) != 0))
}

type Code = Vec<bool>;

struct Codec {
    tree: Tree,
    table: BTreeMap<u8, Code>,
}

impl Codec {
    fn from_sample(sample: &[u8]) -> Result<Codec, HuffError> {
        let mut counts: BTreeMap<u8, usize> = BTreeMap::new();
        for &b in sample {
            *counts.entry(b).or_insert(0) += 1;
        }
        // The order number keeps equal weights in a fixed order.
        let mut heap: BinaryHeap<Reverse<(usize, usize, Tree)>> = counts.iter().enumerate().map(|(i, (&b, &n))| Reverse((n, i, Tree::Leaf(b)))).collect();
        let mut order = heap.len();
        while heap.len() > 1 {
            let (Reverse((n1, _, a)), Reverse((n2, _, b))) = (heap.pop().unwrap(), heap.pop().unwrap());
            heap.push(Reverse((n1 + n2, order, Tree::Node(Box::new(a), Box::new(b)))));
            order += 1;
        }
        let Reverse((_, _, tree)) = heap.pop().ok_or(HuffError::Empty)?;
        let mut table = BTreeMap::new();
        fn walk(tree: &Tree, prefix: &mut Code, table: &mut BTreeMap<u8, Code>) {
            match tree {
                Tree::Leaf(b) => {
                    // A text of one symbol still needs a bit for each.
                    table.insert(*b, if prefix.is_empty() { vec![false] } else { prefix.clone() });
                }
                Tree::Node(left, right) => {
                    for (bit, side) in [(false, left), (true, right)] {
                        prefix.push(bit);
                        walk(side, prefix, table);
                        prefix.pop();
                    }
                }
            }
        }
        walk(&tree, &mut Vec::new(), &mut table);
        Ok(Codec { tree, table })
    }

    fn encode(&self, data: &[u8]) -> Result<(Vec<u8>, usize), HuffError> {
        let mut writer = BitWriter::default();
        for &b in data {
            let code = self.table.get(&b).ok_or(HuffError::UnknownByte(b))?;
            code.iter().for_each(|&bit| writer.push(bit));
        }
        let len = writer.bit_len();
        Ok((writer.bytes, len))
    }

    fn decode(&self, packed: &[u8], symbols: usize) -> Result<Vec<u8>, HuffError> {
        let mut out = Vec::with_capacity(symbols);
        let mut stream = bits(packed);
        while out.len() < symbols {
            let mut node = &self.tree;
            if let Tree::Leaf(b) = node {
                stream.next().ok_or(HuffError::Truncated { decoded: out.len(), expected: symbols })?;
                out.push(*b);
                continue;
            }
            while let Tree::Node(left, right) = node {
                let bit = stream.next().ok_or(HuffError::Truncated { decoded: out.len(), expected: symbols })?;
                node = if bit { right } else { left };
            }
            if let Tree::Leaf(b) = node {
                out.push(*b);
            }
        }
        Ok(out)
    }

    fn depth(&self) -> usize {
        fn depth(t: &Tree) -> usize {
            match t {
                Tree::Leaf(_) => 0,
                Tree::Node(l, r) => 1 + depth(l).max(depth(r)),
            }
        }
        depth(&self.tree)
    }
}

fn show_code(code: &Code) -> String {
    code.iter().map(|&b| if b { '1' } else { '0' }).collect()
}

fn printable(b: u8) -> String {
    match b {
        b' ' => "space".to_string(),
        b'\n' => "\\n".to_string(),
        0x21..=0x7e => (b as char).to_string(),
        _ => format!("{b:#04x}"),
    }
}

fn report(name: &str, text: &[u8]) {
    let codec = match Codec::from_sample(text) {
        Ok(c) => c,
        Err(e) => {
            println!("{name}: {e}");
            return;
        }
    };
    let (packed, bit_len) = codec.encode(text).expect("every byte of the sample has a code");
    let ratio = bit_len as f64 / (text.len() * 8) as f64;
    println!("{name}: {} bytes, {} symbols, tree depth {}, {bit_len} bits in {} bytes ({:.1}%)", text.len(), codec.table.len(), codec.depth(), packed.len(), ratio * 100.0);
    let mut by_length: Vec<(&u8, &Code)> = codec.table.iter().collect();
    by_length.sort_by_key(|(b, code)| (code.len(), **b));
    let shown: Vec<String> = by_length.iter().take(6).map(|(b, code)| format!("{}={}", printable(**b), show_code(code))).collect();
    println!("  shortest codes: {}", shown.join(" "));
    let hex: String = packed.iter().take(12).map(|b| format!("{b:02x}")).collect();
    println!("  packed starts with {hex}");
    match codec.decode(&packed, text.len()) {
        Ok(back) => println!("  decoded equals the text: {}", back == text),
        Err(e) => println!("  decode failed: {e}"),
    }
    let prefix_free = by_length.iter().all(|(a, x)| by_length.iter().all(|(b, y)| a == b || !y.starts_with(x)));
    println!("  no code begins another: {prefix_free}");
}

fn main() {
    report("sentence", b"it was the best of times, it was the worst of times, it was the age of wisdom");
    report("skewed", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaabbbbbbbbbbcccccdde".as_bytes());
    report("single", b"zzzzzzzz");
    report("two", b"ab");
    report("bytes", &(0..=255u8).chain(0..64).collect::<Vec<u8>>());
    report("unicode", "größer, weiter, höher — ÄÖÜ ñ\n".as_bytes());
    report("empty", b"");

    let codec = Codec::from_sample(b"abracadabra").unwrap();
    let table: Vec<String> = codec.table.iter().map(|(b, c)| format!("{}:{}", *b as char, show_code(c))).collect();
    println!("{}", table.join(" "));
    println!("{:?}", codec.encode(b"abc x").map(|(b, n)| (b.len(), n)));
    let (packed, _) = codec.encode(b"abracadabra").unwrap();
    println!("{:?}", codec.decode(&packed[..1], 11));
    println!("{:?}", codec.decode(&packed, 4).map(|b| String::from_utf8_lossy(&b).into_owned()));
    println!("{}", codec.decode(&[], 1).unwrap_err());
}
