//! Text editor core: a balanced rope, cursors, undo groups and search, driven by key commands.


use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt;
use std::ops::{Bound, Range, RangeBounds};
use std::rc::Rc;

// ================================================================= rope =====

const MAX_LEAF: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Metrics {
    bytes: usize,
    chars: usize,
    lines: usize,
}

impl Metrics {
    fn of(s: &str) -> Self {
        Metrics { bytes: s.len(), chars: s.chars().count(), lines: s.matches('\n').count() }
    }
}

impl std::ops::Add for Metrics {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Metrics {
            bytes: self.bytes + rhs.bytes,
            chars: self.chars + rhs.chars,
            lines: self.lines + rhs.lines,
        }
    }
}

#[derive(Debug)]
enum Node {
    Leaf { text: String, metrics: Metrics },
    Branch { left: Rope, right: Rope, metrics: Metrics, height: u8 },
}

/// An immutable string with cheap copies; changes share all untouched parts.
#[derive(Debug, Clone)]
pub struct Rope(Rc<Node>);

impl Default for Rope {
    fn default() -> Self {
        Rope::leaf(String::new())
    }
}

impl From<&str> for Rope {
    fn from(s: &str) -> Self {
        let mut leaves = Vec::new();
        let mut rest = s;
        while rest.len() > MAX_LEAF {
            let mut cut = MAX_LEAF;
            while !rest.is_char_boundary(cut) {
                cut -= 1;
            }
            let (head, tail) = rest.split_at(cut);
            leaves.push(Rope::leaf(head.to_string()));
            rest = tail;
        }
        leaves.push(Rope::leaf(rest.to_string()));
        Rope::merge(&leaves)
    }
}

impl Rope {
    fn leaf(text: String) -> Rope {
        let metrics = Metrics::of(&text);
        Rope(Rc::new(Node::Leaf { text, metrics }))
    }

    fn merge(parts: &[Rope]) -> Rope {
        match parts {
            [] => Rope::default(),
            [one] => one.clone(),
            many => {
                let (a, b) = many.split_at(many.len() / 2);
                Rope::branch(Rope::merge(a), Rope::merge(b))
            }
        }
    }

    fn branch(left: Rope, right: Rope) -> Rope {
        let metrics = left.metrics() + right.metrics();
        let height = 1 + left.height().max(right.height());
        Rope(Rc::new(Node::Branch { left, right, metrics, height }))
    }

    fn metrics(&self) -> Metrics {
        match *self.0 {
            Node::Leaf { metrics, .. } | Node::Branch { metrics, .. } => metrics,
        }
    }

    fn height(&self) -> u8 {
        match &*self.0 {
            Node::Leaf { .. } => 0,
            Node::Branch { height, .. } => *height,
        }
    }

