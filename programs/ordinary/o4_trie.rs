// A prefix tree for completion: borrowed iterators over the words below a prefix, counts and removal.
use std::collections::BTreeMap;

#[derive(Debug, Default)]
struct Node {
    children: BTreeMap<char, Node>,
    count: u32,
}

#[derive(Debug, Default)]
pub struct Trie {
    root: Node,
    words: usize,
}

/// Walks the tree in order; the path so far is the word.
pub struct Words<'t> {
    stack: Vec<std::collections::btree_map::Iter<'t, char, Node>>,
    word: String,
    first: Option<&'t Node>,
}

impl<'t> Iterator for Words<'t> {
    type Item = (String, u32);

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(node) = self.first.take() {
            self.stack.push(node.children.iter());
            if node.count > 0 {
                return Some((self.word.clone(), node.count));
            }
        }
        loop {
            let top = self.stack.last_mut()?;
            match top.next() {
                Some((&c, child)) => {
                    self.word.push(c);
                    self.stack.push(child.children.iter());
                    if child.count > 0 {
                        return Some((self.word.clone(), child.count));
                    }
                }
                None => {
                    self.stack.pop();
                    self.word.pop();
                }
            }
        }
    }
}

impl Trie {
    pub fn insert(&mut self, word: &str) -> u32 {
        let mut node = &mut self.root;
        for c in word.chars() {
            node = node.children.entry(c).or_default();
        }
        if node.count == 0 {
            self.words += 1;
        }
        node.count += 1;
        node.count
    }

    fn find(&self, prefix: &str) -> Option<&Node> {
        prefix.chars().try_fold(&self.root, |node, c| node.children.get(&c))
    }

    pub fn count(&self, word: &str) -> u32 {
        self.find(word).map_or(0, |n| n.count)
    }

    pub fn with_prefix<'t>(&'t self, prefix: &str) -> Words<'t> {
        Words { stack: Vec::new(), word: prefix.to_string(), first: self.find(prefix) }
    }

    pub fn iter(&self) -> Words<'_> {
        self.with_prefix("")
    }

    /// The most frequent words below a prefix; equal counts in alphabetical order.
    pub fn complete(&self, prefix: &str, limit: usize) -> Vec<(String, u32)> {
        let mut found: Vec<(String, u32)> = self.with_prefix(prefix).collect();
        found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        found.truncate(limit);
        found
    }

    /// The longest prefix of `text` that is a word.
    pub fn longest_match<'a>(&self, text: &'a str) -> Option<&'a str> {
        let mut node = &self.root;
        let mut best = None;
        for (i, c) in text.char_indices() {
            match node.children.get(&c) {
                Some(next) => node = next,
                None => break,
            }
            if node.count > 0 {
                best = Some(&text[..i + c.len_utf8()]);
            }
        }
        best
    }

    pub fn remove(&mut self, word: &str) -> bool {
        fn go(node: &mut Node, mut rest: std::str::Chars<'_>) -> Option<bool> {
            match rest.next() {
                None => {
                    if node.count == 0 {
                        return None;
                    }
                    node.count = 0;
                }
                Some(c) => {
                    let child = node.children.get_mut(&c)?;
                    if go(child, rest)? {
                        node.children.remove(&c);
                    }
                }
            }
            Some(node.count == 0 && node.children.is_empty())
        }
        let removed = go(&mut self.root, word.chars()).is_some();
        if removed {
            self.words -= 1;
        }
        removed
    }

    pub fn node_count(&self) -> usize {
        fn count(node: &Node) -> usize {
            1 + node.children.values().map(count).sum::<usize>()
        }
        count(&self.root)
    }

    pub fn common_prefix(&self) -> String {
        let mut node = &self.root;
        let mut prefix = String::new();
        while node.count == 0 && node.children.len() == 1 {
            let (&c, child) = node.children.iter().next().unwrap();
            prefix.push(c);
            node = child;
        }
        prefix
    }
}

impl<'a> FromIterator<&'a str> for Trie {
    fn from_iter<I: IntoIterator<Item = &'a str>>(iter: I) -> Self {
        let mut trie = Trie::default();
        for word in iter {
            trie.insert(word);
        }
        trie
    }
}

const TEXT: &str = "the quick brown fox jumps over the lazy dog the fox thinks then the dog throws three thin things \
    through the thick thorn there the theory ends über übung überall quick quiet quit";

fn main() {
    let trie: Trie = TEXT.split_whitespace().collect();
    println!("{} different words in {} nodes", trie.words, trie.node_count());
    println!("all: {}", trie.iter().map(|(w, n)| if n > 1 { format!("{w}x{n}") } else { w }).collect::<Vec<_>>().join(" "));
    for prefix in ["th", "thi", "qu", "the", "x", "", "über", "fox"] {
        let top: Vec<String> = trie.complete(prefix, 4).into_iter().map(|(w, n)| format!("{w}({n})")).collect();
        println!("{prefix:>5}: {} below; top: {}", trie.with_prefix(prefix).count(), top.join(" "));
    }
    println!("count: the={} th={} fox={} cat={}", trie.count("the"), trie.count("th"), trie.count("fox"), trie.count("cat"));
    for text in ["theory of everything", "thinking", "quix", "übungen machen", "zebra"] {
        println!("longest word at the start of {text:?}: {:?}", trie.longest_match(text));
    }
    let mut trie = trie;
    for word in ["the", "th", "theory", "quick", "missing", "the"] {
        let before = trie.node_count();
        println!("remove {word}: {} ({} nodes fewer)", trie.remove(word), before - trie.node_count());
    }
    println!("{} words; below th: {:?}", trie.words, trie.with_prefix("th").map(|(w, _)| w).collect::<Vec<_>>());
    let paths: Trie = ["src/main.rs", "src/lib.rs", "src/parse/mod.rs", "src/parse/expr.rs"].into_iter().collect();
    println!("common prefix {:?}; below src/parse/: {:?}", paths.common_prefix(), paths.with_prefix("src/parse/").collect::<Vec<_>>());
    let lengths: BTreeMap<usize, usize> = paths.iter().fold(BTreeMap::new(), |mut m, (w, _)| {
        *m.entry(w.len()).or_default() += 1;
        m
    });
    println!("{lengths:?} {:?}", Trie::default().iter().next());
}
