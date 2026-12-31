//! A B-tree map with insert, lookup, ordered iteration and range queries, generic over the key.
use std::borrow::Borrow;
use std::fmt::Debug;

const ORDER: usize = 4; // max children; a node holds at most ORDER - 1 keys

#[derive(Debug)]
struct Node<K, V> {
    keys: Vec<K>,
    values: Vec<V>,
    children: Vec<Box<Node<K, V>>>,
}

impl<K: Ord, V> Node<K, V> {
    fn leaf() -> Self {
        Node { keys: Vec::new(), values: Vec::new(), children: Vec::new() }
    }

    fn is_leaf(&self) -> bool {
        self.children.is_empty()
    }

    fn is_full(&self) -> bool {
        self.keys.len() == ORDER - 1
    }

    /// Splits the full child at `index`, moving its middle key up into `self`.
    fn split_child(&mut self, index: usize) {
        let child = &mut self.children[index];
        let middle = child.keys.len() / 2;
        let right = Box::new(Node {
            keys: child.keys.split_off(middle + 1),
            values: child.values.split_off(middle + 1),
            children: if child.is_leaf() { Vec::new() } else { child.children.split_off(middle + 1) },
        });
        let key = child.keys.pop().unwrap();
        let value = child.values.pop().unwrap();
        self.keys.insert(index, key);
        self.values.insert(index, value);
        self.children.insert(index + 1, right);
    }

    fn insert_non_full(&mut self, key: K, value: V) -> Option<V> {
        match self.keys.binary_search(&key) {
            Ok(found) => Some(std::mem::replace(&mut self.values[found], value)),
            Err(mut slot) => {
                if self.is_leaf() {
                    self.keys.insert(slot, key);
                    self.values.insert(slot, value);
                    return None;
                }
                if self.children[slot].is_full() {
                    self.split_child(slot);
                    match key.cmp(&self.keys[slot]) {
                        std::cmp::Ordering::Greater => slot += 1,
                        std::cmp::Ordering::Equal => return Some(std::mem::replace(&mut self.values[slot], value)),
                        std::cmp::Ordering::Less => {}
                    }
                }
                self.children[slot].insert_non_full(key, value)
            }
        }
    }

    fn depth(&self) -> usize {
        1 + self.children.first().map_or(0, |c| c.depth())
    }

    fn count_nodes(&self) -> usize {
        1 + self.children.iter().map(|c| c.count_nodes()).sum::<usize>()
    }

    fn visit<'a>(&'a self, low: Option<&K>, high: Option<&K>, out: &mut Vec<(&'a K, &'a V)>) {
        for i in 0..=self.keys.len() {
            let below_low = low.is_some_and(|low| i < self.keys.len() && self.keys[i] < *low);
            if !self.is_leaf() && !below_low {
                self.children[i].visit(low, high, out);
            }
            if let Some(key) = self.keys.get(i) {
                if high.is_some_and(|high| key >= high) {
                    return;
                }
                if low.is_none_or(|low| key >= low) {
                    out.push((key, &self.values[i]));
                }
            }
        }
    }
}

pub struct BTree<K, V> {
    root: Box<Node<K, V>>,
    len: usize,
}

impl<K: Ord, V> Default for BTree<K, V> {
    fn default() -> Self {
        BTree { root: Box::new(Node::leaf()), len: 0 }
    }
}

impl<K: Ord, V> BTree<K, V> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if self.root.is_full() {
            let old_root = std::mem::replace(&mut self.root, Box::new(Node::leaf()));
            self.root.children.push(old_root);
            self.root.split_child(0);
        }
        let old = self.root.insert_non_full(key, value);
        if old.is_none() {
            self.len += 1;
        }
        old
    }

    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        let mut node = &self.root;
        loop {
            match node.keys.binary_search_by(|probe| probe.borrow().cmp(key)) {
                Ok(i) => return Some(&node.values[i]),
                Err(_) if node.is_leaf() => return None,
                Err(i) => node = &node.children[i],
            }
        }
    }

    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let mut node = &mut self.root;
        loop {
            match node.keys.binary_search(key) {
                Ok(i) => return Some(&mut node.values[i]),
                Err(_) if node.is_leaf() => return None,
                Err(i) => node = &mut node.children[i],
            }
        }
    }

    pub fn contains_key<Q: Ord + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.get(key).is_some()
    }

    pub fn iter(&self) -> std::vec::IntoIter<(&K, &V)> {
        self.range(None, None)
    }

    /// Entries with `low <= key < high`.
    pub fn range(&self, low: Option<&K>, high: Option<&K>) -> std::vec::IntoIter<(&K, &V)> {
        let mut out = Vec::new();
        self.root.visit(low, high, &mut out);
        out.into_iter()
    }

    pub fn first(&self) -> Option<(&K, &V)> {
        let mut node = &self.root;
        while let Some(child) = node.children.first() {
            node = child;
        }
        node.keys.first().zip(node.values.first())
    }

    pub fn shape(&self) -> (usize, usize) {
        (self.root.depth(), self.root.count_nodes())
    }
}

