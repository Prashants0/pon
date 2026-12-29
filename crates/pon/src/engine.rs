//! Incremental compilation of one file. After an edit, only functions are
//! compiled again whose text changed, or a declaration that they depend on.
use pon_front::{Item, Lowered, Sig};
use pon_ir::{CompiledFn, Diag, IrFn, Program, ProgramFn, Runtime, SymId};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

/// The compiler stages the engine drives. A trait so that tests can count calls.
pub trait Stages: Sync {
    type Sigs: Sync;
    fn new_sigs(&self) -> Self::Sigs;
    fn intern(&self, sigs: &mut Self::Sigs, name: &str) -> SymId;
    fn set(&self, sigs: &mut Self::Sigs, sym: SymId, sig: Option<Sig>);
    fn scan(&self, src: &str) -> Result<Vec<Item>, Vec<Diag>>;
    fn lower(&self, text: &str, item: &Item, sigs: &Self::Sigs) -> Result<Lowered, Vec<Diag>>;
    fn compile(&self, f: &IrFn) -> CompiledFn;
    /// Is this a function that the program uses without having written it?
    fn is_provided(&self, sym: SymId, sigs: &Self::Sigs) -> bool;
    fn provide(&self, sym: SymId, sigs: &Self::Sigs) -> Option<Provided>;
    /// Release code for `f`, and every function whose body it depends on.
    fn optimize<'a>(&self, f: &'a IrFn, body: &dyn Fn(SymId) -> Option<&'a IrFn>) -> (CompiledFn, Vec<SymId>);
}

/// A function of the library, or one that copies, frees, compares or prints a struct.
#[derive(Clone)]
pub struct Provided {
    code: Arc<CompiledFn>,
    ir: Arc<IrFn>,
    callees: Vec<SymId>,
    uses: Vec<SymId>,
}

pub struct Real;
impl Stages for Real {
    type Sigs = pon_front::Sigs;
    fn new_sigs(&self) -> Self::Sigs { pon_front::Sigs::new() }
    fn intern(&self, sigs: &mut Self::Sigs, name: &str) -> SymId { sigs.intern(name) }
    fn set(&self, sigs: &mut Self::Sigs, sym: SymId, sig: Option<Sig>) { sigs.set(sym, sig) }
    fn scan(&self, src: &str) -> Result<Vec<Item>, Vec<Diag>> { pon_front::scan(src) }
    fn lower(&self, text: &str, item: &Item, sigs: &Self::Sigs) -> Result<Lowered, Vec<Diag>> {
        pon_front::lower_fn(text, item, sigs)
    }
    fn compile(&self, f: &IrFn) -> CompiledFn { pon_codegen::compile_fn(f) }
    fn is_provided(&self, sym: SymId, sigs: &Self::Sigs) -> bool { pon_front::is_provided(sym, sigs) }
    fn provide(&self, sym: SymId, sigs: &Self::Sigs) -> Option<Provided> {
        // The library is the same for every program, so its code is made once per process.
        static LIBRARY: [OnceLock<Option<Provided>>; pon_front::LIBRARY as usize] = [const { OnceLock::new() }; pon_front::LIBRARY as usize];
        let make = || pon_front::provide(sym, sigs).map(|low| Provided {
            code: Arc::new(self.compile(&low.ir)), ir: Arc::new(low.ir), callees: low.callees, uses: low.uses,
        });
        match LIBRARY.get(sym.0 as usize) { Some(slot) => slot.get_or_init(make).clone(), None => make() }
    }
    fn optimize<'a>(&self, f: &'a IrFn, body: &dyn Fn(SymId) -> Option<&'a IrFn>) -> (CompiledFn, Vec<SymId>) {
        let o = pon_opt::optimize(f, body, pon_opt::Options { overflow_checks: false, ..Default::default() });
        (pon_emit::emit(&o.func), o.consulted)
    }
}

