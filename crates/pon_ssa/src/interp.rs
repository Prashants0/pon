//! A slow, simple definition of what the representation means, for tests.
use crate::mem::{Memory, debug_text, text};
use crate::*;
use std::collections::HashMap;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stop {
    /// Message as rustc words it, with its location.
    Panic(String, Loc),
    /// The step or call-depth limit was reached.
    Limit,
    /// The program ended itself with this code.
    Exit(i32),
    /// The function itself is wrong, such as reaching `Unreachable`.
    Broken(String),
}

/// What running code can change, for this interpreter and the one in `ir`.
pub struct State { pub stdout: String, pub stderr: String, pub steps: u64, pub mem: Memory, depth: u32, strs: HashMap<(SymId, u32), u64> }

pub struct Interp<'a> { pub funcs: &'a HashMap<SymId, Func>, pub state: State }

pub fn mask(ty: Ty, v: u64) -> u64 { if ty.bits() >= 64 { v } else { v & ((1 << ty.bits()) - 1) } }
/// The mathematical value of `bits` in `ty`.
pub fn wide(ty: Ty, bits: u64) -> i128 {
    match ty {
        Ty::I8 => bits as i8 as i128, Ty::I16 => bits as i16 as i128,
        Ty::I32 => bits as i32 as i128, Ty::I64 => bits as i64 as i128, _ => bits as i128,
    }
}
/// The same bits for every NaN, whose sign and payload nothing in Pon can see.
pub fn same(ty: Ty, bits: u64) -> u64 { if ty == Ty::F64 && f64::from_bits(bits).is_nan() { f64::NAN.to_bits() } else { bits } }
/// Is it true that `a op b`?
pub fn cmp(op: CmpOp, ty: Ty, a: u64, b: u64) -> bool {
    let o = if ty == Ty::F64 { f64::from_bits(a).partial_cmp(&f64::from_bits(b)) } else { Some(wide(ty, a).cmp(&wide(ty, b))) };
    match (op, o) {
        (CmpOp::Ne, None) => true,
        (_, None) => false,
        (CmpOp::Eq, Some(o)) => o.is_eq(), (CmpOp::Ne, Some(o)) => o.is_ne(), (CmpOp::Lt, Some(o)) => o.is_lt(),
        (CmpOp::Le, Some(o)) => o.is_le(), (CmpOp::Gt, Some(o)) => o.is_gt(), (CmpOp::Ge, Some(o)) => o.is_ge(),
    }
}
/// Rust `as`.
pub fn cast(from: Ty, to: Ty, a: u64) -> u64 {
    match (from, to) {
        (Ty::F64, Ty::F64) => a,
        (Ty::F64, _) => {
            // Saturates at limits beyond those of every type, then again.
            let x = f64::from_bits(a) as i128;
            let (min, max) = limits(to);
            mask(to, x.clamp(min, max) as u64)
        }
        (_, Ty::F64) => (wide(from, a) as f64).to_bits(),
        _ => mask(to, wide(from, a) as u64),
    }
}
/// Smallest and largest value of an integer type.
pub fn limits(ty: Ty) -> (i128, i128) {
    if ty.is_signed() { (-(1i128 << (ty.bits() - 1)), (1i128 << (ty.bits() - 1)) - 1) } else { (0, (1i128 << ty.bits()) - 1) }
}
pub fn float(op: FloatOp, a: u64) -> u64 {
    let x = f64::from_bits(a);
    match op {
        FloatOp::Sqrt => x.sqrt(), FloatOp::Abs => x.abs(), FloatOp::Floor => x.floor(),
        FloatOp::Ceil => x.ceil(), FloatOp::Trunc => x.trunc(), FloatOp::Round => x.round(),
    }.to_bits()
}
/// A pure C function, or None for the others.
pub fn pure(f: CFn, a: &[u64]) -> Option<u64> {
    let x = f64::from_bits(*a.first()?);
    let y = f64::from_bits(*a.get(1).unwrap_or(&0));
    Some(match f {
        CFn::Pow => x.powf(y), CFn::Atan2 => x.atan2(y), CFn::Sin => x.sin(), CFn::Cos => x.cos(), CFn::Tan => x.tan(),
        CFn::Exp => x.exp(), CFn::Ln => x.ln(), CFn::Log2 => x.log2(), CFn::Log10 => x.log10(),
        _ => return None,
    }.to_bits())
}

