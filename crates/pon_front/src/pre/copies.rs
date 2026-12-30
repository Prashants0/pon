//! Closed library functions. Each is made in a fresh symbol table. The
//! numbers from MADE on are local to that function, in order of creation.
use super::*;
use crate::Helper;
use crate::instance::{Heads, MADE, Made, is_net};
use std::cell::RefCell;

#[derive(Default, PartialEq)]
struct Questions {
    impls: Vec<(SymId, Heads)>,
    methods: Vec<Box<str>>,
}
codec_struct!(Questions { impls, methods });

thread_local! {
    static QUERIES: RefCell<Option<Questions>> = const { RefCell::new(None) };
}

impl Questions {
    fn record(&mut self, of: SymId, heads: Heads) {
        if !self.impls.contains(&(of, heads)) { self.impls.push((of, heads)) }
    }
}

pub(crate) fn asked(of: SymId, heads: Heads) {
    QUERIES.with_borrow_mut(|q| if let Some(q) = q { q.record(of, heads) });
}

/// Even without an impl, an identically named user trait method can
/// change which calls take the fast path.
pub(crate) fn asked_method(name: &str) {
    QUERIES.with_borrow_mut(|q| {
        if let Some(q) = q && !q.methods.iter().any(|n| &**n == name) { q.methods.push(name.into()) }
    });
}

/// A writer can observe individual formatting operations, even for a
/// primitive. Lowering asks about all writers without probing a receiver.
pub(crate) fn asked_about_writers(names: [&str; 2]) {
    QUERIES.with_borrow_mut(|q| {
        if let Some(q) = q {
            for name in names {
                if let Some((of, _)) = crate::instance::std_item(name) { q.record(of, [crate::instance::ANY_HEAD; 2]) }
            }
        }
    });
}

#[derive(PartialEq)]
enum Link { Copy(SymId, Vec<Type>), Helper(Type, Helper) }
codec_unit!(Helper: Drop, Clone, Eq, Debug, Order, Total, Shown, Call, CallOnce);
codec_enum!(Link { Copy(of, args), Helper(ty, which) });

#[derive(PartialEq)]
struct Dependencies {
    queries: Questions,
    links: Vec<Link>,
    callees: Vec<SymId>,
    uses: Vec<SymId>,
}
codec_struct!(Dependencies { queries, links, callees, uses });

/// Traverse every place where a symbol number is stored, both when
/// verifying the local numbers and when replacing them in a program.
fn relocate(low: &mut Lowered, mut visit: impl FnMut(&mut SymId)) {
    visit(&mut low.ir.sym);
    for s in low.callees.iter_mut().chain(&mut low.uses) { visit(s) }
    for i in &mut low.ir.insts {
        if let Inst::Call { callee, .. } | Inst::FnAddr(callee) = i { visit(callee) }
    }
    for t in &mut low.ir.tables {
        let t = Arc::make_mut(t);
        for (_, s) in &mut t.funcs { visit(s) }
        for (_, s, _) in &mut t.writable { visit(s) }
    }
}

fn closed(t: &Type) -> bool {
    let mut ok = true;
    t.walk(&mut |t| ok &= match t {
        Type::Named(n) => n.starts_with("::"),
        Type::Of(o) => o.name.starts_with("::"),
        Type::Dyn(d) => d.0.name.starts_with("::") && d.2.iter().all(|n| n.starts_with("::")),
        Type::Closure(_) | Type::Hidden(_) | Type::Open | Type::Param(_) | Type::Assoc(_)
        | Type::Opaque(_) | Type::Pointer(_) => false,
        _ => true,
    });
    ok
}

fn make(of: SymId) -> Option<(Dependencies, IrFn)> {
    let sigs = Sigs::new();
    let root = sigs.make(Made::Copy { of, args: vec![] });
    sigs.plan(of)?;
    QUERIES.set(Some(Questions::default()));
    let low = crate::copy(root, of, &[], &sigs);
    let queries = QUERIES.take()?;
    let mut low = low?;
    let symbols = sigs.into_copy_symbols()?;
    let mut valid = low.ir.sym == root;
    relocate(&mut low, |s| {
        valid &= sym_is_global(*s) && !is_net(*s) || (s.0.wrapping_sub(MADE) as usize) < symbols.len();
    });
    if !valid { return None }
    let mut links = Vec::with_capacity(symbols.len() - 1);
    for m in symbols.into_iter().skip(1) {
        links.push(match Arc::unwrap_or_clone(m) {
            Made::Copy { of, args } if is_std(of) && !is_net(of) && args.iter().all(closed) => Link::Copy(of, args),
            Made::Helper { of, which } if closed(&of) => Link::Helper(of, which),
            _ => return None,
        });
    }
    Some((Dependencies { queries, links, callees: low.callees, uses: low.uses }, low.ir))
}