/// Less source than this is compiled on the calling thread, because starting
/// threads would take longer than the work.
const PARALLEL_BYTES: usize = 32 * 1024;
/// The same as a main thread's, so that deep nesting behaves alike on all.
const STACK: usize = 8 << 20;

/// `SymId`s are small distinct numbers, which need no strong hash.
#[derive(Default)]
struct SymHasher(u64);
impl std::hash::Hasher for SymHasher {
    fn write(&mut self, _: &[u8]) { unreachable!("only SymId is hashed") }
    fn write_u32(&mut self, n: u32) { self.0 = (n as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15); }
    fn finish(&self) -> u64 { self.0 }
}
type Fast = std::hash::BuildHasherDefault<SymHasher>;

/// What is known about an item. Structs and constants are checked like
/// functions, so that their errors are found and kept, but have no code.
struct FnState {
    sym: SymId,
    /// Checked without errors, and compiled if it is a function.
    done: bool,
    code: Option<Arc<CompiledFn>>,
    /// Present when `code` is; what the optimizer starts from.
    ir: Option<Arc<IrFn>>,
    /// Generation in which `ir` was made.
    version: u64,
    optimized: Option<Optimized>,
    callees: Vec<SymId>,
    /// Structs and constants that it depends on, directly or not.
    uses: Vec<SymId>,
    /// Positions are relative to the item.
    diags: Vec<Diag>,
    /// Last generation in which this function, or one it can reach, changed.
    affected: u64,
    /// Generation of the newest code this test passed with, 0 for never.
    passed: u64,
}

struct Optimized {
    code: Arc<CompiledFn>,
    /// The function itself and every body the optimizer looked at, each with
    /// its version, or 0 when there was no such function.
    used: Vec<(SymId, u64)>,
}

pub struct Engine<S: Stages> {
    stages: S,
    sigs: S::Sigs,
    /// The last source that scanned without errors. `items` points into it and
    /// `fns` runs parallel to `items`, followed by the provided functions that these use.
    src: Option<String>,
    items: Vec<Item>,
    fns: Vec<FnState>,
    index: HashMap<SymId, u32, Fast>,
    /// A newer source that failed to scan, with its errors.
    broken: Option<(String, Vec<Diag>)>,
    generation: u64,
    /// Functions compiled since `affected` was last brought up to date.
    pending: Vec<SymId>,
}

/// `total` and `redone` count functions only.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stats { pub total: usize, pub redone: usize, pub scan_ns: u64, pub compile_ns: u64 }

fn internal(what: &str) -> Vec<Diag> {
    vec![Diag { code: "internal-error", message: format!("internal compiler error: {what}"), start: 0, end: 0, fix: None }]
}

impl<S: Stages> Engine<S> {
    pub fn new(stages: S) -> Self {
        let sigs = stages.new_sigs();
        Engine {
            stages, sigs, src: None, items: vec![], fns: vec![], index: HashMap::default(),
            broken: None, generation: 0, pending: vec![],
        }
    }

