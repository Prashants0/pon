//! Text wrapping, and a line diff with the longest common subsequence.
use std::borrow::Cow;
use std::fmt::{self, Display, Write as _};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Align { Left, Right, Center, Justify }

struct Wrapper<'a> { width: usize, indent: Cow<'a, str>, align: Align }

impl<'a> Wrapper<'a> {
    fn new(width: usize) -> Self { Wrapper { width, indent: Cow::Borrowed(""), align: Align::Left } }
    fn indent(mut self, by: impl Into<Cow<'a, str>>) -> Self { self.indent = by.into(); self }
    fn align(self, align: Align) -> Self { Wrapper { align, ..self } }
    fn wrap(&self, text: &str) -> Vec<String> {
        let room = self.width.saturating_sub(self.indent.len());
        let mut lines: Vec<Vec<&str>> = vec![];
        let mut used = usize::MAX;
        for word in text.split_whitespace() {
            let len = word.chars().count();
            if used.saturating_add(1 + len) > room { lines.push(vec![word]); used = len; }
            else { lines.last_mut().unwrap().push(word); used += 1 + len; }
        }
        let last = lines.len().saturating_sub(1);
        lines.iter().enumerate().map(|(i, words)| {
            let plain = words.join(" ");
            let body = match self.align {
                Align::Left => plain,
                Align::Right => format!("{plain:>room$}"),
                Align::Center => format!("{plain:^room$}").trim_end().to_string(),
                Align::Justify if i < last && words.len() > 1 => {
                    let gaps = words.len() - 1;
                    let spaces = room - words.iter().map(|w| w.chars().count()).sum::<usize>();
                    let mut s = String::with_capacity(room);
                    for (k, w) in words.iter().enumerate() {
                        s += w;
                        if k < gaps { s.extend(std::iter::repeat(' ').take(spaces / gaps + usize::from(k < spaces % gaps))); }
                    }
                    s
                }
                Align::Justify => plain,
            };
            format!("{}{body}", self.indent)
        }).collect()
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Change<'t> { Keep(&'t str), Add(&'t str), Remove(&'t str) }

impl Display for Change<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (sign, line) = match *self { Change::Keep(l) => (' ', l), Change::Add(l) => ('+', l), Change::Remove(l) => ('-', l) };
        write!(f, "{sign}{line}")
    }
}

fn diff<'t>(old: &'t str, new: &'t str) -> Vec<Change<'t>> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let mut len = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            len[i][j] = if a[i] == b[j] { len[i + 1][j + 1] + 1 } else { len[i + 1][j].max(len[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() || j < b.len() {
        match (a.get(i), b.get(j)) {
            (Some(x), Some(y)) if x == y => { out.push(Change::Keep(x)); i += 1; j += 1; }
            (Some(x), y) if y.is_none() || len[i + 1][j] >= len[i][j + 1] => { out.push(Change::Remove(x)); i += 1; }
            (_, Some(y)) => { out.push(Change::Add(y)); j += 1; }
            (_, None) => unreachable!(),
        }
    }
    out
}

fn main() {
    let text = "The quick brown fox jumps over the lazy dog, and then it sleeps for a very long time under the old oak tree.";
    for align in [Align::Left, Align::Right, Align::Center, Align::Justify] {
        println!("{align:?}:");
        for line in Wrapper::new(30).indent("  ").align(align).wrap(text) { println!("|{line}|"); }
    }
    println!("{:?}", Wrapper::new(4).indent(String::from(">")).wrap("incomprehensible a b c"));
    let old = "fn main() {\n    let x = 1;\n    println!(\"{x}\");\n}\n";
    let new = "fn main() {\n    let x = 2;\n    let y = 3;\n    println!(\"{x}\");\n}\n// end\n";
    let changes = diff(old, new);
    let mut out = String::new();
    for c in &changes { writeln!(out, "{c}").unwrap(); }
    print!("{out}");
    let (added, removed) = changes.iter().fold((0, 0), |(a, r), c| match c { Change::Add(_) => (a + 1, r), Change::Remove(_) => (a, r + 1), _ => (a, r) });
    println!("+{added} -{removed}");
    assert_eq!(diff("", ""), []);
    println!("{:?}", diff("a", "b"));
}
