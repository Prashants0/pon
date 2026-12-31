//! Shared by the tests: the comparison of every stage of the optimizer with
//! the meaning of the IR, which `tovi_ssa` defines.
#![allow(dead_code)]
pub mod build;
pub mod random;

use tovi_ir::*;
use tovi_opt::{Options, claims, optimize_traced};
use tovi_ssa::{Func, Loc, interp::{self, Interp, Stop}, ir};
use std::collections::HashMap;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum End { Value(u64), Panic(String, Loc), Exit(i32), GaveUp, Broken(String) }

pub fn mask(ty: Ty) -> u64 { interp::mask(ty, !0) }

fn end(r: Result<u64, Stop>, ret: Ty) -> End {
    match r {
        // The sign and payload of a NaN are nobody's business.
        Ok(v) => End::Value(interp::same(ret, v)),
        Err(Stop::Panic(m, l)) => End::Panic(m, l),
        Err(Stop::Exit(code)) => End::Exit(code),
        Err(Stop::Limit) => End::GaveUp,
        Err(Stop::Broken(m)) => End::Broken(m),
    }
}

pub fn run_ir(funcs: &[IrFn], sym: SymId, args: &[u64], checks: bool, fuel: u64) -> (String, End) {
    let ret = funcs.iter().find(|f| f.sym == sym).map_or(Ty::Unit, |f| f.ret);
    let mut m = ir::Interp::new(funcs, checks, fuel);
    let r = m.call(sym, args);
    (m.state.stdout + "|" + &m.state.stderr, end(r, ret))
}

/// Also returns the number of steps taken.
pub fn run_ssa(funcs: &HashMap<SymId, Func>, sym: SymId, args: &[u64], steps: u64, claims: &HashMap<SymId, Claims>) -> (String, End, u64) {
    let mut i = Interp::new(funcs, steps);
    i.claims = Some(claims);
    let r = i.call(sym, args);
    (i.state.stdout + "|" + &i.state.stderr, end(r, funcs.get(&sym).map_or(Ty::Unit, |f| f.ret)), steps - i.state.steps)
}

/// Smallest and largest number that each value may be.
pub type Claims = Vec<(i128, i128)>;
pub type Stages = Vec<(&'static str, Func, Option<Claims>)>;

/// Every stage of optimizing one function, checked by the verifier.
pub fn stages(f: &IrFn, all: &[IrFn], o: Options) -> Result<Stages, String> {
    let body = |s: SymId| all.iter().find(|f| f.sym == s);
    let mut out: Stages = vec![];
    let mut bad = None;
    let r = optimize_traced(f, &body, o, &mut |name, f| {
        if let Err(e) = tovi_ssa::verify::verify(f) && bad.is_none() { bad = Some(format!("{name}: {e}\n{}", tovi_opt::print(f))) }
        // What is claimed about values is checked where most is still to be found out.
        if name == "simplify" && let Some(l) = out.last() { let (g, c) = claims(&l.1); out.push(("claims", g, Some(c))) }
        out.push((name, f.clone(), None));
    });
    if let Some(e) = bad { return Err(e) }
    if out.last().map(|l| &l.1) != Some(&r.func) { return Err("the trace does not end with the result".into()) }
    Ok(out)
}

/// Compare every stage with the IR interpreter on each argument list.
/// Returns how many comparisons were possible.
pub fn compare(funcs: &[IrFn], sym: SymId, inputs: &[Vec<u64>], o: Options, fuel: u64) -> Result<u32, String> {
    let want: Vec<(String, End)> = inputs.iter().map(|a| run_ir(funcs, sym, a, o.overflow_checks, fuel)).collect();
    let mut all = vec![];
    for f in funcs { all.push((f.sym, stages(f, funcs, o).map_err(|e| format!("f{} {e}", f.sym.0))?)) }
    let most = all.iter().map(|s| s.1.len()).max().unwrap_or(0);
    let mut done = 0;
    for i in 0..most {
        let (mut names, mut claimed) = (vec![], HashMap::new());
        let map: HashMap<SymId, Func> = all.iter().map(|(s, st)| {
            let (name, f, c) = &st[i.min(st.len() - 1)];
            names.push(*name);
            if let Some(c) = c { claimed.insert(*s, c.clone()); }
            (*s, f.clone())
        }).collect();
        for (args, w) in inputs.iter().zip(&want) {
            if w.1 == End::GaveUp { continue }
            if let End::Broken(e) = &w.1 { return Err(format!("the program itself is wrong: {e}\n{}", all.iter().map(|(s, st)| format!("f{}\n{}", s.0, tovi_opt::print(&st[0].1))).collect::<String>())) }
            // Shared fuel is generous: a pass may add nodes, but not many times over.
            let got = run_ssa(&map, sym, args, fuel * 8 + 1000, &claimed);
            if (&got.0, &got.1) != (&w.0, &w.1) {
                return Err(format!("after {names:?} with {args:?}:\nwant {:?}\n got {:?}\nbefore:\n{}\nafter:\n{}", w, (&got.0, &got.1),
                    all.iter().map(|(s, st)| format!("f{}\n{}", s.0, tovi_opt::print(&st[i.saturating_sub(1).min(st.len() - 1)].1))).collect::<String>(),
                    all.iter().map(|(s, st)| format!("f{}\n{}", s.0, tovi_opt::print(&st[i.min(st.len() - 1)].1))).collect::<String>()));
            }
            done += 1;
        }
    }
    Ok(done)
}