/// Evaluate a binary operation, or say how it panics.
pub fn bin(op: BinOp, ty: Ty, a: u64, b: u64, trap: bool) -> Result<u64, &'static str> {
    if ty == Ty::F64 {
        let (x, y) = (f64::from_bits(a), f64::from_bits(b));
        return Ok(match op {
            BinOp::Add => x + y, BinOp::Sub => x - y, BinOp::Mul => x * y, BinOp::Div => x / y, BinOp::Rem => x % y,
            _ => unreachable!("{op:?} of F64"),
        }.to_bits());
    }
    let (x, y) = (wide(ty, a), wide(ty, b));
    let (min, max) = limits(ty);
    let fit = |r: i128, msg| if trap && (r < min || r > max) { Err(msg) } else { Ok(mask(ty, r as u64)) };
    match op {
        BinOp::Add => fit(x + y, "attempt to add with overflow"),
        BinOp::Sub => fit(x - y, "attempt to subtract with overflow"),
        BinOp::Mul => match x.checked_mul(y) {
            Some(r) => fit(r, "attempt to multiply with overflow"),
            None if trap => Err("attempt to multiply with overflow"),
            None => Ok(mask(ty, a.wrapping_mul(b))),
        },
        BinOp::Div if y == 0 => Err("attempt to divide by zero"),
        BinOp::Rem if y == 0 => Err("attempt to calculate the remainder with a divisor of zero"),
        BinOp::Div if x / y > max => Err("attempt to divide with overflow"),
        BinOp::Rem if x / y > max => Err("attempt to calculate the remainder with overflow"),
        BinOp::Div => Ok(mask(ty, (x / y) as u64)),
        BinOp::Rem => Ok(mask(ty, (x % y) as u64)),
        BinOp::And => Ok(a & b),
        BinOp::Or => Ok(a | b),
        BinOp::Xor => Ok(a ^ b),
        BinOp::Shl | BinOp::Shr => {
            if trap && b >= ty.bits() as u64 {
                return Err(if op == BinOp::Shl { "attempt to shift left with overflow" } else { "attempt to shift right with overflow" });
            }
            let s = b & (ty.bits() as u64 - 1);
            Ok(mask(ty, if op == BinOp::Shl { a << s } else { (x >> s) as u64 }))
        }
    }
}

impl State {
    pub fn new(steps: u64) -> State { State { stdout: String::new(), stderr: String::new(), steps, mem: Memory::default(), depth: 0, strs: HashMap::new() } }

    /// Begin a call: addresses of its slots.
    pub fn enter(&mut self, slots: &[Slot]) -> Result<Vec<u64>, Stop> {
        if self.depth >= 200 { return Err(Stop::Limit); }
        self.depth += 1;
        slots.iter().map(|s| self.mem.alloc(s.size as usize).ok_or(Stop::Limit)).collect()
    }

    pub fn leave(&mut self, slots: Vec<u64>) {
        for s in slots { self.mem.end(s) }
        self.depth -= 1;
    }

    pub fn step(&mut self) -> Result<(), Stop> {
        if self.steps == 0 { return Err(Stop::Limit); }
        self.steps -= 1;
        Ok(())
    }

    /// `Inst::StrAddr`.
    pub fn str_addr(&mut self, sym: SymId, n: u32, text: &str) -> Result<u64, Stop> {
        // Another version of the function may have other strings.
        if let Some(&at) = self.strs.get(&(sym, n)) && self.mem.read(at, text.len() as u64) == Ok(text.as_bytes()) { return Ok(at) }
        let at = self.mem.constant(text.as_bytes()).ok_or(Stop::Limit)?;
        self.strs.insert((sym, n), at);
        Ok(at)
    }

