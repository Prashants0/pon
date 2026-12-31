//! A small regular expression engine: parser to a syntax tree, compiled to a
//! Thompson NFA and run with a set of threads (no backtracking).
use std::collections::HashSet;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
enum Ast {
    Empty,
    Char(char),
    Any,
    Set(Vec<(char, char)>, bool),
    Concat(Vec<Ast>),
    Alt(Box<Ast>, Box<Ast>),
    Repeat { inner: Box<Ast>, min: u32, max: Option<u32> },
    Group(Box<Ast>),
    Start,
    End,
}

#[derive(Debug)]
struct ParseError {
    pos: usize,
    msg: &'static str,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "regex error at {}: {}", self.pos, self.msg)
    }
}

struct Parser<'a> {
    chars: std::iter::Peekable<std::str::CharIndices<'a>>,
    len: usize,
}

type PResult<T> = Result<T, ParseError>;

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Parser { chars: src.char_indices().peekable(), len: src.len() }
    }

    fn pos(&mut self) -> usize {
        self.chars.peek().map_or(self.len, |&(i, _)| i)
    }

    fn err<T>(&mut self, msg: &'static str) -> PResult<T> {
        Err(ParseError { pos: self.pos(), msg })
    }

    fn peek(&mut self) -> Option<char> {
        self.chars.peek().map(|&(_, c)| c)
    }

    fn eat(&mut self, want: char) -> bool {
        self.chars.next_if(|&(_, c)| c == want).is_some()
    }

    fn alternation(&mut self) -> PResult<Ast> {
        let left = self.concat()?;
        if self.eat('|') {
            let right = self.alternation()?;
            Ok(Ast::Alt(Box::new(left), Box::new(right)))
        } else {
            Ok(left)
        }
    }

    fn concat(&mut self) -> PResult<Ast> {
        let mut items = vec![];
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            let atom = self.atom()?;
            items.push(self.postfix(atom)?);
        }
        Ok(match items.len() {
            0 => Ast::Empty,
            1 => items.pop().unwrap(),
            _ => Ast::Concat(items),
        })
    }

    fn number(&mut self) -> Option<u32> {
        let mut n: Option<u32> = None;
        while let Some(d) = self.peek().and_then(|c| c.to_digit(10)) {
            self.chars.next();
            n = Some(n.unwrap_or(0) * 10 + d);
        }
        n
    }

    fn postfix(&mut self, mut atom: Ast) -> PResult<Ast> {
        loop {
            let (min, max) = match self.peek() {
                Some('*') => (0, None),
                Some('+') => (1, None),
                Some('?') => (0, Some(1)),
                Some('{') => {
                    self.chars.next();
                    let Some(min) = self.number() else { return self.err("expected a number") };
                    let max = if self.eat(',') { self.number() } else { Some(min) };
                    if self.peek() != Some('}') {
                        return self.err("expected `}`");
                    }
                    if max.is_some_and(|m| m < min) {
                        return self.err("bad repeat range");
                    }
                    (min, max)
                }
                _ => return Ok(atom),
            };
            self.chars.next();
            if matches!(atom, Ast::Start | Ast::End) {
                return self.err("nothing to repeat");
            }
            atom = Ast::Repeat { inner: Box::new(atom), min, max };
        }
    }

    fn atom(&mut self) -> PResult<Ast> {
        let Some((_, c)) = self.chars.next() else { return self.err("unexpected end") };
        Ok(match c {
            '.' => Ast::Any,
            '^' => Ast::Start,
            '$' => Ast::End,
            '(' => {
                let inner = self.alternation()?;
                if !self.eat(')') {
                    return self.err("missing `)`");
                }
                Ast::Group(Box::new(inner))
            }
            '[' => {
                let negated = self.eat('^');
                let mut ranges = Vec::new();
                loop {
                    let Some((_, lo)) = self.chars.next() else { return self.err("missing `]`") };
                    if lo == ']' && !ranges.is_empty() {
                        break;
                    }
                    if self.peek() == Some('-') {
                        self.chars.next();
                        match self.chars.next() {
                            Some((_, ']')) => {
                                ranges.push((lo, lo));
                                ranges.push(('-', '-'));
                                break;
                            }
                            Some((_, hi)) if hi >= lo => ranges.push((lo, hi)),
                            _ => return self.err("bad range in class"),
                        }
                    } else {
                        ranges.push((lo, lo));
                    }
                }
                Ast::Set(ranges, negated)
            }
            '\\' => match self.chars.next() {
                Some((_, 'd')) => Ast::Set(vec![('0', '9')], false),
                Some((_, 'w')) => Ast::Set(vec![('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_')], false),
                Some((_, 's')) => Ast::Set(vec![(' ', ' '), ('\t', '\t'), ('\n', '\n')], false),
                Some((_, 'D')) => Ast::Set(vec![('0', '9')], true),
                Some((_, other)) => Ast::Char(other),
                None => return self.err("pattern ends with `\\`"),
            },
            '*' | '+' | '?' => return self.err("nothing to repeat"),
            other => Ast::Char(other),
        })
    }
}

