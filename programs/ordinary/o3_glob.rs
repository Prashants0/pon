//! Glob patterns with `*`, `**`, `?`, character classes and braces, matched against a list of paths.
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Literal(char),
    AnyChar,
    AnyRun,
    AnyDirs,
    Class { negated: bool, ranges: Vec<(char, char)> },
}

#[derive(Debug, PartialEq, Eq)]
enum GlobError {
    UnclosedClass(usize),
    UnclosedBrace(usize),
    EmptyClass(usize),
    TrailingEscape,
}

impl fmt::Display for GlobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GlobError::UnclosedClass(at) => write!(f, "class opened at {at} is never closed"),
            GlobError::UnclosedBrace(at) => write!(f, "brace opened at {at} is never closed"),
            GlobError::EmptyClass(at) => write!(f, "class at {at} is empty"),
            GlobError::TrailingEscape => f.write_str("pattern ends with a backslash"),
        }
    }
}

impl std::error::Error for GlobError {}

#[derive(Debug, Clone)]
struct Glob {
    source: String,
    alternatives: Vec<Vec<Token>>,
}

/// Expands `a{b,c}d` into `abd` and `acd`; nested braces are allowed.
fn expand_braces(pattern: &str) -> Result<Vec<String>, GlobError> {
    let chars: Vec<char> = pattern.chars().collect();
    let Some(open) = chars.iter().position(|&c| c == '{') else {
        return Ok(vec![pattern.to_string()]);
    };
    let mut depth = 0;
    let mut close = None;
    let mut commas = Vec::new();
    for (i, &c) in chars.iter().enumerate().skip(open) {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(i);
                    break;
                }
            }
            ',' if depth == 1 => commas.push(i),
            _ => {}
        }
    }
    let close = close.ok_or(GlobError::UnclosedBrace(open))?;
    let prefix: String = chars[..open].iter().collect();
    let suffix: String = chars[close + 1..].iter().collect();
    let mut bounds = vec![open];
    bounds.extend(commas);
    bounds.push(close);
    let mut out = Vec::new();
    for pair in bounds.windows(2) {
        let middle: String = chars[pair[0] + 1..pair[1]].iter().collect();
        for expanded in expand_braces(&format!("{prefix}{middle}{suffix}"))? {
            if !out.contains(&expanded) {
                out.push(expanded);
            }
        }
    }
    Ok(out)
}

fn tokenize(pattern: &str) -> Result<Vec<Token>, GlobError> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut tokens = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\\' => {
                i += 1;
                let c = *chars.get(i).ok_or(GlobError::TrailingEscape)?;
                tokens.push(Token::Literal(c));
            }
            '?' => tokens.push(Token::AnyChar),
            '*' => {
                if chars.get(i + 1) == Some(&'*') {
                    i += 1;
                    if chars.get(i + 1) == Some(&'/') {
                        i += 1;
                    }
                    tokens.push(Token::AnyDirs);
                } else if tokens.last() != Some(&Token::AnyRun) {
                    tokens.push(Token::AnyRun);
                }
            }
            '[' => {
                let start = i;
                i += 1;
                let negated = matches!(chars.get(i), Some('!') | Some('^'));
                if negated {
                    i += 1;
                }
                let mut ranges = Vec::new();
                loop {
                    let c = *chars.get(i).ok_or(GlobError::UnclosedClass(start))?;
                    if c == ']' {
                        break;
                    }
                    if chars.get(i + 1) == Some(&'-') && chars.get(i + 2).is_some_and(|&e| e != ']') {
                        ranges.push((c, chars[i + 2]));
                        i += 3;
                    } else {
                        ranges.push((c, c));
                        i += 1;
                    }
                }
                if ranges.is_empty() {
                    return Err(GlobError::EmptyClass(start));
                }
                tokens.push(Token::Class { negated, ranges });
            }
            c => tokens.push(Token::Literal(c)),
        }
        i += 1;
    }
    Ok(tokens)
}