    pub fn len(&self) -> usize {
        self.metrics().chars
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn line_count(&self) -> usize {
        self.metrics().lines + 1
    }

    fn children(&self) -> Option<(&Rope, &Rope)> {
        match self.0.as_ref() {
            Node::Branch { left, right, .. } => Some((left, right)),
            Node::Leaf { .. } => None,
        }
    }

    /// Joins two ropes and restores the balance, as in an AVL tree.
    pub fn concat(self, other: Rope) -> Rope {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        if let (Node::Leaf { text: a, metrics: m }, Node::Leaf { text: b, metrics: n }) = (&*self.0, &*other.0) {
            if m.bytes + n.bytes <= MAX_LEAF {
                return Rope::leaf([a.as_str(), b.as_str()].concat());
            }
        }
        let (h1, h2) = (self.height(), other.height());
        if h1 > h2 + 1 {
            let (l, r) = self.children().expect("higher than a leaf");
            return Rope::balance(l.clone(), r.clone().concat(other));
        }
        if h2 > h1 + 1 {
            let (l, r) = other.children().expect("higher than a leaf");
            return Rope::balance(self.concat(l.clone()), r.clone());
        }
        Rope::branch(self, other)
    }

    fn balance(left: Rope, right: Rope) -> Rope {
        let diff = i16::from(left.height()) - i16::from(right.height());
        if diff > 1 {
            let (ll, lr) = left.children().unwrap();
            if ll.height() >= lr.height() {
                return Rope::branch(ll.clone(), Rope::branch(lr.clone(), right));
            }
            let (lrl, lrr) = lr.children().unwrap();
            return Rope::branch(
                Rope::branch(ll.clone(), lrl.clone()),
                Rope::branch(lrr.clone(), right),
            );
        }
        if diff < -1 {
            let (rl, rr) = right.children().unwrap();
            if rr.height() >= rl.height() {
                return Rope::branch(Rope::branch(left, rl.clone()), rr.clone());
            }
            let (rll, rlr) = rl.children().unwrap();
            return Rope::branch(
                Rope::branch(left, rll.clone()),
                Rope::branch(rlr.clone(), rr.clone()),
            );
        }
        Rope::branch(left, right)
    }

    /// Splits before the character at `at`.
    pub fn split(&self, at: usize) -> (Rope, Rope) {
        if at == 0 {
            return (Rope::default(), self.clone());
        }
        if at >= self.len() {
            return (self.clone(), Rope::default());
        }
        match &*self.0 {
            Node::Leaf { text, .. } => {
                let byte = text.char_indices().nth(at).map_or(text.len(), |(i, _)| i);
                (Rope::leaf(text[..byte].to_owned()), Rope::leaf(text[byte..].to_owned()))
            }
            Node::Branch { left, right, .. } => {
                let n = left.len();
                if at < n {
                    let (a, b) = left.split(at);
                    (a, b.concat(right.clone()))
                } else {
                    let (a, b) = right.split(at - n);
                    (left.clone().concat(a), b)
                }
            }
        }
    }

    fn resolve(&self, range: impl RangeBounds<usize>) -> Range<usize> {
        let start = match range.start_bound() {
            Bound::Included(&s) => s,
            Bound::Excluded(&s) => s + 1,
            Bound::Unbounded => 0,
        };
        let end = match range.end_bound() {
            Bound::Included(&e) => e + 1,
            Bound::Excluded(&e) => e,
            Bound::Unbounded => self.len(),
        };
        start.min(self.len())..end.min(self.len())
    }

    pub fn slice(&self, range: impl RangeBounds<usize>) -> Rope {
        let r = self.resolve(range);
        let (head, _) = self.split(r.end);
        head.split(r.start).1
    }

    pub fn replace(&self, range: Range<usize>, text: &str) -> Rope {
        let (head, rest) = self.split(range.start);
        let (_, tail) = rest.split(range.len());
        head.concat(Rope::from(text)).concat(tail)
    }

    pub fn leaves(&self) -> Leaves<'_> {
        Leaves { stack: vec![self] }
    }

    pub fn chars(&self) -> impl Iterator<Item = char> + '_ {
        self.leaves().flat_map(|s| s.chars())
    }

    pub fn char_at(&self, at: usize) -> Option<char> {
        let mut node = self;
        let mut at = at;
        while let Some((l, r)) = node.children() {
            if at < l.len() {
                node = l;
            } else {
                at -= l.len();
                node = r;
            }
        }
        match &*node.0 {
            Node::Leaf { text, .. } => text.chars().nth(at),
            Node::Branch { .. } => None,
        }
    }

    /// Position of the first character of a line.
    pub fn line_start(&self, line: usize) -> usize {
        if line == 0 {
            return 0;
        }
        let mut node = self;
        let (mut line, mut offset) = (line, 0);
        while let Some((l, r)) = node.children() {
            if line <= l.metrics().lines {
                node = l;
            } else {
                line -= l.metrics().lines;
                offset += l.len();
                node = r;
            }
        }
        let text = node.leaves().next().unwrap_or("");
        let inside = text
            .chars()
            .enumerate()
            .filter(|&(_, c)| c == '\n')
            .nth(line - 1)
            .map_or(node.len(), |(i, _)| i + 1);
        offset + inside
    }

    pub fn line_of(&self, at: usize) -> usize {
        let mut node = self;
        let (mut at, mut lines) = (at, 0);
        while let Some((l, r)) = node.children() {
            if at < l.len() {
                node = l;
            } else {
                at -= l.len();
                lines += l.metrics().lines;
                node = r;
            }
        }
        lines + node.leaves().flat_map(str::chars).take(at).filter(|c| *c == '\n').count()
    }

    pub fn line(&self, line: usize) -> String {
        let start = self.line_start(line);
        self.chars_from(start).take_while(|&c| c != '\n').collect()
    }

    fn chars_from(&self, start: usize) -> impl Iterator<Item = char> + '_ {
        self.split(start).1.into_chars()
    }

    fn into_chars(self) -> std::vec::IntoIter<char> {
        self.chars().collect::<Vec<_>>().into_iter()
    }
}

