//! A backtracking-free regular expression engine: parser, NFA (Pike VM) with captures, and a lazy DFA.

use std::collections::{BTreeSet, HashMap};
use std::fmt;

// --- character classes ------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Class {
    ranges: Vec<(char, char)>,
    negated: bool,
}

impl Class {
    fn single(c: char) -> Class {
        Class { ranges: vec![(c, c)], negated: false }
    }

    fn any() -> Class {
        Class { ranges: vec![('\n', '\n')], negated: true }
    }

    fn escape(c: char) -> Option<Class> {
        let (ranges, negated): (&[(char, char)], bool) = match c {
            'd' => (&[('0', '9')], false),
            'D' => (&[('0', '9')], true),
            'w' => (&[('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')], false),
            'W' => (&[('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')], true),
            's' => (&[('\t', '\r'), (' ', ' ')], false),
            'S' => (&[('\t', '\r'), (' ', ' ')], true),
            _ => return None,
        };
        Some(Class { ranges: ranges.to_vec(), negated })
    }

    fn normalize(&mut self) {
        self.ranges.sort_unstable();
        let mut merged: Vec<(char, char)> = Vec::with_capacity(self.ranges.len());
        for &(lo, hi) in &self.ranges {
            match merged.last_mut() {
                Some((_, end)) if lo as u32 <= *end as u32 + 1 => *end = (*end).max(hi),
                _ => merged.push((lo, hi)),
            }
        }
        self.ranges = merged;
    }

    fn contains(&self, c: char) -> bool {
        let inside = match self.ranges.len() {
            0..=4 => self.ranges.iter().any(|&(lo, hi)| (lo..=hi).contains(&c)),
            _ => self
                .ranges
                .binary_search_by(|&(lo, hi)| {
                    if hi < c {
                        std::cmp::Ordering::Less
                    } else if lo > c {
                        std::cmp::Ordering::Greater
                    } else {
                        std::cmp::Ordering::Equal
                    }
                })
                .is_ok(),
        };
        inside != self.negated
    }
}

impl fmt::Display for Class {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}", if self.negated { "^" } else { "" })?;
        for (lo, hi) in &self.ranges {
            if lo == hi {
                write!(f, "{lo}")?;
            } else {
                write!(f, "{lo}-{hi}")?;
            }
        }
        write!(f, "]")
    }
}

// --- syntax -----------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Ast {
    Empty,
    Class(Class),
    Start,
    End,
    WordEdge(bool),
    Concat(Vec<Ast>),
    Alternate(Vec<Ast>),
    Repeat { node: Box<Ast>, min: u32, max: Option<u32>, greedy: bool },
    Group { node: Box<Ast>, index: Option<usize>, name: Option<String> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    UnclosedGroup,
    UnclosedClass,
    NothingToRepeat,
    BadRange,
    BadRepeat,
    BadEscape,
    UnmatchedParen,
    TooLarge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexError {
    pub kind: ErrorKind,
    pub at: usize,
}

impl fmt::Display for RegexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self.kind {
            ErrorKind::UnclosedGroup => "missing ')'",
            ErrorKind::UnclosedClass => "missing ']'",
            ErrorKind::NothingToRepeat => "nothing to repeat",
            ErrorKind::BadRange => "invalid range",
            ErrorKind::BadRepeat => "invalid repetition",
            ErrorKind::BadEscape => "unknown escape",
            ErrorKind::UnmatchedParen => "unmatched ')'",
            ErrorKind::TooLarge => "expression too large",
        };
        write!(f, "{text} at {}", self.at)
    }
}

impl std::error::Error for RegexError {}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    groups: Vec<Option<String>>,
}

type Parsed<T> = Result<T, RegexError>;

impl Parser {
    fn new(pattern: &str) -> Self {
        Parser { chars: pattern.chars().collect(), pos: 0, groups: vec![None] }
    }