    /// Bring everything up to date with `src`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn update(&mut self, src: &str) -> Stats {
        self.update_owned(src.to_string(), true)
    }

    /// Bring everything up to date with `src`, skipping tier-1 codegen when
    /// `compile_debug` is false (for `check` and `--release`).
    pub fn update_owned(&mut self, src: String, compile_debug: bool) -> Stats {
        if self.broken.as_ref().is_some_and(|(s, _)| *s == src) { return Stats::default(); }
        let unchanged = Stats { total: self.items.iter().filter(|i| i.is_fn()).count(), ..Stats::default() };
        if self.src.as_deref() == Some(src.as_str()) {
            self.broken = None;
            return unchanged;
        }
        let t0 = std::time::Instant::now();
        let scanned = self.stages.scan(&src);
        let scan_ns = t0.elapsed().as_nanos() as u64;
        let items = match scanned {
            Ok(items) => items,
            Err(diags) => {
                let diags = if diags.is_empty() { internal("scan failed without an error") } else { diags };
                self.broken = Some((src, diags));
                return Stats { scan_ns, ..Stats::default() };
            }
        };
        self.broken = None;
        // Unique in this process, so a result from a dropped engine for the same
        // file is always older than anything in its replacement.
        static NEXT: AtomicU64 = AtomicU64::new(1);
        self.generation = NEXT.fetch_add(1, Relaxed);
        let t1 = std::time::Instant::now();

        let old_src = self.src.take().unwrap_or_default();
        let old_items = std::mem::take(&mut self.items);
        let same_order = !old_items.is_empty()
            && items.len() == old_items.len()
            && items.iter().zip(&old_items).all(|(a, b)| a.name == b.name);

        // Update signatures, noting every name that was added, removed or changed.
        let mut changed_sigs: HashSet<SymId, Fast> = HashSet::default();
        // Words that now mean something else, even to functions that did not
        // depend on the item so far.
        let mut words: Vec<&str> = vec![];
        let mut redo = vec![];
        let (mut fns, old_extras) = if old_items.is_empty() {
            // Fresh build: every item is new, so skip name matching and change tracking.
            let mut fns: Vec<FnState> = Vec::with_capacity(items.len());
            redo.reserve(items.len());
            for (i, item) in items.iter().enumerate() {
                let sym = self.stages.intern(&mut self.sigs, &item.name);
                self.stages.set(&mut self.sigs, sym, Some(item.sig.clone()));
                redo.push(i);
                fns.push(FnState {
                    sym, done: false, code: None, ir: None, version: 0, optimized: None, callees: vec![], uses: vec![], diags: vec![],
                    affected: 0, passed: 0,
                });
            }
            (fns, vec![])
        } else if same_order {
            let mut fns = std::mem::take(&mut self.fns);
            let old_extras = fns.split_off(old_items.len());
            for (i, (item, old)) in items.iter().zip(&old_items).enumerate() {
                let state = &mut fns[i];
                if old.sig != item.sig {
                    self.stages.set(&mut self.sigs, state.sym, Some(item.sig.clone()));
                    changed_sigs.insert(state.sym);
                    if old.shadows().is_none() { words.extend(item.shadows()) }
                }
                if !state.done || old.col != item.col || old_src[old.start as usize..old.end as usize] != src[item.start as usize..item.end as usize] {
                    redo.push(i);
                }
            }
            (fns, old_extras)
        } else {
            let mut old_fns: Vec<Option<FnState>> = std::mem::take(&mut self.fns).into_iter().map(Some).collect();
            let old_extras: Vec<FnState> = old_fns.split_off(old_items.len()).into_iter().flatten().collect();
            let by_name: HashMap<&str, usize> = old_items.iter().enumerate().map(|(i, it)| (&*it.name, i)).collect();
            let mut fns: Vec<FnState> = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                let text = &src[item.start as usize..item.end as usize];
                match by_name.get(&*item.name).copied().and_then(|o| Some((&old_items[o], old_fns[o].take()?))) {
                    Some((old, state)) => {
                        if old.sig != item.sig {
                            self.stages.set(&mut self.sigs, state.sym, Some(item.sig.clone()));
                            changed_sigs.insert(state.sym);
                            if old.shadows().is_none() { words.extend(item.shadows()) }
                        }
                        if !state.done || old.col != item.col || old_src[old.start as usize..old.end as usize] != *text { redo.push(i); }
                        fns.push(state);
                    }
                    None => {
                        let sym = self.stages.intern(&mut self.sigs, &item.name);
                        self.stages.set(&mut self.sigs, sym, Some(item.sig.clone()));
                        changed_sigs.insert(sym);
                        redo.push(i);
                        words.extend(item.shadows());
                        fns.push(FnState {
                            sym, done: false, code: None, ir: None, version: 0, optimized: None, callees: vec![], uses: vec![], diags: vec![],
                            affected: 0, passed: 0,
                        });
                    }
                }
            }
            for gone in old_fns.into_iter().flatten() {
                self.stages.set(&mut self.sigs, gone.sym, None);
                changed_sigs.insert(gone.sym);
            }
            (fns, old_extras)
        };
        if !changed_sigs.is_empty() {
            // `redo` is sorted, so merge by walking both in order.
            let mut listed = redo.iter().copied().peekable();
            let stale = |i: usize| {
                let text = &src[items[i].start as usize..items[i].end as usize];
                fns[i].callees.iter().chain(&fns[i].uses).any(|c| changed_sigs.contains(c)) || words.iter().any(|w| text.contains(w))
            };
            redo = (0..fns.len()).filter(|&i| listed.next_if_eq(&i).is_some() || stale(i)).collect();
        }

        let results = compile_all(&self.stages, &self.sigs, &src, &items, &redo, compile_debug);
        for (&i, result) in redo.iter().zip(results) {
            let f = &mut fns[i];
            f.version = self.generation;
            f.done = result.is_ok();
            (f.code, f.ir, f.callees, f.uses, f.diags) = match result {
                Ok((code, low)) => (code.map(Arc::new), items[i].is_fn().then(|| Arc::new(low.ir)), low.callees, low.uses, vec![]),
                Err(diags) => (None, None, vec![], vec![], diags),
            };
            self.pending.push(f.sym);
        }
        if !same_order || self.index.is_empty() {
            self.index = fns.iter().enumerate().map(|(i, f)| (f.sym, i as u32)).collect();
        } else {
            for f in &old_extras { self.index.remove(&f.sym); }
        }
        let no_new_provided = same_order
            && old_extras.is_empty()
            && changed_sigs.is_empty()
            && redo.iter().all(|&i| fns[i].callees.iter().all(|&c| !self.stages.is_provided(c, &self.sigs)));
        if !no_new_provided {
            self.add_provided(&mut fns, old_extras, &changed_sigs);
        }
        self.src = Some(src);
        self.items = items;
        self.fns = fns;
        let redone = redo.iter().filter(|&&i| self.items[i].is_fn()).count();
        let total = self.items.iter().filter(|i| i.is_fn()).count();
        Stats { total, redone, scan_ns, compile_ns: t1.elapsed().as_nanos() as u64 }
    }

    /// Compile tier-1 machine code for any functions that were lowered without it
    /// (e.g. by a prior `check` or `--release` run).
    pub fn ensure_debug_code(&mut self) {
        let missing: Vec<usize> = (0..self.items.len())
            .filter(|&i| self.items[i].is_fn() && self.fns[i].done && self.fns[i].code.is_none() && self.fns[i].ir.is_some())
            .collect();
        if missing.is_empty() { return; }
        let bytes: usize = missing.iter().map(|&i| (self.items[i].end - self.items[i].start) as usize).sum();
        let codes = fan_out_weighted(
            missing.len(), bytes >= PARALLEL_BYTES, 2048,
            |n| (self.items[missing[n]].end - self.items[missing[n]].start) as usize,
            |n| self.stages.compile(self.fns[missing[n]].ir.as_deref().unwrap()),
        );
        for (i, code) in missing.into_iter().zip(codes) {
            self.fns[i].code = Some(Arc::new(code));
        }
    }

    /// Add what the functions use beyond the file, directly or not, in an order that
    /// depends on nothing but the source.
    fn add_provided(&mut self, fns: &mut Vec<FnState>, old: Vec<FnState>, changed: &HashSet<SymId, Fast>) {
        let mut old: HashMap<SymId, FnState, Fast> = old.into_iter()
            .filter(|f| !f.uses.iter().chain(&f.callees).any(|s| changed.contains(s))).map(|f| (f.sym, f)).collect();
        let mut from = 0;
        while from < fns.len() {
            let mut wanted = vec![];
            for f in &fns[from..] {
                for &c in &f.callees {
                    if self.stages.is_provided(c, &self.sigs) && !self.index.contains_key(&c) {
                        self.index.insert(c, (fns.len() + wanted.len()) as u32);
                        wanted.push((c, old.remove(&c)));
                    }
                }
            }
            from = fns.len();
            let made = fan_out(wanted.len(), wanted.len() >= 256, |i| {
                if wanted[i].1.is_some() { None } else { self.stages.provide(wanted[i].0, &self.sigs) }
            });
            for ((sym, old), new) in wanted.into_iter().zip(made) {
                fns.push(old.unwrap_or_else(|| {
                    self.pending.push(sym);
                    let mut f = FnState {
                        sym, done: false, code: None, ir: None, version: self.generation, optimized: None, callees: vec![], uses: vec![], diags: vec![],
                        affected: 0, passed: 0,
                    };
                    if let Some(p) = new { (f.done, f.code, f.ir, f.callees, f.uses) = (true, Some(p.code), Some(p.ir), p.callees, p.uses) }
                    f
                }));
            }
        }
    }

    /// Bring release code up to date for everything `main` can reach, and return
    /// how many functions were optimized. Call only when there are no errors.
    pub fn optimize(&mut self, main: SymId) -> usize {
        let version = |sym: &SymId| self.index.get(sym).map_or(0, |&i| self.fns[i as usize].version);
        let (mut seen, mut work, mut redo) = (vec![false; self.fns.len()], vec![main], vec![]);
        while let Some(sym) = work.pop() {
            let Some(&i) = self.index.get(&sym) else { continue };
            if std::mem::replace(&mut seen[i as usize], true) { continue; }
            let f = &self.fns[i as usize];
            work.extend(&f.callees);
            if !f.optimized.as_ref().is_some_and(|o| o.used.iter().all(|(s, v)| version(s) == *v)) { redo.push(i as usize); }
        }
        redo.sort_unstable();
        let body = |sym: SymId| self.fns[*self.index.get(&sym)? as usize].ir.as_deref();
        let bytes: usize = redo.iter().map(|&i| self.items.get(i).map_or(300, |i| (i.end - i.start) as usize)).sum();
        let results = fan_out_weighted(
            redo.len(), bytes >= PARALLEL_BYTES / 8, 256,
            |n| self.fns[redo[n]].ir.as_deref().map_or(0, |ir| ir.insts.len()),
            |n| {
                let f = &self.fns[redo[n]];
                let (code, looked_at) = self.stages.optimize(f.ir.as_deref()?, &body);
                let used = std::iter::once(f.sym).chain(looked_at).map(|s| (s, version(&s))).collect();
                Some(Optimized { code: Arc::new(code), used })
            },
        );
        for (&i, o) in redo.iter().zip(results) { self.fns[i].optimized = o; }
        redo.len()
    }

    /// Every error in the current source, in file order, with positions in the file.
    pub fn diags(&self) -> Vec<Diag> {
        if let Some((_, d)) = &self.broken { return d.clone(); }
        let mut out = vec![];
        for (item, f) in self.items.iter().zip(&self.fns) {
            for d in &f.diags {
                let mut d = d.clone();
                d.start += item.start;
                d.end += item.start;
                if let Some(fix) = &mut d.fix { fix.start += item.start; fix.end += item.start; }
                out.push(d);
            }
        }
        if self.items.iter().any(|i| i.is_test) { self.calls_to_tests(&mut out); }
        // An item without errors of its own can fail because of another's.
        if out.is_empty() && self.fns.iter().any(|f| !f.done) { return internal("a function failed without an error"); }
        out.sort_by_key(|d| (d.start, d.end));
        out
    }

    /// Outside `cargo test`, rustc removes #[test] functions, so a call to one
    /// from ordinary code does not compile.
    fn calls_to_tests(&self, out: &mut Vec<Diag>) {
        let src = self.src.as_deref().unwrap_or("");
        for (item, f) in self.items.iter().zip(&self.fns).filter(|(i, _)| !i.is_test) {
            for callee in &f.callees {
                let Some(target) = self.index.get(callee).and_then(|&i| self.items.get(i as usize)).filter(|t| t.is_test) else { continue };
                let text = &src[item.start as usize..item.end as usize];
                let (start, end) = find_call(text, &target.name).unwrap_or((0, text.len()));
                out.push(Diag {
                    code: "test-called",
                    message: format!("`{}` is a #[test] function; only other tests may call it", target.name),
                    start: item.start + start as u32, end: item.start + end as u32, fix: None,
                });
            }
        }
    }

    /// Error for a program that cannot be run or built because it has no `main`.
    pub fn missing_main(&self) -> Option<Diag> {
        if self.broken.is_some() || self.main().is_some() { return None; }
        let end = self.src.as_deref().map_or(0, |s| s.trim_end().len()) as u32;
        Some(Diag {
            code: "missing-main",
            message: "this file has no `fn main() { .. }`, which `run` and `build` need; `check` and `test` work without it".into(),
            start: end, end, fix: None,
        })
    }

    pub fn main(&self) -> Option<SymId> {
        let i = self.items.iter().position(|i| i.name == "main" && !i.is_test)?;
        Some(self.fns[i].sym)
    }

    /// All tests in file order, and whether each still passes for certain.
    pub fn tests(&mut self) -> Vec<TestInfo> {
        self.spread_changes();
        self.items.iter().zip(&self.fns).filter(|(i, _)| i.is_test)
            .map(|(i, f)| TestInfo { name: i.name.clone(), sym: f.sym, line: i.line, cached: f.passed != 0 && f.passed >= f.affected })
            .collect()
    }

    pub fn generation(&self) -> u64 { self.generation }

    /// The most recent source text passed to `update_owned` (including broken scans).
    pub fn source(&self) -> &str {
        self.broken.as_ref().map(|(s, _)| s.as_str()).or(self.src.as_deref()).unwrap_or("")
    }

    /// Record that a test passed with the code of `generation`.
    pub fn record_pass(&mut self, sym: SymId, generation: u64) {
        if let Some(&i) = self.index.get(&sym) {
            let f = &mut self.fns[i as usize];
            f.passed = f.passed.max(generation);
        }
    }

    /// Mark everything that can reach a function in `pending` as affected.
    ///
    /// Following today's calls is enough even after several updates: a caller
    /// whose own calls changed was compiled again, so it is in `pending` too.
    fn spread_changes(&mut self) {
        let mut work: Vec<u32> = self.pending.drain(..).filter_map(|s| self.index.get(&s).copied()).collect();
        if work.is_empty() { return; }
        let mut callers: Vec<Vec<u32>> = vec![vec![]; self.fns.len()];
        for (i, f) in self.fns.iter().enumerate() {
            for c in &f.callees { if let Some(&c) = self.index.get(c) { callers[c as usize].push(i as u32); } }
        }
        while let Some(i) = work.pop() {
            let f = &mut self.fns[i as usize];
            if f.affected == self.generation { continue; }
            f.affected = self.generation;
            work.extend(&callers[i as usize]);
        }
    }

    /// The compiled program as it is now, unaffected by later updates.
    /// Call only when there are no errors. For `release`, call `optimize` first;
    /// functions that `main` cannot reach then still have their quick code.
    pub fn snapshot(&self, release: bool) -> Snapshot {
        let code = |f: &FnState| match &f.optimized {
            Some(o) if release => o.code.clone(),
            _ => f.code.clone().unwrap_or_default(),
        };
        // A panic in a provided function has no place in the file.
        let lines = self.items.iter().map(|i| i.line).chain(std::iter::repeat(1));
        let funcs = self.fns.iter().zip(lines).map(|(f, line)| (f.sym, line, code(f))).collect();
        let (mut ends, mut calls) = (Vec::with_capacity(self.fns.len()), vec![]);
        for f in &self.fns {
            calls.extend(f.callees.iter().filter_map(|c| self.index.get(c).copied()));
            ends.push(calls.len());
        }
        Snapshot { funcs, ends, calls }
    }

    /// Call `f` with the reachable `Program` borrowed straight from `self.fns`,
    /// along with each function's file-order index for deterministic symbol names.
    /// Avoids cloning `Arc<CompiledFn>`s and `CompiledFn` bodies on `run` and `build`.
    pub fn with_program<R>(
        &self, main: SymId, release: bool, file_name: &str, runtime: &[(Runtime, CompiledFn)],
        f: impl FnOnce(&Program, &[u32]) -> R,
    ) -> R {
        static EMPTY: CompiledFn = CompiledFn { code: vec![], relocs: vec![], strs: vec![] };
        let mut seen = vec![false; self.fns.len()];
        let mut work = Vec::with_capacity(64);
        if let Some(&i) = self.index.get(&main) { work.push(i); }
        while let Some(i) = work.pop() {
            let i = i as usize;
            if std::mem::replace(&mut seen[i], true) { continue; }
            for c in &self.fns[i].callees {
                if let Some(&j) = self.index.get(c) && !seen[j as usize] {
                    work.push(j);
                }
            }
        }
        let count = seen.iter().filter(|&&s| s).count();
        let mut funcs = Vec::with_capacity(count);
        let mut sym_nums = Vec::with_capacity(count);
        for (i, (st, &keep)) in self.fns.iter().zip(&seen).enumerate() {
            if !keep { continue; }
            let code: &CompiledFn = match &st.optimized {
                Some(o) if release => &o.code,
                _ => st.code.as_deref().unwrap_or(&EMPTY),
            };
            let line = self.items.get(i).map_or(1, |it| it.line);
            funcs.push(ProgramFn { sym: st.sym, line, code });
            sym_nums.push(i as u32);
        }
        let prog = Program { file_name, funcs, runtime, main };
        f(&prog, &sym_nums)
    }
}