impl fmt::Display for Rope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.leaves().try_for_each(|s| f.write_str(s))
    }
}

impl PartialEq<str> for Rope {
    fn eq(&self, other: &str) -> bool {
        self.metrics().bytes == other.len() && self.chars().eq(other.chars())
    }
}

pub struct Leaves<'a> {
    stack: Vec<&'a Rope>,
}

impl<'a> Iterator for Leaves<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        loop {
            match &*self.stack.pop()?.0 {
                Node::Leaf { text, .. } if text.is_empty() => {}
                Node::Leaf { text, .. } => return Some(text),
                Node::Branch { left, right, .. } => {
                    self.stack.push(right);
                    self.stack.push(left);
                }
            }
        }
    }
}

// =============================================================== search =====

/// Something that can be looked for in a text.
trait Pattern {
    fn find_in(&self, text: &[char], from: usize) -> Option<Range<usize>>;

    fn describe(&self) -> String {
        "pattern".to_string()
    }
}

/// Boyer-Moore-Horspool over characters.
struct Literal {
    needle: Vec<char>,
    skip: BTreeMap<char, usize>,
    fold_case: bool,
}

impl Literal {
    fn new(needle: &str, fold_case: bool) -> Self {
        let needle: Vec<char> =
            needle.chars().map(|c| if fold_case { c.to_ascii_lowercase() } else { c }).collect();
        let skip = needle.iter().enumerate().take(needle.len().saturating_sub(1)).map(|(i, c)| (*c, needle.len() - 1 - i)).collect();
        Literal { needle, skip, fold_case }
    }

    fn norm(&self, c: char) -> char {
        if self.fold_case { c.to_ascii_lowercase() } else { c }
    }
}

impl Pattern for Literal {
    fn find_in(&self, text: &[char], from: usize) -> Option<Range<usize>> {
        let n = self.needle.len();
        if n == 0 {
            return None;
        }
        let mut at = from;
        while at + n <= text.len() {
            let window = &text[at..at + n];
            if window.iter().zip(&self.needle).rev().all(|(a, b)| self.norm(*a) == *b) {
                return Some(at..at + n);
            }
            let last = self.norm(window[n - 1]);
            at += self.skip.get(&last).copied().unwrap_or(n);
        }
        None
    }

    fn describe(&self) -> String {
        let text: String = self.needle.iter().collect();
        format!("{text:?}{}", if self.fold_case { " (any case)" } else { "" })
    }
}

/// Whole words that satisfy a condition.
struct Word<F: Fn(&str) -> bool>(F);

