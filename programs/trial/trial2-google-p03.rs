enum State {
    Match,
    Any(usize),
    Lit(char, usize),
    Class { neg: bool, ranges: Vec<(char, char)>, out: usize },
    Split(usize, usize),
}

struct Nfa { states: Vec<State>, start: usize }
struct Frag { start: usize, outs: Vec<usize> }
struct Compiler { chars: Vec<char>, pos: usize, states: Vec<State> }

impl Compiler {
    fn compile(pat: &str) -> Result<Nfa, &'static str> {
        let mut c = Self { chars: pat.chars().collect(), pos: 0, states: Vec::new() };
        let frag = c.alt()?;
        if c.pos != c.chars.len() { return Err("trailing token"); }
        let acc = c.push(State::Match);
        c.patch(&frag.outs, acc);
        Ok(Nfa { states: c.states, start: frag.start })
    }

    fn push(&mut self, s: State) -> usize { self.states.push(s); self.states.len() - 1 }
    fn peek(&self) -> Option<char> { self.chars.get(self.pos).copied() }
    fn single(&mut self, s: State) -> Frag { let id = self.push(s); Frag { start: id, outs: vec![id] } }

    fn patch(&mut self, outs: &[usize], target: usize) {
        for &i in outs {
            match &mut self.states[i] {
                State::Any(o) | State::Lit(_, o) | State::Class { out: o, .. } => *o = target,
                State::Split(a, b) => {
                    if *a == usize::MAX { *a = target; }
                    if *b == usize::MAX { *b = target; }
                }
                State::Match => {}
            }
        }
    }

    fn alt(&mut self) -> Result<Frag, &'static str> {
        let mut lhs = self.seq()?;
        while self.peek() == Some('|') {
            self.pos += 1;
            let rhs = self.seq()?;
            let s = self.push(State::Split(lhs.start, rhs.start));
            lhs.outs.extend(rhs.outs);
            lhs = Frag { start: s, outs: lhs.outs };
        }
        Ok(lhs)
    }

    fn seq(&mut self) -> Result<Frag, &'static str> {
        let mut cur: Option<Frag> = None;
        while self.peek().is_some_and(|c| c != ')' && c != '|') {
            let next = self.quant()?;
            cur = Some(match cur {
                None => next,
                Some(prev) => { self.patch(&prev.outs, next.start); Frag { start: prev.start, outs: next.outs } }
            });
        }
        Ok(cur.unwrap_or_else(|| self.single(State::Split(usize::MAX, usize::MAX))))
    }

    fn quant(&mut self) -> Result<Frag, &'static str> {
        let a = self.atom()?;
        match self.peek() {
            Some('*') => { self.pos += 1; let s = self.push(State::Split(a.start, usize::MAX)); self.patch(&a.outs, s); Ok(Frag { start: s, outs: vec![s] }) }
            Some('+') => { self.pos += 1; let s = self.push(State::Split(a.start, usize::MAX)); self.patch(&a.outs, s); Ok(Frag { start: a.start, outs: vec![s] }) }
            Some('?') => { self.pos += 1; let s = self.push(State::Split(a.start, usize::MAX)); let mut o = a.outs; o.push(s); Ok(Frag { start: s, outs: o }) }
            _ => Ok(a),
        }
    }

    fn atom(&mut self) -> Result<Frag, &'static str> {
        let ch = self.peek().ok_or("unexpected end")?;
        self.pos += 1;
        match ch {
            '(' => {
                let inner = self.alt()?;
                if self.peek() != Some(')') { return Err("unclosed '('"); }
                self.pos += 1;
                Ok(inner)
            }
            '.' => Ok(self.single(State::Any(usize::MAX))),
            '[' => self.class(),
            '\\' => { let l = self.peek().ok_or("dangling \\")?; self.pos += 1; Ok(self.single(State::Lit(l, usize::MAX))) }
            lit => Ok(self.single(State::Lit(lit, usize::MAX))),
        }
    }

    fn class(&mut self) -> Result<Frag, &'static str> {
        let neg = self.peek() == Some('^');
        if neg { self.pos += 1; }
        let mut ranges = Vec::new();
        while let Some(c) = self.peek() {
            self.pos += 1;
            if c == ']' { return Ok(self.single(State::Class { neg, ranges, out: usize::MAX })); }
            if self.peek() == Some('-') && self.chars.get(self.pos + 1).is_some_and(|&x| x != ']') {
                self.pos += 1;
                ranges.push((c, self.chars[self.pos]));
                self.pos += 1;
            } else { ranges.push((c, c)); }
        }
        Err("unclosed '['")
    }
}

impl Nfa {
    fn closure(&self, id: usize, out: &mut Vec<usize>, seen: &mut [bool]) {
        if id >= self.states.len() || seen[id] { return; }
        seen[id] = true;
        if let State::Split(a, b) = self.states[id] { self.closure(a, out, seen); self.closure(b, out, seen); }
        else { out.push(id); }
    }

    fn matches(&self, text: &str) -> bool {
        let (mut cur, mut next, mut seen) = (Vec::new(), Vec::new(), vec![false; self.states.len()]);
        self.closure(self.start, &mut cur, &mut seen);
        for ch in text.chars() {
            next.clear();
            seen.fill(false);
            for &s in &cur {
                match &self.states[s] {
                    State::Any(o) => self.closure(*o, &mut next, &mut seen),
                    State::Lit(c, o) if *c == ch => self.closure(*o, &mut next, &mut seen),
                    State::Class { neg, ranges, out }
                        if ranges.iter().any(|&(lo, hi)| ch >= lo && ch <= hi) != *neg =>
                    { self.closure(*out, &mut next, &mut seen); }
                    _ => {}
                }
            }
            std::mem::swap(&mut cur, &mut next);
        }
        cur.iter().any(|&s| matches!(self.states[s], State::Match))
    }
}

fn main() {
    let cases = [
        ("a.c", "abc", true),       ("a.c", "ac", false),
        ("ab*c", "ac", true),       ("ab+c", "abbbc", true),
        ("ab+c", "ac", false),      ("colou?r", "color", true),
        ("colou?r", "colour", true), ("[a-z]+[0-9]+", "item42", true),
        ("[a-z]+[0-9]+", "Item42", false), ("[^0-9]+", "hello!", true),
        ("(cat|dog)s?", "dogs", true),     ("(ab)+c", "ababc", true),
        ("(a|b)*abb", "aabbabb", true),
        ("[A-Z][a-z]+( [A-Z][a-z]+)?", "Ada Lovelace", true),
        ("[A-Z][a-z]+( [A-Z][a-z]+)?", "ada", false),
    ];
    let mut passed = 0;
    println!("{:<28} | {:<13} | {:<5} | {:<5} | Result\n{}", "Pattern", "Input", "Got", "Exp", "-".repeat(66));
    for (pat, input, exp) in cases {
        let got = Compiler::compile(pat).expect("valid regex").matches(input);
        if got == exp { passed += 1; }
        println!("{pat:<28} | {input:<13} | {got:<5} | {exp:<5} | {}", if got == exp { "PASS" } else { "FAIL" });
    }
    println!("Summary: {passed}/{} regex test cases passed.", cases.len());
}