    fn fail<T>(&self, kind: ErrorKind) -> Parsed<T> {
        Err(RegexError { kind, at: self.pos })
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse(mut self) -> Parsed<(Ast, Vec<Option<String>>)> {
        let ast = self.alternation()?;
        if self.pos < self.chars.len() {
            return self.fail(ErrorKind::UnmatchedParen);
        }
        Ok((ast, self.groups))
    }

    fn alternation(&mut self) -> Parsed<Ast> {
        let mut options = vec![self.sequence()?];
        while self.eat('|') {
            options.push(self.sequence()?);
        }
        Ok(if options.len() == 1 { options.remove(0) } else { Ast::Alternate(options) })
    }

    fn sequence(&mut self) -> Parsed<Ast> {
        let mut items = Vec::new();
        while let Some(c) = self.peek() {
            if matches!(c, '|' | ')') {
                break;
            }
            let atom = self.atom()?;
            items.push(self.repetition(atom)?);
        }
        Ok(match items.len() {
            0 => Ast::Empty,
            1 => items.swap_remove(0),
            _ => Ast::Concat(items),
        })
    }

    fn atom(&mut self) -> Parsed<Ast> {
        let c = self.chars[self.pos];
        match c {
            '(' => self.group(),
            '[' => self.class().map(Ast::Class),
            '*' | '+' | '?' => self.fail(ErrorKind::NothingToRepeat),
            '.' => {
                self.pos += 1;
                Ok(Ast::Class(Class::any()))
            }
            '^' => {
                self.pos += 1;
                Ok(Ast::Start)
            }
            '$' => {
                self.pos += 1;
                Ok(Ast::End)
            }
            '\\' => {
                self.pos += 1;
                match self.peek() {
                    Some(b @ ('b' | 'B')) => {
                        self.pos += 1;
                        Ok(Ast::WordEdge(b == 'b'))
                    }
                    _ => self.escaped().map(Ast::Class),
                }
            }
            _ => {
                self.pos += 1;
                Ok(Ast::Class(Class::single(c)))
            }
        }
    }

    fn escaped(&mut self) -> Parsed<Class> {
        let Some(c) = self.peek() else { return self.fail(ErrorKind::BadEscape) };
        let class = match c {
            'n' => Class::single('\n'),
            't' => Class::single('\t'),
            'r' => Class::single('\r'),
            c if !c.is_alphanumeric() => Class::single(c),
            c => match Class::escape(c) {
                Some(class) => class,
                None => return self.fail(ErrorKind::BadEscape),
            },
        };
        self.pos += 1;
        Ok(class)
    }

    fn group(&mut self) -> Parsed<Ast> {
        let open = self.pos;
        self.pos += 1;
        let (index, name) = if self.eat('?') {
            if self.eat(':') {
                (None, None)
            } else {
                self.eat('P');
                if !self.eat('<') {
                    return self.fail(ErrorKind::BadEscape);
                }
                let name: String = self.chars[self.pos..].iter().take_while(|c| c.is_alphanumeric()).collect();
                self.pos += name.chars().count();
                if name.is_empty() || !self.eat('>') {
                    return self.fail(ErrorKind::BadEscape);
                }
                self.groups.push(Some(name.clone()));
                (Some(self.groups.len() - 1), Some(name))
            }
        } else {
            self.groups.push(None);
            (Some(self.groups.len() - 1), None)
        };
        let node = Box::new(self.alternation()?);
        if !self.eat(')') {
            return Err(RegexError { kind: ErrorKind::UnclosedGroup, at: open });
        }
        Ok(Ast::Group { node, index, name })
    }

    fn class(&mut self) -> Parsed<Class> {
        let open = self.pos;
        let unclosed = RegexError { kind: ErrorKind::UnclosedClass, at: open };
        self.pos += 1;
        let mut class = Class { negated: self.eat('^'), ..Class::default() };
        let mut first = true;
        loop {
            let c = self.peek().ok_or_else(|| unclosed.clone())?;
            if c == ']' && !first {
                self.pos += 1;
                break;
            }
            first = false;
            self.pos += 1;
            let lo = if c == '\\' {
                let set = self.escaped()?;
                match set.ranges[..] {
                    [(a, b)] if a == b && !set.negated => a,
                    _ if set.negated => return self.fail(ErrorKind::BadEscape),
                    _ => {
                        class.ranges.extend(set.ranges);
                        continue;
                    }
                }
            } else {
                c
            };
            let is_range = self.peek() == Some('-') && self.chars.get(self.pos + 1).is_some_and(|c| *c != ']');
            let hi = if is_range {
                self.pos += 1;
                let hi = self.chars[self.pos];
                if hi < lo {
                    return self.fail(ErrorKind::BadRange);
                }
                self.pos += 1;
                hi
            } else {
                lo
            };
            class.ranges.push((lo, hi));
        }
        class.normalize();
        Ok(class)
    }

    fn number(&mut self) -> Option<u32> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        self.chars[start..self.pos].iter().collect::<String>().parse().ok()
    }