#[derive(Debug, Clone)]
enum Inst {
    Char(char),
    Any,
    Set(Vec<(char, char)>, bool),
    Split(usize, usize),
    Jump(usize),
    AssertStart,
    AssertEnd,
    Match,
}

#[derive(Default)]
struct Compiler {
    prog: Vec<Inst>,
}

impl Compiler {
    fn emit(&mut self, inst: Inst) -> usize {
        self.prog.push(inst);
        self.prog.len() - 1
    }

    fn compile(&mut self, ast: &Ast) {
        match ast {
            Ast::Empty => {}
            Ast::Char(c) => { self.emit(Inst::Char(*c)); }
            Ast::Any => { self.emit(Inst::Any); }
            Ast::Set(ranges, neg) => { self.emit(Inst::Set(ranges.clone(), *neg)); }
            Ast::Start => { self.emit(Inst::AssertStart); }
            Ast::End => { self.emit(Inst::AssertEnd); }
            Ast::Group(inner) => self.compile(inner),
            Ast::Concat(items) => items.iter().for_each(|item| self.compile(item)),
            Ast::Alt(a, b) => {
                let split = self.emit(Inst::Split(0, 0));
                self.compile(a);
                let jump = self.emit(Inst::Jump(0));
                let second = self.prog.len();
                self.compile(b);
                self.prog[split] = Inst::Split(split + 1, second);
                self.prog[jump] = Inst::Jump(self.prog.len());
            }
            Ast::Repeat { inner, min, max } => {
                for _ in 0..*min {
                    self.compile(inner);
                }
                match max {
                    None => {
                        let split = self.emit(Inst::Split(0, 0));
                        self.compile(inner);
                        self.emit(Inst::Jump(split));
                        self.prog[split] = Inst::Split(split + 1, self.prog.len());
                    }
                    Some(max) => {
                        let mut splits = vec![];
                        for _ in *min..*max {
                            splits.push(self.emit(Inst::Split(0, 0)));
                            self.compile(inner);
                        }
                        let end = self.prog.len();
                        for s in splits {
                            self.prog[s] = Inst::Split(s + 1, end);
                        }
                    }
                }
            }
        }
    }
}

pub struct Regex {
    prog: Vec<Inst>,
    source: String,
}

impl Regex {
    pub fn new(source: &str) -> Result<Regex, ParseError> {
        let mut parser = Parser::new(source);
        let ast = parser.alternation()?;
        if parser.peek().is_some() {
            return parser.err("unmatched `)`");
        }
        let mut compiler = Compiler::default();
        compiler.compile(&ast);
        compiler.emit(Inst::Match);
        Ok(Regex { prog: compiler.prog, source: source.to_string() })
    }

    fn add_thread(&self, list: &mut Vec<usize>, seen: &mut HashSet<usize>, pc: usize, at_start: bool, at_end: bool) {
        if !seen.insert(pc) {
            return;
        }
        match &self.prog[pc] {
            Inst::Jump(to) => self.add_thread(list, seen, *to, at_start, at_end),
            Inst::Split(a, b) => {
                self.add_thread(list, seen, *a, at_start, at_end);
                self.add_thread(list, seen, *b, at_start, at_end);
            }
            Inst::AssertStart => {
                if at_start {
                    self.add_thread(list, seen, pc + 1, at_start, at_end);
                }
            }
            Inst::AssertEnd => {
                if at_end {
                    self.add_thread(list, seen, pc + 1, at_start, at_end);
                }
            }
            _ => list.push(pc),
        }
    }