/// Where `name` is called in `text`, as a byte range of the name.
fn find_call(text: &str, name: &str) -> Option<(usize, usize)> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let body = text.find('{')?;
    text[body..].match_indices(name).map(|(i, _)| (i + body, i + body + name.len())).find(|&(s, e)| {
        !text[..s].ends_with(word) && !text[e..].starts_with(word) && text[e..].trim_start().starts_with('(')
    })
}

/// Only functions have code.
type Compiled = Result<(Option<CompiledFn>, Lowered), Vec<Diag>>;

fn compile_all<S: Stages>(stages: &S, sigs: &S::Sigs, src: &str, items: &[Item], redo: &[usize], compile_debug: bool) -> Vec<Compiled> {
    let one = |i: usize| {
        let item = &items[i];
        let low = stages.lower(&src[item.start as usize..item.end as usize], item, sigs)?;
        Ok(((compile_debug && item.is_fn()).then(|| stages.compile(&low.ir)), low))
    };
    let bytes: usize = redo.iter().map(|&i| (items[i].end - items[i].start) as usize).sum();
    fan_out_weighted(
        redo.len(), bytes >= PARALLEL_BYTES, 2048,
        |n| (items[redo[n]].end - items[redo[n]].start) as usize,
        |n| one(redo[n]),
    )
}