    fn repetition(&mut self, mut node: Ast) -> Parsed<Ast> {
        loop {
            let (min, max) = match self.peek() {
                Some('*') => (0, None),
                Some('+') => (1, None),
                Some('?') => (0, Some(1)),
                Some('{') => {
                    self.pos += 1;
                    let min = self.number();
                    let max = if self.eat(',') { self.number() } else { min };
                    let Some(min) = min.filter(|m| max.is_none_or(|x| *m <= x) && *m <= 1000) else {
                        return self.fail(ErrorKind::BadRepeat);
                    };
                    if self.peek() != Some('}') {
                        return self.fail(ErrorKind::BadRepeat);
                    }
                    (min, max)
                }
                _ => return Ok(node),
            };
            self.pos += 1;
            let greedy = !self.eat('?');
            node = Ast::Repeat { node: Box::new(node), min, max, greedy };
        }
    }
}

// --- program ----------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Inst {
    Match,
    Class(usize),
    Split(usize, usize),
    Jump(usize),
    Save(usize),
    Assert(Assertion),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Assertion {
    Start,
    End,
    Edge,
    NoEdge,
}

struct Compiler {
    prog: Vec<Inst>,
    classes: Vec<Class>,
}

impl Compiler {
    const LIMIT: usize = 20_000;

    fn emit(&mut self, inst: Inst) -> Result<usize, RegexError> {
        if self.prog.len() >= Self::LIMIT {
            return Err(RegexError { kind: ErrorKind::TooLarge, at: 0 });
        }
        self.prog.push(inst);
        Ok(self.prog.len() - 1)
    }

    fn split(&mut self, at: usize, body: usize, exit: usize, greedy: bool) {
        self.prog[at] = if greedy { Inst::Split(body, exit) } else { Inst::Split(exit, body) };
    }

