use std::collections::BTreeMap;

const STORY: &str = "At dawn the tide turned, and the boats came home.
    The first boat carried ice, the second carried fish, and the last
    carried a small brass bell. At noon the bell rang twice. The boats
    left the harbor, and the tide turned again. At dusk a child stood
    near the harbor and waited for the bell.";

fn frequencies(text: &str) -> Vec<(String, usize)> {
    let mut counts = BTreeMap::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        if !word.is_empty() {
            *counts.entry(word.to_lowercase()).or_default() += 1;
        }
    }

    let mut entries: Vec<(String, usize)> = counts.into_iter().collect();
    entries.sort_by(|(a, x), (b, y)| y.cmp(x).then_with(|| a.cmp(b)));
    entries
}

fn chart(entries: &[(String, usize)], limit: usize) {
    let Some((_, peak)) = entries.first() else {
        return;
    };
    let width = entries
        .iter()
        .take(limit)
        .map(|(word, _)| word.chars().count())
        .max()
        .unwrap_or(0);

    let scale = peak.div_ceil(20);
    println!("Each block represents up to {scale} occurrence(s).");
    for (word, count) in entries.iter().take(limit) {
        let blocks = count.div_ceil(scale);
        let bar = "█".repeat(blocks);
        println!("{word:width$}  {count:>3}  {bar}");
    }
}

fn main() {
    let entries = frequencies(STORY);
    let total: usize = entries.iter().map(|(_, count)| count).sum();
    let singletons = entries.iter().filter(|(_, count)| *count == 1).count();

    println!("{total} words, {} distinct", entries.len());
    println!("{singletons} words occur only once");
    println!("\nMost frequent words");
    let limit = 12;
    chart(&entries, limit);

    let displayed: usize = entries.iter().take(limit).map(|(_, count)| count).sum();
    if total > 0 {
        let share = 100.0 * displayed as f64 / total as f64;
        println!("Chart covers {displayed} of {total} words ({share:.1}%)");
    }
}
