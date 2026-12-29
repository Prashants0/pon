use std::collections::BTreeMap;

struct TrieNode<V> {
    children: BTreeMap<char, TrieNode<V>>,
    value: Option<V>,
}

impl<V> Default for TrieNode<V> {
    fn default() -> Self {
        Self { children: BTreeMap::new(), value: None }
    }
}

struct Trie<V> {
    root: TrieNode<V>,
    size: usize,
}

impl<V> Trie<V> {
    fn new() -> Self {
        Self { root: TrieNode::default(), size: 0 }
    }

    fn insert(&mut self, key: &str, value: V) -> Option<V> {
        let mut node = &mut self.root;
        for ch in key.chars() {
            node = node.children.entry(ch).or_default();
        }
        if node.value.is_none() {
            self.size += 1;
        }
        node.value.replace(value)
    }

    fn get(&self, key: &str) -> Option<&V> {
        let mut node = &self.root;
        for ch in key.chars() {
            node = node.children.get(&ch)?;
        }
        node.value.as_ref()
    }

    fn remove(&mut self, key: &str) -> Option<V> {
        let chars: Vec<char> = key.chars().collect();
        let removed = Self::remove_rec(&mut self.root, &chars, 0);
        if removed.is_some() {
            self.size -= 1;
        }
        removed
    }

    fn remove_rec(node: &mut TrieNode<V>, chars: &[char], depth: usize) -> Option<V> {
        if depth == chars.len() {
            return node.value.take();
        }
        let ch = chars[depth];
        let child = node.children.get_mut(&ch)?;
        let res = Self::remove_rec(child, chars, depth + 1);
        if child.value.is_none() && child.children.is_empty() {
            node.children.remove(&ch);
        }
        res
    }

    fn autocomplete(&self, prefix: &str) -> Vec<(String, &V)> {
        let mut node = &self.root;
        for ch in prefix.chars() {
            let Some(next) = node.children.get(&ch) else {
                return Vec::new();
            };
            node = next;
        }
        let mut buf = prefix.to_string();
        let mut out = Vec::new();
        Self::collect(node, &mut buf, &mut out);
        out
    }

    fn collect<'a>(node: &'a TrieNode<V>, buf: &mut String, out: &mut Vec<(String, &'a V)>) {
        if let Some(ref v) = node.value {
            out.push((buf.clone(), v));
        }
        for (&ch, child) in &node.children {
            buf.push(ch);
            Self::collect(child, buf, out);
            buf.pop();
        }
    }
}

fn main() {
    let mut trie = Trie::new();
    for (word, score) in [
        ("compile", 10),
        ("compiler", 25),
        ("compute", 15),
        ("compact", 8),
        ("rust", 99),
        ("rustup", 40),
        ("rustc", 80),
    ] {
        trie.insert(word, score);
    }
    println!("size={} get(compiler)={:?}", trie.size, trie.get("compiler"));
    println!("prefix 'comp': {:?}", trie.autocomplete("comp"));
    println!("remove 'compute': {:?}", trie.remove("compute"));
    println!("prefix 'comp' after remove: {:?}", trie.autocomplete("comp"));
    println!("prefix 'rust': {:?}", trie.autocomplete("rust"));
    println!("final size={}", trie.size);
}
