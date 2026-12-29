use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy)]
enum Op<'a> {
    Push(i64),
    Load(&'a str),
    Store(&'a str),
    Math(char),
    Jump(usize),
    JumpZero(usize),
    Print,
}

fn tokenize(mut source: &str) -> VecDeque<&str> {
    let mut tokens = VecDeque::new();
    while !source.is_empty() {
        source = source.trim_start();
        let Some(first) = source.chars().next() else {
            break;
        };
        let len = if first.is_ascii_alphanumeric() {
            source
                .find(|c: char| !c.is_ascii_alphanumeric())
                .unwrap_or(source.len())
        } else {
            first.len_utf8()
        };
        tokens.push_back(&source[..len]);
        source = &source[len..];
    }
    tokens
}

struct Compiler<'a> {
    tokens: VecDeque<&'a str>,
    code: Vec<Op<'a>>,
}

impl<'a> Compiler<'a> {
    fn take(&mut self) -> &'a str {
        self.tokens.pop_front().expect("missing token")
    }

    fn expression(&mut self, minimum: u8) {
        let word = self.take();
        let operand = match word.parse() {
            Ok(n) => Op::Push(n),
            Err(_) => Op::Load(word),
        };
        self.code.push(operand);
        while let Some(&token) = self.tokens.front() {
            let precedence = match token {
                "<" => 1,
                "+" | "-" => 2,
                "*" => 3,
                _ => break,
            };
            if precedence < minimum {
                break;
            }
            let operator = self.take().chars().next().unwrap();
            self.expression(precedence + 1);
            self.code.push(Op::Math(operator));
        }
    }

    fn block(&mut self) {
        while !self.tokens.is_empty() && self.tokens.front() != Some(&"}") {
            let statement = self.take();
            if statement == "while" {
                let start = self.code.len();
                self.expression(0);
                assert_eq!(self.take(), "{");
                let branch = self.code.len();
                self.code.push(Op::JumpZero(0));
                self.block();
                assert_eq!(self.take(), "}");
                self.code.push(Op::Jump(start));
                self.code[branch] = Op::JumpZero(self.code.len());
            } else {
                let action = if statement == "print" {
                    Op::Print
                } else {
                    assert_eq!(self.take(), "=");
                    Op::Store(statement)
                };
                self.expression(0);
                assert_eq!(self.take(), ";");
                self.code.push(action);
            }
        }
    }
}

fn run(code: &[Op]) {
    let mut stack = Vec::new();
    let mut vars = BTreeMap::new();
    let mut pc = 0;
    while let Some(&op) = code.get(pc) {
        pc += 1;
        match op {
            Op::Push(n) => stack.push(n),
            Op::Load(name) => stack.push(vars[name]),
            Op::Store(name) => {
                vars.insert(name, stack.pop().unwrap());
            }
            Op::Math(operator) => {
                let b = stack.pop().unwrap();
                let a = stack.pop().unwrap();
                stack.push(match operator {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '<' => i64::from(a < b),
                    _ => unreachable!(),
                });
            }
            Op::Jump(target) => pc = target,
            Op::JumpZero(target) => {
                if stack.pop() == Some(0) {
                    pc = target;
                }
            }
            Op::Print => println!("{}", stack.pop().unwrap()),
        }
    }
    assert!(stack.is_empty());
}

fn main() {
    let source = "
        i=1; total=0;
        while i<11 {
            total=total+i*i;
            print total;
            i=i+1;
        }
    ";
    let mut compiler = Compiler {
        tokens: tokenize(source),
        code: Vec::new(),
    };
    compiler.block();
    assert!(compiler.tokens.is_empty());
    run(&compiler.code);
}
