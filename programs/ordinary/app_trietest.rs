//! A trie with completion and wildcard search, tested against a plain set.
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Trie { children: BTreeMap<char, Trie>, end: bool }

impl Trie {
    pub fn insert(&mut self, word: &str) -> bool {
        let node = word.chars().fold(self, |n, c| n.children.entry(c).or_default());
        !std::mem::replace(&mut node.end, true)
    }
    fn node(&self, prefix: &str) -> Option<&Trie> { prefix.chars().try_fold(self, |n, c| n.children.get(&c)) }
    pub fn contains(&self, word: &str) -> bool { self.node(word).is_some_and(|n| n.end) }
    pub fn remove(&mut self, word: &str) -> bool {
        fn go(n: &mut Trie, mut rest: std::str::Chars<'_>) -> bool {
            match rest.next() {
                None => std::mem::take(&mut n.end),
                Some(c) => {
                    let Some(child) = n.children.get_mut(&c) else { return false };
                    let removed = go(child, rest);
                    if !child.end && child.children.is_empty() { n.children.remove(&c); }
                    removed
                }
            }
        }
        go(self, word.chars())
    }
    fn collect(&self, text: &mut String, out: &mut Vec<String>) {
        if self.end { out.push(text.clone()); }
        for (&c, child) in &self.children { text.push(c); child.collect(text, out); text.pop(); }
    }
    pub fn complete(&self, prefix: &str) -> Vec<String> {
        let mut out = vec![];
        if let Some(n) = self.node(prefix) { n.collect(&mut prefix.to_string(), &mut out); }
        out
    }
    /// `?` stands for one character, `*` for any number of them.
    pub fn search(&self, pattern: &str) -> BTreeSet<String> {
        fn go(n: &Trie, p: &[char], text: &mut String, out: &mut BTreeSet<String>) {
            match p {
                [] => if n.end { out.insert(text.clone()); },
                ['*', rest @ ..] => {
                    go(n, rest, text, out);
                    for (c, child) in &n.children { text.push(*c); go(child, p, text, out); text.pop(); }
                }
                [first, rest @ ..] => for (c, child) in n.children.iter().filter(|(c, _)| *first == '?' || first == *c) { text.push(*c); go(child, rest, text, out); text.pop(); },
            }
        }
        let mut out = BTreeSet::new();
        go(self, &pattern.chars().collect::<Vec<_>>(), &mut String::new(), &mut out);
        out
    }
    pub fn longest_prefix<'t>(&self, text: &'t str) -> Option<&'t str> {
        let mut node = self;
        let mut best = None;
        for (i, c) in text.char_indices() {
            node = match node.children.get(&c) { Some(n) => n, None => break };
            if node.end { best = Some(&text[..i + c.len_utf8()]); }
        }
        best
    }
    pub fn nodes(&self) -> usize { 1 + self.children.values().map(Trie::nodes).sum::<usize>() }
}
impl<S: AsRef<str>> FromIterator<S> for Trie { fn from_iter<I: IntoIterator<Item = S>>(it: I) -> Self { let mut t = Trie::default(); for s in it { t.insert(s.as_ref()); } t } }

fn main() {
    let mut t: Trie = "to tea ted ten in inn".split(' ').collect();
    println!("{:?} {:?} {:?} {}", t.complete("te"), t.search("?n*"), t.longest_prefix("inner"), t.nodes());
    println!("{} {} {:?}", t.remove("ten"), t.remove("te"), t.complete(""));
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: &[&str] = &["car", "card", "care", "cat", "dog", "do", "über", "übel"];
    struct Random(u64);
    impl Random { fn next(&mut self, below: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % below } }

    #[test]
    fn completes() {
        let t: Trie = WORDS.iter().collect();
        assert_eq!(t.complete("car"), ["car", "card", "care"]);
        assert_eq!(t.complete("ü"), vec!["übel", "über"]);
        assert!(t.complete("x").is_empty());
        assert_eq!(t.complete("").len(), WORDS.len());
    }
    #[test]
    fn searches() {
        let t = Trie::from_iter(WORDS);
        assert_eq!(t.search("ca?").into_iter().collect::<Vec<_>>().join(" "), "car cat");
        assert_eq!(t.search("*e*").len(), 3);
        assert_eq!(t.search("d*o*"), BTreeSet::from(["do", "dog"].map(String::from)));
        assert_eq!(t.search("?"), BTreeSet::new());
    }
    #[test]
    fn longest() {
        let t: Trie = WORDS.iter().map(|w| w.to_string()).collect();
        assert_eq!(t.longest_prefix("cards"), Some("card"));
        assert_eq!(t.longest_prefix("doing"), Some("do"));
        assert_eq!(t.longest_prefix("bird"), None);
    }
    #[test]
    fn same_as_a_set() {
        let mut random = Random(0x2545F4914F6CDD1D);
        let (mut trie, mut set) = (Trie::default(), BTreeSet::new());
        for step in 0..3000 {
            let word: String = (0..random.next(5)).map(|_| char::from(b'a' + random.next(3) as u8)).collect();
            match random.next(3) {
                0 => assert_eq!(trie.remove(&word), set.remove(&word), "step {step}: remove {word:?}"),
                1 => assert_eq!(trie.contains(&word), set.contains(&word), "step {step}"),
                _ => assert_eq!(trie.insert(&word), set.insert(word)),
            }
        }
        assert_eq!(trie.complete(""), set.iter().cloned().collect::<Vec<_>>());
        for w in &set { trie.remove(w); }
        assert_eq!((trie.nodes(), &trie), (1, &Trie::default()));
    }
}
