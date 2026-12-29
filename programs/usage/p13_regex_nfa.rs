#[derive(Debug, Clone)]
enum Inst {
    Char(char),
    Any,
    Class(Vec<(char, char)>),
    Split(usize, usize),
    Jmp(usize),
    Match,
}

#[derive(Debug, Clone)]
enum RegexAst {
    Lit(char),
    Any,
    Class(Vec<(char, char)>),
    Seq(Vec<RegexAst>),
    Alt(Box<RegexAst>, Box<RegexAst>),
    Star(Box<RegexAst>),
    Plus(Box<RegexAst>),
    Quest(Box<RegexAst>),
}

struct RxParser<'a> {
    chars: Vec<char>,
    pos: usize,
    _marker: std::marker::PhantomData<&'a ()>,
}

impl<'a> RxParser<'a> {
    fn new(pat: &'a str) -> Self {
        Self {
            chars: pat.chars().collect(),
            pos: 0,
            _marker: std::marker::PhantomData,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn parse_alt(&mut self) -> RegexAst {
        let mut left = self.parse_seq();
        while self.peek() == Some('|') {
            self.pos += 1;
            let right = self.parse_seq();
            left = RegexAst::Alt(Box::new(left), Box::new(right));
        }
        left
    }

    fn parse_seq(&mut self) -> RegexAst {
        let mut items = Vec::new();
        while let Some(c) = self.peek() {
            if c == ')' || c == '|' {
                break;
            }
            items.push(self.parse_quant());
        }
        RegexAst::Seq(items)
    }

    fn parse_quant(&mut self) -> RegexAst {
        let mut atom = self.parse_atom();
        loop {
            match self.peek() {
                Some('*') => {
                    self.pos += 1;
                    atom = RegexAst::Star(Box::new(atom));
                }
                Some('+') => {
                    self.pos += 1;
                    atom = RegexAst::Plus(Box::new(atom));
                }
                Some('?') => {
                    self.pos += 1;
                    atom = RegexAst::Quest(Box::new(atom));
                }
                _ => break,
            }
        }
        atom
    }

    fn parse_atom(&mut self) -> RegexAst {
        match self.peek().unwrap() {
            '(' => {
                self.pos += 1;
                let e = self.parse_alt();
                assert_eq!(self.peek(), Some(')'));
                self.pos += 1;
                e
            }
            '[' => {
                self.pos += 1;
                let mut ranges = Vec::new();
                while let Some(c) = self.peek() {
                    if c == ']' {
                        self.pos += 1;
                        break;
                    }
                    self.pos += 1;
                    if self.peek() == Some('-') {
                        self.pos += 1;
                        let end = self.peek().unwrap();
                        self.pos += 1;
                        ranges.push((c, end));
                    } else {
                        ranges.push((c, c));
                    }
                }
                RegexAst::Class(ranges)
            }
            '.' => {
                self.pos += 1;
                RegexAst::Any
            }
            c => {
                self.pos += 1;
                RegexAst::Lit(c)
            }
        }
    }
}

fn compile_ast(ast: &RegexAst, out: &mut Vec<Inst>) {
    match ast {
        RegexAst::Lit(c) => out.push(Inst::Char(*c)),
        RegexAst::Any => out.push(Inst::Any),
        RegexAst::Class(r) => out.push(Inst::Class(r.clone())),
        RegexAst::Seq(list) => {
            for item in list {
                compile_ast(item, out);
            }
        }
        RegexAst::Alt(a, b) => {
            let split_idx = out.len();
            out.push(Inst::Split(0, 0));
            let l1 = out.len();
            compile_ast(a, out);
            let jmp_idx = out.len();
            out.push(Inst::Jmp(0));
            let l2 = out.len();
            compile_ast(b, out);
            let end = out.len();
            out[split_idx] = Inst::Split(l1, l2);
            out[jmp_idx] = Inst::Jmp(end);
        }
        RegexAst::Star(a) => {
            let l1 = out.len();
            out.push(Inst::Split(0, 0));
            let l2 = out.len();
            compile_ast(a, out);
            out.push(Inst::Jmp(l1));
            let l3 = out.len();
            out[l1] = Inst::Split(l2, l3);
        }
        RegexAst::Plus(a) => {
            let l1 = out.len();
            compile_ast(a, out);
            let l3 = out.len() + 1;
            out.push(Inst::Split(l1, l3));
        }
        RegexAst::Quest(a) => {
            let split_idx = out.len();
            out.push(Inst::Split(0, 0));
            let l1 = out.len();
            compile_ast(a, out);
            let l2 = out.len();
            out[split_idx] = Inst::Split(l1, l2);
        }
    }
}

fn add_state(prog: &[Inst], pc: usize, states: &mut Vec<usize>, seen: &mut [bool]) {
    if seen[pc] {
        return;
    }
    seen[pc] = true;
    match prog[pc] {
        Inst::Jmp(t) => add_state(prog, t, states, seen),
        Inst::Split(a, b) => {
            add_state(prog, a, states, seen);
            add_state(prog, b, states, seen);
        }
        _ => states.push(pc),
    }
}

fn is_full_match(pat: &str, text: &str) -> bool {
    let ast = RxParser::new(pat).parse_alt();
    let mut prog = Vec::new();
    compile_ast(&ast, &mut prog);
    prog.push(Inst::Match);

    let mut cur = Vec::new();
    let mut seen = vec![false; prog.len()];
    add_state(&prog, 0, &mut cur, &mut seen);

    for ch in text.chars() {
        let mut next = Vec::new();
        seen.fill(false);
        for &pc in &cur {
            let matched = match &prog[pc] {
                Inst::Char(c) => *c == ch,
                Inst::Any => true,
                Inst::Class(ranges) => ranges.iter().any(|&(lo, hi)| ch >= lo && ch <= hi),
                _ => false,
            };
            if matched {
                add_state(&prog, pc + 1, &mut next, &mut seen);
            }
        }
        cur = next;
    }
    cur.iter().any(|&pc| matches!(prog[pc], Inst::Match))
}

fn main() {
    let tests = [
        ("a+b*", "aaabbb"),
        ("a+b*", "bbb"),
        ("(cat|dog)+", "catdogcat"),
        ("[a-z]+[0-9]?", "hello7"),
        ("[a-z]+[0-9]?", "hello77"),
        ("foo.*bar", "fooxxxbar"),
    ];
    for (pat, txt) in tests {
        println!("{pat} vs {txt} => {}", is_full_match(pat, txt));
    }
}
