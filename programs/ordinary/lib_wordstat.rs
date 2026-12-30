use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

const TEXT: &str = "\
It was the best of times, it was the worst of times,
it was the age of wisdom, it was the age of foolishness,
it was the epoch of belief, it was the epoch of incredulity,
it was the season of Light, it was the season of Darkness.

We had everything before us, we had nothing before us -- naïve café-goers,
don't you think? The year was 1775; the king's jaw was large.";

#[derive(Debug, Default, Clone, PartialEq)]
struct WordInfo {
    count: usize,
    lines: BTreeSet<usize>,
    first: Option<(usize, usize)>,
}

#[derive(Debug)]
struct Index<'a> {
    words: HashMap<String, WordInfo>,
    source: &'a str,
}

impl<'a> Index<'a> {
    fn build(source: &'a str) -> Self {
        let mut words: HashMap<String, WordInfo> = HashMap::new();
        for (line_no, line) in source.lines().enumerate() {
            for (col, word) in split_words(line) {
                let info = words.entry(word.to_lowercase()).or_default();
                info.count += 1;
                info.lines.insert(line_no + 1);
                info.first.get_or_insert((line_no + 1, col + 1));
            }
        }
        Index { words, source }
    }

    fn top(&self, n: usize) -> Vec<(&str, usize)> {
        let mut all: Vec<_> = self.words.iter().map(|(w, i)| (w.as_str(), i.count)).collect();
        all.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        all.truncate(n);
        all
    }

    fn by_length(&self) -> BTreeMap<usize, Vec<&str>> {
        let mut out: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
        for w in self.words.keys() {
            out.entry(w.chars().count()).or_default().push(w);
        }
        out.values_mut().for_each(|v| v.sort());
        out
    }
}

fn split_words(line: &str) -> impl Iterator<Item = (usize, &str)> + '_ {
    line.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '-'))
        .map(|w| w.trim_matches(|c| c == '-' || c == '\''))
        .filter(|w| !w.is_empty())
        .map(move |w| (line.find(w).unwrap(), w))
}

impl fmt::Display for Index<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let total: usize = self.words.values().map(|i| i.count).sum();
        writeln!(f, "{} bytes, {} chars, {} words, {} distinct", self.source.len(), self.source.chars().count(), total, self.words.len())?;
        for (w, c) in self.top(5) {
            let share = c as f64 / total as f64 * 100.0;
            writeln!(f, "{w:<10}|{c:>4} |{share:>6.2}% {}", "#".repeat(c))?;
        }
        Ok(())
    }
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let last = lines.last_mut().unwrap();
        if !last.is_empty() && last.chars().count() + 1 + word.chars().count() > width {
            lines.push(word.to_owned());
        } else {
            if !last.is_empty() { last.push(' '); }
            last.push_str(word);
        }
    }
    lines
}

fn title_case(s: &str) -> String {
    s.split(' ').map(|w| {
        let mut cs = w.chars();
        match cs.next() {
            Some(c) => c.to_uppercase().collect::<String>() + cs.as_str(),
            None => String::new(),
        }
    }).collect::<Vec<_>>().join(" ")
}

fn main() {
    let index = Index::build(TEXT);
    print!("{index}");
    for (len, words) in index.by_length().iter().rev().take(4) {
        println!("{len:02}: {}", words.join(", "));
    }
    let was = &index.words["was"];
    println!("was: {:?} first at {:?}", was.lines, was.first);
    println!("{:?}", index.words.get("light"));
    for l in wrap(TEXT, 30).iter().take(6) { println!("[{l:^30}]"); }
    println!("{}", title_case("the king's jaw — élan vital"));
    let mut longest = TEXT.split(['.', '?', ';']).map(str::trim).filter(|s| !s.is_empty()).max_by_key(|s| s.len()).unwrap_or("").to_string();
    longest.retain(|c| c != ',');
    longest.replace_range(..2, "THAT");
    println!("{}...", longest.chars().take(40).collect::<String>());
    let vowels = TEXT.chars().filter(|c| "aeiouAEIOU".contains(*c)).fold([0usize; 5], |mut a, c| { a["aeiou".find(c.to_ascii_lowercase()).unwrap()] += 1; a });
    println!("{vowels:?}");
    let caesar: String = "Hello, World".bytes().map(|b| match b { b'a'..=b'z' => (b - b'a' + 13) % 26 + b'a', b'A'..=b'Z' => (b - b'A' + 13) % 26 + b'A', _ => b } as char).collect();
    println!("{caesar}");
}
