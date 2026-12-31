//! Spelling suggestions: edit distances, a BK-tree for fast search, and ranking by word frequency.
use std::collections::HashMap;

/// Levenshtein distance with two rows.
fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        current[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let substitute = previous[j] + usize::from(ca != cb);
            current[j + 1] = substitute.min(previous[j + 1] + 1).min(current[j] + 1);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

/// Like Levenshtein, but swapping two neighbours counts as one edit.
fn damerau(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=b.len() {
        d[0][j] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = (a[i - 1] != b[j - 1]) as usize;
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

struct BkNode {
    word: String,
    children: Vec<(usize, BkNode)>,
}

/// A tree where each child hangs at its distance from the parent, so whole
/// branches can be skipped by the triangle inequality.
struct BkTree<F> {
    root: Option<BkNode>,
    distance: F,
    size: usize,
}

impl<F: Fn(&str, &str) -> usize> BkTree<F> {
    fn new(distance: F) -> Self {
        BkTree { root: None, distance, size: 0 }
    }

    fn insert(&mut self, word: &str) -> bool {
        let Some(mut node) = self.root.as_mut() else {
            self.root = Some(BkNode { word: word.to_string(), children: Vec::new() });
            self.size = 1;
            return true;
        };
        loop {
            let d = (self.distance)(&node.word, word);
            if d == 0 {
                return false;
            }
            match node.children.iter().position(|(dist, _)| *dist == d) {
                Some(index) => node = &mut node.children[index].1,
                None => {
                    node.children.push((d, BkNode { word: word.to_string(), children: Vec::new() }));
                    self.size += 1;
                    return true;
                }
            }
        }
    }

    /// All words within `tolerance`, with their distance, and how many nodes were compared.
    fn search(&self, word: &str, tolerance: usize) -> (Vec<(usize, &str)>, usize) {
        let mut found = Vec::new();
        let mut visited = 0;
        let mut stack: Vec<&BkNode> = self.root.iter().collect();
        while let Some(node) = stack.pop() {
            visited += 1;
            let d = (self.distance)(&node.word, word);
            if d <= tolerance {
                found.push((d, node.word.as_str()));
            }
            let range = d.saturating_sub(tolerance)..=d + tolerance;
            stack.extend(node.children.iter().filter(|(dist, _)| range.contains(dist)).map(|(_, child)| child));
        }
        found.sort_unstable();
        (found, visited)
    }

    fn depth(&self) -> usize {
        fn go(node: &BkNode) -> usize {
            1 + node.children.iter().map(|(_, c)| go(c)).max().unwrap_or(0)
        }
        self.root.as_ref().map_or(0, go)
    }
}

const TEXT: &str = "the quick brown fox jumps over the lazy dog while the other dogs watch \
the weather report and the reporter writes a letter about the better butter that the baker \
bought from the market near the river where the water runs faster than the winter wind and \
every reader of the paper learns that the matter of the letter is the price of bread and butter \
because the writer wanted the people to know what happens when the weather changes the harvest \
and the farmers gather their wheat before the thunder and the lightning frighten the horses \
there their they them then than that this these those which while where when what who whose \
receive believe achieve necessary separate definitely government environment occurrence";

fn main() {
    let pairs = [("kitten", "sitting"), ("flaw", "lawn"), ("", "abc"), ("same", "same"), ("recieve", "receive"), ("über", "uber"), ("abcdef", "badcfe")];
    for (a, b) in pairs {
        println!("{a:?} -> {b:?}: levenshtein {}, damerau {}", levenshtein(a, b), damerau(a, b));
        assert_eq!(levenshtein(a, b), levenshtein(b, a));
    }

    let mut frequency: HashMap<&str, u32> = HashMap::new();
    for word in TEXT.split_whitespace() {
        *frequency.entry(word).or_insert(0) += 1;
    }
    let mut tree = BkTree::new(damerau);
    let mut words: Vec<&str> = frequency.keys().copied().collect();
    words.sort_unstable();
    let inserted = words.iter().filter(|w| tree.insert(w)).count();
    let again = tree.insert("the");
    println!("{inserted} words in the tree (size {}), depth {}; inserting again adds {}", tree.size, tree.depth(), again as u8);
    let mut common: Vec<(&str, u32)> = frequency.iter().map(|(w, c)| (*w, *c)).filter(|&(_, c)| c > 2).collect();
    common.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    println!("most common: {common:?}");

    let sentence = "teh wether reprot says taht thier goverment will recieve a leter abuot buter definately tommorow";
    let mut corrected = Vec::new();
    for word in sentence.split(' ') {
        if frequency.contains_key(word) {
            corrected.push(word.to_string());
            continue;
        }
        let tolerance = if word.chars().count() <= 4 { 1 } else { 2 };
        let (mut candidates, visited) = tree.search(word, tolerance);
        // Closest first; among equally close ones the more frequent word, then the alphabet.
        candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| frequency[b.1].cmp(&frequency[a.1])).then_with(|| a.1.cmp(b.1)));
        let shown: Vec<String> = candidates.iter().take(4).map(|(d, w)| format!("{w}({d})")).collect();
        println!("{word:<11} {:<44} compared {visited:>2} of {}", if shown.is_empty() { "?".into() } else { shown.join(" ") }, tree.size);
        corrected.push(candidates.first().map_or_else(|| format!("[{word}]"), |(_, w)| w.to_string()));
    }
    println!("{}", corrected.join(" "));

    // The tree must find exactly what a full scan finds.
    for probe in ["wether", "th", "zzzzzz", "lettre"] {
        for tolerance in 0..=3 {
            let (found, visited) = tree.search(probe, tolerance);
            let mut scan: Vec<(usize, &str)> = words.iter().map(|w| (damerau(w, probe), *w)).filter(|(d, _)| *d <= tolerance).collect();
            scan.sort_unstable();
            assert_eq!(found, scan, "{probe} within {tolerance}");
            if tolerance == 2 {
                println!("{probe}: {} within 2, visited {visited}", found.len());
            }
        }
    }
    let by_length = BkTree::new(|a: &str, b: &str| a.len().abs_diff(b.len()));
    println!("empty tree: {:?}, depth {}", by_length.search("x", 5), by_length.depth());
    let mut by_length = by_length;
    for w in ["a", "bb", "cc", "dddd", "e"] {
        by_length.insert(w);
    }
    println!("by length only: {} kept, search {:?}", by_length.size, by_length.search("xyz", 1).0);
}
