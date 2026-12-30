//! A symbolic checker for register allocation, after the one in regalloc2.
//!
//! While code is emitted, a trace of it is recorded: which register each
//! operand was read from, where each result went, and every move. The checker
//! then follows, along all paths, which values every register and stack slot
//! holds, and complains if an instruction reads a register that need not hold
//! its operand or is of the wrong kind. It shares nothing with the allocator but
//! the instructions.
use crate::cfg::Cfg;
use crate::isel::{Con, FLOAT, Isel};
use crate::ra::{Loc, REMAT, SLOT, survives_calls, survives_calls_for, survives_light_calls, survives_light_calls_for};
use crate::x64::X64Regs;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug)]
pub enum Ev {
    /// An operand is read from a register.
    Use(u32, Loc),
    /// A constant operand of a call or return.
    UseConst(Con, Loc),
    Def(u32, Loc),
    /// dst, src, constant
    Move(Loc, Loc, Con),
    /// The register gets some other value.
    Kill(Loc),
    /// A call.
    Clobber,
    /// The same for `Call::is_light`.
    ClobberLight,
    /// Control may go to a block; with the parameters of that edge given their values.
    Edge(u32, Option<(u32, u32)>),
    /// Control may go to the separate code of an edge.
    Side(u32, u32),
    /// The parameters of an edge get their values.
    Rename(u32, u32),
    /// Control goes to a block, a copy of which follows right here.
    Into(u32),
}

/// Id of a piece of code: a block, or an edge's own code.
type Id = (u32, u32);
const BLOCK: u32 = 2;

