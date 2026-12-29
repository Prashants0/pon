use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Ident(String), Num(i64), While, Print,
    Eq, Lt, Gt, Plus, Minus, Star, LParen, RParen, LBrace, RBrace, Semi,
}

fn tokenize(src: &str) -> Vec<Tok> {
    let b = src.as_bytes();
    let (mut i, mut out) = (0, Vec::new());
    while i < b.len() {
        if b[i].is_ascii_whitespace() { i += 1; continue; }
        if b[i].is_ascii_digit() {
            let s = i;
            while i < b.len() && b[i].is_ascii_digit() { i += 1; }
            out.push(Tok::Num(src[s..i].parse().unwrap()));
        } else if b[i].is_ascii_alphabetic() || b[i] == b'_' {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') { i += 1; }
            out.push(match &src[s..i] {
                "while" => Tok::While,
                "print" => Tok::Print,
                word => Tok::Ident(word.to_string()),
            });
        } else {
            out.push(match b[i] {
                b'=' => Tok::Eq, b'<' => Tok::Lt, b'>' => Tok::Gt,
                b'+' => Tok::Plus, b'-' => Tok::Minus, b'*' => Tok::Star,
                b'(' => Tok::LParen, b')' => Tok::RParen,
                b'{' => Tok::LBrace, b'}' => Tok::RBrace, b';' => Tok::Semi,
                c => panic!("unexpected char '{}'", c as char),
            });
            i += 1;
        }
    }
    out
}

#[derive(Clone, Copy)]
enum Op { Push(i64), Load(usize), Store(usize), Add, Sub, Mul, Lt, Gt, Jmp(usize), Jz(usize), Print }

struct Compiler { toks: Vec<Tok>, pos: usize, vars: BTreeMap<String, usize>, code: Vec<Op> }

impl Compiler {
    fn compile(toks: Vec<Tok>) -> (Vec<Op>, BTreeMap<String, usize>) {
        let mut c = Self { toks, pos: 0, vars: BTreeMap::new(), code: Vec::new() };
        while c.pos < c.toks.len() { c.stmt(); }
        (c.code, c.vars)
    }

    fn slot(&mut self, name: &str) -> usize {
        let next = self.vars.len();
        *self.vars.entry(name.to_string()).or_insert(next)
    }

    fn expect(&mut self, t: Tok) {
        assert_eq!(self.toks.get(self.pos), Some(&t), "syntax error at token {}", self.pos);
        self.pos += 1;
    }

    fn stmt(&mut self) {
        match self.toks[self.pos].clone() {
            Tok::Print => { self.pos += 1; self.expr(); self.expect(Tok::Semi); self.code.push(Op::Print); }
            Tok::While => {
                self.pos += 1;
                let loop_start = self.code.len();
                self.expect(Tok::LParen); self.expr(); self.expect(Tok::RParen);
                let jz_idx = self.code.len();
                self.code.push(Op::Jz(0));
                self.expect(Tok::LBrace);
                while self.toks.get(self.pos) != Some(&Tok::RBrace) { self.stmt(); }
                self.expect(Tok::RBrace);
                self.code.push(Op::Jmp(loop_start));
                self.code[jz_idx] = Op::Jz(self.code.len());
            }
            Tok::Ident(name) => {
                self.pos += 1; self.expect(Tok::Eq); self.expr(); self.expect(Tok::Semi);
                let slot = self.slot(&name);
                self.code.push(Op::Store(slot));
            }
            _ => panic!("unexpected token at {}", self.pos),
        }
    }

    fn expr(&mut self) {
        self.add_sub();
        while let Some(op) = self.toks.get(self.pos) {
            let instr = match op { Tok::Lt => Op::Lt, Tok::Gt => Op::Gt, _ => break };
            self.pos += 1; self.add_sub(); self.code.push(instr);
        }
    }

    fn add_sub(&mut self) {
        self.mul();
        while let Some(op) = self.toks.get(self.pos) {
            let instr = match op { Tok::Plus => Op::Add, Tok::Minus => Op::Sub, _ => break };
            self.pos += 1; self.mul(); self.code.push(instr);
        }
    }

    fn mul(&mut self) {
        self.atom();
        while self.toks.get(self.pos) == Some(&Tok::Star) {
            self.pos += 1; self.atom(); self.code.push(Op::Mul);
        }
    }

    fn atom(&mut self) {
        match self.toks[self.pos].clone() {
            Tok::Num(n) => { self.pos += 1; self.code.push(Op::Push(n)); }
            Tok::Ident(name) => { self.pos += 1; let s = self.slot(&name); self.code.push(Op::Load(s)); }
            Tok::LParen => { self.pos += 1; self.expr(); self.expect(Tok::RParen); }
            _ => panic!("expected expression at {}", self.pos),
        }
    }
}

fn run_vm(code: &[Op], var_count: usize) -> (Vec<i64>, Vec<i64>, usize) {
    let (mut stk, mut vars, mut out) = (Vec::new(), vec![0i64; var_count], Vec::new());
    let (mut ip, mut steps) = (0usize, 0usize);
    while ip < code.len() {
        steps += 1;
        match code[ip] {
            Op::Push(v) => stk.push(v),
            Op::Load(s) => stk.push(vars[s]),
            Op::Store(s) => vars[s] = stk.pop().unwrap(),
            Op::Add => { let (b, a) = (stk.pop().unwrap(), stk.pop().unwrap()); stk.push(a + b); }
            Op::Sub => { let (b, a) = (stk.pop().unwrap(), stk.pop().unwrap()); stk.push(a - b); }
            Op::Mul => { let (b, a) = (stk.pop().unwrap(), stk.pop().unwrap()); stk.push(a * b); }
            Op::Lt => { let (b, a) = (stk.pop().unwrap(), stk.pop().unwrap()); stk.push(i64::from(a < b)); }
            Op::Gt => { let (b, a) = (stk.pop().unwrap(), stk.pop().unwrap()); stk.push(i64::from(a > b)); }
            Op::Jmp(t) => { ip = t; continue; }
            Op::Jz(t) => if stk.pop().unwrap() == 0 { ip = t; continue; },
            Op::Print => out.push(stk.pop().unwrap()),
        }
        ip += 1;
    }
    (out, vars, steps)
}

fn main() {
    let program = "
        a = 0; b = 1; i = 0;
        while (i < 8) { print a; next = a + b; a = b; b = next; i = i + 1; }
        n = 6; fact = 1;
        while (n > 1) { fact = fact * n; n = n - 1; }
        print fact;
    ";
    let tokens = tokenize(program);
    let (code, vars) = Compiler::compile(tokens.clone());
    let (output, final_vars, steps) = run_vm(&code, vars.len());

    println!("=== Mini-Language Compiler & Stack VM ===");
    println!("Tokens: {} | Bytecode ops: {} | VM steps: {}", tokens.len(), code.len(), steps);
    println!("Fibonacci (first 8): {:?}", &output[..8]);
    println!("6! via while loop  : {}", output[8]);
    println!("Final variables:");
    for (name, slot) in vars { println!("  {name:<5} = {}", final_vars[slot]); }
}
