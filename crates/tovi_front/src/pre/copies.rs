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
    let library = |name: &str| name.strip_prefix("::").and_then(crate::instance::std_item).is_some_and(|(s, _)| !is_net(s));
    let mut ok = true;
    t.walk(&mut |t| ok &= match t {
        Type::Named(n) => library(n),
        Type::Of(o) => library(&o.name),
        Type::Dyn(d) => library(&d.0.name) && d.2.iter().all(|n| library(n)),
        Type::Number(n) => matches!(**n, Len::Value(_)),
        Type::Array(a) => matches!(a.1, Len::Value(_)),
        Type::Fault(_) | Type::Closure(_) | Type::Hidden(_) | Type::Open | Type::Param(_) | Type::Assoc(_)
        | Type::Opaque(_) | Type::Pointer(_) => false,
        _ => true,
    });
    ok
}

#[cfg(test)]
mod select;

/// The list contains source types, never symbol numbers. Read them in
/// library scope and use the same closed spelling as a call site.
fn arguments(line: &str, sigs: &Sigs) -> Option<Vec<Type>> {
    let mut tt = crate::types::Types::new(sigs);
    tt.frame.std = true;
    tt.in_copy = true;
    line.split('\t').skip(1).map(|text| {
        if let Ok(n) = text.parse() { return Some(Type::Number(Box::new(Len::Value(n)))) }
        let mut lx = crate::lex::Lexer::new(text, false);
        lx.next();
        let mut diags = vec![];
        let ty = crate::written::ty(&mut lx, &mut diags, true, &mut Default::default(), 0)?;
        if lx.tok != crate::lex::T::Eof || !diags.is_empty() { return None }
        let ty = tt.resolve_unsized(&ty).ok()?;
        if tt.blocked || tt.is_over() || ty == crate::types::ERR { return None }
        let arg = tt.write(ty);
        closed(&arg).then_some(arg)
    }).collect()
}

fn eligible(f: &FnSig, args: &[Type]) -> bool {
    !args.is_empty() && f.fixed.is_none()
        && f.generics.as_ref().is_some_and(|g| g.types.len() == args.len() && g.opaque.is_empty())
}

fn make(of: SymId, args: &[Type]) -> Option<(Dependencies, IrFn)> {
    let sigs = Sigs::new();
    let root = sigs.make(Made::Copy { of, args: args.to_vec() });
    sigs.plan(of)?;
    QUERIES.set(Some(Questions::default()));
    let low = crate::copy(root, of, args, &sigs);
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

// The hash narrows the search only. Always compare every argument before
// decoding dependencies or assigning any numbers in the program.
fn fingerprint(args: &[Type]) -> u32 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    args.hash(&mut h);
    h.finish() as u32
}

pub(super) fn prepare(std: &Sigs, enc: &mut Enc) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let mut index = vec![[0u32; 2]; std.sym_count()];
    let mut data = vec![];
    for (i, entry) in index.iter_mut().enumerate() {
        let Some(Sig::Fn(f)) = std.own_at(i) else { continue };
        if f.body.is_none() || f.fixed.is_some() || f.generics.as_ref().is_some_and(|g| !g.types.is_empty() || !g.opaque.is_empty()) { continue }
        let of = SymId(STD | i as u32);
        let Some((deps, ir)) = make(of, &[]) else { continue };
        let start = data.len();
        if encode_verified(enc, &deps, &mut data).is_some() && encode_verified(enc, &ir, &mut data).is_some() {
            *entry = [start as u32, data.len() as u32];
        } else {
            data.truncate(start);
        }
    }
    // A name that no longer exists on this target just loses its entry.
    // Rebuild every body from the current source. No IR is checked in.
    let mut generic = vec![];
    let sigs = Sigs::new();
    let base = data.len() + enc.str_bytes.len() + enc.str_ends.len();
    let (keys, limit) = (include_str!("copies.txt"), 250_000);
    #[cfg(test)]
    let (keys, limit) = select::TRIAL.get().map_or((keys, limit), |all| (all, usize::MAX));
    for line in keys.lines().filter(|s| !s.starts_with('#')) {
        let Some((name, _)) = line.split_once('\t') else { continue };
        let Some((sym, Sig::Fn(f))) = std.lookup(name) else { continue };
        let Some(args) = arguments(line, &sigs) else { continue };
        if !eligible(f, &args) { continue }
        let of = SymId(STD | sym.0);
        let Some((deps, ir)) = make(of, &args) else { continue };
        let start = data.len();
        if encode_verified(enc, &args, &mut data).is_some() && encode_verified(enc, &deps, &mut data).is_some()
            && encode_verified(enc, &ir, &mut data).is_some()
            && data.len() + enc.str_bytes.len() + enc.str_ends.len() - base + 16 * (generic.len() + 1) <= limit {
            generic.push([of.0, fingerprint(&args), start as u32, data.len() as u32]);
        } else {
            data.truncate(start);
        }
    }
    generic.sort_unstable();
    (LeTable::encode(&index), LeTable::encode(&generic), data)
}