impl<F: Fn(&str) -> bool> Pattern for Word<F> {
    fn find_in(&self, text: &[char], from: usize) -> Option<Range<usize>> {
        let mut i = from;
        while i < text.len() {
            if !is_word(text[i]) || (i > 0 && is_word(text[i - 1])) {
                i += 1;
                continue;
            }
            let end = text[i..].iter().position(|c| !is_word(*c)).map_or(text.len(), |n| i + n);
            let word: String = text[i..end].iter().collect();
            if (self.0)(&word) {
                return Some(i..end);
            }
            i = end;
        }
        None
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn find_all(text: &Rope, pattern: &dyn Pattern) -> Vec<Range<usize>> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(hit) = pattern.find_in(&chars, from) {
        from = hit.end;
        found.push(hit);
    }
    found
}

// =============================================================== editor =====

#[derive(Debug, Clone, PartialEq, Eq)]
struct Change {
    at: usize,
    removed: String,
    inserted: String,
}

impl Change {
    fn invert(&self) -> Change {
        Change { at: self.at, removed: self.inserted.clone(), inserted: self.removed.clone() }
    }

    fn apply(&self, text: &Rope) -> Rope {
        text.replace(self.at..self.at + self.removed.chars().count(), &self.inserted)
    }

    /// Typing one character after another becomes one undo step.
    fn absorb(&mut self, next: &Change) -> bool {
        let end = self.at + self.inserted.chars().count();
        let typing = self.removed.is_empty() && next.removed.is_empty() && next.at == end;
        if typing && !next.inserted.contains([' ', '\n']) {
            self.inserted.push_str(&next.inserted);
            return true;
        }
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Motion {
    Left,
    Right,
    Up,
    Down,
    LineStart,
    LineEnd,
    WordNext,
    WordBack,
    Top,
    Bottom,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Command {
    Insert(String),
    Backspace,
    DeleteLine,
    Move(Motion, usize),
    Select,
    Copy,
    Cut,
    Paste,
    Undo,
    Redo,
    ReplaceAll { from: String, to: String },
}

#[derive(Debug, PartialEq, Eq)]
enum EditError {
    NothingToUndo,
    NothingToRedo,
    NoSelection,
    BadCommand(String),
    BadCount(std::num::ParseIntError),
}

impl From<std::num::ParseIntError> for EditError {
    fn from(e: std::num::ParseIntError) -> Self {
        EditError::BadCount(e)
    }
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::NothingToUndo => write!(f, "nothing to undo"),
            EditError::NothingToRedo => write!(f, "nothing to redo"),
            EditError::NoSelection => write!(f, "no selection"),
            EditError::BadCommand(c) => write!(f, "bad command: {c}"),
            EditError::BadCount(e) => write!(f, "bad count: {e}"),
        }
    }
}

impl std::str::FromStr for Command {
    type Err = EditError;

    fn from_str(s: &str) -> Result<Command, EditError> {
        let mut words = s.splitn(2, ' ');
        let (head, arg) = (words.next().unwrap_or_default(), words.next());
        let count = |arg: Option<&str>| -> Result<usize, EditError> {
            Ok(match arg {
                Some(n) => n.trim().parse()?,
                None => 1,
            })
        };
        let motion = match head {
            "left" => Some(Motion::Left),
            "right" => Some(Motion::Right),
            "up" => Some(Motion::Up),
            "down" => Some(Motion::Down),
            "home" => Some(Motion::LineStart),
            "end" => Some(Motion::LineEnd),
            "word" => Some(Motion::WordNext),
            "back" => Some(Motion::WordBack),
            "top" => Some(Motion::Top),
            "bottom" => Some(Motion::Bottom),
            _ => None,
        };
        if let Some(m) = motion {
            return Ok(Command::Move(m, count(arg)?));
        }
        match (head, arg) {
            ("insert", Some(text)) => Ok(Command::Insert(text.replace("\\n", "\n"))),
            ("backspace", None) => Ok(Command::Backspace),
            ("dd", None) => Ok(Command::DeleteLine),
            ("select", None) => Ok(Command::Select),
            ("copy", None) => Ok(Command::Copy),
            ("cut", None) => Ok(Command::Cut),
            ("paste", None) => Ok(Command::Paste),
            ("undo", None) => Ok(Command::Undo),
            ("redo", None) => Ok(Command::Redo),
            ("replace", Some(arg)) => match arg.split_once('/') {
                Some((from, to)) => Ok(Command::ReplaceAll { from: from.into(), to: to.into() }),
                None => Err(EditError::BadCommand(s.to_string())),
            },
            _ => Err(EditError::BadCommand(s.to_string())),
        }
    }
}

#[derive(Default)]
struct Editor {
    text: Rope,
    cursor: usize,
    goal_column: Option<usize>,
    anchor: Option<usize>,
    clipboard: String,
    undo: Vec<Vec<Change>>,
    redo: Vec<Vec<Change>>,
    listeners: Vec<Box<dyn Fn(&Change)>>,
}

impl Editor {
    fn new(text: &str) -> Editor {
        Editor { text: text.into(), ..Default::default() }
    }

