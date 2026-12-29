//! Huffman coding: build the tree, encode a text, decode it again and compare the sizes.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tree {
    Leaf(char),
    Node(Box<Tree>, Box<Tree>),
}

impl Tree {
    /// Returns `None` for an empty text.
    fn build(counts: &BTreeMap<char, usize>) -> Option<Tree> {
        // The running number keeps equal weights in a fixed order.
        let mut heap: BinaryHeap<_> =
            counts.iter().enumerate().map(|(i, (&c, &count))| Reverse((count, i, Tree::Leaf(c)))).collect();
        let mut number = heap.len();
        while heap.len() > 1 {
            let Reverse((left_count, _, left)) = heap.pop()?;
            let Reverse((right_count, _, right)) = heap.pop()?;
            heap.push(Reverse((left_count + right_count, number, Tree::Node(Box::new(left), Box::new(right)))));
            number += 1;
        }
        heap.pop().map(|Reverse((_, _, tree))| tree)
    }

    fn codes(&self) -> BTreeMap<char, String> {
        fn visit(tree: &Tree, prefix: String, codes: &mut BTreeMap<char, String>) {
            match tree {
                Tree::Leaf(c) => {
                    // A text with a single distinct character still needs one bit each.
                    codes.insert(*c, if prefix.is_empty() { "0".to_string() } else { prefix });
                }
                Tree::Node(left, right) => {
                    visit(left, format!("{prefix}0"), codes);
                    visit(right, format!("{prefix}1"), codes);
                }
            }
        }
        let mut codes = BTreeMap::new();
        visit(self, String::new(), &mut codes);
        codes
    }

    fn decode(&self, bits: &Bits) -> Option<String> {
        let mut text = String::new();
        let mut at = self;
        for bit in bits.iter() {
            if let Tree::Node(left, right) = at {
                at = if bit { right } else { left };
            }
            if let Tree::Leaf(c) = at {
                text.push(*c);
                at = self;
            }
        }
        // Stopping in the middle of a code means that the data was cut off.
        std::ptr::eq(at, self).then_some(text)
    }
}

/// A sequence of bits packed into bytes.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    length: usize,
}

impl Bits {
    fn push(&mut self, bit: bool) {
        if self.length % 8 == 0 {
            self.bytes.push(0);
        }
        if bit {
            self.bytes[self.length / 8] |= 0x80 >> (self.length % 8);
        }
        self.length += 1;
    }

    fn iter(&self) -> impl Iterator<Item = bool> + '_ {
        (0..self.length).map(|i| self.bytes[i / 8] & (0x80 >> (i % 8)) != 0)
    }
}

fn encode(text: &str, codes: &BTreeMap<char, String>) -> Bits {
    let mut bits = Bits::default();
    for bit in text.chars().flat_map(|c| codes[&c].bytes()) {
        bits.push(bit == b'1');
    }
    bits
}

fn count(text: &str) -> BTreeMap<char, usize> {
    let mut counts = BTreeMap::new();
    for c in text.chars() {
        *counts.entry(c).or_insert(0) += 1;
    }
    counts
}

fn entropy(counts: &BTreeMap<char, usize>) -> f64 {
    let total = counts.values().sum::<usize>() as f64;
    counts.values().map(|&count| count as f64 / total).map(|p| -p * p.log2()).sum()
}

fn main() {
    let poem = "the sea is calm to night, the tide is full, the moon lies fair upon the straits; \
                on the french coast the light gleams and is gone";
    let samples = [
        ("poem", poem.to_string()),
        ("skewed", format!("{}bbbbccd", "a".repeat(60))),
        ("one letter", "z".repeat(40)),
        ("accents", "déjà vu, déjà lu, déjà su".to_string()),
        ("alphabet", ('a'..='z').collect()),
    ];

    println!("{:<11} {:>5} {:>6} {:>6} {:>8} {:>8}  round trip", "text", "bytes", "packed", "saved", "bits/chr", "entropy");
    for (name, text) in &samples {
        let counts = count(text);
        let Some(tree) = Tree::build(&counts) else { continue };
        let bits = encode(text, &tree.codes());
        let intact = tree.decode(&bits).as_ref() == Some(text);
        println!(
            "{name:<11} {:>5} {:>6} {:>5.1}% {:>8.3} {:>8.3}  {}",
            text.len(),
            bits.bytes.len(),
            100.0 - 100.0 * bits.bytes.len() as f64 / text.len() as f64,
            bits.length as f64 / text.chars().count() as f64,
            entropy(&counts).abs(),
            if intact { "ok" } else { "BROKEN" },
        );
    }

    let counts = count(poem);
    let codes = Tree::build(&counts).expect("the poem is not empty").codes();
    let mut table: Vec<_> = codes.iter().collect();
    table.sort_by_key(|&(c, code)| (code.len(), Reverse(counts[c]), *c));
    println!("\nCodes of the poem:");
    for (c, code) in table {
        println!("  {c:?} {:>3} x  {code}", counts[c]);
    }
}