    /// Length in chars of the longest match that starts exactly at `text[0]`.
    fn match_at(&self, text: &[char], offset: usize, total: usize) -> Option<usize> {
        let mut current = Vec::new();
        let mut seen = HashSet::new();
        self.add_thread(&mut current, &mut seen, 0, offset == 0, offset == total);
        let mut best = None;
        let mut i = 0;
        loop {
            if current.iter().any(|&pc| matches!(self.prog[pc], Inst::Match)) {
                best = Some(i);
            }
            let Some(&c) = text.get(i) else { break };
            let mut next = Vec::new();
            seen.clear();
            for &pc in &current {
                let ok = match &self.prog[pc] {
                    Inst::Char(want) => *want == c,
                    Inst::Any => c != '\n',
                    Inst::Set(ranges, neg) => ranges.iter().any(|&(lo, hi)| lo <= c && c <= hi) ^ neg,
                    _ => false,
                };
                if ok {
                    self.add_thread(&mut next, &mut seen, pc + 1, false, offset + i + 1 == total);
                }
            }
            if next.is_empty() {
                break;
            }
            current = next;
            i += 1;
        }
        best
    }

    pub fn find(&self, text: &str) -> Option<(usize, String)> {
        let chars: Vec<char> = text.chars().collect();
        (0..=chars.len()).find_map(|start| {
            self.match_at(&chars[start..], start, chars.len())
                .map(|len| (start, chars[start..start + len].iter().collect()))
        })
    }

    pub fn find_all(&self, text: &str) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        let mut out = vec![];
        let mut start = 0;
        while start <= chars.len() {
            match self.match_at(&chars[start..], start, chars.len()) {
                Some(len) if len > 0 => {
                    out.push(chars[start..start + len].iter().collect());
                    start += len;
                }
                _ => start += 1,
            }
        }
        out
    }

    pub fn is_match(&self, text: &str) -> bool {
        self.find(text).is_some()
    }
}

fn main() {
    let cases: &[(&str, &[&str])] = &[
        ("a+b", &["aaab", "b", "xxabyy", "ba"]),
        ("^(cat|dog)s?$", &["cat", "dogs", "cats!", "hotdog"]),
        ("\\d{3}-\\d{4}", &["call 555-1234 now", "55-12345", "1234567"]),
        ("[a-c]x{2,3}[^0-9]", &["axx!", "bxxxxz", "cxx9", "dxxy"]),
        ("colou?r", &["color", "colour", "colouur"]),
        ("(ab)*c", &["c", "ababc", "abac"]),
        ("^$", &["", "x"]),
        ("h.llo\\.", &["hello.", "hallo!", "h\nllo."]),
        ("[-a]+|\\w+@\\w+", &["--a-", "me@example", "@"]),
    ];
    for (pattern, inputs) in cases {
        let re = Regex::new(pattern).expect("pattern is valid");
        println!("/{}/ ({} instructions)", re.source, re.prog.len());
        for input in inputs.iter() {
            match re.find(input) {
                Some((at, text)) => println!("  {input:?}: match {text:?} at {at}"),
                None => println!("  {input:?}: no match"),
            }
        }
    }
    let words = Regex::new("[A-Za-z]+").unwrap();
    let numbers = Regex::new("-?\\d+(\\.\\d+)?").unwrap();
    let text = "Order 66: 3 crates at 12.50 each, -4 returned (total 33.5)";
    println!("words: {:?}", words.find_all(text));
    println!("numbers: {:?}", numbers.find_all(text));
    let total: f64 = numbers.find_all(text).iter().filter_map(|n| n.parse::<f64>().ok()).sum();
    println!("sum of numbers: {total:.2}");
    println!("is_match: {}", [words.is_match("123"), words.is_match("1a3")].map(|b| b.to_string()).join(","));
    for bad in ["a(b", "*a", "a{3,1}", "[z-a]", "ab)", "x{", "\\"] {
        match Regex::new(bad) {
            Ok(_) => println!("{bad}: accepted"),
            Err(e) => println!("{bad}: {e}"),
        }
    }
}