pub(super) fn prepare(std: &Sigs, enc: &mut Enc) -> (Vec<u8>, Vec<u8>) {
    let mut index = vec![[0u32; 2]; std.sym_count()];
    let mut data = vec![];
    for (i, entry) in index.iter_mut().enumerate() {
        let Some(Sig::Fn(f)) = std.own_at(i) else { continue };
        if f.body.is_none() || f.fixed.is_some() || f.generics.as_ref().is_some_and(|g| !g.types.is_empty() || !g.opaque.is_empty()) { continue }
        let of = SymId(STD | i as u32);
        let Some((deps, ir)) = make(of) else { continue };
        let start = data.len();
        if encode_verified(enc, &deps, &mut data).is_some() && encode_verified(enc, &ir, &mut data).is_some() {
            *entry = [start as u32, data.len() as u32];
        } else {
            data.truncate(start);
        }
    }
    (LeTable::encode(&index), data)
}

impl PreLib {
    pub(crate) fn closed_copy(&self, sigs: &Sigs, sym: SymId, of: SymId, dependencies_only: bool) -> Option<Lowered> {
        let [start, end] = self.copies.get((of.0 - STD) as usize)?;
        if start == end { return None }
        let mut d = Dec::new(self.copy_data.get(start as usize..end as usize)?, self.str_bytes, self.str_ends);
        let deps = Dependencies::dec(&mut d).ok()?;
        if !sigs.permits_closed_copy(&deps.queries.impls, &deps.queries.methods) { return None }
        let mut low = if dependencies_only {
            let mut l = crate::empty(SymId(MADE), deps.uses);
            l.callees = deps.callees;
            l
        } else {
            Lowered { ir: IrFn::dec(&mut d).ok()?, callees: deps.callees, uses: deps.uses }
        };
        // All decisions to fall back precede interning. Even a link absent
        // from the final IR must get its turn, in the ordinary order.
        let mut ids = Vec::with_capacity(1 + deps.links.len());
        ids.push(sym);
        for link in deps.links {
            ids.push(sigs.make(match link {
                Link::Copy(of, args) => Made::Copy { of, args },
                Link::Helper(of, which) => Made::Helper { of, which },
            }));
        }
        relocate(&mut low, |s| if s.0 >= MADE { *s = ids[(s.0 - MADE) as usize] });
        // In debug builds check the answer against this program, catching
        // changes to lowering that depend on an unrecorded program property.
        #[cfg(debug_assertions)]
        {
            let live = crate::copy(sym, of, &[], sigs).expect("prepared library copy must still be valid");
            assert_eq!(low.callees, live.callees);
            assert_eq!(low.uses, live.uses);
            if !dependencies_only { assert_eq!(low.ir, live.ir) }
        }
        Some(low)
    }
}

#[cfg(test)]
pub(super) fn compare(pre: &'static PreLib, ordinary: &'static PreLib) {
    let mut count = 0;
    for i in 0..pre.copies.len() {
        let [start, end] = pre.copies.get(i).unwrap();
        if start == end { continue }
        count += 1;
        let of = SymId(STD | i as u32);
        let run = |lib: &'static PreLib, check: bool| {
            TEST_OVERRIDE.set(Some(Some(lib)));
            let mut sigs = Sigs::new();
            if check { sigs.omit_call_sites() }
            sigs.make(Made::Helper { of: Type::String, which: Helper::Drop });
            let root = sigs.make(Made::Copy { of, args: vec![] });
            let low = crate::provide_for_driver(root, &sigs).unwrap();
            TEST_OVERRIDE.set(None);
            (low, sigs.into_copy_symbols().unwrap())
        };
        let (low, ids) = run(ordinary, false);
        let (ready, symbols) = run(pre, false);
        assert_eq!(ready, low, "{}", pre.name_at(i));
        assert_eq!(symbols, ids, "{}", pre.name_at(i));
        let (checked, symbols) = run(pre, true);
        assert_eq!((checked.callees, checked.uses), (low.callees, low.uses));
        assert_eq!(symbols, ids);
    }
    assert!(count > 0);
}