/// `one(0)`, `one(1)` and so on up to `count`, in order, on several threads if `parallel`.
fn fan_out<T: Send>(count: usize, parallel: bool, one: impl Fn(usize) -> T + Sync) -> Vec<T> {
    fan_out_weighted(count, parallel, usize::MAX, |_| 0, one)
}

/// Like `fan_out`, but dispatches items with `weight(i) >= big_threshold` first
/// (largest first, one at a time) so one huge function like `main` starts at t=0
/// instead of straggling after thousands of small functions.
fn fan_out_weighted<T: Send>(
    count: usize, parallel: bool, big_threshold: usize,
    weight: impl Fn(usize) -> usize, one: impl Fn(usize) -> T + Sync,
) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(count);
    if !parallel || threads < 2 { return (0..count).map(one).collect(); }

    let mut big: Vec<(usize, usize)> = vec![];
    let mut small: Vec<usize> = Vec::with_capacity(count);
    for i in 0..count {
        let w = weight(i);
        if w >= big_threshold { big.push((w, i)); } else { small.push(i); }
    }
    big.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    let big: Vec<usize> = big.into_iter().map(|(_, i)| i).collect();

    let mut out: Vec<std::mem::MaybeUninit<T>> = (0..count).map(|_| std::mem::MaybeUninit::uninit()).collect();
    struct OutPtr<T>(*mut std::mem::MaybeUninit<T>);
    // SAFETY: each index `0..count` is claimed by at most one worker via the atomic counters.
    unsafe impl<T: Send> Sync for OutPtr<T> {}
    let out_ptr = OutPtr(out.as_mut_ptr());

    // Big items are taken 1 at a time first, then small items in groups of 16.
    const GROUP: usize = 16;
    let next_big = AtomicUsize::new(0);
    let next_small = AtomicUsize::new(0);
    let work = || {
        let _ = &out_ptr;
        loop {
            let b = next_big.fetch_add(1, Relaxed);
            if b < big.len() {
                let idx = big[b];
                let val = one(idx);
                unsafe { (*out_ptr.0.add(idx)).write(val); }
                continue;
            }
            let from = next_small.fetch_add(GROUP, Relaxed);
            if from >= small.len() { return; }
            let to = (from + GROUP).min(small.len());
            for &idx in &small[from..to] {
                let val = one(idx);
                unsafe { (*out_ptr.0.add(idx)).write(val); }
            }
        }
    };
    let panicked = std::thread::scope(|s| {
        let handles: Vec<_> = (1..threads)
            .filter_map(|_| std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, &work).ok()).collect();
        work();
        // Join each thread by hand: the scope alone does not wait for the
        // threads to be fully gone, and we are about to fork.
        let mut panic_payload = None;
        for h in handles {
            if let Err(p) = h.join() && panic_payload.is_none() { panic_payload = Some(p); }
        }
        panic_payload
    });
    if let Some(p) = panicked {
        // Drop any initialized elements? Only reachable on internal compiler panic,
        // which immediately aborts/exits(2); avoid double-drop or UB by leaking `out`.
        std::mem::forget(out);
        std::panic::resume_unwind(p);
    }
    // SAFETY: every index in `0..count` appeared once in `big` or `small` and was initialized.
    let (ptr, len, cap) = (out.as_mut_ptr().cast::<T>(), out.len(), out.capacity());
    std::mem::forget(out);
    unsafe { Vec::from_raw_parts(ptr, len, cap) }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestInfo { pub name: String, pub sym: SymId, pub line: u32, pub cached: bool }

