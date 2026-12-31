#[derive(Clone, Copy)] enum Val { Int(i64), Flag(bool), Num(f64), Word(&'static str), Nil }
#[derive(Clone, Copy)] enum Op { Push(Val), Load(usize), Store(usize), Add, Less, Not, JumpIf(usize), Jump(usize), End }
struct Vm { stack: Vec<Val>, vars: Vec<Val>, steps: usize }
impl Vm {
    #[inline(never)] fn run(&mut self, code: &[Op]) {
        let mut at = 0;
        loop {
            self.steps += 1;
            match code[at] {
                Op::Push(v) => self.stack.push(v), Op::Load(n) => { let v = self.vars[n]; self.stack.push(v) } Op::Store(n) => { let v = self.stack.pop().unwrap(); self.vars[n] = v }
                Op::Add => { let b = self.stack.pop().unwrap(); let a = self.stack.pop().unwrap(); self.stack.push(match (a, b) { (Val::Int(a), Val::Int(b)) => Val::Int(a.wrapping_add(b)), (Val::Num(a), Val::Num(b)) => Val::Num(a + b), (Val::Word(a), _) => Val::Word(a), _ => Val::Nil }) }
                Op::Less => { let b = self.stack.pop().unwrap(); let a = self.stack.pop().unwrap(); self.stack.push(match (a, b) { (Val::Int(a), Val::Int(b)) => Val::Flag(a < b), (Val::Num(a), Val::Num(b)) => Val::Flag(a < b), _ => Val::Nil }) }
                Op::Not => { if let Some(Val::Flag(b)) = self.stack.last_mut() { *b = !*b } }
                Op::JumpIf(n) => { if let Some(Val::Flag(true)) = self.stack.pop() { at = n; continue } } Op::Jump(n) => { at = n; continue } Op::End => return,
            }
            at += 1;
        }
    }
}
fn main() {
    let code = [Op::Push(Val::Int(0)), Op::Store(0), Op::Push(Val::Num(0.0)), Op::Store(1), Op::Load(0), Op::Push(Val::Int(6_000_000)), Op::Less, Op::Not, Op::JumpIf(18), Op::Load(0), Op::Push(Val::Int(1)), Op::Add, Op::Store(0), Op::Load(1), Op::Push(Val::Num(0.5)), Op::Add, Op::Store(1), Op::Jump(4), Op::Push(Val::Word("done")), Op::End];
    let mut vm = Vm { stack: Vec::new(), vars: vec![Val::Nil; 2], steps: 0 }; vm.run(&code);
    if let (Val::Int(a), Val::Num(b)) = (vm.vars[0], vm.vars[1]) { println!("{a} {b} {}", vm.steps) }
}