    fn on_change(&mut self, f: impl Fn(&Change) + 'static) {
        self.listeners.push(Box::new(f));
    }

    fn position(&self) -> (usize, usize) {
        let line = self.text.line_of(self.cursor);
        (line, self.cursor - self.text.line_start(line))
    }

    fn selection(&self) -> Option<Range<usize>> {
        let a = self.anchor?;
        (a != self.cursor).then(|| a.min(self.cursor)..a.max(self.cursor))
    }

    fn commit(&mut self, change: Change) {
        self.apply(&change);
        self.redo.clear();
        if let Some([last]) = self.undo.last_mut().map(|v| &mut v[..])
            && last.absorb(&change)
        {
            return;
        }
        self.undo.push(vec![change]);
    }

    fn apply(&mut self, change: &Change) {
        self.text = change.apply(&self.text);
        self.cursor = change.at + change.inserted.chars().count();
        self.anchor = None;
        self.goal_column = None;
        for l in &self.listeners {
            l(change);
        }
    }

    fn replace(&mut self, range: Range<usize>, with: &str) {
        let removed = self.text.slice(range.clone()).to_string();
        self.commit(Change { at: range.start, removed, inserted: with.to_string() });
    }

    fn run(&mut self, command: Command) -> Result<(), EditError> {
        match command {
            Command::Insert(text) => {
                let range = self.selection().unwrap_or(self.cursor..self.cursor);
                self.replace(range, &text);
            }
            Command::Backspace => match self.selection() {
                Some(r) => self.replace(r, ""),
                None if self.cursor > 0 => self.replace(self.cursor - 1..self.cursor, ""),
                None => {}
            },
            Command::DeleteLine => {
                let (line, _) = self.position();
                let start = self.text.line_start(line);
                let end = self.text.line_start(line + 1);
                self.clipboard = self.text.slice(start..end).to_string();
                self.replace(start..end, "");
            }
            Command::Move(m, count) => {
                for _ in 0..count {
                    self.step(m);
                }
            }
            Command::Select => self.anchor = Some(self.cursor),
            Command::Copy | Command::Cut => {
                let r = self.selection().ok_or(EditError::NoSelection)?;
                self.clipboard = self.text.slice(r.clone()).to_string();
                if command == Command::Cut {
                    self.replace(r, "");
                }
            }
            Command::Paste => {
                let text = std::mem::take(&mut self.clipboard);
                let range = self.selection().unwrap_or(self.cursor..self.cursor);
                self.replace(range, &text);
                self.clipboard = text;
            }
            Command::Undo => {
                let step = self.undo.pop().ok_or(EditError::NothingToUndo)?;
                for c in step.iter().rev() {
                    self.apply(&c.invert());
                }
                self.redo.push(step);
            }
            Command::Redo => {
                let step = self.redo.pop().ok_or(EditError::NothingToRedo)?;
                step.iter().for_each(|c| self.apply(c));
                self.undo.push(step);
            }
            Command::ReplaceAll { from, to } => {
                let hits = find_all(&self.text, &Literal::new(&from, false));
                let mut group = Vec::with_capacity(hits.len());
                for r in hits.into_iter().rev() {
                    let c = Change { at: r.start, removed: from.clone(), inserted: to.clone() };
                    self.apply(&c);
                    group.push(c);
                }
                if !group.is_empty() {
                    self.redo.clear();
                    self.undo.push(group);
                }
            }
        }
        Ok(())
    }