pub struct Snapshot {
    /// Name, line and code of every item, in file order, and then of the provided
    /// functions. What is not a function has no code, and nothing calls it.
    funcs: Vec<(SymId, u32, Arc<CompiledFn>)>,
    /// `calls[ends[i-1]..ends[i]]` are the functions `i` calls.
    ends: Vec<usize>,
    calls: Vec<u32>,
}
impl Snapshot {
    /// Lay out only what `main` can reach.
    pub fn program<'a>(&'a self, main: SymId, file_name: &'a str, runtime: &'a [(Runtime, CompiledFn)]) -> Program<'a> {
        let mut seen = vec![false; self.funcs.len()];
        let mut work: Vec<u32> = self.funcs.iter().position(|f| f.0 == main).map(|i| i as u32).into_iter().collect();
        while let Some(i) = work.pop() {
            let i = i as usize;
            if std::mem::replace(&mut seen[i], true) { continue; }
            let from = if i == 0 { 0 } else { self.ends[i - 1] };
            work.extend(&self.calls[from..self.ends[i]]);
        }
        let funcs = self.funcs.iter().zip(&seen).filter(|(_, s)| **s)
            .map(|((sym, line, code), _)| ProgramFn { sym: *sym, line: *line, code }).collect();
        Program { file_name, funcs, runtime, main }
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