    fn compile(&mut self, ast: &Ast) -> Result<(), RegexError> {
        match ast {
            Ast::Empty => {}
            Ast::Class(c) => {
                let id = self.classes.iter().position(|k| k == c).unwrap_or_else(|| {
                    self.classes.push(c.clone());
                    self.classes.len() - 1
                });
                self.emit(Inst::Class(id))?;
            }
            Ast::Start => drop(self.emit(Inst::Assert(Assertion::Start))?),
            Ast::End => drop(self.emit(Inst::Assert(Assertion::End))?),
            Ast::WordEdge(yes) => {
                let a = if *yes { Assertion::Edge } else { Assertion::NoEdge };
                self.emit(Inst::Assert(a))?;
            }
            Ast::Concat(items) => items.iter().try_for_each(|i| self.compile(i))?,
            Ast::Alternate(options) => {
                let mut jumps = Vec::new();
                for (i, o) in options.iter().enumerate() {
                    if i + 1 == options.len() {
                        self.compile(o)?;
                        break;
                    }
                    let split = self.emit(Inst::Match)?;
                    self.compile(o)?;
                    jumps.push(self.emit(Inst::Jump(0))?);
                    let next = self.prog.len();
                    self.split(split, split + 1, next, true);
                }
                let end = self.prog.len();
                for j in jumps {
                    self.prog[j] = Inst::Jump(end);
                }
            }
            Ast::Group { node, index: Some(i), .. } => {
                self.emit(Inst::Save(2 * i))?;
                self.compile(node)?;
                self.emit(Inst::Save(2 * i + 1))?;
            }
            Ast::Group { node, index: None, .. } => self.compile(node)?,
            Ast::Repeat { node, min, max, greedy } => {
                for _ in 0..*min {
                    self.compile(node)?;
                }
                match max {
                    None => {
                        let split = self.emit(Inst::Match)?;
                        self.compile(node)?;
                        self.emit(Inst::Jump(split))?;
                        let exit = self.prog.len();
                        self.split(split, split + 1, exit, *greedy);
                    }
                    Some(max) => {
                        let mut splits = vec![];
                        for _ in *min..*max {
                            splits.push(self.emit(Inst::Match)?);
                            self.compile(node)?;
                        }
                        let exit = self.prog.len();
                        for s in splits {
                            self.split(s, s + 1, exit, *greedy);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

// --- matching ---------------------------------------------------------------

/// Set of program positions that keeps its order; clearing is O(1).
struct SparseSet {
    dense: Vec<usize>,
    sparse: Vec<usize>,
}

impl SparseSet {
    fn new(n: usize) -> Self {
        SparseSet { dense: Vec::with_capacity(n), sparse: vec![0; n] }
    }

    fn insert(&mut self, x: usize) -> bool {
        if self.dense.get(self.sparse[x]) == Some(&x) {
            return false;
        }
        self.sparse[x] = self.dense.len();
        self.dense.push(x);
        true
    }

    fn clear(&mut self) {
        self.dense.clear();
    }
}

type Slots = Vec<Option<usize>>;

pub struct Regex {
    prog: Vec<Inst>,
    classes: Vec<Class>,
    groups: Vec<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match<'t> {
    text: &'t str,
    slots: Slots,
}

impl<'t> Match<'t> {
    pub fn start(&self) -> usize {
        self.slots[0].unwrap_or(0)
    }

    pub fn end(&self) -> usize {
        self.slots[1].unwrap_or(0)
    }

    pub fn as_str(&self) -> &'t str {
        &self.text[self.start()..self.end()]
    }

    pub fn group(&self, i: usize) -> Option<&'t str> {
        let (start, end) = (*self.slots.get(2 * i)?, *self.slots.get(2 * i + 1)?);
        Some(&self.text[start?..end?])
    }
}

struct Threads {
    set: SparseSet,
    slots: Vec<Slots>,
}

impl Regex {
    pub fn new(pattern: &str) -> Result<Regex, RegexError> {
        let (ast, groups) = Parser::new(pattern).parse()?;
        let mut c = Compiler { prog: Vec::new(), classes: Vec::new() };
        c.compile(&Ast::Group { node: Box::new(ast), index: Some(0), name: None })?;
        c.emit(Inst::Match)?;
        Ok(Regex { prog: c.prog, classes: c.classes, groups })
    }

    fn holds(a: Assertion, prev: Option<char>, next: Option<char>) -> bool {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        match a {
            Assertion::Start => prev.is_none(),
            Assertion::End => next.is_none(),
            Assertion::Edge => word(prev) != word(next),
            Assertion::NoEdge => word(prev) == word(next),
        }
    }

    fn follow(&self, th: &mut Threads, pc: usize, at: usize, around: (Option<char>, Option<char>), slots: &mut Slots) {
        if !th.set.insert(pc) {
            return;
        }
        match self.prog[pc] {
            Inst::Jump(to) => self.follow(th, to, at, around, slots),
            Inst::Split(a, b) => {
                self.follow(th, a, at, around, slots);
                self.follow(th, b, at, around, slots);
            }
            Inst::Save(i) => {
                let old = std::mem::replace(&mut slots[i], Some(at));
                self.follow(th, pc + 1, at, around, slots);
                slots[i] = old;
            }
            Inst::Assert(a) => {
                if Self::holds(a, around.0, around.1) {
                    self.follow(th, pc + 1, at, around, slots);
                }
            }
            Inst::Class(_) | Inst::Match => th.slots[pc] = slots.clone(),
        }
    }

    pub fn find_at<'t>(&self, text: &'t str, start: usize) -> Option<Match<'t>> {
        let n = self.prog.len();
        let width = 2 * self.groups.len();
        let make = || Threads { set: SparseSet::new(n), slots: vec![vec![None; width]; n] };
        let (mut now, mut next) = (make(), make());
        let mut best: Option<Slots> = None;
        let mut prev = text[..start].chars().next_back();
        let mut rest = text[start..].char_indices().map(|(i, c)| (start + i, Some(c))).chain([(text.len(), None)]).peekable();
        while let Some((at, c)) = rest.next() {
            if best.is_none() {
                self.follow(&mut now, 0, at, (prev, c), &mut vec![None; width]);
            }
            if now.set.dense.is_empty() {
                break;
            }
            let after = rest.peek().and_then(|(_, c)| *c);
            let end = at + c.map_or(0, |c| c.len_utf8());
            for i in 0..now.set.dense.len() {
                let pc = now.set.dense[i];
                match &self.prog[pc] {
                    Inst::Class(k) => {
                        if c.is_some_and(|c| self.classes[*k].contains(c)) {
                            self.follow(&mut next, pc + 1, end, (c, after), &mut now.slots[pc]);
                        }
                    }
                    Inst::Match => {
                        best = Some(now.slots[pc].clone());
                        break;
                    }
                    _ => {}
                }
            }
            std::mem::swap(&mut now, &mut next);
            next.set.clear();
            prev = c;
        }
        best.map(|slots| Match { text, slots })
    }

    pub fn find<'t>(&self, text: &'t str) -> Option<Match<'t>> {
        self.find_at(text, 0)
    }

    pub fn find_iter<'r, 't>(&'r self, text: &'t str) -> FindIter<'r, 't> {
        FindIter { regex: self, text, at: Some(0) }
    }

    pub fn replace_all(&self, text: &str, mut with: impl FnMut(&Match) -> String) -> String {
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for m in self.find_iter(text) {
            out += &text[last..m.start()];
            out += &with(&m);
            last = m.end();
        }
        out + &text[last..]
    }

    pub fn split<'t>(&self, text: &'t str) -> Vec<&'t str> {
        let mut parts = Vec::new();
        let mut last = 0;
        for m in self.find_iter(text) {
            parts.push(&text[last..m.start()]);
            last = m.end();
        }
        parts.push(&text[last..]);
        parts
    }

    fn listing(&self) -> String {
        let mut s = String::new();
        for (i, inst) in self.prog.iter().enumerate() {
            s += &match inst {
                Inst::Class(k) => format!("{i:>3} class {}\n", self.classes[*k]),
                Inst::Split(a, b) => format!("{i:>3} split {a} {b}\n"),
                Inst::Jump(a) => format!("{i:>3} jump {a}\n"),
                other => format!("{i:>3} {}\n", format!("{other:?}").to_lowercase()),
            };
        }
        s
    }
}

