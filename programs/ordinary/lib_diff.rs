use std::borrow::Borrow;
use std::collections::{BTreeMap, HashMap};
use std::fmt::{self, Display};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edit<'a, T: ?Sized> { Keep(&'a T), Remove(&'a T), Insert(&'a T) }
impl<T: Display + ?Sized> Display for Edit<'_, T> { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { match self { Edit::Keep(t) => write!(f, "  {t}"), Edit::Remove(t) => write!(f, "- {t}"), Edit::Insert(t) => write!(f, "+ {t}") } } }

fn lcs_table<T: PartialEq>(a: &[T], b: &[T]) -> Vec<Vec<u16>> {
    let mut t = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, x) in a.iter().enumerate().rev() { for (j, y) in b.iter().enumerate().rev() { t[i][j] = if x == y { t[i + 1][j + 1] + 1 } else { t[i + 1][j].max(t[i][j + 1]) }; } }
    t
}
fn diff<'a, T: PartialEq + ?Sized>(a: &[&'a T], b: &[&'a T]) -> Vec<Edit<'a, T>> {
    let t = lcs_table(a, b);
    let (mut i, mut j, mut out) = (0, 0, Vec::with_capacity(a.len().max(b.len())));
    while i < a.len() || j < b.len() {
        out.push(match (a.get(i), b.get(j)) {
            (Some(x), Some(y)) if x == y => { i += 1; j += 1; Edit::Keep(*x) }
            (Some(x), y) if y.is_none() || t[i + 1][j] >= t[i][j + 1] => { i += 1; Edit::Remove(*x) }
            (_, Some(y)) => { j += 1; Edit::Insert(*y) }
            _ => unreachable!("one of them goes on"),
        });
    }
    out
}
fn hunks<'d, 'a>(edits: &'d [Edit<'a, str>], context: usize) -> Vec<(std::ops::Range<usize>, &'d [Edit<'a, str>])> {
    let mut out: Vec<std::ops::Range<usize>> = vec![];
    for (i, _) in edits.iter().enumerate().filter(|(_, e)| !matches!(e, Edit::Keep(_))) {
        let r = i.saturating_sub(context)..(i + context + 1).min(edits.len());
        match out.last_mut() { Some(last) if last.end >= r.start => last.end = r.end, _ => out.push(r) }
    }
    out.into_iter().map(|r| (r.clone(), &edits[r])).collect()
}
fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut prev = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() { let next = [row[j + 1] + 1, row[j] + 1, prev + (x != *y) as usize].into_iter().min().unwrap(); prev = std::mem::replace(&mut row[j + 1], next); }
    }
    *row.last().unwrap()
}
fn closest<'w, S: AsRef<str> + 'w>(word: &str, all: impl IntoIterator<Item = &'w S>) -> Option<(&'w str, usize)> { all.into_iter().map(|w| w.as_ref()).map(|w| (w, levenshtein(word, w))).filter(|(w, d)| *d <= w.len().max(word.len()) / 2).min_by_key(|&(w, d)| (d, w)) }
fn group_anagrams<S: Borrow<str>>(words: &[S]) -> BTreeMap<String, Vec<&str>> { let mut m: BTreeMap<String, Vec<&str>> = BTreeMap::new(); for w in words { let mut k: Vec<char> = w.borrow().to_lowercase().chars().collect(); k.sort_unstable(); m.entry(k.iter().collect()).or_default().push(w.borrow()); } m.retain(|_, v| v.len() > 1); m }
struct Trie { next: HashMap<char, Trie>, end: bool }
impl Trie {
    fn new() -> Self { Trie { next: HashMap::new(), end: false } }
    fn add(&mut self, w: &str) { w.chars().fold(self, |t, c| t.next.entry(c).or_insert_with(Trie::new)).end = true; }
    fn with(&self, prefix: &str) -> Vec<String> {
        let Some(t) = prefix.chars().try_fold(self, |t, c| t.next.get(&c)) else { return Vec::new() };
        let (mut out, mut todo) = (vec![], vec![(t, prefix.to_string())]);
        while let Some((t, s)) = todo.pop() { if t.end { out.push(s.clone()) } todo.extend(t.next.iter().map(|(c, t)| (t, format!("{s}{c}")))); }
        out.sort_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
        out
    }
}
fn glob(p: &[u8], s: &[u8]) -> bool { match (p, s) { ([], []) => true, ([b'*', rest @ ..], _) => glob(rest, s) || !s.is_empty() && glob(p, &s[1..]), ([b'?', p @ ..], [_, s @ ..]) => glob(p, s), ([a, p @ ..], [b, s @ ..]) if a == b => glob(p, s), _ => false } }
fn common_prefix<'a>(all: &[&'a str]) -> &'a str { let Some((first, rest)) = all.split_first() else { return "" }; let n = rest.iter().map(|s| first.char_indices().zip(s.chars()).find(|((_, a), b)| a != b).map_or(first.len().min(s.len()), |((i, _), _)| i)).min().unwrap_or(first.len()); &first[..n] }

fn main() {
    let old = "fn main() {\n    let x = 1;\n    println!(\"{}\", x);\n    done();\n}\n\n// end\n// of file";
    let new = "use std::io;\nfn main() {\n    let x = 2;\n    println!(\"{}\", x);\n    done();\n}\n\n// end";
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.split('\n').collect());
    let d = diff(&a, &b);
    for (r, h) in hunks(&d, 1) { println!("@@ {}..{} @@", r.start, r.end); h.iter().for_each(|e| println!("{e}")); }
    let patched: Vec<&str> = d.iter().filter_map(|e| match *e { Edit::Keep(s) | Edit::Insert(s) => Some(s), Edit::Remove(_) => None }).collect(); println!("{}", patched.join("\n") == new);
    let (x, y): (Vec<char>, Vec<char>) = ("kitten".chars().collect(), "sitting".chars().collect());
    println!("{:?}", diff(&x.iter().collect::<Vec<_>>(), &y.iter().collect::<Vec<_>>()).into_iter().filter(|e| !matches!(e, Edit::Keep(_))).collect::<Vec<_>>());
    println!("{} {} {}", levenshtein("kitten", "sitting"), levenshtein("", "abc"), levenshtein("größe", "grosse"));
    println!("{:?} {:?}", closest("pirntln", &["print", "println", "eprintln"]), closest("zzz", &vec!["print".to_string()]));
    println!("{:?}", group_anagrams(&["listen", "Silent", "google", "enlist", "tac", "Cat"]));
    let mut t = Trie::new(); for w in "car card care cart cat dog über übel".split_ascii_whitespace() { t.add(w) } println!("{:?} {:?} {:?}", t.with("car"), t.with("üb"), t.with("x"));
    println!("{:?}", ["*.rs", "m?in.*", "*a*i*", "", "*"].map(|p| ["main.rs", "maain.rs", ""].iter().filter(|s| glob(p.as_bytes(), s.as_bytes())).count()));
    println!("{:?} {:?} {:?}", common_prefix(&["überall", "überaus", "überhaupt"]), common_prefix(&["a", "b"]), common_prefix(&["alone"]));
    let s = "the cat sat on the mat"; println!("{:?} {:?}", s.match_indices("at").map(|m| m.0).collect::<Vec<_>>(), s.rmatches(char::is_whitespace).count());
    println!("{}", s.char_indices().rev().map(|(i, c)| if i % 4 == 0 { c.to_ascii_uppercase() } else { c }).collect::<String>());
}
