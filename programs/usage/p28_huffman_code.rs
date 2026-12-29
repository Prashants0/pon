use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

#[derive(Debug, Eq, PartialEq)]
enum Node {
    Leaf { freq: usize, ch: char },
    Internal { freq: usize, min_ch: char, left: Box<Node>, right: Box<Node> },
}

impl Node {
    fn freq(&self) -> usize {
        match self {
            Node::Leaf { freq, .. } | Node::Internal { freq, .. } => *freq,
        }
    }

    fn min_ch(&self) -> char {
        match self {
            Node::Leaf { ch, .. } => *ch,
            Node::Internal { min_ch, .. } => *min_ch,
        }
    }
}

impl Ord for Node {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .freq()
            .cmp(&self.freq())
            .then_with(|| other.min_ch().cmp(&self.min_ch()))
    }
}

impl PartialOrd for Node {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn build_tree(text: &str) -> Node {
    let mut counts: BTreeMap<char, usize> = BTreeMap::new();
    for ch in text.chars() {
        *counts.entry(ch).or_insert(0) += 1;
    }
    let mut heap = BinaryHeap::new();
    for (ch, freq) in counts {
        heap.push(Node::Leaf { freq, ch });
    }
    while heap.len() > 1 {
        let a = heap.pop().unwrap();
        let b = heap.pop().unwrap();
        let freq = a.freq() + b.freq();
        let min_ch = a.min_ch().min(b.min_ch());
        heap.push(Node::Internal {
            freq,
            min_ch,
            left: Box::new(a),
            right: Box::new(b),
        });
    }
    heap.pop().unwrap()
}

fn build_codes(node: &Node, prefix: &mut String, table: &mut BTreeMap<char, String>) {
    match node {
        Node::Leaf { ch, .. } => {
            let code = if prefix.is_empty() { "0".to_string() } else { prefix.clone() };
            table.insert(*ch, code);
        }
        Node::Internal { left, right, .. } => {
            prefix.push('0');
            build_codes(left, prefix, table);
            prefix.pop();
            prefix.push('1');
            build_codes(right, prefix, table);
            prefix.pop();
        }
    }
}

fn decode(root: &Node, bits: &str) -> String {
    let mut out = String::new();
    let mut cur = root;
    for b in bits.bytes() {
        cur = match (cur, b) {
            (Node::Internal { left, .. }, b'0') => left,
            (Node::Internal { right, .. }, b'1') => right,
            _ => panic!("invalid bitstream"),
        };
        if let Node::Leaf { ch, .. } = cur {
            out.push(*ch);
            cur = root;
        }
    }
    out
}

fn main() {
    let text = "she sells sea shells by the sea shore";
    let tree = build_tree(text);
    let mut table = BTreeMap::new();
    build_codes(&tree, &mut String::new(), &mut table);

    let encoded: String = text.chars().map(|c| table[&c].as_str()).collect();
    let decoded = decode(&tree, &encoded);
    assert_eq!(text, decoded);

    println!("orig_bits={} huff_bits={}", text.len() * 8, encoded.len());
    for (ch, code) in &table {
        println!("  {ch:?} => {code}");
    }
}
