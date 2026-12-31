//! Runs functions while compiling, to find the values of constants. It runs the same code that the back end
//! gets, so a value is what the program itself would compute.
use crate::consts::{Tree, wide};
use crate::parse::NONE;
use crate::types::*;
use crate::instance::is_made;
use crate::{Sig, Sigs, is_provided, provide};
use pon_ir::{BinOp, BitOp, BlockId, CFn, CmpOp, FloatOp, Inst, IrFn, SymId, Term, Ty, Value};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// Why there is no value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stop {
    /// It panics with this message.
    Panic(String),
    /// The same in a function, but only where numbers that are too large are looked for: `rustc -O` goes on without the
    /// upper bits. In the constant itself it looks for them too.
    Overflow(String),
    /// Something that is not possible while compiling, or not here.
    Cannot(String),
    /// A function that is made for other types has this error only for these: its code, and what it says.
    Made(&'static str, String),
    /// A declaration that this needs is wrong, which is reported there.
    Blocked,
    /// It depends on itself.
    Cycle,
}
impl Stop {
    pub fn trouble(self) -> Trouble {
        match self {
            Stop::Panic(m) => Trouble::Report("constant-overflow", format!("there is no value for this constant, because finding it panics: {m}"), None),
            Stop::Overflow(m) => Trouble::Report("unsupported", format!("finding this value panics in a function that it calls: {m}; if it should lose the upper bits there, as it does with `rustc -O`, say so in the function, as in `a.wrapping_add(b)`"), None),
            Stop::Cannot(m) => Trouble::Report("unsupported", format!("this value cannot be found while compiling: {m}"), None),
            Stop::Made(code, m) => Trouble::Report(code, m, None),
            Stop::Blocked => Trouble::Blocked,
            Stop::Cycle => Trouble::Report("recursive-constant", "the value of this constant depends on itself".into(), None),
        }
    }
}
type Run<T> = Result<T, Stop>;
fn cannot<T>(what: &str) -> Run<T> { Err(Stop::Cannot(what.into())) }

/// Turns of loops and calls. rustc refuses more by default.
const MAX_TURNS: u32 = 2_000_000;
/// Calls inside each other, as in rustc.
const MAX_DEPTH: usize = 128;
const MAX_MEMORY: usize = 1 << 28;

/// Where the memory of calls begins, that of text and tables, and what stands for the addresses of functions.
const FRAMES: u64 = 1 << 20;
const FIXED: u64 = 1 << 40;
const FUNCTIONS: u64 = 1 << 50;

struct Frame {
    f: Rc<IrFn>,
    locals: Vec<u64>,
    values: Vec<u64>,
    slots: Vec<u64>,
    /// The block, and the next instruction in it.
    block: usize, next: usize,
    /// How much memory there was before the call, and the instruction that made it.
    base: usize, from: usize,
}

pub struct Machine<'s> {
    sigs: &'s Sigs,
    code: HashMap<SymId, Rc<IrFn>>,
    /// Text and tables of functions that have an address already.
    placed: HashMap<(SymId, bool, u32), u64>,
    frames: Vec<u8>,
    fixed: Vec<u8>,
    turns: u32,
    /// Is this as in a debug build, and did it matter?
    checks: bool, asked: std::cell::Cell<bool>,
    /// What the value depends on.
    pub uses: Vec<SymId>,
}

