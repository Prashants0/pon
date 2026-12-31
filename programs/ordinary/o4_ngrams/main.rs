// Word statistics of a text in several files: tokens that borrow from the text, counts of n-grams, a tiny text generator.
mod stats;
mod text;

use stats::{Counter, Ranked, markov::Chain};
use text::{Token, sentences, tokens};

const SAMPLE: &str = "The cat sat on the mat. The dog sat on the log! Did the cat see the dog? \
The dog saw the cat, and the cat saw the dog. It's 9 o'clock: the cat's dinner-time; the dog's too.\n\n\
Über-clever cats don't sit on café mats... The dog sat. The end.";

fn main() {
    let all: Vec<Token<'_>> = tokens(SAMPLE).collect();
    println!("{} tokens; first {:?}", all.len(), &all[..8]);
    let words: Vec<&str> = all.iter().filter_map(Token::word).collect();
    let numbers: Vec<u64> = all.iter().filter_map(|t| if let Token::Number(n) = t { Some(*n) } else { None }).collect();
    println!("{} words, numbers {numbers:?}, marks {:?}", words.len(), all.iter().filter_map(|t| match t {
        Token::Mark(c) => Some(*c),
        _ => None,
    }).collect::<String>());

    let lower: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let singles: Counter<&str> = lower.iter().map(String::as_str).collect();
    println!("{} different words of {}; most common:", singles.len(), singles.total());
    for Ranked { rank, item, count, share } in singles.top(6) {
        println!("  {rank}. {item:<6} {count:>2} {:>5.1}% {}", share * 100.0, "#".repeat(count));
    }
    let once: Vec<&&str> = singles.with_count(1).collect();
    println!("only once: {once:?}");

    let pairs: Counter<(&str, &str)> = lower.windows(2).map(|w| (w[0].as_str(), w[1].as_str())).collect();
    println!("pairs: {:?}", pairs.top(5).iter().map(|r| (r.item, r.count)).collect::<Vec<_>>());
    let triples: Counter<[&str; 3]> = lower.windows(3).map(|w| [w[0].as_str(), w[1].as_str(), w[2].as_str()]).collect();
    println!("triples: {:?}", triples.top(3).iter().map(|r| (r.item.join(" "), r.count)).collect::<Vec<_>>());
    let letters: Counter<char> = SAMPLE.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase).collect();
    println!("letters: {}", letters.top(8).iter().map(|r| format!("{}={}", r.item, r.count)).collect::<Vec<_>>().join(" "));
    let lengths: Counter<usize> = words.iter().map(|w| w.chars().count()).collect();
    let mut by_length: Vec<(usize, usize)> = lengths.iter().map(|(k, v)| (*k, v)).collect();
    by_length.sort();
    println!("lengths: {by_length:?}, mean {:.3}", by_length.iter().map(|(l, n)| l * n).sum::<usize>() as f64 / lengths.total() as f64);

    for (i, sentence) in sentences(SAMPLE).enumerate() {
        let count = tokens(sentence).filter(|t| t.word().is_some()).count();
        println!("sentence {}: {count} words, {:?}", i + 1, if sentence.len() > 34 { &sentence[..34] } else { sentence });
    }

    let chain = Chain::learn(lower.iter().map(String::as_str));
    println!("after `the`: {:?}", chain.after("the"));
    println!("after `sat`: {:?}, after `zebra`: {:?}", chain.after("sat"), chain.after("zebra"));
    for seed in [1, 2, 3] {
        println!("seed {seed}: {}", chain.babble("the", 12, seed).join(" "));
    }
    println!("{:?}", chain.babble("end", 5, 9));
    let merged = singles.clone() + pairs.iter().map(|((a, _), n)| (*a, n)).collect();
    println!("merged the: {} cat: {} total {}", merged.get(&"the"), merged.get(&"cat"), merged.total());
    let empty: Counter<&str> = tokens("... !!! 42").filter_map(|t| t.word()).collect();
    println!("{} {} {:?}", empty.len(), empty.total(), empty.top(3).len());
}