impl PreLib {
    fn copy_reader(&self, of: SymId, args: &[Type]) -> Option<Dec<'_>> {
        let read = |start: u32, end: u32| {
            self.copy_data.get(start as usize..end as usize).map(|b| Dec::new(b, self.str_bytes, self.str_ends))
        };
        if args.is_empty() {
            let [start, end] = self.copies.get((of.0 - STD) as usize)?;
            return if start == end { None } else { read(start, end) }
        }
        let key = (of.0, fingerprint(args));
        let (mut lo, mut hi) = (0, self.generic.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            let [sym, hash, ..] = self.generic.get(mid)?;
            if (sym, hash) < key { lo = mid + 1 } else { hi = mid }
        }
        while let Some([sym, hash, start, end]) = self.generic.get(lo) {
            if (sym, hash) != key { break }
            let mut d = read(start, end)?;
            if Vec::<Type>::dec(&mut d).ok()? == args { return Some(d) }
            lo += 1;
        }
        None
    }

    pub(crate) fn closed_copy(&self, sigs: &Sigs, sym: SymId, of: SymId, args: &[Type], dependencies_only: bool) -> Option<Lowered> {
        // Skip hashing arguments and decoding guards when no body can be used.
        if !sigs.can_use_closed_copies() { return None }
        let mut d = self.copy_reader(of, args)?;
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
            let live = crate::copy(sym, of, args, sigs).expect("prepared library copy must still be valid");
            assert_eq!(low.callees, live.callees);
            assert_eq!(low.uses, live.uses);
            if !dependencies_only && !sigs.check_only { assert_eq!(low.ir, live.ir) }
        }
        Some(low)
    }
}

#[cfg(test)]
pub(super) fn compare(pre: &'static PreLib, ordinary: &'static PreLib) {
    let simple = pre.copies.range(0, pre.copies.len()).enumerate().filter_map(|(i, [start, end])| {
        (start != end).then_some((SymId(STD | i as u32), vec![]))
    });
    let generic = pre.generic.range(0, pre.generic.len()).map(|[sym, _, start, end]| {
        let mut d = Dec::new(&pre.copy_data[start as usize..end as usize], pre.str_bytes, pre.str_ends);
        (SymId(sym), Vec::<Type>::dec(&mut d).unwrap())
    });
    assert!(pre.generic.len() > 0);
    eprintln!("prepared {} generic library bodies", pre.generic.len());
    for (of, args) in simple.chain(generic) {
        let i = (of.0 - STD) as usize;
        assert!(pre.copy_reader(of, &args).is_some());
        let run = |lib: &'static PreLib, check: bool| {
            TEST_OVERRIDE.set(Some(Some(lib)));
            let mut sigs = Sigs::new();
            if check { sigs.omit_call_sites() }
            sigs.make(Made::Helper { of: Type::String, which: Helper::Drop });
            let root = sigs.make(Made::Copy { of, args: args.clone() });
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

}
