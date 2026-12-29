//! Word count with a small bar chart.

use std::collections::{HashMap, HashSet};

const TEXT: &str = "\
The river ran past the old mill, and the mill had not turned for years. \
Children said the mill was haunted; the miller's daughter said it was only \
the wind. When the wind came down the valley, the wheel would creak, the \
doors would knock, and the river would answer. \"It is the wind,\" she said, \
\"and the river, and nothing else.\" But the children did not believe her, \
and at night they listened: creak, knock, creak. The old wheel turned once, \
and the river ran on.";

const STOP_WORDS: [&str; 10] = ["the", "and", "a", "it", "is", "was", "for", "at", "on", "had"];

const TOP: usize = 12;
const BAR_WIDTH: usize = 30;

/// Splits text into lowercase words. An apostrophe inside a word is kept.
fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|w| w.trim_matches('\''))
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

fn count_words(text: &str) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for word in words(text) {
        *counts.entry(word).or_insert(0) += 1;
    }
    counts
}

/// The most frequent words first; equal counts in alphabetical order.
fn ranked<'a>(
    counts: &'a HashMap<String, usize>,
    keep: impl Fn(&str) -> bool,
) -> Vec<(&'a str, usize)> {
    let mut list: Vec<(&str, usize)> = counts
        .iter()
        .map(|(word, &n)| (word.as_str(), n))
        .filter(|(word, _)| keep(word))
        .collect();
    list.sort_by(|(word_a, a), (word_b, b)| b.cmp(a).then_with(|| word_a.cmp(word_b)));
    list
}

fn print_chart(rows: &[(&str, usize)]) {
    let Some(&(_, max)) = rows.first() else {
        println!("  (no words)");
        return;
    };
    let width = rows.iter().map(|(word, _)| word.chars().count()).max().unwrap_or(0);
    for (word, n) in rows {
        let bar = "#".repeat((n * BAR_WIDTH).div_ceil(max));
        println!("  {word:<width$} {n:>3} {bar}");
    }
}

fn main() {
    let counts = count_words(TEXT);
    let total: usize = counts.values().sum();
    let once = counts.values().filter(|&&n| n == 1).count();

    println!("{total} words, {} different, {once} used only once", counts.len());

    println!("\nTop {TOP}, all words:");
    let all = ranked(&counts, |_| true);
    print_chart(&all[..TOP.min(all.len())]);

    println!("\nTop {TOP}, without common words:");
    let stop: HashSet<&str> = STOP_WORDS.into_iter().collect();
    let rest = ranked(&counts, |word| !stop.contains(word));
    print_chart(&rest[..TOP.min(rest.len())]);

    let longest = counts
        .keys()
        .max_by(|a, b| a.chars().count().cmp(&b.chars().count()).then_with(|| b.cmp(a)));
    if let Some(word) = longest {
        println!("\nLongest word: {word} ({} letters)", word.chars().count());
    }
}
