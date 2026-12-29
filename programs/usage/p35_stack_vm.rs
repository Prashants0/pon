#[derive(Debug, Clone, Copy)]
enum Op {
    Push(i64),
    Load(usize),
    Store(usize),
    Add,
    Sub,
    Mul,
    Lt,
    JmpIfFalse(usize),
    Jmp(usize),
    Call { addr: usize, argc: usize },
    Ret,
    Halt,
}

struct Frame {
    ret_pc: usize,
    base: usize,
}

struct Vm {
    code: Vec<Op>,
    stack: Vec<i64>,
    frames: Vec<Frame>,
    pc: usize,
    steps: usize,
}

impl Vm {
    fn new(code: Vec<Op>) -> Self {
        Self {
            code,
            stack: Vec::new(),
            frames: vec![Frame { ret_pc: usize::MAX, base: 0 }],
            pc: 0,
            steps: 0,
        }
    }

    fn run(&mut self) -> i64 {
        loop {
            let op = self.code[self.pc];
            self.pc += 1;
            self.steps += 1;
            match op {
                Op::Push(v) => self.stack.push(v),
                Op::Load(slot) => {
                    let base = self.frames.last().unwrap().base;
                    let val = self.stack[base + slot];
                    self.stack.push(val);
                }
                Op::Store(slot) => {
                    let val = self.stack.pop().unwrap();
                    let base = self.frames.last().unwrap().base;
                    self.stack[base + slot] = val;
                }
                Op::Add => {
                    let b = self.stack.pop().unwrap();
                    let a = self.stack.pop().unwrap();
                    self.stack.push(a + b);
                }
                Op::Sub => {
                    let b = self.stack.pop().unwrap();
                    let a = self.stack.pop().unwrap();
                    self.stack.push(a - b);
                }
                Op::Mul => {
                    let b = self.stack.pop().unwrap();
                    let a = self.stack.pop().unwrap();
                    self.stack.push(a * b);
                }
                Op::Lt => {
                    let b = self.stack.pop().unwrap();
                    let a = self.stack.pop().unwrap();
                    self.stack.push(i64::from(a < b));
                }
                Op::JmpIfFalse(target) => {
                    if self.stack.pop().unwrap() == 0 {
                        self.pc = target;
                    }
                }
                Op::Jmp(target) => self.pc = target,
                Op::Call { addr, argc } => {
                    let base = self.stack.len() - argc;
                    self.frames.push(Frame { ret_pc: self.pc, base });
                    self.pc = addr;
                }
                Op::Ret => {
                    let ret = self.stack.pop().unwrap();
                    let frame = self.frames.pop().unwrap();
                    self.stack.truncate(frame.base);
                    self.stack.push(ret);
                    self.pc = frame.ret_pc;
                }
                Op::Halt => return self.stack.pop().unwrap(),
            }
        }
    }
}

fn main() {
    // Program: calls fib(10) and fact(7), returns fib(10) * 10000 + fact(7)
    // main at 0:
    //   0: Push(10), 1: Call(fib=6, 1), 2: Push(10000), 3: Mul, 4: Push(7), 5: Call(fact=22, 1), 6: Add, 7: Halt
    // Wait: let's compute addresses precisely by building vectors!
    let mut code = Vec::new();
    code.push(Op::Push(10));
    let call_fib = code.len();
    code.push(Op::Call { addr: 0, argc: 1 });
    code.push(Op::Push(10000));
    code.push(Op::Mul);
    code.push(Op::Push(7));
    let call_fact = code.len();
    code.push(Op::Call { addr: 0, argc: 1 });
    code.push(Op::Add);
    code.push(Op::Halt);

    let fib_addr = code.len();
    // fib(n): if n < 2 return n else return fib(n-1) + fib(n-2)
    code.push(Op::Load(0));
    code.push(Op::Push(2));
    code.push(Op::Lt);
    let fib_j = code.len();
    code.push(Op::JmpIfFalse(0));
    code.push(Op::Load(0));
    code.push(Op::Ret);
    let fib_rec = code.len();
    code.push(Op::Load(0));
    code.push(Op::Push(1));
    code.push(Op::Sub);
    code.push(Op::Call { addr: fib_addr, argc: 1 });
    code.push(Op::Load(0));
    code.push(Op::Push(2));
    code.push(Op::Sub);
    code.push(Op::Call { addr: fib_addr, argc: 1 });
    code.push(Op::Add);
    code.push(Op::Ret);
    code[fib_j] = Op::JmpIfFalse(fib_rec);

    let fact_addr = code.len();
    // fact(n): iterative using local 1 = acc
    code.push(Op::Push(1)); // slot 1 = acc
    let loop_top = code.len();
    code.push(Op::Push(1));
    code.push(Op::Load(0));
    code.push(Op::Lt); // 1 < n
    let loop_exit_j = code.len();
    code.push(Op::JmpIfFalse(0));
    code.push(Op::Load(1));
    code.push(Op::Load(0));
    code.push(Op::Mul);
    code.push(Op::Store(1));
    code.push(Op::Load(0));
    code.push(Op::Push(1));
    code.push(Op::Sub);
    code.push(Op::Store(0));
    code.push(Op::Jmp(loop_top));
    let loop_exit = code.len();
    code.push(Op::Load(1));
    code.push(Op::Ret);
    code[loop_exit_j] = Op::JmpIfFalse(loop_exit);

    code[call_fib] = Op::Call { addr: fib_addr, argc: 1 };
    code[call_fact] = Op::Call { addr: fact_addr, argc: 1 };

    let mut vm = Vm::new(code);
    let res = vm.run();
    println!("result={res} steps={}", vm.steps);
}