impl<'s> Machine<'s> {
    pub fn new(sigs: &'s Sigs) -> Self { Machine { sigs, code: HashMap::new(), placed: HashMap::new(), frames: vec![], fixed: vec![], turns: 0, checks: true, asked: false.into(), uses: vec![] } }

    /// The value, of type `t`, that the function `of` without parameters gives.
    pub fn value_of(&mut self, of: SymId, tt: &Types, t: Tv) -> Run<Arc<Tree>> { let f = self.function(of)?; self.value(f, tt, t) }
    pub fn value(&mut self, f: Rc<IrFn>, tt: &Types, t: Tv) -> Run<Arc<Tree>> {
        self.asked.set(false);
        let v = self.once(f.clone(), tt, t)?;
        if !self.asked.get() { return Ok(v) }
        (self.checks, self.turns) = (false, 0);
        let other = self.once(f, tt, t);
        self.checks = true;
        if other.as_ref() != Ok(&v) { return cannot("its value is not the same in `--release`") }
        Ok(v)
    }
    fn once(&mut self, f: Rc<IrFn>, tt: &Types, t: Tv) -> Run<Arc<Tree>> {
        let vars = Vars::default();
        let layout = tt.layout(&vars, t);
        let to = self.room(layout.size, 16)?;
        let args = if layout.scalars > 1 { vec![to] } else { vec![] };
        let v = self.run(f, args)?;
        if layout.scalars == 1 {
            let mut list = vec![];
            tt.scalars(&vars, t, 0, &mut list);
            let (ty, off) = list[0];
            self.store(to + off as u64, ty, v)?;
        }
        self.read(tt, &vars, t, to)
    }

    fn function(&mut self, sym: SymId) -> Run<Rc<IrFn>> {
        if let Some(f) = self.code.get(&sym) { return Ok(f.clone()) }
        let low = if is_provided(sym, self.sigs) {
            // Nothing of what was done here before, which may have been another program with the same numbers.
            crate::instance::why_unmade(sym);
            let low = provide(sym, self.sigs);
            if low.is_none() && let Some((code, m)) = crate::instance::why_unmade(sym) { return Err(Stop::Made(code, m)) }
            low
        } else {
            match self.sigs.signature(sym) {
                Some(Sig::Fn(f)) if let Some(fixed) = &f.fixed => crate::of_text(sym, &fixed.text, self.sigs),
                _ => return cannot("a function that is no `const fn` is called"),
            }
        };
        let Some(low) = low else {
            // Something in it is not possible with these types only, which nobody else says.
            let why = crate::copy_fails(sym, self.sigs).filter(|d| d.code == "unsupported" && is_provided(sym, self.sigs));
            return Err(why.map_or(Stop::Blocked, |d| Stop::Cannot(d.message)));
        };
        if !is_made(sym) { self.uses.push(sym) }
        self.uses.extend(low.uses);
        let f = Rc::new(low.ir);
        self.code.insert(sym, f.clone());
        Ok(f)
    }

    // ---------------------------------------------------------------- Memory

    fn room(&mut self, size: u64, align: u64) -> Run<u64> {
        let at = (self.frames.len() as u64).next_multiple_of(align.max(1));
        if at + size > MAX_MEMORY as u64 { return cannot("it needs too much memory") }
        if size >= 1 << 10 { self.work(size)? }
        self.frames.resize((at + size) as usize, 0);
        Ok(FRAMES + at)
    }
    /// Memory that keeps its address, with these bytes.
    fn place(&mut self, bytes: &[u8]) -> Run<u64> {
        let at = self.fixed.len().next_multiple_of(16);
        if at + bytes.len() > MAX_MEMORY { return cannot("it needs too much memory") }
        self.fixed.resize(at, 0);
        self.fixed.extend_from_slice(bytes);
        Ok(FIXED + at as u64)
    }
    fn bytes(&self, at: u64, size: u64) -> Run<&[u8]> {
        if size == 0 { return Ok(&[]) }
        let (all, from) = if at >= FIXED { (&self.fixed, at - FIXED) } else { (&self.frames, at.wrapping_sub(FRAMES)) };
        match from.checked_add(size).and_then(|to| all.get(from as usize..to as usize)) { Some(b) => Ok(b), None => cannot("it uses memory that is not there while compiling") }
    }
    fn load(&self, at: u64, ty: Ty) -> Run<u64> {
        let mut v = [0; 8];
        let size = ty.size() as usize;
        v[..size].copy_from_slice(self.bytes(at, size as u64)?);
        Ok(u64::from_le_bytes(v))
    }
    fn write(&mut self, at: u64, bytes: &[u8]) -> Run<()> {
        if bytes.is_empty() { return Ok(()) }
        if bytes.len() >= 1 << 10 { self.work(bytes.len() as u64)? }
        // Text and tables are never written.
        match self.frames.get_mut((at.wrapping_sub(FRAMES)) as usize..).and_then(|m| m.get_mut(..bytes.len())) {
            Some(m) => { m.copy_from_slice(bytes); Ok(()) }
            None => cannot("it writes to memory that is not there while compiling"),
        }
    }
    fn store(&mut self, at: u64, ty: Ty, v: u64) -> Run<()> { self.write(at, &v.to_le_bytes()[..ty.size() as usize]) }

    fn text(&mut self, f: &IrFn, n: u32) -> Run<u64> {
        if let Some(at) = self.placed.get(&(f.sym, false, n)) { return Ok(*at) }
        let at = self.place(f.strs[n as usize].as_bytes())?;
        self.placed.insert((f.sym, false, n), at);
        Ok(at)
    }
    fn table(&mut self, f: &IrFn, n: u32) -> Run<u64> {
        if let Some(at) = self.placed.get(&(f.sym, true, n)) { return Ok(*at) }
        let table = &f.tables[n as usize];
        let at = self.place(&table.bytes)?;
        let word = |m: &mut Self, i: u32, add: u64| {
            let i = (at - FIXED) as usize + i as usize;
            let v = u64::from_le_bytes(m.fixed[i..i + 8].try_into().unwrap_or_default());
            m.fixed[i..i + 8].copy_from_slice(&(v + add).to_le_bytes());
        };
        for i in &table.links { word(self, *i, at) }
        for (i, sym) in &table.funcs { word(self, *i, FUNCTIONS + sym.0 as u64) }
        self.placed.insert((f.sym, true, n), at);
        Ok(at)
    }

    /// The value of type `t` at an address.
    fn read(&self, tt: &Types, vars: &Vars, t: Tv, at: u64) -> Run<Arc<Tree>> {
        let t = vars.settle(t);
        if t == UNIT { return Ok(Tree::Parts(NONE, vec![]).into()) }
        if is_128_ty(t) {
            let lo = self.load(at, Ty::U64)? as u128;
            let hi = self.load(at + 8, Ty::U64)? as u128;
            return Ok(Tree::Bits128(lo | (hi << 64)).into());
        }
        if is_single(t) { return Ok(Tree::Bits(self.load(at, crate::check::scalar(t))?).into()) }
        let odd = || cannot(&format!("its value has a `{}` in it, which cannot be kept", tt.show(vars, t)));
        let list = |elem: Tv, from: u64, n: u64| -> Run<Tree> {
            if elem == U8 { return Ok(Tree::Bytes(self.bytes(from, n)?.to_vec())) }
            let size = tt.layout(vars, elem).size;
            if size == 0 && n > 0 { return Ok(Tree::Repeat(self.read(tt, vars, elem, from)?, n)) }
            (0..n).map(|i| self.read(tt, vars, elem, from + i * size)).collect::<Run<Vec<_>>>().map(Tree::List)
        };
        if t == REF_STR {
            let (from, len) = (self.load(at, Ty::Usize)?, self.load(at + 8, Ty::Usize)?);
            return Ok(Tree::Text(String::from_utf8_lossy(self.bytes(from, len)?).into_owned()).into());
        }
        if tt.is_object(t) { return odd() }
        if tt.is_pointer(t) {
            let Some(sym) = self.load(at, Ty::Usize)?.checked_sub(FUNCTIONS).and_then(|s| u32::try_from(s).ok()) else { return odd() };
            return Ok(Tree::Func(SymId(sym)).into())
        }
        let Some(d) = tt.get(t) else {
            let Some(s) = tt.as_struct(t).filter(|s| s.closure.is_none()) else { return odd() };
            // Where something stands while compiling is not where it stands in the program.
            if tt.raw_pointer(t).is_some() && self.load(at, Ty::Usize)? >= FRAMES { return cannot("a pointer to a value cannot be kept in a constant") }
            return self.parts(tt, vars, &tt.shape_of(vars, s), s.variants.is_some(), at);
        };
        match d.kind {
            Kind::Ref => {
                let (to, elem) = (self.load(at, Ty::Usize)?, vars.settle(d.elem));
                if tt.is_object(elem) { return odd() }
                let value: Arc<Tree> = match tt.get(elem) {
                    Some(l) if l.kind == Kind::Slice => list(vars.settle(l.elem), to, self.load(at + 8, Ty::Usize)?)?.into(),
                    _ => self.read(tt, vars, elem, to)?,
                };
                // A copy must not take the place of what can change, for example a part of a static.
                // References to a whole static do not come here, see consts::tree.
                if crate::consts::has_cell(tt, vars, elem, &value) { return cannot("cannot keep a computed reference to interior mutable data in a constant") }
                Ok(Tree::Link(value).into())
            }
            // While compiling there is no memory that it could own.
            Kind::Vec | Kind::String if (0..3).all(|i| self.load(at + i * 8, Ty::Usize).is_ok_and(|v| v == 0)) => Ok(Tree::Parts(NONE, vec![]).into()),
            Kind::Array => list(vars.settle(d.elem), at, d.len).map(Arc::new),
            Kind::Tuple | Kind::Option | Kind::Result => match tt.compound_shape(vars, t, d) { Some(s) => self.parts(tt, vars, &s, d.kind != Kind::Tuple, at), None => odd() },
            _ => odd(),
        }
    }
    fn parts(&self, tt: &Types, vars: &Vars, s: &Shape, choice: bool, at: u64) -> Run<Arc<Tree>> {
        let way = if !choice { NONE } else { s.way(if s.tag == Ty::Unit { 0 } else { self.load(at + s.tag_at.0 as u64, s.tag)? }) };
        let Some((first, count)) = s.ways.get(if way == NONE { 0 } else { way as usize }) else { return cannot("its value is none of its type") };
        let parts = s.parts[*first as usize..][..*count as usize].iter().map(|p| self.read(tt, vars, p.ty, at + p.off as u64));
        Ok(Tree::Parts(way, parts.collect::<Run<Vec<_>>>()?).into())
    }

    // ---------------------------------------------------------------- Running

    fn enter(&mut self, f: Rc<IrFn>, args: Vec<u64>, from: usize) -> Run<Frame> {
        let base = self.frames.len();
        let mut slots = Vec::with_capacity(f.slots.len());
        for s in &f.slots { slots.push(self.room(s.size as u64, s.align as u64)?) }
        let mut locals = args;
        locals.resize(f.locals.len(), 0);
        let next = f.blocks[0].start as usize;
        Ok(Frame { locals, values: vec![0; f.insts.len()], slots, block: 0, next, base, from, f })
    }

    fn run(&mut self, f: Rc<IrFn>, args: Vec<u64>) -> Run<u64> {
        let mut outer: Vec<Frame> = vec![];
        let mut now = self.enter(f, args, 0)?;
        loop {
            let f = now.f.clone();
            let block = &f.blocks[now.block];
            let mut called = None;
            while now.next < block.end as usize {
                let i = now.next;
                now.next += 1;
                let v = |v: Value| now.values[v.0 as usize];
                match &f.insts[i] {
                    Inst::Call { callee, args, .. } => { called = Some((*callee, args.iter().map(|a| v(*a)).collect::<Vec<_>>(), i)); break }
                    Inst::CallAt { args, .. } => {
                        let mut args: Vec<u64> = args.iter().map(|a| v(*a)).collect();
                        let Some(at) = args.pop().and_then(|a| a.checked_sub(FUNCTIONS)) else { return cannot("it calls what is no function") };
                        called = Some((SymId(at as u32), args, i));
                        break;
                    }
                    Inst::Set(l, a) => { let v = v(*a); now.locals[l.0 as usize] = v }
                    inst => {
                        let r = self.step(&f, &now, inst).map_err(|s| match s { Stop::Overflow(m) if outer.is_empty() => Stop::Panic(m), s => s })?;
                        now.values[i] = r
                    }
                }
            }
            if let Some((callee, args, i)) = called {
                self.turn()?;
                if outer.len() + 1 >= MAX_DEPTH { return cannot("calls are too deep inside each other") }
                let f = self.function(callee)?;
                let inner = self.enter(f, args, i)?;
                outer.push(std::mem::replace(&mut now, inner));
                continue;
            }
            let v = |v: Value| now.values[v.0 as usize];
            let to = match &block.term {
                Term::Jump(to) => *to,
                Term::Branch { cond, then, els } => if v(*cond) != 0 { *then } else { *els },
                Term::Return(r) => {
                    let r = r.map_or(0, v);
                    // The value may refer to what the outermost function keeps, as in `&f()`, which then lasts for ever.
                    let Some(before) = outer.pop() else { return Ok(r) };
                    self.frames.truncate(now.base);
                    let from = now.from;
                    now = before;
                    now.values[from] = r;
                    continue;
                }
                Term::Panic { msg, .. } => return Err(Stop::Panic(f.strs[*msg as usize].clone())),
                Term::Unreachable => return cannot("it reaches a place that it should not"),
            };
            let BlockId(to) = to;
            if to as usize <= now.block { self.turn()? }
            (now.block, now.next) = (to as usize, f.blocks[to as usize].start as usize);
        }
    }
    fn turn(&mut self) -> Run<()> {
        self.turns += 1;
        if self.turns > MAX_TURNS { return cannot("it takes too long") }
        Ok(())
    }

    /// To fill and copy so many bytes takes time too.
    fn work(&mut self, bytes: u64) -> Run<()> {
        self.turns = self.turns.saturating_add((bytes >> 10) as u32);
        if self.turns > MAX_TURNS { return cannot("it takes too long") }
        Ok(())
    }

    /// An instruction that neither calls nor sets a local.
    fn step(&mut self, f: &IrFn, now: &Frame, inst: &Inst) -> Run<u64> {
        let v = |v: &Value| now.values[v.0 as usize];
        let at = |a: &Value, off: &i32| v(a).wrapping_add(*off as i64 as u64);
        let float = |a: &Value| f64::from_bits(v(a));
        Ok(match inst {
            Inst::Const { bits, .. } => *bits,
            Inst::Checked => { self.asked.set(true); self.checks as u64 }
            Inst::Get(l) => now.locals[l.0 as usize],
            Inst::Bin { op, ty, a, b, trap, .. } => binary(*op, *ty, v(a), v(b), *trap)?,
            Inst::Cmp { op, ty, a, b } => compare(*op, *ty, v(a), v(b)) as u64,
            Inst::Not { ty, a } => cut(*ty, !v(a)),
            Inst::Neg { ty: Ty::F64, a, .. } => v(a) ^ (1 << 63),
            Inst::Neg { ty: Ty::F32, a, .. } => ((v(a) as u32) ^ (1 << 31)) as u64,
            Inst::Neg { ty, a, trap, .. } => {
                let r = cut(*ty, v(a).wrapping_neg());
                if *trap && r != 0 && r == v(a) { return Err(Stop::Overflow("attempt to negate with overflow".into())) }
                r
            }
            Inst::Cast { from: Ty::Usize, to: Ty::Usize, a } => { debug_assert!(v(a) >> 63 == 0, "neither an address nor a length"); v(a) }
            Inst::Cast { from, to, a } => convert(*from, *to, v(a)),
            Inst::Float { op, ty: Ty::F32, a } => {
                let x = f32::from_bits(v(a) as u32);
                match op { FloatOp::Sqrt => x.sqrt(), FloatOp::Abs => x.abs(), FloatOp::Floor => x.floor(), FloatOp::Ceil => x.ceil(), FloatOp::Trunc => x.trunc(), FloatOp::Round => x.round() }.to_bits() as u64
            }
            Inst::Float { op, ty: _, a } => {
                let x = float(a);
                match op { FloatOp::Sqrt => x.sqrt(), FloatOp::Abs => x.abs(), FloatOp::Floor => x.floor(), FloatOp::Ceil => x.ceil(), FloatOp::Trunc => x.trunc(), FloatOp::Round => x.round() }.to_bits()
            }
            Inst::Fma { ty: Ty::F32, a, b, c } => f32::from_bits(v(a) as u32).mul_add(f32::from_bits(v(b) as u32), f32::from_bits(v(c) as u32)).to_bits() as u64,
            Inst::Fma { a, b, c, .. } => float(a).mul_add(float(b), float(c)).to_bits(),
            Inst::Bit { op, ty, a } => bits_of(*op, *ty, v(a)),
            Inst::Rotate { left, ty, a, b } => {
                let (x, n) = (v(a), ty.bits());
                let by = v(b) as u32 % n;
                let by = if *left { by } else { (n - by) % n };
                cut(*ty, if by == 0 { x } else { x << by | x >> (n - by) })
            }
            Inst::MulHi { ty, a, b } => cut(*ty, (wide(*ty, v(a)).wrapping_mul(wide(*ty, v(b))) as u128 >> ty.bits()) as u64),
            Inst::FnAddr(sym) => FUNCTIONS + sym.0 as u64,
            Inst::SlotAddr(s) => now.slots[s.0 as usize],
            Inst::StrAddr(n) => self.text(f, *n)?,
            Inst::TableAddr(n) => self.table(f, *n)?,
            Inst::Load { ty, addr, off } => self.load(at(addr, off), *ty)?,
            Inst::Store { ty, addr, off, a } => { self.store(at(addr, off), *ty, v(a))?; 0 }
            Inst::Copy { to, from, size, .. } => { let b = self.bytes(v(from), *size as u64)?.to_vec(); self.write(v(to), &b)?; 0 }
            Inst::CallC { f: CFn::Memcpy | CFn::Memmove, args } => { let b = self.bytes(v(&args[1]), v(&args[2]))?.to_vec(); self.write(v(&args[0]), &b)?; 0 }
            Inst::CallC { f: CFn::Fma, args } => f64::from_bits(v(&args[0])).mul_add(f64::from_bits(v(&args[1])), f64::from_bits(v(&args[2]))).to_bits(),
            Inst::CallC { f: CFn::Memset, args } => { let n = v(&args[2]); self.bytes(v(&args[0]), n)?; self.write(v(&args[0]), &vec![v(&args[1]) as u8; n as usize])?; 0 }
            Inst::CallC { f: CFn::Memcmp, args } => {
                let n = v(&args[2]);
                cut(Ty::I32, self.bytes(v(&args[0]), n)?.cmp(self.bytes(v(&args[1]), n)?) as i64 as u64)
            }
            // Nothing goes on here after a panic.
            Inst::CallC { f: CFn::Landing, .. } => 0,
            Inst::Bounds { index, len, .. } if v(index) < v(len) => 0,
            Inst::Bounds { index, len, .. } => return Err(Stop::Panic(format!("index out of bounds: the len is {} but the index is {}", v(len), v(index)))),
            Inst::PanicBytes { addr, len, .. } => return Err(Stop::Panic(String::from_utf8_lossy(self.bytes(v(addr), v(len) & !pon_ir::LASTS)?).into_owned())),
            _ => return cannot("it does something that is only possible while the program runs"),
        })
    }
}

/// The bits of a value of this type, of which none above are set.
fn cut(ty: Ty, v: u64) -> u64 { if ty.bits() >= 64 { v } else { v & ((1 << ty.bits()) - 1) } }

fn binary(op: BinOp, ty: Ty, a: u64, b: u64, trap: bool) -> Run<u64> {
    if ty == Ty::F64 {
        let (a, b) = (f64::from_bits(a), f64::from_bits(b));
        return Ok(match op { BinOp::Add => a + b, BinOp::Sub => a - b, BinOp::Mul => a * b, BinOp::Div => a / b, _ => a % b }.to_bits());
    }
    if ty == Ty::F32 {
        let (a, b) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
        return Ok(match op { BinOp::Add => a + b, BinOp::Sub => a - b, BinOp::Mul => a * b, BinOp::Div => a / b, _ => a % b }.to_bits() as u64);
    }
    let panics = |what: &str| Err(Stop::Panic(format!("attempt to {what}")));
    let overflows = |what: &str| Err(Stop::Overflow(format!("attempt to {what}")));
    let (x, y) = (wide(ty, a), wide(ty, b));
    // Two u64 may exceed an i128, but then they do not fit either.
    let (low, exact, what) = match op {
        BinOp::Add => (a.wrapping_add(b), x + y, "add with overflow"),
        BinOp::Sub => (a.wrapping_sub(b), x - y, "subtract with overflow"),
        BinOp::Mul => (a.wrapping_mul(b), x.saturating_mul(y), "multiply with overflow"),
        BinOp::Div | BinOp::Rem => {
            let div = op == BinOp::Div;
            if y == 0 { return panics(if div { "divide by zero" } else { "calculate the remainder with a divisor of zero" }) }
            if y == -1 && x == -(1 << (ty.bits() - 1)) { return panics(if div { "divide with overflow" } else { "calculate the remainder with overflow" }) }
            return Ok(cut(ty, if div { x / y } else { x % y } as u64));
        }
        BinOp::And => return Ok(a & b),
        BinOp::Or => return Ok(a | b),
        BinOp::Xor => return Ok(a ^ b),
        BinOp::Shl | BinOp::Shr => {
            if trap && b >= ty.bits() as u64 { return overflows(if op == BinOp::Shl { "shift left with overflow" } else { "shift right with overflow" }) }
            let by = b & (ty.bits() as u64 - 1);
            return Ok(cut(ty, if op == BinOp::Shl { a << by } else { (x >> by) as u64 }));
        }
    };
    let low = cut(ty, low);
    if trap && wide(ty, low) != exact { return overflows(what) }
    Ok(low)
}

fn bits_of(op: BitOp, ty: Ty, a: u64) -> u64 {
    let n = ty.bits();
    (match op {
        BitOp::LeadingZeros => a.leading_zeros() - (64 - n),
        BitOp::TrailingZeros => a.trailing_zeros().min(n),
        BitOp::CountOnes => a.count_ones(),
        BitOp::SwapBytes => return a.swap_bytes() >> (64 - n),
        BitOp::ReverseBits => return a.reverse_bits() >> (64 - n),
    }) as u64
}

fn compare(op: CmpOp, ty: Ty, a: u64, b: u64) -> bool {
    let o = match ty {
        Ty::F64 => f64::from_bits(a).partial_cmp(&f64::from_bits(b)),
        Ty::F32 => f32::from_bits(a as u32).partial_cmp(&f32::from_bits(b as u32)),
        _ => Some(wide(ty, a).cmp(&wide(ty, b))),
    };
    match op {
        CmpOp::Eq => o.is_some_and(|o| o.is_eq()), CmpOp::Ne => o.is_none_or(|o| o.is_ne()),
        CmpOp::Lt => o.is_some_and(|o| o.is_lt()), CmpOp::Le => o.is_some_and(|o| o.is_le()),
        CmpOp::Gt => o.is_some_and(|o| o.is_gt()), CmpOp::Ge => o.is_some_and(|o| o.is_ge()),
    }
}

fn convert(from: Ty, to: Ty, v: u64) -> u64 {
    match (from, to) {
        (Ty::F64, Ty::F64) => v,
        (Ty::F32, Ty::F32) => v as u32 as u64,
        (Ty::F64, Ty::F32) => (f64::from_bits(v) as f32).to_bits() as u64,
        (Ty::F32, Ty::F64) => (f32::from_bits(v as u32) as f64).to_bits(),
        (Ty::F64, _) => {
            // Saturates, and turns NaN into 0.
            let (bits, x) = (to.bits(), f64::from_bits(v) as i128);
            let (min, max) = if to.is_signed() { (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1) } else { (0, (1i128 << bits) - 1) };
            cut(to, x.clamp(min, max) as u64)
        }
        (Ty::F32, _) => {
            let (bits, x) = (to.bits(), f32::from_bits(v as u32) as i128);
            let (min, max) = if to.is_signed() { (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1) } else { (0, (1i128 << bits) - 1) };
            cut(to, x.clamp(min, max) as u64)
        }
        (_, Ty::F64) => if from.is_signed() { wide(from, v) as i64 as f64 } else { v as f64 }.to_bits(),
        (_, Ty::F32) => (if from.is_signed() { wide(from, v) as i64 as f32 } else { v as f32 }).to_bits() as u64,
        _ => cut(to, wide(from, v) as u64),
    }
}
