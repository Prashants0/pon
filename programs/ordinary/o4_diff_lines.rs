// Compares two texts line by line (longest common subsequence) and prints a unified diff with hunks.
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change<'a> {
    Same(&'a str),
    Removed(&'a str),
    Added(&'a str),
}

impl fmt::Display for Change<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Change::Same(l) => write!(f, " {l}"),
            Change::Removed(l) => write!(f, "-{l}"),
            Change::Added(l) => write!(f, "+{l}"),
        }
    }
}

fn lcs_table(a: &[&str], b: &[&str]) -> Vec<Vec<u32>> {
    let mut table = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            table[i][j] = if a[i] == b[j] { table[i + 1][j + 1] + 1 } else { table[i + 1][j].max(table[i][j + 1]) };
        }
    }
    table
}

fn diff<'a>(old: &'a str, new: &'a str) -> Vec<Change<'a>> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let table = lcs_table(&a, &b);
    let (mut i, mut j) = (0, 0);
    let mut changes = Vec::with_capacity(a.len().max(b.len()));
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            changes.push(Change::Same(a[i]));
            i += 1;
            j += 1;
        } else if table[i + 1][j] >= table[i][j + 1] {
            changes.push(Change::Removed(a[i]));
            i += 1;
        } else {
            changes.push(Change::Added(b[j]));
            j += 1;
        }
    }
    changes.extend(a[i..].iter().map(|l| Change::Removed(l)));
    changes.extend(b[j..].iter().map(|l| Change::Added(l)));
    changes
}

#[derive(Debug)]
struct Hunk<'c, 'a> {
    old_start: usize,
    new_start: usize,
    changes: &'c [Change<'a>],
}

impl Hunk<'_, '_> {
    fn counts(&self) -> (usize, usize) {
        let old = self.changes.iter().filter(|c| !matches!(c, Change::Added(_))).count();
        let new = self.changes.iter().filter(|c| !matches!(c, Change::Removed(_))).count();
        (old, new)
    }
}

impl fmt::Display for Hunk<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (old, new) = self.counts();
        writeln!(f, "@@ -{},{} +{},{} @@", self.old_start, old, self.new_start, new)?;
        for change in self.changes {
            writeln!(f, "{change}")?;
        }
        Ok(())
    }
}

/// Groups the changes with `context` unchanged lines around them.
fn hunks<'c, 'a>(changes: &'c [Change<'a>], context: usize) -> Vec<Hunk<'c, 'a>> {
    let changed: Vec<usize> = changes.iter().enumerate().filter(|(_, c)| !matches!(c, Change::Same(_))).map(|(i, _)| i).collect();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for &i in &changed {
        let (from, to) = (i.saturating_sub(context), (i + context + 1).min(changes.len()));
        match ranges.last_mut() {
            Some(last) if from <= last.1 => last.1 = to,
            _ => ranges.push((from, to)),
        }
    }
    ranges
        .into_iter()
        .map(|(from, to)| {
            let before = &changes[..from];
            let old_start = before.iter().filter(|c| !matches!(c, Change::Added(_))).count() + 1;
            let new_start = before.iter().filter(|c| !matches!(c, Change::Removed(_))).count() + 1;
            Hunk { old_start, new_start, changes: &changes[from..to] }
        })
        .collect()
}

fn apply(old: &str, changes: &[Change<'_>]) -> Result<String, String> {
    let mut lines = old.lines();
    let mut out = Vec::new();
    for (n, change) in changes.iter().enumerate() {
        match change {
            Change::Same(l) | Change::Removed(l) => {
                let have = lines.next().ok_or_else(|| format!("change {n}: the text is too short"))?;
                if have != *l {
                    return Err(format!("change {n}: expected {l:?}, found {have:?}"));
                }
                if let Change::Same(_) = change {
                    out.push(have);
                }
            }
            Change::Added(l) => out.push(l),
        }
    }
    if let Some(extra) = lines.next() {
        return Err(format!("the text goes on with {extra:?}"));
    }
    Ok(out.join("\n"))
}

fn stats(changes: &[Change<'_>]) -> (usize, usize, usize) {
    changes.iter().fold((0, 0, 0), |(s, r, a), c| match c {
        Change::Same(_) => (s + 1, r, a),
        Change::Removed(_) => (s, r + 1, a),
        Change::Added(_) => (s, r, a + 1),
    })
}

const OLD: &str = "fn main() {
    let name = \"world\";
    println!(\"hello {name}\");
    let a = 1;
    let b = 2;
    let c = 3;
    let d = 4;
    let e = 5;
    let f = 6;
    let g = 7;
    println!(\"{}\", a + b);
    // done
}";

const NEW: &str = "use std::env;

fn main() {
    let name = env::args().nth(1).unwrap_or(\"world\".into());
    println!(\"hello {name}\");
    let a = 1;
    let b = 2;
    let c = 3;
    let d = 4;
    let e = 5;
    let f = 6;
    let g = 7;
    println!(\"{}\", a + b + c);
}";

fn main() {
    let changes = diff(OLD, NEW);
    let (same, removed, added) = stats(&changes);
    println!("{same} unchanged, {removed} removed, {added} added");
    for context in [0, 2] {
        println!("--- old\n+++ new (context {context})");
        for hunk in hunks(&changes, context) {
            print!("{hunk}");
        }
    }
    match apply(OLD, &changes) {
        Ok(text) => println!("applying the diff gives the new text: {}", text == NEW),
        Err(e) => println!("cannot apply: {e}"),
    }
    println!("{:?}", apply(NEW, &changes));
    println!("{:?}", apply("fn main() {", &changes[..1]));
    println!("{:?}", apply("", &[Change::Added("x"), Change::Added("y")]));
    let cases = [("", ""), ("a\nb", "a\nb"), ("a\nb\nc", ""), ("", "x\ny"), ("a\nb\nc\nd", "b\nd\ne"), ("x\na\nx", "a\nx\na")];
    for (old, new) in cases {
        let d = diff(old, new);
        let compact: String = d.iter().map(|c| c.to_string()).collect::<Vec<_>>().join("|");
        println!("{:?} -> {:?}: [{compact}] {:?} hunks {}", old, new, stats(&d), hunks(&d, 1).len());
    }
}