    /// `Inst::Format` and `Inst::FormatFixed`.
    pub fn format(&mut self, text: &str, buf: u64) -> Result<u64, Stop> {
        self.mem.write(buf, text.as_bytes()).map_err(Stop::Broken)?;
        Ok(text.len() as u64)
    }

    /// `Inst::PanicBytes`.
    pub fn panic_bytes(&self, at: u64, len: u64, loc: Loc) -> Stop {
        match self.mem.read(at, len) { Ok(b) => Stop::Panic(String::from_utf8_lossy(b).into(), loc), Err(e) => Stop::Broken(e) }
    }

    pub fn print_bytes(&mut self, at: u64, len: u64) -> Result<(), Stop> {
        let b = self.mem.read(at, len).map_err(Stop::Broken)?;
        self.stdout.push_str(&String::from_utf8_lossy(b));
        Ok(())
    }

    /// `Inst::CallC`.
    pub fn c(&mut self, f: CFn, a: &[u64]) -> Result<u64, Stop> {
        let broken = |e| Stop::Broken(format!("{f:?}: {e}"));
        match f {
            CFn::Malloc => return self.mem.malloc(a[0]).ok_or(Stop::Limit),
            CFn::Calloc => {
                let n = a[0].checked_mul(a[1]).ok_or(Stop::Limit)?;
                let at = self.mem.malloc(n).ok_or(Stop::Limit)?;
                self.mem.write(at, &vec![0; n as usize]).map_err(broken)?;
                return Ok(at);
            }
            CFn::Write => {
                let b = self.mem.read(a[1], a[2]).map_err(broken)?;
                self.stderr.push_str(&String::from_utf8_lossy(b));
                return Ok(a[2]);
            }
            CFn::Exit => return Err(Stop::Exit(a[0] as i32)),
            CFn::Realloc => return self.mem.realloc(a[0], a[1]).map_err(broken)?.ok_or(Stop::Limit),
            CFn::Free => self.mem.free(a[0]),
            CFn::Memcpy => self.mem.copy_apart(a[0], a[1], a[2], 1),
            CFn::Memmove => self.mem.copy(a[0], a[1], a[2]),
            CFn::Memset if a[2] > mem::LIMIT as u64 => Err("too long".into()),
            CFn::Memset => self.mem.write(a[0], &vec![a[1] as u8; a[2] as usize]),
            CFn::Memcmp => {
                let o = self.mem.read(a[0], a[2]).map_err(broken)?.cmp(self.mem.read(a[1], a[2]).map_err(broken)?);
                return Ok(mask(Ty::I32, o as i8 as u64));
            }
            CFn::Strtod => {
                let mut text = String::new();
                loop {
                    match self.mem.read(a[0] + text.len() as u64, 1).map_err(broken)?[0] { 0 => break, b => text.push(b as char) }
                }
                return text.parse::<f64>().map(f64::to_bits).map_err(|e| broken(e.to_string()));
            }
            _ => return pure(f, a).ok_or_else(|| Stop::Broken(format!("{f:?} without arguments"))),
        }.map_err(broken)?;
        Ok(0)
    }
}