pub struct FindIter<'r, 't> {
    regex: &'r Regex,
    text: &'t str,
    at: Option<usize>,
}

impl<'r, 't> Iterator for FindIter<'r, 't> {
    type Item = Match<'t>;

    fn next(&mut self) -> Option<Match<'t>> {
        let from = self.at?;
        let Some(m) = self.regex.find_at(self.text, from) else {
            self.at = None;
            return None;
        };
        self.at = if m.end() > m.start() {
            Some(m.end())
        } else {
            self.text[m.end()..].chars().next().map(|c| m.end() + c.len_utf8())
        };
        Some(m)
    }
}

// --- lazy DFA for yes/no questions -------------------------------------------

/// States are built when they are first reached. Assertions are not supported.
struct Dfa<'r> {
    regex: &'r Regex,
    states: Vec<(Vec<usize>, bool)>,
    ids: HashMap<Vec<usize>, usize>,
    edges: HashMap<(usize, char), usize>,
}

impl<'r> Dfa<'r> {
    fn new(regex: &'r Regex) -> Option<Dfa<'r>> {
        if regex.prog.iter().any(|i| matches!(i, Inst::Assert(_))) {
            return None;
        }
        let mut dfa = Dfa { regex, states: vec![], ids: HashMap::new(), edges: HashMap::new() };
        let start = dfa.closure([0]);
        dfa.intern(start);
        Some(dfa)
    }

    fn closure<I: IntoIterator<Item = usize>>(&self, from: I) -> BTreeSet<usize> {
        let mut set = BTreeSet::new();
        let mut stack: Vec<usize> = from.into_iter().collect();
        while let Some(pc) = stack.pop() {
            if !set.insert(pc) {
                continue;
            }
            match self.regex.prog[pc] {
                Inst::Jump(a) => stack.push(a),
                Inst::Split(a, b) => stack.extend([a, b]),
                Inst::Save(_) => stack.push(pc + 1),
                _ => {}
            }
        }
        set
    }

    fn intern(&mut self, set: BTreeSet<usize>) -> usize {
        let prog = &self.regex.prog;
        let key: Vec<usize> = set.into_iter().filter(|&pc| matches!(prog[pc], Inst::Class(_) | Inst::Match)).collect();
        if let Some(&id) = self.ids.get(&key) {
            return id;
        }
        let accepting = key.iter().any(|&pc| prog[pc] == Inst::Match);
        let id = self.states.len();
        self.states.push((key.clone(), accepting));
        self.ids.insert(key, id);
        id
    }

    fn step(&mut self, state: usize, c: char) -> usize {
        if let Some(to) = self.edges.get(&(state, c)) {
            return *to;
        }
        let regex = self.regex;
        let moved = self.states[state].0.iter().filter_map(|&pc| match regex.prog[pc] {
            Inst::Class(k) if regex.classes[k].contains(c) => Some(pc + 1),
            _ => None,
        });
        let set = self.closure(moved);
        let to = self.intern(set);
        self.edges.insert((state, c), to);
        to
    }

    fn full_match(&mut self, text: &str) -> bool {
        let end = text.chars().fold(0, |s, c| self.step(s, c));
        self.states[end].1
    }
}

fn heavy(n: usize) -> Result<(usize, usize, usize), RegexError> {
    let mut log = String::new();
    let mut x = 99u32;
    for i in 0..n {
        x = x.wrapping_mul(1103515245).wrapping_add(12345);
        let level = ["info", "warn", "error"][(x >> 16) as usize % 3];
        log += &format!("2024-01-{:02} {level}: user{}@mail.example took {}ms\n", i % 28 + 1, x % 1000, x >> 24);
    }
    let mails = Regex::new(r"(\w+)@(\w+\.)+\w+")?;
    let slow = Regex::new(r"(error|warn): .* took (\d{3,})ms")?;
    let numbers = Regex::new("(?:[0-9]+[a-z ]*)*x?")?;
    let mut dfa = Dfa::new(&numbers).expect("no assertions");
    let accepted = log.lines().filter(|l| dfa.full_match(&l[11..])).count() + dfa.states.len();
    Ok((mails.find_iter(&log).count(), slow.find_iter(&log).count(), accepted))
}

fn main() {
    let scale = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    let cases = [
        ("a+b", "xaaab"),
        ("(a|ab)(c|bcd)(d*)", "abcd"),
        ("(?P<year>\\d{4})-(?P<month>\\d\\d)", "on 2024-05-17"),
        ("a*?b", "aab"),
        ("^\\s*(\\w+)\\s*=\\s*(.*?)\\s*$", "  key = some value  "),
        ("\\bfoo\\b", "food foo"),
        ("[^a-c\\d]+", "abc12xyz3"),
        ("(x)?y", "y"),
        ("[a-z]+$", "abc DEF"),
        ("ö.ü", "aöäüb"),
        ("", "abc"),
        ("(a{2,3}){2}", "aaaaaaa"),
    ];
    for (pattern, text) in cases {
        let re = match Regex::new(pattern) {
            Ok(re) => re,
            Err(e) => {
                println!("/{pattern}/ {e}");
                continue;
            }
        };
        match re.find(text) {
            Some(m) => {
                print!("/{pattern}/ {text:?}: {}..{} {:?}", m.start(), m.end(), m.as_str());
                for (i, name) in re.groups.iter().enumerate().skip(1) {
                    let label = name.clone().unwrap_or(i.to_string());
                    print!(" {label}={}", m.group(i).map_or("-".to_string(), |g| format!("{g:?}")));
                }
                println!();
            }
            None => println!("/{pattern}/ {text:?}: no match"),
        }
    }
    for bad in ["(ab", "a)", "*a", "[a-", "[z-a]", "a{3,1}", "\\q", "(?<>x)", "((a{999}){999})"] {
        match Regex::new(bad) {
            Ok(_) => println!("/{bad}/ is fine?"),
            Err(e) => println!("/{bad}/ {e} ({:?})", e.kind),
        }
    }
    let re = Regex::new("(ab|c)+?d?").unwrap();
    print!("{}", re.listing());
    let swap = Regex::new(r"(\w+) (\w+)").unwrap();
    println!("{}", swap.replace_all("hello world, good day", |m| {
        format!("{} {}", m.group(2).unwrap_or(""), m.group(1).unwrap_or(""))
    }));
    println!("{:?}", Regex::new(r"[,;]\s*").unwrap().split("a, b;c,,d"));
    let all: Vec<_> = Regex::new("a*").unwrap().find_iter("baac").map(|m| (m.start(), m.end())).collect();
    println!("{all:?}");
    match heavy(scale) {
        Ok(counts) => println!("{counts:?}"),
        Err(e) => println!("{e}"),
    }
}

fn found(pattern: &str, text: &str) -> Option<String> {
    Regex::new(pattern).unwrap().find(text).map(|m| m.as_str().to_string())
}

#[test]
fn leftmost_first() {
    assert_eq!(found("a|ab", "xab").as_deref(), Some("a"));
    assert_eq!(found("(a+)(a+)", "aaaa").as_deref(), Some("aaaa"));
    assert_eq!(found("z", "abc"), None);
}

#[test]
fn no_exponential_time() {
    let pattern = format!("{}{}", "a?".repeat(25), "a".repeat(25));
    assert_eq!(found(&pattern, &"a".repeat(25)).map(|s| s.len()), Some(25));
}

#[test]
fn classes() {
    let mut c = Class { ranges: vec![('m', 'p'), ('a', 'c'), ('d', 'f')], negated: false };
    c.normalize();
    assert_eq!(c.ranges, [('a', 'f'), ('m', 'p')]);
    assert_eq!(c.to_string(), "[a-fm-p]");
    assert!(c.contains('e') && !c.contains('g'));
}

#[test]
fn dfa_agrees() {
    let re = Regex::new("(ab|a)*c").unwrap();
    let mut dfa = Dfa::new(&re).unwrap();
    for text in ["abac", "c", "abb", "", "aaabc", "cab"] {
        let nfa = re.find(text).is_some_and(|m| m.as_str().len() == text.len());
        assert_eq!(dfa.full_match(text), nfa, "{text}");
    }
    assert!(Dfa::new(&Regex::new("^a").unwrap()).is_none());
}

#[test]
fn errors() {
    let e = Regex::new("ab(c").err().unwrap();
    assert_eq!(e, RegexError { kind: ErrorKind::UnclosedGroup, at: 2 });
}
