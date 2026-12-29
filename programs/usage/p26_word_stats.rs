use std::collections::HashMap;

fn tokenize_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|w| w.trim_matches('\'').to_ascii_lowercase())
        .filter(|w| !w.is_empty())
        .collect()
}

fn sentence_lengths(text: &str) -> Vec<usize> {
    text.split(['.', '!', '?'])
        .map(tokenize_words)
        .map(|ws| ws.len())
        .filter(|&n| n > 0)
        .collect()
}

fn top_k<K: Ord + Clone>(counts: &HashMap<K, usize>, k: usize) -> Vec<(K, usize)> {
    let mut items: Vec<(K, usize)> = counts.iter().map(|(k, &v)| (k.clone(), v)).collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    items.truncate(k);
    items
}

fn main() {
    let corpus = "\
Rust builds fast and reliable software. Memory safety without garbage collection makes Rust \
great for systems programming! Compilers, databases, and command-line tools benefit from \
fast execution and strong type checking. Strong type checking catches bugs early; fast \
compilers keep developers happy. Good tools make systems software reliable and fast.";

    let words = tokenize_words(corpus);
    let mut freq: HashMap<String, usize> = HashMap::new();
    for w in &words {
        *freq.entry(w.clone()).or_insert(0) += 1;
    }

    let mut bigrams: HashMap<(String, String), usize> = HashMap::new();
    for win in words.windows(2) {
        *bigrams
            .entry((win[0].clone(), win[1].clone()))
            .or_insert(0) += 1;
    }

    let unique = freq.len();
    let total = words.len();
    let ttr = unique as f64 / total as f64;
    let avg_word_len = words.iter().map(|w| w.len()).sum::<usize>() as f64 / total as f64;
    let sent_lens = sentence_lengths(corpus);

    println!("total_words={total} unique={unique} ttr={ttr:.4} avg_len={avg_word_len:.2}");
    println!("sentence_lengths={sent_lens:?}");

    println!("top words:");
    for (w, c) in top_k(&freq, 6) {
        println!("  {w}: {c}");
    }

    println!("top bigrams:");
    for ((a, b), c) in top_k(&bigrams, 5) {
        println!("  '{a} {b}': {c}");
    }

    let hapax = freq.values().filter(|&&v| v == 1).count();
    println!("hapax_legomena={hapax}");
}