    fn step(&mut self, m: Motion) {
        let len = self.text.len();
        let (line, column) = self.position();
        let vertical = |line: usize, goal: usize| {
            let start = self.text.line_start(line);
            start + goal.min(self.text.line(line).chars().count())
        };
        let goal = self.goal_column.unwrap_or(column);
        let mut keep_goal = None;
        self.cursor = match m {
            Motion::Left => self.cursor.saturating_sub(1),
            Motion::Right => (self.cursor + 1).min(len),
            Motion::Up if line == 0 => 0,
            Motion::Up => {
                keep_goal = Some(goal);
                vertical(line - 1, goal)
            }
            Motion::Down if line + 1 == self.text.line_count() => len,
            Motion::Down => {
                keep_goal = Some(goal);
                vertical(line + 1, goal)
            }
            Motion::LineStart => self.text.line_start(line),
            Motion::LineEnd => vertical(line, usize::MAX),
            Motion::WordNext => {
                let mut at = self.cursor;
                while self.text.char_at(at).is_some_and(is_word) {
                    at += 1;
                }
                while self.text.char_at(at).is_some_and(|c| !is_word(c)) {
                    at += 1;
                }
                at
            }
            Motion::WordBack => {
                let mut at = self.cursor;
                while at > 0 && !self.text.char_at(at - 1).is_some_and(is_word) {
                    at -= 1;
                }
                while at > 0 && self.text.char_at(at - 1).is_some_and(is_word) {
                    at -= 1;
                }
                at
            }
            Motion::Top => 0,
            Motion::Bottom => len,
        };
        self.goal_column = keep_goal;
    }

    fn script(&mut self, script: &str) -> Vec<String> {
        let mut problems = Vec::new();
        for (i, line) in script.lines().map(str::trim_start).enumerate().filter(|(_, l)| !l.is_empty()) {
            let result = line.parse::<Command>().and_then(|c| self.run(c));
            if let Err(e) = result {
                problems.push(format!("line {}: {e}", i + 1));
            }
        }
        problems
    }

