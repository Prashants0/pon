use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

enum Node {
    Leaf(u8),
    Branch(usize, usize),
}

struct Tree {
    nodes: Vec<Node>,
    root: usize,
}

impl Tree {
    fn build(text: &[u8]) -> Self {
        let mut counts = BTreeMap::new();
        for &byte in text {
            *counts.entry(byte).or_insert(0usize) += 1;
        }
        let mut nodes = Vec::new();
        let mut heap = BinaryHeap::new();
        for (byte, count) in counts {
            heap.push(Reverse((count, nodes.len())));
            nodes.push(Node::Leaf(byte));
        }
        while heap.len() > 1 {
            let Reverse((a, left)) = heap.pop().unwrap();
            let Reverse((b, right)) = heap.pop().unwrap();
            heap.push(Reverse((a + b, nodes.len())));
            nodes.push(Node::Branch(left, right));
        }
        let Reverse((_, root)) = heap.pop().expect("nonempty text");
        Self { nodes, root }
    }

    fn codes(&self, id: usize, prefix: &mut String, table: &mut BTreeMap<u8, String>) {
        match self.nodes[id] {
            Node::Leaf(byte) => {
                let code = if prefix.is_empty() {
                    "0".to_owned()
                } else {
                    prefix.clone()
                };
                table.insert(byte, code);
            }
            Node::Branch(left, right) => {
                for (bit, child) in [('0', left), ('1', right)] {
                    prefix.push(bit);
                    self.codes(child, prefix, table);
                    prefix.pop();
                }
            }
        }
    }

    fn decode(&self, data: &[u8], bits: usize) -> Vec<u8> {
        let mut output = Vec::new();
        let mut id = self.root;
        for i in 0..bits {
            let bit = (data[i / 8] >> (7 - i % 8)) & 1;
            if let Node::Branch(left, right) = self.nodes[id] {
                id = if bit == 0 { left } else { right };
            }
            if let Node::Leaf(byte) = self.nodes[id] {
                output.push(byte);
                id = self.root;
            }
        }
        assert_eq!(id, self.root);
        output
    }
}

fn encode(text: &[u8], table: &BTreeMap<u8, String>) -> (Vec<u8>, usize) {
    let mut data = Vec::new();
    let mut bits = 0;
    for byte in text {
        for bit in table[byte].bytes() {
            if bits % 8 == 0 {
                data.push(0);
            }
            data[bits / 8] |= (bit - b'0') << (7 - bits % 8);
            bits += 1;
        }
    }
    (data, bits)
}

fn main() {
    let text = b"the rain in spain falls mainly on the plain";
    let tree = Tree::build(text);
    let mut table = BTreeMap::new();
    tree.codes(tree.root, &mut String::new(), &mut table);
    for (&byte, code) in &table {
        println!("{:?}  {code}", char::from(byte));
    }
    let (data, bits) = encode(text, &table);
    let decoded = tree.decode(&data, bits);
    assert_eq!(decoded, text);
    println!("Decoded: {}", String::from_utf8(decoded).unwrap());
    println!("Original: {} bytes", text.len());
    println!(
        "Payload without tree: {bits} bits, {} packed bytes",
        data.len()
    );
}