fn matches_from(tokens: &[Token], text: &[char]) -> bool {
    match tokens {
        [] => text.is_empty(),
        [Token::AnyDirs, rest @ ..] => {
            if matches_from(rest, text) {
                return true;
            }
            (0..text.len()).filter(|&i| text[i] == '/').any(|i| matches_from(rest, &text[i + 1..]))
                || rest.is_empty()
        }
        [Token::AnyRun, rest @ ..] => {
            let limit = text.iter().position(|&c| c == '/').unwrap_or(text.len());
            (0..=limit).rev().any(|n| matches_from(rest, &text[n..]))
        }
        [first, rest @ ..] => {
            let Some((&c, tail)) = text.split_first() else { return false };
            let ok = match first {
                Token::Literal(l) => *l == c,
                Token::AnyChar => c != '/',
                Token::Class { negated, ranges } => {
                    c != '/' && ranges.iter().any(|&(lo, hi)| (lo..=hi).contains(&c)) != *negated
                }
                Token::AnyRun | Token::AnyDirs => unreachable!(),
            };
            ok && matches_from(rest, tail)
        }
    }
}

impl Glob {
    fn new(source: &str) -> Result<Glob, GlobError> {
        let alternatives = expand_braces(source)?
            .iter()
            .map(|p| tokenize(p))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Glob { source: source.to_owned(), alternatives })
    }

    fn is_match(&self, path: &str) -> bool {
        let text: Vec<char> = path.chars().collect();
        self.alternatives.iter().any(|tokens| matches_from(tokens, &text))
    }

    /// The longest leading part of the pattern without any wildcard.
    fn literal_prefix(&self) -> String {
        let mut prefixes = self.alternatives.iter().map(|tokens| {
            tokens
                .iter()
                .map_while(|t| if let Token::Literal(c) = t { Some(*c) } else { None })
                .collect::<String>()
        });
        let first = prefixes.next().unwrap_or_default();
        prefixes.fold(first, |acc, p| {
            acc.chars().zip(p.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a).collect()
        })
    }
}

impl fmt::Display for Glob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({} alternative{})", self.source, self.alternatives.len(), if self.alternatives.len() == 1 { "" } else { "s" })
    }
}

const PATHS: &[&str] = &[
    "Cargo.toml",
    "README.md",
    "src/main.rs",
    "src/lib.rs",
    "src/parse/mod.rs",
    "src/parse/expr.rs",
    "src/parse/tests/data1.txt",
    "src/parse/tests/data2.txt",
    "src/parse/tests/dataX.txt",
    "docs/guide.md",
    "docs/img/logo.png",
    "docs/img/photo.jpeg",
    "target/debug/build.log",
    "notes [draft].md",
];

fn main() {
    let patterns = [
        "*.md",
        "**/*.rs",
        "src/*.rs",
        "src/**/data[0-9].txt",
        "src/**/data[!0-9].txt",
        "docs/**",
        "**/*.{png,jpeg,gif}",
        "{src,docs}/*/*.{rs,png}",
        "s?c/l*b.rs",
        "notes \\[draft\\].md",
        "*",
        "**/{mod,lib}.rs",
    ];
    let mut hits: BTreeMap<&str, usize> = BTreeMap::new();
    for source in patterns {
        let glob = match Glob::new(source) {
            Ok(g) => g,
            Err(e) => {
                println!("{source}: error: {e}");
                continue;
            }
        };
        let matched: Vec<&str> = PATHS.iter().copied().filter(|p| glob.is_match(p)).collect();
        println!("{glob} prefix={:?}", glob.literal_prefix());
        for path in &matched {
            *hits.entry(path).or_default() += 1;
            println!("    {path}");
        }
        if matched.is_empty() {
            println!("    (nothing)");
        }
    }
    println!("-- how often each path was matched");
    let width = hits.keys().map(|k| k.len()).max().unwrap_or(0);
    for (path, count) in &hits {
        println!("{path:<width$} {}", "#".repeat(*count));
    }
    let never: Vec<_> = PATHS.iter().filter(|p| !hits.contains_key(**p)).collect();
    println!("never matched: {never:?}");
    println!("-- bad patterns");
    for bad in ["src/[abc", "x{a,b", "[]", "tail\\", "ok{a,{b,c}}"] {
        match Glob::new(bad) {
            Ok(g) => println!("{bad}: fine, {:?}", g.alternatives.len()),
            Err(e) => println!("{bad}: {e} / {e:?}"),
        }
    }
    assert_eq!(Glob::new("[]").unwrap_err(), GlobError::UnclosedClass(0));
}
