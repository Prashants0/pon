//! A small backtracking regular expression engine that matches whole strings.

use std::iter::Peekable;
use std::str::Chars;

#[derive(Debug)]
enum Regex {
    Any,
    Literal(char),
    Class { negated: bool, ranges: Vec<(char, char)> },
    Sequence(Vec<Regex>),
    Choice(Vec<Regex>),
    Repeat { inner: Box<Regex>, min: usize, max: usize },
}

struct Parser<'a> {
    chars: Peekable<Chars<'a>>,
}

impl Parser<'_> {
    fn parse(pattern: &str) -> Result<Regex, String> {
        let mut parser = Parser { chars: pattern.chars().peekable() };
        let regex = parser.choice()?;
        match parser.chars.next() {
            None => Ok(regex),
            Some(c) => Err(format!("unexpected '{c}'")),
        }
    }

    fn choice(&mut self) -> Result<Regex, String> {
        let mut options = vec![self.sequence()?];
        while self.chars.next_if_eq(&'|').is_some() {
            options.push(self.sequence()?);
        }
        Ok(if options.len() == 1 { options.remove(0) } else { Regex::Choice(options) })
    }

    fn sequence(&mut self) -> Result<Regex, String> {
        let mut items = Vec::new();
        while self.chars.peek().is_some_and(|c| !matches!(c, '|' | ')')) {
            let mut item = self.atom()?;
            while let Some(op) = self.chars.next_if(|c| matches!(c, '*' | '+' | '?')) {
                let (min, max) = match op {
                    '*' => (0, usize::MAX),
                    '+' => (1, usize::MAX),
                    _ => (0, 1),
                };
                item = Regex::Repeat { inner: Box::new(item), min, max };
            }
            items.push(item);
        }
        Ok(Regex::Sequence(items))
    }

    fn atom(&mut self) -> Result<Regex, String> {
        match self.chars.next().ok_or("unexpected end")? {
            '.' => Ok(Regex::Any),
            '[' => self.class(),
            '(' => {
                let inner = self.choice()?;
                self.chars.next_if_eq(&')').ok_or("missing ')'")?;
                Ok(inner)
            }
            '\\' => Ok(Regex::Literal(self.chars.next().ok_or("nothing after '\\'")?)),
            c @ ('*' | '+' | '?') => Err(format!("nothing to repeat before '{c}'")),
            c => Ok(Regex::Literal(c)),
        }
    }

    fn class(&mut self) -> Result<Regex, String> {
        let negated = self.chars.next_if_eq(&'^').is_some();
        let mut ranges = Vec::new();
        loop {
            let start = match self.chars.next().ok_or("missing ']'")? {
                ']' => return Ok(Regex::Class { negated, ranges }),
                c => c,
            };
            if self.chars.next_if_eq(&'-').is_none() {
                ranges.push((start, start));
            } else if self.chars.peek() == Some(&']') {
                ranges.extend([(start, start), ('-', '-')]);
            } else {
                ranges.push((start, self.chars.next().ok_or("missing ']'")?));
            }
        }
    }
}

impl Regex {
    /// Tries to match a prefix of `text`; `rest` decides whether the remainder is acceptable.
    fn run(&self, text: &[char], rest: &mut dyn FnMut(&[char]) -> bool) -> bool {
        match self {
            Regex::Any => text.split_first().is_some_and(|(_, tail)| rest(tail)),
            Regex::Literal(want) => text.split_first().is_some_and(|(c, tail)| c == want && rest(tail)),
            Regex::Class { negated, ranges } => text.split_first().is_some_and(|(c, tail)| {
                ranges.iter().any(|(low, high)| (low..=high).contains(&c)) != *negated && rest(tail)
            }),
            Regex::Sequence(items) => run_all(items, text, rest),
            Regex::Choice(options) => options.iter().any(|option| option.run(text, rest)),
            Regex::Repeat { inner, min, max } => repeat(inner, *min, *max, text, rest),
        }
    }

    fn matches(&self, text: &str) -> bool {
        let chars: Vec<char> = text.chars().collect();
        self.run(&chars, &mut |tail| tail.is_empty())
    }
}

fn run_all(items: &[Regex], text: &[char], rest: &mut dyn FnMut(&[char]) -> bool) -> bool {
    match items.split_first() {
        None => rest(text),
        Some((first, others)) => first.run(text, &mut |tail| run_all(others, tail, rest)),
    }
}

fn repeat(inner: &Regex, min: usize, max: usize, text: &[char], rest: &mut dyn FnMut(&[char]) -> bool) -> bool {
    // A round that consumes nothing cannot help once the minimum is reached, so it is cut off.
    let greedy = max > 0
        && inner.run(text, &mut |tail| {
            (min > 0 || tail.len() < text.len()) && repeat(inner, min.saturating_sub(1), max.saturating_sub(1), tail, rest)
        });
    greedy || (min == 0 && rest(text))
}

fn main() {
    let table: [(&str, &[&str]); 10] = [
        ("h.llo", &["hello", "hallo", "hllo", "hello!"]),
        ("ab*c", &["ac", "abbbc", "abb", "bc"]),
        ("(ab)+", &["ab", "ababab", "aba", ""]),
        ("colou?r", &["color", "colour", "colouur"]),
        ("[a-z_][a-z0-9_]*", &["snake_case2", "2fast", "x", "No"]),
        ("[^aeiou]+", &["rhythm", "vowel"]),
        ("-?[0-9]+(\\.[0-9]+)?", &["-12.50", "7", "3.", ".5"]),
        ("(cat|dog)s?( and (cat|dog)s?)*", &["cats and dog", "dogs", "cat and"]),
        ("(a*)*b", &["aaaaaab", "b", "aaaa"]),
        (".*(na)+.?", &["banana", "nab", "ban"]),
    ];
    let mut total = 0;
    for (pattern, texts) in table {
        let regex = Parser::parse(pattern).expect("the table holds only valid patterns");
        let (yes, no): (Vec<&str>, Vec<&str>) = texts.iter().partition(|text| regex.matches(text));
        total += yes.len();
        println!("{pattern:<31} matches {yes:?}, not {no:?}");
    }
    println!("{total} matches in total");
    for broken in ["(ab", "*a", "[a-z", "a)"] {
        match Parser::parse(broken) {
            Ok(regex) => println!("{broken:<6} parsed as {regex:?}"),
            Err(error) => println!("{broken:<6} error: {error}"),
        }
    }
}
