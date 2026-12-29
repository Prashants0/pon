use std::collections::BTreeMap;

const PARAGRAPH: &str = "\
Rust builds fast, reliable software without a garbage collector. \
Clear ownership rules help teams catch memory bugs early, and strong types \
guide design as code grows. When a program is small, clear code is easy to read; \
when a system grows large, clear structure and reliable tools keep every team \
moving fast. Good tests, clear names, and small functions make software easy \
to change, easy to read, and reliable over time.";

const TOP_N: usize = 12;
const MAX_BAR_WIDTH: usize = 24;

fn extract_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();

    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            current.push(ch.to_ascii_lowercase());
        } else if !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn count_words(words: &[String]) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for word in words {
        *counts.entry(word.clone()).or_insert(0) += 1;
    }

    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by(|(word_a, count_a), (word_b, count_b)| {
        count_b.cmp(count_a).then_with(|| word_a.cmp(word_b))
    });
    ranked
}

fn render_bar(count: usize, max_count: usize) -> String {
    if max_count == 0 {
        return String::new();
    }
    let scaled = (count * MAX_BAR_WIDTH + max_count / 2) / max_count;
    "#".repeat(scaled.max(1))
}

fn main() {
    let words = extract_words(PARAGRAPH);
    let ranked = count_words(&words);
    let shown = ranked.len().min(TOP_N);
    let max_count = ranked.first().map_or(0, |(_, count)| *count);

    let total_words = words.len();
    let unique_words = ranked.len();
    let max_word_len = ranked[..shown]
        .iter()
        .map(|(w, _)| w.len())
        .max()
        .unwrap_or(4);

    println!(
        "Word Frequency Report ({total_words} total words, {unique_words} unique)"
    );
    println!("Top {shown} words (ties broken alphabetically):");
    println!();

    for (rank, (word, count)) in ranked.iter().take(shown).enumerate() {
        let bar = render_bar(*count, max_count);
        println!(
            "{:>2}. {:<width$} | {:>2} | {}",
            rank + 1,
            word,
            count,
            bar,
            width = max_word_len,
        );
    }

    let repeated = ranked.iter().filter(|(_, c)| *c > 1).count();
    println!();
    println!("Words appearing more than once: {repeated}");
}
