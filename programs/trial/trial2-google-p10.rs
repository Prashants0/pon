use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

enum Node {
    Leaf(char),
    Branch(Box<Node>, Box<Node>),
}

fn build_tree(freqs: &BTreeMap<char, usize>) -> Node {
    let mut pool: Vec<Option<Node>> = Vec::new();
    let mut heap: BinaryHeap<Reverse<(usize, char, usize)>> = BinaryHeap::new();

    for (&ch, &freq) in freqs {
        let id = pool.len();
        pool.push(Some(Node::Leaf(ch)));
        heap.push(Reverse((freq, ch, id)));
    }

    while heap.len() > 1 {
        let Reverse((f1, c1, id1)) = heap.pop().unwrap();
        let Reverse((f2, c2, id2)) = heap.pop().unwrap();
        let left = pool[id1].take().unwrap();
        let right = pool[id2].take().unwrap();
        let merged = pool.len();
        pool.push(Some(Node::Branch(Box::new(left), Box::new(right))));
        heap.push(Reverse((f1 + f2, c1.min(c2), merged)));
    }

    let Reverse((_, _, root_id)) = heap.pop().unwrap();
    pool[root_id].take().unwrap()
}

fn build_codes(node: &Node, prefix: &mut String, table: &mut BTreeMap<char, String>) {
    match node {
        Node::Leaf(ch) => {
            table.insert(*ch, if prefix.is_empty() { "0".into() } else { prefix.clone() });
        }
        Node::Branch(left, right) => {
            prefix.push('0');
            build_codes(left, prefix, table);
            prefix.pop();
            prefix.push('1');
            build_codes(right, prefix, table);
            prefix.pop();
        }
    }
}

fn encode(text: &str, codes: &BTreeMap<char, String>) -> Vec<bool> {
    let mut bits = Vec::new();
    for ch in text.chars() {
        for b in codes[&ch].bytes() {
            bits.push(b == b'1');
        }
    }
    bits
}

fn decode(bits: &[bool], root: &Node) -> String {
    let mut out = String::new();
    let mut cur = root;
    for &bit in bits {
        cur = match cur {
            Node::Branch(l, r) => if bit { r } else { l },
            Node::Leaf(_) => cur,
        };
        if let Node::Leaf(ch) = cur {
            out.push(*ch);
            cur = root;
        }
    }
    out
}

fn display_char(ch: char) -> String {
    match ch {
        ' ' => "SPC".into(),
        '\n' => "\\n".into(),
        c => format!("'{c}'"),
    }
}

fn main() {
    let text = "she sells seashells by the seashore; the shells she sells are surely seashells, \
                so if she sells shells on the seashore, I am sure she sells seashore shells.";

    let mut freqs: BTreeMap<char, usize> = BTreeMap::new();
    for ch in text.chars() {
        *freqs.entry(ch).or_insert(0) += 1;
    }

    let root = build_tree(&freqs);
    let mut codes = BTreeMap::new();
    build_codes(&root, &mut String::new(), &mut codes);

    let encoded = encode(text, &codes);
    let decoded = decode(&encoded, &root);

    let mut by_freq: Vec<(char, usize, &str)> = freqs
        .iter()
        .map(|(&ch, &f)| (ch, f, codes[&ch].as_str()))
        .collect();
    by_freq.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let orig_bits = text.len() * 8;
    let enc_bits = encoded.len();
    let enc_bytes = enc_bits.div_ceil(8);
    let ratio = enc_bits as f64 / orig_bits as f64 * 100.0;
    let avg_bits = enc_bits as f64 / text.chars().count() as f64;

    println!("=== Huffman Coding Report ===");
    println!("Alphabet size : {} distinct symbols", freqs.len());
    println!("Top 10 symbol codes:");
    for (ch, f, code) in by_freq.iter().take(10) {
        println!("  {:>3} (freq {:>2}) -> {}", display_char(*ch), f, code);
    }
    println!("--- Compression Comparison ---");
    println!("Original size : {} bytes ({} bits)", text.len(), orig_bits);
    println!("Encoded size  : {} bytes ({} bits)", enc_bytes, enc_bits);
    println!("Compression   : {:.1}% of original ({:.1}% saved)", ratio, 100.0 - ratio);
    println!("Avg bits/char : {:.2} (vs 8.00 fixed ASCII)", avg_bits);
    println!("Round-trip OK : {}", decoded == text);
}