#[derive(Default)]
pub struct Trace { blocks: Vec<(Id, Vec<Ev>)> }
impl Trace {
    pub fn clear(&mut self) { self.blocks.clear(); }
    pub fn block(&mut self, b: u32) { self.blocks.push(((b, BLOCK), vec![])); }
    pub fn enter_side(&mut self, b: u32, k: u32) { self.blocks.push(((b, k), vec![])); }
    pub fn push(&mut self, e: Ev) { if let Some(b) = self.blocks.last_mut() { b.1.push(e); } }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Sym { V(u32), C(Con) }
type State = BTreeMap<Loc, BTreeSet<Sym>>;

pub fn check(t: &Trace, cfg: &Cfg, is: &Isel) -> Result<(), String> {
    check_for(false, t, cfg, is)
}

pub fn check_for(x64: bool, t: &Trace, cfg: &Cfg, is: &Isel) -> Result<(), String> {
    let index: BTreeMap<Id, usize> = t.blocks.iter().enumerate().map(|(i, b)| (b.0, i)).collect();
    if index.len() != t.blocks.len() { return Err("a block was emitted twice".into()); }
    let mut states: Vec<Option<State>> = vec![None; t.blocks.len()];
    let mut work = VecDeque::from([0usize]);
    states[0] = Some(State::new());
    let sym = |v: u32| if is.vregs[v as usize].is_const { Sym::C(is.vregs[v as usize].con) } else { Sym::V(v) };
    let rename = |s: &mut State, (b, k): (u32, u32)| {
        let e = is.edges[b as usize][k as usize];
        let list = &is.edge_moves[e.start as usize..e.end as usize];
        for set in s.values_mut() {
            let mut new: BTreeSet<Sym> = set.iter().copied().filter(|x| !list.iter().any(|m| Sym::V(m.0) == *x)).collect();
            for &(p, a) in list {
                if set.contains(&if a.v == crate::NONE { Sym::C(a.c) } else { sym(a.v) }) { new.insert(Sym::V(p)); }
            }
            *set = new;
        }
    };
    while let Some(i) = work.pop_front() {
        let mut s = states[i].clone().unwrap();
        let mut out: Vec<(Id, State)> = vec![];
        for (n, &e) in t.blocks[i].1.iter().enumerate() {
            if let Ev::Use(v, l) | Ev::Def(v, l) = e && l < SLOT && (l >= FLOAT) != is.vregs[v as usize].float {
                return Err(format!("{:?} event {n}: v{v} is in {l}, a register of the other kind", t.blocks[i].0));
            }
            match e {
                Ev::Use(v, l) => if !s.get(&l).is_some_and(|x| x.contains(&sym(v))) {
                    return Err(format!("{:?} event {n}: v{v} read from {l}, which holds {:?}", t.blocks[i].0, s.get(&l)));
                },
                Ev::UseConst(c, l) => if !s.get(&l).is_some_and(|x| x.contains(&Sym::C(c))) {
                    return Err(format!("{:?} event {n}: {c:?} read from {l}, which holds {:?}", t.blocks[i].0, s.get(&l)));
                },
                Ev::Def(v, l) => {
                    // Copies of an earlier value of v are stale now.
                    for x in s.values_mut() { x.remove(&Sym::V(v)); }
                    s.insert(l, BTreeSet::from([sym(v)]));
                }
                Ev::Move(d, src, c) => {
                    let new = if src == REMAT { BTreeSet::from([Sym::C(c)]) } else { s.get(&src).cloned().unwrap_or_default() };
                    s.insert(d, new);
                }
                Ev::Kill(l) => { s.remove(&l); }
                Ev::Clobber => s.retain(|&l, _| if x64 { survives_calls_for::<X64Regs>(l) } else { survives_calls(l) }),
                Ev::ClobberLight => s.retain(|&l, _| if x64 { survives_light_calls_for::<X64Regs>(l) } else { survives_light_calls(l) }),
                Ev::Rename(b, k) => rename(&mut s, (b, k)),
                Ev::Into(_) => {}
                Ev::Side(b, k) => out.push(((b, k), s.clone())),
                Ev::Edge(to, r) => {
                    let mut n = s.clone();
                    if let Some(r) = r { rename(&mut n, r); }
                    out.push(((to, BLOCK), n));
                }
            }
        }
        for (id, new) in out {
            let Some(&j) = index.get(&id) else { return Err(format!("no code for {id:?}")) };
            let merged = match &states[j] {
                None => new,
                Some(old) => old.iter().filter_map(|(l, x)| {
                    let both: BTreeSet<Sym> = x.intersection(new.get(l)?).copied().collect();
                    (!both.is_empty()).then_some((*l, both))
                }).collect(),
            };
            if states[j].as_ref() != Some(&merged) { states[j] = Some(merged); if !work.contains(&j) { work.push_back(j); } }
        }
    }
    // Every edge of the graph has to be in the trace, those of a copy behind its start.
    let all_edges = |b: u32, events: &[Ev]| {
        let end = events.iter().position(|e| matches!(e, Ev::Into(_))).map_or(events.len(), |i| i + 1);
        for (k, &s) in cfg.succs(b).iter().enumerate() {
            let there = events[..end].iter().any(|e| match *e { Ev::Edge(to, _) | Ev::Into(to) => to == s, Ev::Side(_, j) => j == k as u32, _ => false });
            if !there { return Err(format!("block {b} does not go to {s}")); }
        }
        Ok(())
    };
    for &b in &cfg.order {
        let Some(&i) = index.get(&(b, BLOCK)) else { return Err(format!("block {b} was not emitted")) };
        all_edges(b, &t.blocks[i].1)?;
    }
    for (_, events) in &t.blocks {
        for (n, e) in events.iter().enumerate() { if let Ev::Into(b) = *e { all_edges(b, &events[n + 1..])?; } }
    }
    Ok(())
}

/// The selected code and its trace, for failure messages.
pub fn dump(t: &Trace, cfg: &Cfg, is: &Isel) -> String {
    let mut s = String::new();
    for &b in &cfg.order {
        let x = &cfg.blocks[b as usize];
        s += &format!("b{b} depth {} freq {} idom b{} -> {:?}\n", x.depth, x.freq, x.idom, cfg.succs(b));
        let span = is.spans[b as usize];
        for i in span.start..span.end { s += &format!("  {i}: {:x?}\n", is.code[i as usize]); }
        for k in 0..cfg.succs(b).len() {
            let e = is.edges[b as usize][k];
            s += &format!("  edge {k}: {:?}\n", &is.edge_moves[e.start as usize..e.end as usize]);
        }
    }
    for (id, evs) in &t.blocks { s += &format!("{id:?}\n"); for (n, e) in evs.iter().enumerate() { s += &format!("  {n}: {e:?}\n"); } }
    s
}

/// The optimizer's random programs, which have both kinds of registers.
#[cfg(test)]
#[path = "../../pon_opt/tests/common/random.rs"]
#[allow(dead_code)]
mod random;
#[cfg(test)]
fn mask(ty: pon_ir::Ty) -> u64 { pon_ssa::interp::mask(ty, !0) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Emitter;

    /// The checker has to notice wrong code, or passing it proves nothing.
    #[test]
    fn notices_mistakes() {
        // Per kind of register and of mistake: made and missed.
        let mut count = [[[0; 2]; 3]; 2];
        for f in (0..200).flat_map(|seed| random::program(seed).funcs) {
            let f = pon_opt::optimize(&f, &|_| None, Default::default()).func;
            let mut e = Emitter::default();
            e.out.trace = Some(Trace::default());
            e.run(&f, pon_ir::Platform::host().os() == pon_ir::Os::Linux);
            let mut t = e.out.trace.take().unwrap();
            check(&t, &e.cfg, &e.isel).unwrap();
            // Each try checks the whole function again.
            if t.blocks.iter().map(|b| b.1.len()).sum::<usize>() > 250 { continue; }
            for b in 0..t.blocks.len() {
                for n in 0..t.blocks[b].1.len() {
                    let old = t.blocks[b].1[n];
                    let float = |l: Loc| (FLOAT..SLOT).contains(&l);
                    let wrong = match old {
                        // An operand read from another register, and from one of the other kind.
                        Ev::Use(v, l) if l < SLOT => vec![(0, float(l), Ev::Use(v, l & FLOAT | (l + 1) % 16)), (1, float(l), Ev::Use(v, l ^ FLOAT))],
                        // A move of something else. One left out may not matter: the
                        // register can hold the same constant already.
                        Ev::Move(d, s, _) if s != d => vec![(2, float(d) || float(s), Ev::Kill(d))],
                        _ => continue,
                    };
                    for (kind, float, new) in wrong {
                        t.blocks[b].1[n] = new;
                        let c = &mut count[float as usize][kind];
                        c[0] += 1;
                        c[1] += check(&t, &e.cfg, &e.isel).is_ok() as i32;
                    }
                    t.blocks[b].1[n] = old;
                }
            }
        }
        println!("{count:?}");
        // The other register may hold the same value, but hardly ever. Some moves
        // are useless: the allocator loaded a value again that nothing needs there.
        for [[a, missed], [b, other], [c, moves]] in count {
            assert!(a > 150 && missed * 50 <= a && b > 150 && other == 0 && c > 50 && moves * 50 <= c);
        }
    }

    /// The end of a loop is written once more for each way to it. The checker follows these copies as it does all other code.
    #[test]
    fn follows_copies() {
        let src = "fn f(ops: &[u8], n: u64) -> u64 {
            let (mut at, mut a, mut b, mut turns) = (0, n, 1u64, 0u32);
            while at < ops.len() {
                match ops[at] {
                    0 => a = a.wrapping_mul(b),
                    1 => { b = a ^ 7; turns += 1; }
                    2 => { let c = a; a = b; b = c; }
                    3 => if a % 3 == 0 { b += a; } else { a >>= 1; },
                    4 => { at += 2; continue; }
                    _ => { b = b.rotate_left(3); }
                }
                at += 1;
            }
            a ^ b + turns as u64
        }";
        let items = pon_front::scan(src).unwrap();
        let mut sigs = pon_front::Sigs::new();
        for i in &items { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())); }
        let ir = pon_front::lower_fn(src, &items[0], &sigs).unwrap().ir;
        let f = pon_opt::optimize(&ir, &|_| None, pon_opt::Options { overflow_checks: false, ..Default::default() }).func;
        for platform in [pon_ir::Platform::host(), pon_ir::Platform::LinuxX64] {
            let mut e = Emitter::default();
            let x64 = platform.arch() == pon_ir::Arch::X64;
            let mut t = if x64 {
                e.x64_out.trace = Some(Trace::default());
                e.run_x64(&f, true);
                e.x64_out.trace.take().unwrap()
            } else {
                e.out.trace = Some(Trace::default());
                e.run(&f, platform.os() == pon_ir::Os::Linux);
                e.out.trace.take().unwrap()
            };
            let ok = |t: &Trace, e: &Emitter| check_for(x64, t, &e.cfg, &e.isel).is_ok();
            assert!(ok(&t, &e));
            let (mut copies, mut wrong, mut missed) = (0, 0, 0);
            for b in 0..t.blocks.len() {
                let all = t.blocks[b].1.clone();
                let Some(n) = all.iter().position(|e| matches!(e, Ev::Into(_))) else { continue };
                copies += 1;
                // It is not told of, it does not go on, or one of its ways is missing.
                let without = |x: usize| { let mut a = all.clone(); a.remove(x); a };
                let mut bad = vec![without(n), all[..=n].to_vec()];
                bad.extend((n + 1..all.len()).filter(|&i| matches!(all[i], Ev::Edge(..) | Ev::Side(..))).map(without));
                for events in bad {
                    t.blocks[b].1 = events;
                    assert!(!ok(&t, &e), "block {b}");
                }
                // An operand in the copy is read from another register.
                for i in n + 1..all.len() {
                    let Ev::Use(v, l) = all[i] else { continue };
                    if l >= FLOAT { continue }
                    t.blocks[b].1 = all.clone();
                    t.blocks[b].1[i] = Ev::Use(v, (l + 1) % 16);
                    wrong += 1;
                    missed += ok(&t, &e) as i32;
                }
                t.blocks[b].1 = all;
            }
            println!("{copies} copies, {wrong} wrong, {missed} missed");
            assert!(copies >= 3 && wrong >= 3 && missed == 0, "{copies} {wrong} {missed}");
        }
    }
}