    fn show(&self) -> String {
        let (line, column) = self.position();
        let mut out = String::new();
        for i in 0..self.text.line_count() {
            let text = self.text.line(i);
            let mark = if i == line { '>' } else { ' ' };
            out += &format!("{mark}{:3} {text}\n", i + 1);
        }
        out + &format!("cursor {}:{}, {} undo steps\n", line + 1, column + 1, self.undo.len())
    }
}

const POEM: &str = "The quick brown fox\njumps over the lazy dog.\n\nÄpfel und Birnen, 12 Stück\nThe end";

fn heavy(rounds: usize) -> (usize, u8, u64) {
    let mut ed = Editor::new("");
    let mut seed = 7u32;
    let mut random = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % n
    };
    for i in 0..rounds {
        ed.cursor = random(ed.text.len() + 1);
        let word = ["alpha", "beta ", "gamma\n", "ö"][i % 4];
        ed.run(Command::Insert(word.to_string())).unwrap();
        if i % 5 == 4 {
            let start = random(ed.text.len());
            let end = (start + 7).min(ed.text.len());
            ed.replace(start..end, "-");
        }
        if i % 11 == 10 {
            ed.run(Command::Undo).unwrap();
        }
    }
    let hash = ed.text.chars().fold(0xcbf29ce484222325u64, |h, c| (h ^ u64::from(c)).wrapping_mul(0x100000001b3));
    (ed.text.len(), ed.text.height(), hash)
}

fn main() {
    let scale = std::env::args().nth(1).map_or(Ok(200), |a| a.parse::<usize>()).unwrap_or_else(|e| {
        eprintln!("bad scale: {e}");
        std::process::exit(2)
    });
    let changed = Rc::new(Cell::new(0usize));
    let mut ed = Editor::new(POEM);
    let counter = Rc::clone(&changed);
    ed.on_change(move |c| counter.set(counter.get() + c.inserted.len() + c.removed.len()));
    print!("{}", ed.show());

    let scripts = [
        ("typing", "down\nend\ninsert  Wow\ninsert !\ninsert !\nundo\nundo\nredo"),
        ("words", "top\nword 2\nselect\nword\ncut\nbottom\npaste\nback\ninsert very "),
        ("lines", "top\ndown 3\nright 20\nup\nup\ndd\ndown\npaste"),
        ("replace", "replace The/A\nreplace nothing/x\nundo\nredo"),
        ("errors", "fly\nleft x\ncopy\nredo\nreplace abc\ntop\nbackspace"),
    ];
    for (name, script) in scripts {
        let problems = ed.script(script);
        println!("-- {name}");
        print!("{}", ed.show());
        problems.iter().for_each(|p| println!("! {p}"));
    }
    println!("{} bytes changed", changed.get());

    let patterns: Vec<Box<dyn Pattern>> = vec![
        Box::new(Literal::new("the", true)),
        Box::new(Literal::new("Birnen", false)),
        Box::new(Literal::new("", false)),
        Box::new(Word(|w| w.chars().count() == 5)),
        Box::new(Word(|w| w.chars().all(char::is_numeric))),
    ];
    let text = Rope::from(POEM);
    for p in &patterns {
        let hits: Vec<String> = find_all(&text, p.as_ref())
            .into_iter()
            .map(|r| format!("{}:{}", text.line_of(r.start) + 1, text.slice(r)))
            .collect();
        println!("{} -> [{}]", p.describe(), hits.join(", "));
    }
    let (len, height, hash) = heavy(scale);
    println!("heavy: {len} characters, balanced {}, hash {hash:016x}", (height as u32) < 2 * len.ilog2() + 2);
}

#[test]
fn split_and_concat_keep_text() {
    let text = POEM.repeat(5);
    let rope = Rope::from(text.as_str());
    assert!(rope == *text.as_str());
    for at in (0..=rope.len()).step_by(17) {
        let (a, b) = rope.split(at);
        assert_eq!(a.len(), at);
        assert_eq!(a.concat(b).to_string(), text);
    }
}

#[test]
fn slices() {
    let r = Rope::from("hello wörld, how are you doing today my friend");
    assert_eq!(r.slice(..5).to_string(), "hello");
    assert_eq!(r.slice(6..=10).to_string(), "wörld");
    assert_eq!(r.slice(40..).to_string(), "friend");
    assert_eq!(r.char_at(7), Some('ö'));
    assert_eq!(r.char_at(700), None);
}

#[test]
fn lines() {
    let r = Rope::from(POEM);
    assert_eq!(r.line_count(), 5);
    assert_eq!(r.line(3), "Äpfel und Birnen, 12 Stück");
    for l in 0..5 {
        assert_eq!(r.line_of(r.line_start(l)), l);
    }
}

#[test]
fn typing_is_one_step() {
    let mut e = Editor::new("");
    for c in ["a", "b", "c", " ", "d"] {
        e.run(Command::Insert(c.to_string())).unwrap();
    }
    assert_eq!(e.undo.len(), 2);
    e.run(Command::Undo).unwrap();
    assert_eq!(e.text.to_string(), "abc");
}

#[test]
fn undo_restores_everything() {
    let mut e = Editor::new(POEM);
    assert!(e.script("replace e/EE\ndd\ninsert xyz\\n\ntop\ndd").is_empty());
    while e.run(Command::Undo).is_ok() {}
    assert_eq!(e.text.to_string(), POEM);
    assert_eq!(e.run(Command::Undo), Err(EditError::NothingToUndo));
}

#[test]
fn commands_parse() {
    assert_eq!("left 3".parse(), Ok(Command::Move(Motion::Left, 3)));
    assert!(matches!("left z".parse::<Command>(), Err(EditError::BadCount(_))));
    assert_eq!("zz".parse::<Command>().unwrap_err().to_string(), "bad command: zz");
}