impl<K: Ord, V> FromIterator<(K, V)> for BTree<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        let mut tree = BTree::new();
        for (k, v) in iter {
            tree.insert(k, v);
        }
        tree
    }
}

impl<K: Ord, V> Extend<(K, V)> for BTree<K, V> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, iter: I) {
        iter.into_iter().for_each(|(k, v)| drop(self.insert(k, v)));
    }
}

impl<'a, K: Ord, V> IntoIterator for &'a BTree<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = std::vec::IntoIter<(&'a K, &'a V)>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

fn check_invariants<K: Ord + Debug, V>(node: &Node<K, V>, is_root: bool, depth: usize, leaf_depth: &mut Option<usize>) {
    assert!(node.keys.len() < ORDER, "too many keys: {:?}", node.keys);
    assert!(is_root || !node.keys.is_empty());
    assert!(node.keys.is_sorted());
    assert_eq!(node.keys.len(), node.values.len());
    if node.is_leaf() {
        assert_eq!(*leaf_depth.get_or_insert(depth), depth, "leaves at different depths");
    } else {
        assert_eq!(node.children.len(), node.keys.len() + 1);
        for child in &node.children {
            check_invariants(child, false, depth + 1, leaf_depth);
        }
    }
}

fn main() {
    let mut tree: BTree<u32, String> = BTree::new();
    let mut x = 17u32;
    for step in 0..200 {
        x = (x * 73 + 41) % 1009;
        let old = tree.insert(x, format!("v{step}"));
        if step < 3 || old.is_some() && step < 150 {
            println!("insert {x:>4} at step {step:>3}: old value {old:?}");
        }
    }
    check_invariants(&tree.root, true, 0, &mut None);
    let (depth, nodes) = tree.shape();
    println!("{} keys, depth {depth}, {nodes} nodes", tree.len());
    let keys: Vec<u32> = tree.iter().map(|(k, _)| *k).collect();
    assert!(keys.windows(2).all(|w| w[0] < w[1]));
    println!("first ten: {:?}", &keys[..10]);
    println!("smallest: {:?}", tree.first());
    println!("in 500..540: {:?}", tree.range(Some(&500), Some(&540)).collect::<Vec<_>>());
    println!("from 1000: {:?}", tree.range(Some(&1000), None).map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>());
    println!("below 20: {}", tree.range(None, Some(&20)).count());
    for probe in [keys[0], keys[keys.len() / 2], 2000, 0] {
        println!("get {probe}: {:?}", tree.get(&probe));
    }
    if let Some(v) = tree.get_mut(&keys[5]) {
        v.push_str("-changed");
    }
    println!("changed: {:?}", tree.get(&keys[5]));

    let mut words: BTree<String, usize> = "the quick brown fox jumps over the lazy dog and the cat"
        .split(' ')
        .map(|w| (w.to_string(), w.len()))
        .collect();
    words.extend([("zebra".to_string(), 5), ("ant".to_string(), 3)]);
    println!("{} words; has fox: {}, has cow: {}", words.len(), words.contains_key("fox"), words.contains_key("cow"));
    let mut line = String::new();
    for (word, len) in &words {
        line += &format!("{word}:{len} ");
    }
    println!("{}", line.trim_end());
    let total: usize = (&words).into_iter().map(|(_, len)| len).sum();
    println!("letters: {total}");

    let ascending: BTree<i32, ()> = (0..1000).map(|i| (i, ())).collect();
    let descending: BTree<i32, ()> = (0..1000).rev().map(|i| (i, ())).collect();
    check_invariants(&ascending.root, true, 0, &mut None);
    check_invariants(&descending.root, true, 0, &mut None);
    println!("ascending {:?}, descending {:?}", ascending.shape(), descending.shape());
    println!("{:?}", BTree::<i32, i32>::new().first());
}
