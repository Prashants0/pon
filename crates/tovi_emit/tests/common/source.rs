//! Compiles Tovi source with the front end, the optimizer and this back end.
use tovi_ir::*;
use tovi_opt::{Options, optimize};
use tovi_ssa::Func;

pub struct Source { pub names: Vec<String>, pub ir: Vec<IrFn> }

pub fn lower(src: &str) -> Source {
    let items = tovi_front::scan(src).unwrap_or_else(|e| panic!("{e:?}"));
    let mut sigs = tovi_front::Sigs::new();
    for i in &items { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())); }
    let mut ir = items.iter().filter(|i| i.is_fn()).map(|i| tovi_front::lower_fn(&src[i.start as usize..i.end as usize], i, &sigs).unwrap_or_else(|e| panic!("{e:?}")).ir).collect();
    tovi_front::complete(&mut ir, &sigs);
    Source { names: ir.iter().map(|f| sigs.name(f.sym).to_string()).collect(), ir }
}

impl Source {
    pub fn optimized(&self, overflow_checks: bool) -> Vec<Func> {
        self.ir.iter().map(|f| {
            optimize(f, &|s| self.ir.iter().find(|g| g.sym == s), Options { overflow_checks, ..Options::default() }).func
        }).collect()
    }
    pub fn main(&self) -> SymId { self.ir[self.names.iter().position(|n| n == "main").unwrap()].sym }
}