impl<'a> Interp<'a> {
    pub fn new(funcs: &'a HashMap<SymId, Func>, steps: u64) -> Self { Interp { funcs, state: State::new(steps) } }

    pub fn call(&mut self, sym: SymId, args: &[u64]) -> Result<u64, Stop> {
        let f = self.funcs.get(&sym).ok_or_else(|| Stop::Broken(format!("no body for {sym:?}")))?;
        let slots = self.state.enter(&f.slots)?;
        let r = self.run(f, args, &slots);
        self.state.leave(slots);
        r
    }

    fn run(&mut self, f: &Func, args: &[u64], slots: &[u64]) -> Result<u64, Stop> {
        let mut val = vec![0u64; f.nodes.len()];
        // Values read from bytes that were never written. The optimizer may
        // move them (Load, Store, block parameters), but nothing may use them.
        let mut undefined = vec![false; f.nodes.len()];
        let (mut b, mut incoming) = (0usize, args.iter().map(|&a| (a, false)).collect::<Vec<_>>());
        loop {
            let bl = &f.blocks[b];
            for (p, a) in bl.params.iter().zip(&incoming) { (val[p.0 as usize], undefined[p.0 as usize]) = *a; }
            for &v in &bl.nodes {
                self.state.step()?;
                let node = f.node(v);
                let g = |x: Value| val[x.0 as usize];
                undefined[v.0 as usize] = false;
                if let Op::Store { addr, off, a } = node.op && undefined[a.0 as usize] && !undefined[addr.0 as usize] {
                    self.state.mem.store_undefined(f.ty(a), g(addr).wrapping_add_signed(off as i64)).map_err(Stop::Broken)?;
                    continue;
                }
                if let Op::Packet { kind: Packet::Fill, lane, a, b: Some(x), .. } = node.op
                    && undefined[x.0 as usize] && !undefined[a.0 as usize] {
                    for off in (0..16).step_by(lane.size() as usize) {
                        self.state.mem.store_undefined(lane, g(a).wrapping_add(off)).map_err(Stop::Broken)?;
                    }
                    continue;
                }
                let mut bad = None;
                node.op.operands(&f.pool, |x| if undefined[x.0 as usize] { bad = Some(x) });
                if let Some(x) = bad { return Err(Stop::Broken(format!("{v:?} uses {x:?}, which was read from memory never written"))) }
                let r = match node.op {
                    Op::Param => return Err(Stop::Broken("parameter in a body".into())),
                    Op::Const(c) => c,
                    Op::Bin { op, a, b, trap, loc } => bin(op, node.ty, g(a), g(b), trap).map_err(|m| Stop::Panic(m.into(), loc))?,
                    Op::DivUnchecked { a, b } => bin(BinOp::Div, node.ty, g(a), g(b), true).map_err(|m| Stop::Broken(m.into()))?,
                    Op::RemUnchecked { a, b } => bin(BinOp::Rem, node.ty, g(a), g(b), true).map_err(|m| Stop::Broken(m.into()))?,
                    Op::Cmp { op, a, b } => {
                        cmp(op, f.ty(a), g(a), g(b)) as u64
                    }
                    Op::Not(a) => mask(node.ty, !g(a)),
                    Op::Neg { a, .. } if node.ty == Ty::F64 => g(a) ^ 1 << 63,
                    Op::Neg { a, trap, loc } => {
                        if trap && g(a) == 1 << (node.ty.bits() - 1) { return Err(Stop::Panic("attempt to negate with overflow".into(), loc)); }
                        mask(node.ty, g(a).wrapping_neg())
                    }
                    Op::Cast(a) => cast(f.ty(a), node.ty, g(a)),
                    Op::Float { op, a } => float(op, g(a)),
                    Op::Select { cond, a, b } => if g(cond) != 0 { g(a) } else { g(b) },
                    Op::MulHi { a, b } => {
                        let (x, y) = (g(a), g(b));
                        let hi = if node.ty.is_signed() { ((wide(node.ty, x) * wide(node.ty, y)) >> node.ty.bits()) as u64 }
                            else { ((x as u128 * y as u128) >> node.ty.bits()) as u64 };
                        mask(node.ty, hi)
                    }
                    Op::Call { callee, args } => {
                        let a: Vec<u64> = f.args(args).iter().map(|&x| g(x)).collect();
                        self.call(callee, &a)?
                    }
                    Op::CallC { f: c, args } => {
                        let a: Vec<u64> = f.args(args).iter().map(|&x| g(x)).collect();
                        self.state.c(c, &a)?
                    }
                    Op::SlotAddr(s) => slots[s.0 as usize],
                    Op::StrAddr(s) => self.state.str_addr(f.sym, s, &f.strs[s as usize])?,
                    Op::Load { addr, off } => {
                        let r = self.state.mem.load_any(node.ty, g(addr).wrapping_add_signed(off as i64)).map_err(Stop::Broken)?;
                        undefined[v.0 as usize] = r.is_none();
                        r.unwrap_or(0)
                    }
                    Op::Store { addr, off, a } => { self.state.mem.store(f.ty(a), g(addr).wrapping_add_signed(off as i64), g(a)).map_err(Stop::Broken)?; 0 }
                    Op::Packet { kind, lane, a, b, c } => {
                        let mut lanes = [None; 16];
                        let mut r = 0u64;
                        let size = lane.size() as u64;
                        for (i, x) in lanes[..16 / size as usize].iter_mut().enumerate() {
                            let load = |v| self.state.mem.load(lane, g(v).wrapping_add(i as u64 * size)).map_err(Stop::Broken);
                            match kind {
                                Packet::Sum => r = mask(node.ty, r.wrapping_add(cast(lane, node.ty, load(a)?))),
                                Packet::Count(op) => r += cmp(op, lane, load(a)?, g(b.unwrap())) as u64,
                                Packet::Min | Packet::Max => {
                                    let y = load(a)?;
                                    if i == 0 || cmp(CmpOp::Lt, lane, y, r) == (kind == Packet::Min) { r = y }
                                }
                                Packet::Fill => *x = Some(g(b.unwrap())),
                                Packet::Copy => *x = self.state.mem.load_any(lane, g(b.unwrap()).wrapping_add(i as u64 * size)).map_err(Stop::Broken)?,
                                Packet::Zip(op) => *x = Some(bin(op, lane, load(b.unwrap())?, load(c.unwrap())?, false).map_err(|e| Stop::Broken(e.into()))?),
                            }
                        }
                        if kind.stores() {
                            for (i, x) in lanes[..16 / size as usize].iter().enumerate() {
                                let at = g(a).wrapping_add(i as u64 * size);
                                match *x {
                                    Some(y) => self.state.mem.store(lane, at, y),
                                    None => self.state.mem.store_undefined(lane, at),
                                }.map_err(Stop::Broken)?;
                            }
                        }
                        r
                    }
                    Op::Copy { to, from, size, align } => { self.state.mem.copy_apart(g(to), g(from), size as u64, align).map_err(Stop::Broken)?; 0 }
                    Op::Bounds { index, len, loc } => {
                        let (i, n) = (g(index), g(len));
                        if i >= n { return Err(Stop::Panic(format!("index out of bounds: the len is {n} but the index is {i}"), loc)) }
                        0
                    }
                    Op::PrintFixed { a, digits } => { self.state.stdout.push_str(&format!("{:.*}", digits as usize, f64::from_bits(g(a)))); 0 }
                    Op::PrintBytes { addr, len } => { self.state.print_bytes(g(addr), g(len))?; 0 }
                    Op::Format { a, debug, buf } => self.state.format(&if debug { debug_text(f.ty(a), g(a)) } else { text(f.ty(a), g(a)) }, g(buf))?,
                    Op::FormatFixed { a, digits, buf } => self.state.format(&format!("{:.*}", digits as usize, f64::from_bits(g(a))), g(buf))?,
                    Op::PanicBytes { addr, len, loc } => return Err(self.state.panic_bytes(g(addr), g(len), loc)),
                    Op::PrintStr(s) => { self.state.stdout.push_str(&f.strs[s as usize]); 0 }
                    Op::PrintVal(a) => { self.state.stdout.push_str(&text(f.ty(a), g(a))); 0 }
                };
                val[v.0 as usize] = r;
            }
            self.state.step()?;
            if let Term::Branch { cond: v, .. } | Term::Return(Some(v)) = &bl.term && undefined[v.0 as usize] {
                return Err(Stop::Broken(format!("{v:?} was read from memory never written")));
            }
            let e = match &bl.term {
                Term::Jump(e) => e,
                Term::Branch { cond, then, els } => if val[cond.0 as usize] != 0 { then } else { els },
                Term::Return(v) => return Ok(v.map_or(0, |v| val[v.0 as usize])),
                Term::Panic { msg, loc } => return Err(Stop::Panic(f.strs[*msg as usize].clone(), *loc)),
                Term::Unreachable => return Err(Stop::Broken("reached Unreachable".into())),
            };
            incoming = e.args.iter().map(|v| (val[v.0 as usize], undefined[v.0 as usize])).collect();
            b = e.to.0 as usize;
        }
    }
}
