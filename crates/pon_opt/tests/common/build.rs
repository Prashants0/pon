//! IR written by hand.
use pon_ir::*;

/// Builds a function block by block, in the order in which they are numbered.
pub struct Fun { pub f: IrFn, start: u32, line: u32 }
impl Fun {
    pub fn new(sym: u32, params: &[Ty], ret: Ty) -> Fun {
        Fun { f: IrFn { raw_access: false, sym: SymId(sym), locals: params.to_vec(), param_count: params.len() as u32, ret, insts: vec![], blocks: vec![], slots: vec![], promises: vec![], mixes: false, strs: vec![" ".into(), "stop".into()], tables: vec![] }, start: 0, line: 0 }
    }
    pub fn i(&mut self, i: Inst) -> Value { self.f.insts.push(i); Value(self.f.insts.len() as u32 - 1) }
    pub fn local(&mut self, ty: Ty) -> Local { self.f.locals.push(ty); Local(self.f.locals.len() as u32 - 1) }
    pub fn slot(&mut self, size: u32, align: u32) -> SlotId { self.f.slots.push(Slot { size, align }); SlotId(self.f.slots.len() as u32 - 1) }
    pub fn end(&mut self, loop_depth: u32, term: Term) {
        let end = self.f.insts.len() as u32;
        self.f.blocks.push(Block { start: self.start, end, term, loop_depth });
        self.start = end;
    }
    pub fn jump(&mut self, depth: u32, to: u32) { self.end(depth, Term::Jump(BlockId(to))) }
    pub fn branch(&mut self, depth: u32, cond: Value, then: u32, els: u32) { self.end(depth, Term::Branch { cond, then: BlockId(then), els: BlockId(els) }) }
    pub fn ret(&mut self, v: Option<Value>) -> IrFn { self.end(0, Term::Return(v)); self.f.clone() }
    pub fn pos(&mut self) -> Pos { self.line += 1; Pos { line: self.line, col: 1 } }
    pub fn c(&mut self, ty: Ty, bits: u64) -> Value { self.i(Inst::Const { ty, bits }) }
    pub fn u(&mut self, n: u64) -> Value { self.c(Ty::Usize, n) }
    pub fn d(&mut self, x: f64) -> Value { self.c(Ty::F64, x.to_bits()) }
    pub fn get(&mut self, l: Local) -> Value { self.i(Inst::Get(l)) }
    pub fn arg(&mut self, n: u32) -> Value { self.get(Local(n)) }
    pub fn set(&mut self, l: Local, v: Value) { self.i(Inst::Set(l, v)); }
    pub fn bin(&mut self, op: BinOp, ty: Ty, a: Value, b: Value) -> Value { let pos = self.pos(); self.i(Inst::Bin { op, ty, a, b, trap: ty != Ty::F64, pos }) }
    pub fn cmp(&mut self, op: CmpOp, ty: Ty, a: Value, b: Value) -> Value { self.i(Inst::Cmp { op, ty, a, b }) }
    pub fn at(&mut self, s: SlotId) -> Value { self.i(Inst::SlotAddr(s)) }
    pub fn load(&mut self, ty: Ty, addr: Value, off: i32) -> Value { self.i(Inst::Load { ty, addr, off }) }
    pub fn store(&mut self, ty: Ty, addr: Value, off: i32, a: Value) { self.i(Inst::Store { ty, addr, off, a }); }
    pub fn copy(&mut self, to: Value, from: Value, size: u32) { self.i(Inst::Copy { to, from, size, align: 8 }); }
    pub fn call(&mut self, f: u32, args: &[Value], ret: Ty) -> Value { self.i(Inst::Call { caller: Default::default(), callee: SymId(f), args: args.into(), ret }) }
    /// Address of element `i` after its check.
    pub fn element(&mut self, base: Value, i: Value, len: Value, size: u64) -> Value {
        let pos = self.pos();
        self.i(Inst::Bounds { index: i, len, pos });
        let k = self.u(size);
        let pos = self.pos();
        let o = self.i(Inst::Bin { op: BinOp::Mul, ty: Ty::Usize, a: i, b: k, trap: false, pos });
        self.i(Inst::Bin { op: BinOp::Add, ty: Ty::Usize, a: base, b: o, trap: false, pos })
    }
    /// `while i < n { .. i += 1 }` from block `head`; call `next` for the last part.
    pub fn head(&mut self, i: Local, n: impl Fn(&mut Fun) -> Value, body: u32, exit: u32) {
        let (x, n) = (self.get(i), n(self));
        let c = self.cmp(CmpOp::Lt, Ty::Usize, x, n);
        self.branch(1, c, body, exit);
    }
    pub fn next(&mut self, i: Local, head: u32) {
        let (x, one) = (self.get(i), self.u(1));
        let x = self.bin(BinOp::Add, Ty::Usize, x, one);
        self.set(i, x);
        self.jump(1, head);
    }
}
