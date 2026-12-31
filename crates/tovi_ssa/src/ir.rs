//! The meaning of `tovi_ir`, as a slow and simple interpreter for tests.
use crate::Loc;
use crate::interp::{State, Stop, bin, bit, called, cast, cmp, float, fma, fn_addr, mask, mul_hi, promised, rotate};
use crate::mem::{debug_text, text};
use tovi_ir::*;

/// `checks: false` ignores `trap`, as release builds do.
pub struct Interp<'a> { pub funcs: &'a [IrFn], pub checks: bool, pub state: State }

impl<'a> Interp<'a> {
    pub fn new(funcs: &'a [IrFn], checks: bool, steps: u64) -> Self { Interp { funcs, checks, state: State::new(steps) } }

    pub fn call(&mut self, sym: SymId, args: &[u64]) -> Result<u64, Stop> {
        let f = self.funcs.iter().find(|f| f.sym == sym).ok_or_else(|| Stop::Broken(format!("no body for {sym:?}")))?;
        if args.len() != f.param_count as usize { return Err(Stop::Broken(format!("{} arguments for {} parameters", args.len(), f.param_count))) }
        let slots = self.state.enter(&f.slots)?;
        let r = self.run(f, args, &slots);
        self.state.leave(slots);
        r
    }

    fn run(&mut self, f: &IrFn, args: &[u64], slots: &[u64]) -> Result<u64, Stop> {
        // Locals that are read before they are set count as 0.
        let mut locals = vec![0u64; f.locals.len()];
        locals[..args.len()].copy_from_slice(args);
        let mut vals = vec![0u64; f.insts.len()];
        let mut b = &f.blocks[0];
        loop {
            for i in b.start as usize..b.end as usize {
                self.state.step()?;
                let v = |v: &Value| vals[v.0 as usize];
                let at = |addr: &Value, off: &i32| v(addr).wrapping_add_signed(*off as i64);
                let loc = |pos: &Pos| Loc { func: f.sym, pos: *pos };
                let s = &mut self.state;
                vals[i] = match &f.insts[i] {
                    Inst::Const { bits, .. } => *bits,
                    Inst::Checked => self.checks as u64,
                    Inst::Get(l) => locals[l.0 as usize],
                    Inst::Set(l, a) => { locals[l.0 as usize] = v(a); 0 }
                    Inst::Bin { op, ty, a, b, trap, pos } => bin(*op, *ty, v(a), v(b), *trap && self.checks).map_err(|m| Stop::Panic(m.into(), loc(pos)))?,
                    Inst::Cmp { op, ty, a, b } => cmp(*op, *ty, v(a), v(b)) as u64,
                    Inst::Not { ty, a } => mask(*ty, !v(a)),
                    Inst::Neg { ty: Ty::F64, a, .. } => v(a) ^ 1 << 63,
                    Inst::Neg { ty: Ty::F32, a, .. } => v(a) ^ 1 << 31,
                    Inst::Neg { ty, a, trap, pos } => {
                        if *trap && self.checks && v(a) == 1 << (ty.bits() - 1) { return Err(Stop::Panic("attempt to negate with overflow".into(), loc(pos))) }
                        mask(*ty, v(a).wrapping_neg())
                    }
                    Inst::Cast { from: Ty::Usize, to: Ty::Usize, a } => promised(v(a)),
                    Inst::Cast { from, to, a } => cast(*from, *to, v(a)),
                    Inst::Float { op, ty, a } => float(*op, *ty, v(a)),
                    Inst::Fma { ty, a, b, c } => fma(*ty, v(a), v(b), v(c)),
                    Inst::Bit { op, ty, a } => bit(*op, *ty, v(a)),
                    Inst::Rotate { left, ty, a, b } => rotate(*left, *ty, v(a), v(b)),
                    Inst::MulHi { ty, a, b } => mul_hi(*ty, v(a), v(b)),
                    Inst::Call { callee, args, caller, .. } => {
                        let args: Vec<u64> = args.iter().map(v).collect();
                        self.call(*callee, &args).map_err(|s| s.seen_from(loc(caller)))?
                    }
                    Inst::FnAddr(sym) => fn_addr(*sym),
                    Inst::CallAt { args, .. } => {
                        let mut args: Vec<u64> = args.iter().map(v).collect();
                        let to = called(args.pop())?;
                        self.call(to, &args)?
                    }
                    Inst::Atomic { op, ty, args } => s.atomic(*op, *ty, &args.iter().map(v).collect::<Vec<_>>())?,
                    Inst::CallC { f, args } => s.c(*f, &args.iter().map(v).collect::<Vec<_>>())?,
                    Inst::SlotAddr(n) => slots[n.0 as usize],
                    Inst::StrAddr(n) => s.str_addr(f.sym, *n, &f.strs[*n as usize])?,
                    Inst::TableAddr(n) => s.table_addr(&f.tables[*n as usize])?,
                    Inst::Load { ty, addr, off } => s.mem.load(*ty, at(addr, off)).map_err(Stop::Broken)?,
                    Inst::Store { ty, addr, off, a } => { s.mem.store(*ty, at(addr, off), v(a)).map_err(Stop::Broken)?; 0 }
                    Inst::Copy { to, from, size, align } => { s.mem.copy_apart(v(to), v(from), *size as u64, *align).map_err(Stop::Broken)?; 0 }
                    Inst::Bounds { index, len, pos } => {
                        let (i, n) = (v(index), v(len));
                        if i >= n { return Err(Stop::Panic(format!("index out of bounds: the len is {n} but the index is {i}"), loc(pos))) }
                        0
                    }
                    Inst::Format { ty, a, debug, buf } => s.format(&if *debug { debug_text(*ty, v(a)) } else { text(*ty, v(a)) }, v(buf))?,
                    Inst::FormatFixed { a, digits, buf } => s.format(&format!("{:.*}", *digits as usize, f64::from_bits(v(a))), v(buf))?,
                    Inst::PanicBytes { addr, len, pos } => return Err(s.panic_bytes(v(addr), v(len), loc(pos))),
                    Inst::PrintStr(n) => { s.stdout.push_str(&f.strs[*n as usize]); 0 }
                    Inst::PrintVal { ty, a } => { s.stdout.push_str(&text(*ty, v(a))); 0 }
                    Inst::PrintFixed { a, digits } => { s.stdout.push_str(&format!("{:.*}", *digits as usize, f64::from_bits(v(a)))); 0 }
                    Inst::PrintBytes { addr, len } => { s.print_bytes(v(addr), v(len))?; 0 }
                };
            }
            self.state.step()?;
            let next = match &b.term {
                Term::Jump(t) => t,
                Term::Branch { cond, then, els } => if vals[cond.0 as usize] != 0 { then } else { els },
                Term::Return(v) => return Ok(v.map_or(0, |v| vals[v.0 as usize])),
                Term::Panic { msg, pos } => return Err(Stop::Panic(f.strs[*msg as usize].clone(), Loc { func: f.sym, pos: *pos })),
                Term::Unreachable => return Err(Stop::Broken("reached Unreachable".into())),
            };
            b = &f.blocks[next.0 as usize];
        }
    }
}
