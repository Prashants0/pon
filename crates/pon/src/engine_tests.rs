//! Engine tests with a toy language: one function per line, written
//! `fn NAME PARAM_COUNT = CALLEE CALLEE ..`. A `!` in the body is an error, a
//! line starting with `?` breaks the scan, and `#[test]` goes on its own line.
#[path = "trees.rs"]
mod trees;
use super::*;
use pon_front::{FnSig, Type};
use pon_ir::Ty;
use std::sync::Mutex;

#[derive(Default)]
struct Fake { redone: Mutex<Vec<String>>, optimized: AtomicUsize, scans: AtomicUsize }

#[derive(Default)]
struct FakeSigs { names: Vec<String>, sigs: Vec<Option<Sig>> }

impl Stages for &Fake {
    type Sigs = FakeSigs;
    fn new_sigs(&self) -> FakeSigs { FakeSigs::default() }
    fn intern(&self, s: &mut FakeSigs, name: &str) -> SymId {
        let i = s.names.iter().position(|n| n == name).unwrap_or_else(|| {
            s.names.push(name.into());
            s.sigs.push(None);
            s.names.len() - 1
        });
        SymId(i as u32)
    }
    fn set(&self, s: &mut FakeSigs, sym: SymId, sig: Option<Sig>) { s.sigs[sym.0 as usize] = sig; }
    fn scan(&self, src: &str, _: &Parts, _: &mut Kept) -> Result<Vec<Item>, Vec<Diag>> {
        self.scans.fetch_add(1, Relaxed);
        let (mut items, mut at, mut test_at) = (vec![], 0u32, None);
        for (n, line) in src.split('\n').enumerate() {
            let end = at + line.len() as u32;
            if line.starts_with('?') { return Err(vec![diag("broken", at, end)]); }
            if line == "#[test]" { test_at = Some(at); }
            if let Some(rest) = line.strip_prefix("fn ") {
                let mut w = rest.split(' ');
                let name = w.next().unwrap().to_string();
                let sig = FnSig { params: vec![Type::default(); w.next().unwrap().parse().unwrap()], ..FnSig::default() };
                items.push(Item {
                    name, sig: Sig::Fn(sig), start: test_at.unwrap_or(at), end,
                    line: n as u32 + 1, col: 0, is_test: test_at.is_some(), expects: Default::default(), testing: test_at.is_some(), within: None, allows: 0,
                });
                test_at = None;
            }
            at = end + 1;
        }
        Ok(items)
    }
    fn lower(&self, text: &str, item: &Item, s: &FakeSigs) -> Result<Lowered, Vec<Diag>> {
        self.redone.lock().unwrap().push(item.name.clone());
        let body = text.find('=').unwrap() + 1;
        let (mut diags, mut callees, mut strs, mut at) = (vec![], vec![], vec![text.to_string()], body);
        for w in text[body..].split(' ') {
            let end = at + w.len();
            if w == "!" { diags.push(diag("bang", at as u32, end as u32)); }
            else if !w.is_empty() {
                match s.names.iter().position(|n| n == w).filter(|&i| s.sigs[i].is_some()) {
                    Some(i) => {
                        callees.push(SymId(i as u32));
                        strs.push(format!("{w}/{:?}", s.sigs[i]));
                    }
                    None => diags.push(diag("unknown", at as u32, end as u32)),
                }
            }
            at = end + 1;
        }
        if !diags.is_empty() { return Err(diags); }
        let insts: Vec<_> = callees.iter().map(|&callee| pon_ir::Inst::Call { caller: Default::default(), callee, args: vec![].into(), ret: Ty::Unit }).collect();
        let blocks = vec![pon_ir::Block { start: 0, end: insts.len() as u32, term: pon_ir::Term::Return(None), loop_depth: 0 }];
        let ir = IrFn { sym: SymId(0), locals: vec![], param_count: 0, ret: Ty::Unit, insts, blocks, slots: vec![], promises: vec![], mixes: false, strs, tables: vec![] };
        Ok(Lowered { ir, callees, uses: vec![] })
    }
    /// The "code" is everything the result may depend on.
    fn compile(&self, f: &IrFn) -> CompiledFn {
        CompiledFn { strs: f.strs.iter().map(|s| s.clone().into_bytes()).collect(), ..Default::default() }
    }
    fn is_provided(&self, _: SymId, _: &FakeSigs) -> bool { false }
    fn provide(&self, _: SymId, _: &FakeSigs) -> Option<Provided> { None }
    /// "Inlines" the bodies of direct callees, which follow the function's own text in `strs`.
    fn optimize<'a>(&self, f: &'a IrFn, body: &dyn Fn(SymId) -> Option<&'a IrFn>, _: &dyn Fn(SymId) -> Use, _: &dyn pon_opt::Known) -> (CompiledFn, Asked) {
        self.optimized.fetch_add(1, Relaxed);
        let mut strs: Vec<Vec<u8>> = f.strs.iter().map(|s| s.clone().into_bytes()).collect();
        let looked_at: Vec<SymId> = f.insts.iter().filter_map(|i| match i { pon_ir::Inst::Call { callee, .. } => Some(*callee), _ => None }).collect();
        for c in &looked_at { strs.push(body(*c).map_or(b"none".to_vec(), |b| b.strs[0].clone().into_bytes())); }
        // The code still calls them.
        let relocs = looked_at.iter().map(|&s| pon_ir::Reloc { at: 0, kind: pon_ir::RelocKind::Branch26, target: pon_ir::Target::Func(s) }).collect();
        (CompiledFn { strs, relocs, ..Default::default() }, Asked { bodies: looked_at, ..Asked::default() })
    }
}

fn diag(code: &'static str, start: u32, end: u32) -> Diag {
    Diag { code, message: code.into(), start, end, fix: None }
}
impl Fake {
    /// Names compiled since the last call, sorted.
    fn take(&self) -> String {
        let mut v = std::mem::take(&mut *self.redone.lock().unwrap());
        v.sort();
        v.join(" ")
    }
}
type State = Vec<(String, u32, Vec<Vec<u8>>)>;
fn state(e: &Engine<&Fake>) -> Result<State, Vec<Diag>> {
    let d = e.diags();
    if !d.is_empty() { return Err(d); }
    Ok(e.items.iter().zip(&e.fns).map(|(i, f)| (i.name.clone(), i.line, f.code.as_ref().unwrap().strs.clone())).collect())
}
fn release_state(e: &Engine<&Fake>) -> Vec<(String, Option<Vec<Vec<u8>>>)> {
    // Functions `main` no longer reaches may keep old release code, which is never used.
    let (mut seen, mut work) = (HashSet::new(), vec![e.main().unwrap()]);
    while let Some(s) = work.pop() {
        if let Some(&i) = e.index.get(&s) && seen.insert(i) { work.extend(&e.fns[i as usize].callees); }
    }
    e.items.iter().zip(&e.fns).enumerate().filter(|(i, _)| seen.contains(&(*i as u32)))
        .map(|(_, (it, f))| (it.name.clone(), f.optimized.as_ref().map(|o| o.code.strs.clone()))).collect()
}
/// Update, check the result equals a build from nothing, return what was redone.
fn step(e: &mut Engine<&Fake>, f: &Fake, src: &str) -> String {
    f.take();
    let stats = e.update(src);
    let redone = f.take();
    assert_eq!(stats.redone, redone.split_whitespace().count());
    let fresh_fake = Fake::default();
    let mut fresh = Engine::new(&fresh_fake);
    fresh.update(src);
    assert_eq!(state(e), state(&fresh), "after {src:?}");
    if state(e).is_ok() && let (Some(a), Some(b)) = (e.main(), fresh.main()) {
        e.optimize(a);
        fresh.optimize(b);
        assert_eq!(release_state(e), release_state(&fresh), "release code after {src:?}");
        assert_eq!(e.optimize(a), 0, "nothing is left to do");
    }
    redone
}
fn codes(e: &Engine<&Fake>) -> String {
    e.diags().iter().map(|d| format!("{}@{}", d.code, d.start)).collect::<Vec<_>>().join(" ")
}

const BASE: &str = "fn a 1 =\nfn b 0 = a\nfn main 0 = b";

macro_rules! engine { ($f:ident, $e:ident, $src:expr) => {
    let $f = Fake::default();
    #[allow(unused_mut)] let mut $e = Engine::new(&$f);
    step(&mut $e, &$f, $src);
}; }

#[test]
fn unchanged_source_does_nothing() {
    engine!(f, e, BASE);
    let scans = f.scans.load(Relaxed);
    assert_eq!(e.update(BASE), Stats { total: 3, ..Stats::default() });
    assert_eq!((f.scans.load(Relaxed), f.take()), (scans, String::new()));
}

#[test]
fn text_edit_redoes_one() {
    engine!(f, e, BASE);
    assert_eq!(step(&mut e, &f, "fn a 1 = \nfn b 0 = a\nfn main 0 = b"), "a");
}

#[test]
fn signature_change_redoes_callers() {
    engine!(f, e, BASE);
    assert_eq!(step(&mut e, &f, "fn a 2 =\nfn b 0 = a\nfn main 0 = b"), "a b");
}

#[test]
fn rename_redoes_callers() {
    engine!(f, e, BASE);
    assert_eq!(step(&mut e, &f, "fn z 1 =\nfn b 0 = a\nfn main 0 = b"), "b z");
    assert_eq!(codes(&e), "unknown@18");
    assert_eq!(step(&mut e, &f, "fn z 1 =\nfn b 0 = z\nfn main 0 = b"), "b");
    assert_eq!(step(&mut e, &f, BASE), "a b");
}

#[test]
fn add_and_remove() {
    engine!(f, e, BASE);
    assert_eq!(step(&mut e, &f, "fn a 1 =\nfn n 0 = a\nfn b 0 = a\nfn main 0 = b"), "n");
    assert_eq!(step(&mut e, &f, BASE), "");
    assert_eq!(step(&mut e, &f, "fn a 1 =\nfn main 0 = b"), "main");
    assert_eq!(codes(&e), "unknown@21");
    assert_eq!(step(&mut e, &f, BASE), "b main");
    assert_eq!(codes(&e), "");
}

#[test]
fn reorder_and_moving_comments_redo_nothing() {
    engine!(f, e, BASE);
    assert_eq!(step(&mut e, &f, "fn main 0 = b\nfn b 0 = a\nfn a 1 ="), "");
    assert_eq!(step(&mut e, &f, "// new\n\nfn main 0 = b\n// more\nfn b 0 = a\nfn a 1 ="), "");
    assert_eq!(e.items[0].line, 3);
}

#[test]
fn error_then_fix() {
    engine!(f, e, BASE);
    assert_eq!(step(&mut e, &f, "fn a 1 =\nfn b 0 = a !\nfn main 0 = b"), "b");
    assert_eq!(codes(&e), "bang@20");
    // An unchanged source replays the error; moving the function moves it.
    assert_eq!(e.update("fn a 1 =\nfn b 0 = a !\nfn main 0 = b").redone, 0);
    assert_eq!(codes(&e), "bang@20");
    assert_eq!(step(&mut e, &f, "\nfn a 1 =\nfn b 0 = a !\nfn main 0 = b"), "b");
    assert_eq!(codes(&e), "bang@21");
    assert_eq!(step(&mut e, &f, BASE), "b");
    assert_eq!(codes(&e), "");
}

#[test]
fn scan_error_keeps_good_state() {
    engine!(f, e, BASE);
    assert_eq!(step(&mut e, &f, "fn a 1 =\n?\nfn b 0 = a\nfn main 0 = b"), "");
    assert_eq!(codes(&e), "broken@9");
    assert!(e.missing_main().is_none());
    // Back to the good source: no work and no leftover error.
    assert_eq!(step(&mut e, &f, BASE), "");
    assert_eq!(codes(&e), "");
    // Broken, then a real edit: compared against the last good source.
    step(&mut e, &f, "?");
    assert_eq!(step(&mut e, &f, "fn a 1 = \nfn b 0 = a\nfn main 0 = b"), "a");
}

#[test]
fn errors_first_then_good() {
    engine!(f, e, "?");
    assert_eq!(codes(&e), "broken@0");
    assert_eq!(step(&mut e, &f, BASE), "a b main");
    assert_eq!(step(&mut e, &f, ""), "");
    assert_eq!(e.missing_main().unwrap().code, "missing-main");
    assert_eq!(step(&mut e, &f, BASE), "a b main");
}

#[test]
fn calling_a_test_is_an_error() {
    engine!(f, e, "#[test]\nfn t 0 =\n#[test]\nfn u 0 = t");
    assert_eq!(codes(&e), "");
    step(&mut e, &f, "#[test]\nfn t 0 =\nfn u 0 = t");
    assert_eq!(codes(&e), "only-for-tests@26");
    step(&mut e, &f, "fn t 0 =\nfn u 0 = t");
    assert_eq!(codes(&e), "");
    step(&mut e, &f, "#[test]\nfn main 0 =");
    assert!(e.main().is_none() && e.missing_main().is_some());
}

fn given() -> Given { Given { time: std::time::Duration::from_secs(10), limits: vec![], release: false } }
fn cached(e: &mut Engine<&Fake>) -> String {
    e.tests(&given()).iter().filter(|t| t.cached).map(|t| t.name.clone()).collect::<Vec<_>>().join(" ")
}
fn pass_all(e: &mut Engine<&Fake>) {
    let g = e.generation();
    for t in e.tests(&given()) { e.record_pass(&t, g, &given()); }
}

#[test]
fn passes_are_kept_until_something_reachable_changes() {
    let src = |x: &str, y: &str, mid: &str| format!("fn x 0 ={x}\nfn y 0 ={y}\nfn mid 0 = {mid}\n#[test]\nfn tx 0 = mid\n#[test]\nfn ty 0 = y");
    engine!(f, e, &src("", "", "x"));
    assert_eq!(cached(&mut e), "");
    pass_all(&mut e);
    assert_eq!(cached(&mut e), "tx ty");
    step(&mut e, &f, &src(" ", "", "x"));
    assert_eq!(cached(&mut e), "ty");
    pass_all(&mut e);
    // The change happens in one update and the call goes away in the next,
    // with nobody asking about tests in between.
    step(&mut e, &f, &src("", "", "x"));
    step(&mut e, &f, &src("", "", "y"));
    assert_eq!(cached(&mut e), "ty");
    pass_all(&mut e);
    // Through an error and back.
    step(&mut e, &f, &src(" !", "", "y"));
    step(&mut e, &f, "?");
    step(&mut e, &f, &src("", " ", "y"));
    assert_eq!(cached(&mut e), "");
}

#[test]
fn a_late_pass_from_old_code_does_not_count() {
    let src = |x: &str| format!("fn x 0 ={x}\n#[test]\nfn t 0 = x");
    engine!(f, e, &src(""));
    let (old, t) = (e.generation(), e.tests(&given()).remove(0));
    step(&mut e, &f, &src(" "));
    e.record_pass(&t, old, &given());
    assert_eq!(cached(&mut e), "");
    e.record_pass(&t, e.generation(), &given());
    assert_eq!(cached(&mut e), "t");
    // Removed and added again: a new function, so no pass is remembered.
    step(&mut e, &f, "fn x 0 =");
    step(&mut e, &f, &src(" "));
    assert_eq!(cached(&mut e), "");
}

/// The time that it may take, the limits of the system and its attributes decide too (xy30, xy31).
#[test]
fn a_pass_counts_only_for_what_was_asked() {
    let src = |of: &str| format!("#[test]\n#[should_panic(expected = \"{of}\")]\nfn t() {{ panic!(\"red\"); }}\n");
    let mut e = Engine::new(Real::HOST);
    e.update(&src("red"));
    assert_eq!(e.diags(), []);
    let with = |ms, limits: &[u8]| Given { time: std::time::Duration::from_millis(ms), limits: limits.to_vec(), release: false };
    let (old, t) = (e.generation(), e.tests(&with(500, &[1])).remove(0));
    e.record_pass(&t, old, &with(500, &[1]));
    let known = |e: &mut Engine<Real>, ms, limits: &[u8]| e.tests(&with(ms, limits))[0].cached;
    assert_eq!([known(&mut e, 500, &[1]), known(&mut e, 900, &[1]), known(&mut e, 499, &[1]), known(&mut e, 500, &[2])], [true, true, false, false]);
    // With `--release` it can do something else.
    assert!(!e.tests(&Given { release: true, ..with(500, &[1]) })[0].cached);
    // It ends only after the text was changed.
    e.update(&src("bad"));
    e.record_pass(&t, old, &with(500, &[1]));
    assert!(!known(&mut e, 500, &[1]));
    e.update(&src("red"));
    assert!(known(&mut e, 500, &[1]));
}

#[test]
fn snapshot_has_only_what_main_reaches() {
    engine!(f, e, "fn unused 0 = a\nfn a 0 = b\nfn b 0 = a\nfn main 0 = a main\n#[test]\nfn t 0 = b");
    let s = e.snapshot(false);
    let main = e.main().unwrap();
    let lines = |sym| s.program(sym, &["f".into()], &[]).funcs.iter().map(|f| f.line).collect::<Vec<_>>();
    assert_eq!(lines(main), [2, 3, 4]);
    assert_eq!(lines(e.tests(&given())[0].sym), [2, 3, 6]);
}

#[test]
fn threads_give_the_same_result() {
    let big = |edit: &str| (0..2000).map(|i| format!("fn f{i} 0 ={edit} f{} f{}\n", i / 2, (i * 7) % 2000)).collect::<String>();
    engine!(f, e, &big(""));
    assert_eq!(e.items.len(), 2000);
    assert_eq!(step(&mut e, &f, &big("  ")).split(' ').count(), 2000);
}

/// Random edits, each compared with a build from nothing.
#[test]
fn random_edits_match_a_fresh_build() {
    let mut seed = 12345u64;
    let mut rnd = |n: u64| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) % n };
    let f = Fake::default();
    let mut e = Engine::new(&f);
    // (name, params, body, is_test, comment above)
    let mut fns: Vec<(u64, u64, String, bool, bool)> = vec![];
    for _ in 0..3000 {
        for _ in 0..=rnd(3) {
            let n = fns.len() as u64;
            let i = if n == 0 { 0 } else { rnd(n) as usize };
            let body: String = (0..rnd(3)).map(|_| format!(" f{}", rnd(12))).collect();
            match rnd(9) {
                0 | 1 if n < 10 => {
                    let name = rnd(12);
                    if fns.iter().all(|f| f.0 != name) { fns.insert(i, (name, rnd(2), body, rnd(3) == 0, false)); }
                }
                _ if n == 0 => {}
                2 => { fns.remove(i); }
                3 => { let j = rnd(n) as usize; fns.swap(i, j); }
                4 => fns[i].1 = rnd(3),
                5 => { let name = rnd(12); if fns.iter().all(|f| f.0 != name) { fns[i].0 = name; } }
                6 => fns[i].3 ^= true,
                7 => fns[i].4 ^= true,
                _ => fns[i].2 = if rnd(8) == 0 { " !".into() } else { body },
            }
        }
        let mut src: String = fns.iter().map(|(name, params, body, test, comment)| format!("{}{}fn f{name} {params} ={body}\n",
            if *comment { "// hello\n" } else { "" }, if *test { "#[test]\n" } else { "" })).collect();
        if rnd(12) == 0 { src.push_str("?\n"); }
        step(&mut e, &f, &src);
    }
}

#[test]
fn release_code_follows_inlined_bodies() {
    let f = Fake::default();
    let mut e = Engine::new(&f);
    let count = |e: &mut Engine<&Fake>, src: &str| {
        e.update(src);
        let main = e.main().unwrap();
        e.optimize(main)
    };
    let base = "fn a 0 =\nfn b 0 = a\nfn main 0 = b\nfn unused 0 =";
    assert_eq!(count(&mut e, base), 3, "not the unused one");
    assert_eq!(count(&mut e, base), 0);
    // `a` is inlined into `b`, but not into `main`.
    assert_eq!(count(&mut e, "fn a 0 =  \nfn b 0 = a\nfn main 0 = b\nfn unused 0 ="), 2);
    assert_eq!(count(&mut e, "fn a 0 =  \nfn b 0 = a\nfn main 0 = b\nfn unused 0 = a"), 0);
    // Moving functions changes nothing.
    assert_eq!(count(&mut e, "fn main 0 = b\nfn b 0 = a\nfn a 0 =  "), 0);
}

/// The real front end, with a stand-in for the code that tells what it was made from.
#[derive(Default)]
struct Front { redone: Mutex<Vec<String>> }
impl Stages for &Front {
    type Sigs = pon_front::Sigs;
    fn writer_modes(&self, sigs: &Self::Sigs) -> [bool; 2] { sigs.writer_modes() }
    fn new_sigs(&self) -> Self::Sigs { Real::HOST.new_sigs() }
    fn intern(&self, sigs: &mut Self::Sigs, name: &str) -> SymId { Real::HOST.intern(sigs, name) }
    fn set(&self, sigs: &mut Self::Sigs, sym: SymId, sig: Option<Sig>) { Real::HOST.set(sigs, sym, sig) }
    fn set_order(&self, sigs: &mut Self::Sigs, sym: SymId, order: u32) { Real::HOST.set_order(sigs, sym, order) }
    fn scan(&self, src: &str, parts: &Parts, kept: &mut Kept) -> Result<Vec<Item>, Vec<Diag>> { Real::HOST.scan(src, parts, kept) }
    fn lower(&self, text: &str, item: &Item, sigs: &Self::Sigs) -> Result<Lowered, Vec<Diag>> {
        self.redone.lock().unwrap().push(item.name.clone());
        let mut low = Real::HOST.lower(text, item, sigs)?;
        // Numbers of symbols depend on history; names do not.
        let names: Vec<&str> = low.callees.iter().map(|&c| sigs.name(c)).collect();
        low.ir.strs.push(names.join(" "));
        Ok(low)
    }
    fn compile(&self, f: &IrFn) -> CompiledFn {
        let mut f = f.clone();
        f.sym = SymId(0);
        for i in &mut f.insts { if let pon_ir::Inst::Call { callee, .. } = i { *callee = SymId(0) } }
        CompiledFn { strs: vec![format!("{f:?}").into_bytes()], ..Default::default() }
    }
    fn is_provided(&self, sym: SymId, sigs: &Self::Sigs) -> bool { Real::HOST.is_provided(sym, sigs) }
    fn closure_in(&self, sym: SymId, sigs: &Self::Sigs) -> Option<SymId> { Real::HOST.closure_in(sym, sigs) }
    fn affects<'a>(&self, sigs: &'a Self::Sigs, item: &'a Item, words: &mut Vec<Word<'a>>, syms: &mut Vec<SymId>) -> bool {
        Real::HOST.affects(sigs, item, words, syms)
    }
    fn leading(&self, sigs: &Self::Sigs, items: &[Item], src: &str, changed: &[SymId]) -> Vec<usize> { Real::HOST.leading(sigs, items, src, changed) }
    fn provide(&self, sym: SymId, sigs: &Self::Sigs) -> Option<Provided> {
        let mut p = Real::HOST.provide(sym, sigs)?;
        let mut ir = (*p.ir).clone();
        ir.strs.extend(p.callees.iter().map(|&c| sigs.name(c).to_string()));
        p.ir = Arc::new(ir);
        Some(p)
    }
    fn optimize<'a>(&self, _: &'a IrFn, _: &dyn Fn(SymId) -> Option<&'a IrFn>, _: &dyn Fn(SymId) -> Use, _: &dyn pon_opt::Known) -> (CompiledFn, Asked) { unreachable!() }
}
type Seen = (Vec<Diag>, Vec<(String, Option<Vec<Vec<u8>>>)>);
fn seen(e: &Engine<&Front>) -> Seen {
    let d = e.diags();
    let code = |f: &FnState| f.code.as_ref().map(|c| c.strs.clone());
    let name = |f: &FnState| e.sigs.name(f.sym).to_string();
    let all = if d.is_empty() { e.fns.iter().map(|f| (name(f), code(f))).collect() } else { vec![] };
    for (i, f) in e.fns.iter().enumerate() { assert_eq!(e.index[&f.sym], i as u32) }
    assert_eq!(e.index.len(), e.fns.len());
    (d, all)
}
/// Update, check that the result equals a build from nothing, and return what was redone.
fn real_step(e: &mut Engine<&Front>, f: &Front, src: &str) -> String {
    f.redone.lock().unwrap().clear();
    e.update(src);
    let mut redone = std::mem::take(&mut *f.redone.lock().unwrap());
    redone.sort();
    let other = Front::default();
    let mut fresh = Engine::new(&other);
    fresh.update(src);
    assert_eq!(seen(e), seen(&fresh), "after {src}");
    redone.join(" ")
}

const SHAPES: &str = "
const SIDE: i32 = 4;
const AREA: i32 = SIDE * SIDE;
#[derive(Clone, Copy)]
struct Point { x: i32, y: i32 }
struct Line { a: Point, b: Point }
struct Other { k: [u8; AREA as usize] }
impl Point {
    const ZERO: i32 = 0;
    fn new(x: i32) -> Point { Point { x, y: Self::ZERO } }
    fn sum(&self) -> i32 { self.x + self.y }
}
impl Line { fn first(&self) -> i32 { self.a.x } }
fn far(l: &Line) -> i32 { l.first() }
fn area() -> i32 { AREA }
fn plain(amount: i32) -> i32 { amount }
fn other(o: &Other) -> u8 { o.k[0] }
fn main() { println!(\"{} {}\", Point::new(area()).sum(), plain(1)); }
";

#[test]
fn an_edited_declaration_redoes_exactly_what_uses_it() {
    let (f, edit) = (Front::default(), |a: &str, b: &str| { assert!(SHAPES.contains(a), "{a}"); SHAPES.replace(a, b) });
    let mut e = Engine::new(&f);
    real_step(&mut e, &f, SHAPES);
    assert_eq!(e.diags(), []);
    let mut check = |src: &str, want: &str| {
        assert_eq!(real_step(&mut e, &f, src), want, "{src}");
        real_step(&mut e, &f, SHAPES);
    };
    // A body, and a method's body.
    check(&edit("{ amount }", "{ amount + 1 }"), "plain");
    check(&edit("self.x + self.y", "self.y + self.x"), "Point::sum");
    // A struct, directly or inside another one.
    check(&edit("Point { x: i32, y: i32 }", "Point { x: i32, y: i32, z: i32 }"), "Line Line::first Point Point::new Point::sum far main");
    check(&edit("Line { a: Point, b: Point }", "Line { b: Point, a: Point }"), "Line Line::first far");
    check(&edit("#[derive(Clone, Copy)]", "#[derive(Clone)]"), "Line Line::first Point Point::new Point::sum far main");
    // Constants, through others and through the length of an array.
    check(&edit("SIDE: i32 = 4", "SIDE: i32 = 5"), "AREA Other SIDE area other");
    check(&edit("AREA: i32 = SIDE", "AREA: i32 = 1 * SIDE"), "AREA Other area other");
    check(&edit("ZERO: i32 = 0", "ZERO: i32 = 1"), "Point::ZERO Point::new");
    // Signatures of methods.
    check(&edit("fn sum(&self)", "fn sum(self)"), "Point::sum main");
    // A new constant takes the name of a parameter.
    check(&format!("{SHAPES}const amount: i32 = 1;"), "amount plain");
    check(&format!("{SHAPES}const unused: i32 = 1;"), "unused");
    // Positions of panics count from the start of the line.
    check(&edit("    fn sum", "  fn sum"), "Point::sum");
    // Layout and comments.
    check(&SHAPES.replace("\nfn ", "\n// hello\n\nfn "), "");
}

#[test]
fn a_wrong_declaration_is_reported_once_and_stays() {
    let f = Front::default();
    let mut e = Engine::new(&f);
    real_step(&mut e, &f, SHAPES);
    let bad = SHAPES.replace("b: Point }", "b: Pont }");
    let found = |e: &Engine<&Front>| e.diags().iter().map(|d| format!("{} {}", d.code, &e.src.as_ref().unwrap().text[d.start as usize..d.end as usize])).collect::<Vec<_>>();
    real_step(&mut e, &f, &bad);
    assert_eq!(found(&e), ["unknown-type Pont"]);
    real_step(&mut e, &f, &bad.replace("{ amount }", "{ amount + 2 }"));
    assert_eq!(found(&e), ["unknown-type Pont"]);
    real_step(&mut e, &f, SHAPES);
    assert_eq!(e.diags(), []);
    for (from, to, want) in [
        ("SIDE: i32 = 4", "SIDE: i32 = AREA", vec!["recursive-constant AREA", "recursive-constant SIDE * SIDE"]),
        ("SIDE: i32 = 4", "SIDE: i32 = 99999", vec!["constant-overflow SIDE * SIDE"]),
        ("x: i32, y: i32 }", "x: i32, y: Other }", vec!["bad-derive Other"]),
        ("x: i32, y: i32 }", "x: i32, y: i32, x: u8 }", vec!["duplicate-name x"]),
    ] {
        real_step(&mut e, &f, &SHAPES.replace(from, to));
        assert_eq!(found(&e), want, "{to}");
    }
}

/// Structs that own memory and bring functions of their own.
const OWNERS: &str = "
#[derive(Clone, Debug, PartialEq)]
struct Name { text: String, id: u8 }
#[derive(Clone, Debug, PartialEq)]
struct Tree { name: Name, kids: Vec<Tree> }
#[derive(Debug)]
struct Plain { n: i32 }
struct Pile { trees: Vec<Tree>, plain: Vec<Plain> }
fn leaf(id: u8) -> Tree { Tree { name: Name { text: id.to_string(), id }, kids: Vec::new() } }
fn grow(t: &mut Tree) { let k = t.clone(); t.kids.push(k); }
fn show(t: &Tree) { println!(\"{:?} {}\", t, t.kids.len()); }
fn pile(t: Tree) -> Pile { Pile { trees: vec![t], plain: vec![Plain { n: 1 }] } }
fn same(p: &Pile) -> bool { p.trees[0] == p.trees[0].kids[0] }
fn main() { let mut t = leaf(3); grow(&mut t); show(&t); let p = pile(t); println!(\"{} {}\", same(&p), p.plain.len()); }
";

/// Random edits of declarations and code, each compared with a build from nothing.
/// The same names in several modules, so that an edit can change what a name stands for elsewhere.
const MODULES: &str = "
use shapes::{Circle, area};
use std::fmt::Write as _;
const SIDE: i32 = 4;
fn double(x: i32) -> i32 { x * 2 }
mod shapes {
    use super::*;
    pub mod round {
        pub const SIDE: i32 = 5;
        pub fn area(x: i32) -> i32 { super::helper(x) + SIDE }
        #[derive(Clone, Debug)]
        pub struct Circle { pub r: i32 }
        impl Circle { pub fn new(r: i32) -> Self { Circle { r } } pub fn size(&self) -> i32 { area(self.r) } }
        pub trait Grow { fn grow(&mut self); }
        impl Grow for Circle { fn grow(&mut self) { self.r += 1; } }
    }
    pub use round::*;
    pub use round::Circle as Disk;
    pub fn all<T: Grow + Clone>(t: &T, n: i32) -> Vec<T> { let mut v = vec![t.clone(); helper(n) as usize % 3 + 1]; v[0].grow(); v }
    fn helper(x: i32) -> i32 { double(x) + crate::SIDE }
    pub static NAMES: [&str; round::SIDE as usize] = [\"a\"; 5];
}
mod text {
    pub fn area(x: i32) -> i32 { x }
    pub fn sum<T>(v: &[T], f: impl Fn(&T) -> i32) -> i32 { v.iter().map(|x| area(f(x))).sum() }
    pub fn show(c: &crate::shapes::Circle) -> String { let mut s = String::new(); write!(s, \"{:?}\", c).unwrap(); s }
    use std::fmt::Write;
}
fn main() {
    use shapes::Grow;
    let mut c = Circle::new(area(SIDE));
    c.grow();
    let d: shapes::Disk = c.clone();
    println!(\"{} {} {} {}\", text::show(&c), c.size(), shapes::NAMES[1], text::sum(&shapes::all(&d, 2), |c| c.size()));
}
#[cfg(test)]
mod tests {
    use super::*;
    fn one() -> Circle { Circle::new(1) }
    #[test]
    fn sizes() { assert_eq!(one().size(), area(1)); }
}
";

#[test]
fn random_edits_with_the_real_front_end() {
    let shapes = [
        ("4", "3"), ("4", "Point::ZERO"), ("SIDE * SIDE", "SIDE + 1"), ("Clone, Copy", "Clone"), ("y: i32 }", "y: i32, z: u8 }"), ("a: Point,", "a: Point, c: i64,"), ("&self", "self"),
        ("&self", "&mut self"), ("x: i32,", "x: i64,"), ("amount", "SIDE"), ("AREA }", "SIDE }"), ("i32 = 0", "i32 = 7"), ("(l: &Line)", "(l: Line)"), ("[u8;", "[u16;"), ("struct Other", "struct Another"),
        ("fn sum", "fn clone"), (".sum()", ".clone()"), (".first()", ".a.x"), ("impl Line", "impl Point"), ("plain(1)", "area()"), ("const SIDE", "fn side() {} const SIDE"), ("fn plain", "fn plane"),
    ];
    let owners = [
        ("text: String,", "text: Vec<char>,"), ("text: String,", "text: String, more: String,"), ("text: String,", "text: String, more: i32,"), ("n: i32 }", "n: Vec<u8> }"), ("n: i32 }", "n: Vec<Pile> }"),
        ("kids: Vec<Tree>", "kids: [Vec<Tree>; 2]"), (".kids", ".kids[1]"), ("Debug, PartialEq", "PartialEq"), ("Clone, Debug", "Debug"), ("(&t)", "(&t.kids[0])"), ("grow(&mut t);", ""), ("grow(&mut t);", "grow(&mut t.kids[0]);"),
        ("t.clone()", "leaf(1)"), ("{:?} {}", "{:?}{}"), ("show(&t);", ""), ("vec![t]", "vec![t.clone(), t]"), ("p: &Pile", "p: Pile"), ("same(&p)", "same(p)"), ("struct Plain", "struct Plane"), ("struct Pile", "struct P {} struct Pile"),
        ("fn same", "fn some"), ("p.trees[0] ==", "p.trees.is_empty() || p.trees[0] =="), ("Vec<Plain>", "[Plain; 1]"), ("vec![Plain", "[Plain"), ("id }", "id, more: 1 }"), ("Vec<Plain>", "Vec<Name>"),
    ];
    let modules = [
        ("pub fn", "fn"), ("pub const", "const"), ("pub struct", "pub(crate) struct"), ("pub trait", "trait"), ("pub r:", "r:"), ("pub mod", "mod"), ("pub use", "use"), ("pub fn", "pub(super) fn"),
        ("use super::*;", ""), ("use super::*;", "use crate::{double, SIDE};"), ("round::*", "round::{Circle, Grow, area, SIDE}"), ("round::*", "round::{self, *}"), ("{Circle, area}", "*"), ("use shapes::Grow;", ""),
        ("{Circle, area}", "{Circle, area as area}"), ("use shapes::", "use text::"), ("super::helper", "crate::double"), ("double", "twice"), ("mod text", "mod words"), ("text::show", "crate::text::show"),
        ("SIDE: i32 = 4", "SIDE: i32 = 6"), ("SIDE: i32 = 5", "SIDE: i32 = 3 + 2"), ("SIDE: i32 = 4", "SIDE: i64 = 4"), ("mod tests {", "mod tests { const SIDE: i32 = 1;"), ("fn helper", "pub fn area(x: i32) -> i32 { x } fn helper"),
        ("as _;", "as Out;"), ("impl Circle", "impl crate::Circle"), ("area(self.r)", "crate::area(self.r)"), ("const SIDE: i32 = 4;", ""), ("#[cfg(test)]", ""), ("fn helper", "#[cfg(test)] fn helper"), ("impl Grow", "#[cfg(test)] impl Grow"), ("pub fn grow", "#[cfg(test)] pub fn grow"), ("pub trait", "#[cfg(test)] pub trait"), ("one()", "two()"), ("shapes::Circle)", "Circle)"), ("Clone, Debug", "Clone"),
        ("Circle as Disk", "Circle as Plate"), ("shapes::Disk", "shapes::Circle"), ("pub use round::Circle as Disk;", "pub type Disk = i32;"), ("{ x }", "{ x + 1 }"), ("area(f(x))", "crate::area(f(x))"), ("pub fn grow", "fn grow"),
        ("use std::fmt::Write;", "use std::fmt::*;"), ("helper(n)", "area(n)"), ("mod text {", "mod text { use super::*;"), ("mod text {", "mod text { use crate::area as size;"), ("area(f(x))", "size(f(x))"), ("pub fn size", "pub(crate) fn size"),
        ("impl Grow for Circle", "impl Grow for i32 { fn grow(&mut self) {} } impl Grow for Circle"), ("fn grow(&mut self);", "fn grow(&mut self) {} fn size(&self) -> i32 { 1 }"), ("pub use round::*;", "pub use self::round::*; use crate::text::*;"),
    ];
    let mut seed = 99u64;
    let mut rnd = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    for (base, swaps) in [(SHAPES, &shapes[..]), (OWNERS, &owners), (MODULES, &modules)] {
        let f = Front::default();
        let mut e = Engine::new(&f);
        real_step(&mut e, &f, base);
        assert_eq!(e.diags(), []);
        let (mut src, mut good) = (base.to_string(), 0);
        for _ in 0..3000 {
            if rnd(12) == 0 { src = base.into(); }
            for _ in 0..=rnd(2) {
                let (mut a, mut b) = swaps[rnd(swaps.len())];
                if rnd(2) == 0 { std::mem::swap(&mut a, &mut b); }
                if a.is_empty() { continue }
                let places: Vec<usize> = src.match_indices(a).map(|m| m.0).collect();
                if !places.is_empty() { let at = places[rnd(places.len())]; src.replace_range(at..at + a.len(), b); }
            }
            real_step(&mut e, &f, &src);
            good += e.diags().is_empty() as usize;
        }
        assert!(good > 200, "{good}");
    }
}

/// Editing a file that defines its own `Cell` (or another library name) must stay incremental
/// and not re-lower unrelated functions or library copies (u01).
#[test]
fn own_std_name_edit_stays_incremental() {
    let base = r#"
use std::collections::{BTreeMap, HashMap};
#[derive(Debug, Clone, PartialEq)]
struct Cell { row: i32, col: i32 }
fn main() {
    let mut m: BTreeMap<i32, Vec<Cell>> = BTreeMap::new();
    m.entry(1).or_default().push(Cell { row: 1, col: 2 });
    let mut h: HashMap<String, i32> = HashMap::new();
    *h.entry("a".to_string()).or_insert(0) += 1;
    println!("{m:?} {h:?}");
}
"#;
    let f = Front::default();
    let mut e = Engine::new(&f);
    real_step(&mut e, &f, base);
    assert_eq!(e.diags(), []);
    let added = format!("{base}fn extra(a: i32) -> i32 {{ a + 1 }}\n");
    assert_eq!(real_step(&mut e, &f, &added), "extra");
    let mut r = Engine::new(Real::HOST);
    r.update(base);
    assert_eq!(closure_step(&mut r, &added), 0);
}

#[test]
fn provided_debug_code_can_wait_until_after_release() {
    let mut e = Engine::new(Real::HOST);
    let src = r#"fn main() { let mut v = Vec::new(); v.push(7); println!("{}", v[0]); }"#;
    e.update_owned(src.into(), false);
    assert!(e.diags().is_empty());
    assert!(e.fns.len() > e.items.len());
    e.optimize(e.main().unwrap());
    assert!(e.fns.iter().all(|f| f.code.is_none()));
    e.update_owned(src.into(), true);
    e.ensure_debug_code();
    assert!(e.fns.iter().all(|f| f.code.is_some()));
}

const CLOSURES: &str = "
use std::collections::BTreeMap;
trait Shape { fn area(&self) -> i64; fn twice(&self) -> i64 { let k = 2; let f = |x: i64| x * k; f(self.area()) } }
struct Square { side: i64 }
impl Shape for Square { fn area(&self) -> i64 { let s = self.side; (0..s).map(|_| s).sum() } }
struct Pile<T> { all: Vec<T> }
impl<T: Clone + Ord> Pile<T> {
    fn sorted(&self, down: bool) -> Vec<T> {
        let mut v = self.all.clone();
        v.sort_by(|a, b| a.cmp(b));
        if down { v.sort_by(|a, b| b.cmp(a)); }
        v
    }
    fn count(&self, f: impl Fn(&T) -> bool) -> usize { self.all.iter().filter(|x| f(x)).count() }
}
impl Square {
    fn grown(&self, by: i64) -> Vec<i64> { let add = |x: i64| x + by * self.side; [1, 2, 3].iter().map(|x| add(*x)).collect() }
}
fn adder(n: i64) -> impl Fn(i64) -> i64 { move |x| x + n }
fn boxed(n: i64) -> Box<dyn Fn(i64) -> i64> { Box::new(move |x| x * n) }
fn apply<F: FnMut(i64) -> i64>(mut f: F, n: i64) -> i64 { let mut g = |x| f(x) + 1; g(n) + g(n + 1) }
fn nested(n: i64) -> i64 { let outer = |x: i64| { let inner = |y: i64| y * n - x; apply(|z| inner(z) + 5, x) }; outer(3) }
fn two(v: &mut Vec<i64>) { v.sort_by(|a, b| a.cmp(b)); v.retain(|x| x % 7 != 0); v.sort_by(|a, b| (a % 10).cmp(&(b % 10))); }
fn words(t: &str) -> BTreeMap<String, usize> { let mut m = BTreeMap::new(); t.split(' ').map(|w| w.to_string()).for_each(|w| *m.entry(w).or_insert(0) += 1); m }
fn total(v: &[i64]) -> i64 { let mut sum = 0; v.iter().for_each(|x| sum += x); sum }
fn main() {
    let s = Square { side: 4 };
    let mut v = vec![21, 13, 42, 5, 38];
    two(&mut v);
    let p = Pile { all: v.clone() };
    println!(\"{} {} {:?} {:?}\", s.area(), s.twice(), s.grown(2), v);
    println!(\"{:?} {:?} {}\", p.sorted(false), p.sorted(true), p.count(|x| *x > 10));
    println!(\"{} {} {} {}\", adder(3)(4), boxed(5)(6), nested(2), total(&v));
    println!(\"{:?} {:?}\", words(\"a b a\"), Pile { all: vec!['b', 'a'] }.sorted(false));
}
";

/// The whole program as a file, or its errors.
fn built(e: &mut Engine<Real>, release: bool) -> Result<Vec<u8>, Vec<Diag>> {
    let d = e.diags();
    if !d.is_empty() { return Err(d) }
    let Some(main) = e.main() else { return Ok(vec![]) };
    if release { e.optimize(main); } else { e.ensure_debug_code() }
    Ok(e.with_program(main, release, &pon_codegen::runtime(), |p, nums| pon_link::link(p, Some(&e.labels(nums)), pon_ir::Platform::host(), &pon_codegen::shims_for(pon_ir::Platform::host()))).unwrap())
}
/// Files that are only in here.
#[derive(Default)]
struct Made(HashMap<std::path::PathBuf, Arc<str>>);
impl crate::files::Files for Made {
    fn has(&mut self, path: &std::path::Path) -> bool { self.0.contains_key(path) }
    fn text(&mut self, path: &std::path::Path) -> Result<Arc<str>, crate::files::Problem> { Ok(self.0[path].clone()) }
}
/// How many functions of the library were made again for this text, whose program must be that of a build from nothing.
fn closure_step(e: &mut Engine<Real>, src: &str) -> usize { program_step(e, src, &mut Made::default()) }
fn program_step(e: &mut Engine<Real>, src: &str, files: &mut Made) -> usize {
    kept_step(e, src, files, &mut Default::default())
}
/// The same with what is kept of the macros in `made`, as the background process does.
fn kept_step(e: &mut Engine<Real>, src: &str, files: &mut Made, made: &mut crate::files::Made) -> usize {
    let mut fresh = Engine::new(Real::HOST);
    e.update_program(src.into(), true, &mut Place { file: "main.rs", base: "".into(), files, made, crates: &crate::files::Crates::none(), helps: false });
    fresh.update_program(src.into(), true, &mut Place { file: "main.rs", base: "".into(), files, made: &mut Default::default(), crates: &crate::files::Crates::none(), helps: false });
    assert_eq!(format!("{:?}", e.diags()), format!("{:?}", fresh.diags()), "after {src}");
    for release in [false, true] { assert!(built(e, release) == built(&mut fresh, release), "release: {release}, after {src}") }
    let copy = |f: &&FnState| e.stages.is_provided(f.sym, &e.sigs) && e.stages.closure_in(f.sym, &e.sigs).is_none();
    e.fns[e.items.len()..].iter().filter(copy).filter(|f| f.version == e.generation).count()
}

/// An edit inside a function with closures leaves what the library made for them alone.
#[test]
fn an_edited_body_keeps_its_closures() {
    let mut e = Engine::new(Real::HOST);
    assert!(closure_step(&mut e, CLOSURES) > 50);
    assert_eq!(e.diags(), []);
    for (a, b) in [
        ("let mut sum = 0;", "let mut sum = 100;"), ("sum += x", "sum += x * 2"), ("|a, b| (a % 10).cmp(&(b % 10))", "|a, b| (b % 10).cmp(&(a % 10))"), ("y * n - x", "y * n + x"),
        ("let s = self.side;", "let s = self.side + 1;"), ("x + by * self.side", "x - by * self.side"), ("x % 7 != 0", "x % 7 == 0"), ("w.to_string()", "if w.len() > 3 { w.to_string() } else { w.to_string() }"),
    ] {
        assert!(CLOSURES.contains(a), "{a}");
        for text in [&*CLOSURES.replace(a, b), CLOSURES] { assert_eq!(closure_step(&mut e, text), 0, "{a} -> {b}") }
    }
}

/// `check` and `--release` need no quick code, of the library neither, and what runs after them makes up for it.
#[test]
fn only_debug_builds_make_quick_code() {
    let (mut e, mut fresh) = (Engine::new(Real::HOST), Engine::new(Real::HOST));
    e.update_owned(CLOSURES.into(), false);
    assert_eq!(e.diags(), []);
    assert!(e.fns.len() > 100 && e.fns.iter().all(|f| f.code.is_none()));
    let release = built(&mut e, true);
    assert!(e.fns.iter().all(|f| f.code.is_none()));
    fresh.update(CLOSURES);
    assert!(fresh.fns.iter().all(|f| f.code.is_some() == f.ir.is_some()));
    assert!(built(&mut e, false) == built(&mut fresh, false) && release == built(&mut fresh, true));
    // An edit between two such builds.
    let edited = CLOSURES.replace("sum += x", "sum -= x");
    e.update_owned(edited.clone(), false);
    fresh.update(&edited);
    assert!(built(&mut e, false) == built(&mut fresh, false));
}

/// Random edits that add, remove, swap and nest closures, each compared with a build from nothing.
#[test]
fn random_edits_of_closures() {
    let swaps = [
        ("v.sort_by(|a, b| a.cmp(b));", ""), ("v.sort_by(|a, b| a.cmp(b));", "v.sort_by(|a, b| b.cmp(a));"), ("v.sort_by(|a, b| a.cmp(b));", "v.sort_by(|a, b| a.cmp(b)); v.sort_by(|a, b| a.cmp(b));"), ("v.retain(|x| x % 7 != 0);", ""),
        ("v.retain(|x| x % 7 != 0);", "v.retain(|x| x % 7 != 0); v.retain(|x| x % 5 != 0);"), ("let mut sum = 0;", "let mut sum = 0; let k = 3; v.iter().for_each(|x| sum += x * k);"), ("move |x| x + n", "move |x| x - n"), ("move |x| x * n", "{ let m = n; move |x| x * m + n }"),
        ("|y: i64| y * n - x", "|y: i64| y - x"), ("|y: i64| y * n - x", "|y: i64| { let deep = |w: i64| w * n; deep(y) - x }"), ("|z| inner(z) + 5", "inner"), ("|z| inner(z) + 5", "|z| z"), ("|x: i64| x * k", "|x: i64| x + k + k"), ("let k = 2;", "let k = self.area();"),
        ("|x| f(x) + 1", "|x| f(x) + f(x)"), ("move |x| x + n", "move |x| { let y = |z| z + n; y(x) }"), ("|_| s", "|i| i"), ("|_| s", "|i| nope"), ("|a, b| b.cmp(a)", "|a, b| a.cmp(b)"), ("|x| f(x)", "|x| !f(x)"), ("|x| add(*x)", "|x| add(add(*x))"),
        ("let add = |x: i64| x + by * self.side;", "let by = by as i32; let add = |x: i64| x + by as i64;"), ("fn nested", "fn before() -> i64 { let f = |x: i64| x; f(1) } fn nested"), ("words(\"a b a\")", "words(\"b\")"), ("fn total", "fn all"), ("total(&v)", "all(&v)"), ("adder(3)(4)", "adder(4)(4)"),
        ("{ side: i64 }", "{ side: i64, more: i64 }"), ("{ side: 4 }", "{ side: 4, more: 1 }"), ("w.to_string()", "{ let n = w.len(); (0..n).map(|_| 'x').collect::<String>() }"), ("vec!['b', 'a']", "vec![3u8, 2]"),
    ];
    let mut seed = 5u64;
    let mut rnd = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    let mut e = Engine::new(Real::HOST);
    let (mut src, mut good) = (CLOSURES.to_string(), 0);
    for _ in 0..400 {
        if rnd(12) == 0 { src = CLOSURES.into(); }
        for _ in 0..=rnd(2) {
            let (mut a, mut b) = swaps[rnd(swaps.len())];
            if rnd(3) == 0 { std::mem::swap(&mut a, &mut b); }
            if a.is_empty() { continue }
            let places: Vec<usize> = src.match_indices(a).map(|m| m.0).collect();
            if !places.is_empty() { let at = places[rnd(places.len())]; src.replace_range(at..at + a.len(), b); }
        }
        closure_step(&mut e, &src);
        good += e.diags().is_empty() as usize;
    }
    assert!(good > 100, "{good}");
}

#[test]
fn changing_a_distant_call_closes_a_cycle() {
    let f = Fake::default();
    let mut e = Engine::new(&f);
    for cycle in [false, true, false] {
        e.update(&format!("fn main 0 = a\nfn a 0 = b\nfn b 0 = c\nfn c 0 = {}", if cycle { "a" } else { "" }));
        let main = e.main().unwrap();
        e.optimize(main);
        for slot in &e.fns {
            assert_eq!(slot.optimized.as_ref().unwrap().own.recursive, cycle && slot.sym != main);
        }
    }
}

/// Adding, removing, or changing methods, associated items, trait impls (including Deref,
/// operators `+`, `==`, `for`, `?`, `{}`, `Drop`, `Copy`, blanket impls), and derives must match
/// a fresh build in both debug and release modes (u02 class).
#[test]
fn random_edits_of_methods_traits_and_impls() {
    // Direct u02 regression: adding an inherent method shadows a trait method of the same name.
    let u02_base = "
struct K(i32);
trait Size { fn size(&self) -> i32; }
impl Size for K { fn size(&self) -> i32 { self.0 } }
fn show(k: &K) -> i32 { k.size() }
fn main() { println!(\"{}\", show(&K(1))); }
";
    let u02_full = format!("{u02_base}impl K {{ fn size(&self) -> i32 {{ 100 }} }}\n");
    let mut e = Engine::new(Real::HOST);
    closure_step(&mut e, u02_base);
    closure_step(&mut e, &u02_full);
    closure_step(&mut e, u02_base);

    // Random toggles across the whole class of method / trait / impl / operator / derive edits.
    let base = "
use std::fmt;
use std::ops::{Add, Deref, Index};
#[derive(Clone, Copy, PartialEq, Debug)]
struct K(i32);
struct Wrap { k: K }
struct Outer(K);
struct E1(i32);
struct E2(i32);
trait Size {
    fn size(&self) -> i32 { 10 }
    fn tag() -> i32 { 3 }
}
impl Size for K {
    fn size(&self) -> i32 { self.0 }
}
impl Deref for Outer {
    type Target = K;
    fn deref(&self) -> &K { &self.0 }
}
impl Index<usize> for Outer {
    type Output = i32;
    fn index(&self, _i: usize) -> &i32 { &self.0.0 }
}
impl Add for K {
    type Output = K;
    fn add(self, o: K) -> K { K(self.0 + o.0) }
}
impl fmt::Display for K {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, \"K({})\", self.0) }
}
impl From<E1> for E2 {
    fn from(e: E1) -> E2 { E2(e.0 + 1) }
}
fn make_wrap() -> Wrap { Wrap { k: K(4) } }
fn generic<T>(k: &K, _t: T) -> i32 { k.size() + K::tag() }
fn try_conv(x: i32) -> Result<i32, E2> {
    let r: Result<i32, E1> = if x < 0 { Err(E1(x)) } else { Ok(x) };
    let v = r?;
    Ok(v)
}
fn use_all(k: K, o: &Outer) -> i32 {
    let _w = make_wrap();
    let a = k + K(1);
    let eq = (a == K(2)) as i32;
    let s = format!(\"{a}\");
    let c = |x: &K| x.size();
    let b = Box::new(a);
    c(&a) + o.deref().size() + o[0] + b.size() + generic(&a, 0i32) + eq + s.len() as i32 + try_conv(k.0).is_ok() as i32
}
fn main() {
    let o = Outer(K(5));
    println!(\"{}\", use_all(K(1), &o));
}
";
    let extras: [&str; 12] = [
        "impl K { fn size(&self) -> i32 { self.0 * 100 } }\n",
        "impl K { fn tag() -> i32 { 99 } }\n",
        "impl K { const SCALE: i32 = 7; }\n",
        "impl K { fn clone(&self) -> K { K(self.0 + 50) } }\n",
        "impl Outer { fn size(&self) -> i32 { 777 } }\n",
        "impl Drop for Wrap { fn drop(&mut self) { println!(\"drop {}\", self.k.0); } }\n",
        "impl Drop for K { fn drop(&mut self) { println!(\"dk {}\", self.0); } }\n",
        "trait Extra { fn size(&self) -> i32 { 5 } }\nimpl<T> Extra for T {}\n",
        "trait Ping { fn ping(&self) -> i32; }\nimpl Ping for i32 { fn ping(&self) -> i32 { *self } }\n",
        "struct IterK { n: i32 }\nimpl Iterator for IterK { type Item = i32; fn next(&mut self) -> Option<i32> { if self.n == 0 { None } else { self.n -= 1; Some(self.n) } } }\n",
        "impl Size for Outer { fn size(&self) -> i32 { 42 } }\n",
        "const K_VAL: i32 = 12;\n",
    ];
    let toggles: [(&str, &str); 9] = [
        ("#[derive(Clone, Copy, PartialEq, Debug)]", "#[derive(Clone, PartialEq, Debug)]"),
        ("#[derive(Clone, Copy, PartialEq, Debug)]", "#[derive(Clone, Copy, Debug)]"),
        ("fn size(&self) -> i32 { self.0 }", ""),
        ("impl Add for K {\n    type Output = K;\n    fn add(self, o: K) -> K { K(self.0 + o.0) }\n}", "impl Add for K {\n    type Output = K;\n    fn add(self, o: K) -> K { K(self.0 + o.0 + 10) }\n}"),
        ("impl fmt::Display for K {\n    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, \"K({})\", self.0) }\n}", ""),
        ("impl From<E1> for E2 {\n    fn from(e: E1) -> E2 { E2(e.0 + 1) }\n}", "impl From<E1> for E2 {\n    fn from(e: E1) -> E2 { E2(e.0 + 20) }\n}"),
        ("impl Deref for Outer {\n    type Target = K;\n    fn deref(&self) -> &K { &self.0 }\n}", ""),
        ("fn size(&self) -> i32 { 10 }", "fn size(&self) -> i32 { 25 }"),
        ("println!(\"{}\", use_all(K(1), &o));", "let mut s = 0; for i in 0..3 { s += i; } println!(\"{} {}\", use_all(K(1), &o), s);"),
    ];
    let mut seed = 42u64;
    let mut rnd = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    let mut active = [false; 12];
    let mut mod_on = [false; 9];
    let mut e = Engine::new(Real::HOST);
    closure_step(&mut e, base);
    assert_eq!(e.diags(), [], "base must compile cleanly");
    let mut good = 0;
    for _ in 0..160 {
        if rnd(20) == 0 {
            active = [false; 12];
            mod_on = [false; 9];
        } else if rnd(2) == 0 {
            let k = rnd(extras.len());
            active[k] = !active[k];
        } else {
            let k = rnd(toggles.len());
            mod_on[k] = !mod_on[k];
        }
        let mut src = base.to_string();
        for (on, &(a, b)) in mod_on.iter().zip(&toggles) {
            if *on { src = src.replace(a, b); }
        }
        for (on, &ex) in active.iter().zip(&extras) {
            if *on { src.push_str(ex); }
        }
        closure_step(&mut e, &src);
        good += e.diags().is_empty() as usize;
    }
    assert!(good > 30, "{good}");
}

/// Release code bytes and diagnostic order/placement must not depend on daemon history (u03, u04).
#[test]
fn daemon_history_does_not_affect_release_bytes_or_diag_order() {
    // u03: prior Rc+RefCell build must not change release bytes of BinaryHeap + Rc+RefCell.
    let u03_first = r#"
fn main() {
    { let r = std::rc::Rc::new(std::cell::RefCell::new(vec![1, 2])); r.borrow_mut().push(3); println!("{r:?} {}", std::rc::Rc::strong_count(&r)); }
}
"#;
    let u03_second = r#"
use std::collections::{BTreeMap, BTreeSet, HashSet};
fn main() {
    { let mut h = std::collections::BinaryHeap::new(); for i in [3, 9, 4] { h.push(i); } println!("{:?} {:?}", h.pop(), h.into_sorted_vec()); }
    { let r = std::rc::Rc::new(std::cell::RefCell::new(vec![1, 2])); r.borrow_mut().push(3); println!("{r:?} {}", std::rc::Rc::strong_count(&r)); }
}
"#;
    let mut e = Engine::new(Real::HOST);
    e.update_owned(u03_first.into(), false);
    assert_eq!(e.diags(), []);
    e.update_owned(u03_second.into(), false);
    let mut fresh = Engine::new(Real::HOST);
    fresh.update_owned(u03_second.into(), false);
    assert_eq!(built(&mut e, true), built(&mut fresh, true), "u03 release bytes differ from fresh");

    // u04 part 1: ambiguous trait method names follow source order, not interning history.
    let u04_first = "trait B { fn f(&self) -> i32; }\nfn main() {}\n";
    let u04_second = "trait A { fn f(&self) -> i32; }\ntrait B { fn f(&self) -> i32; }\nfn g<T: A + B>(t: T) -> i32 { t.f() }\nfn main() {}\n";
    let mut e = Engine::new(Real::HOST);
    e.update(u04_first);
    e.update(u04_second);
    let mut fresh = Engine::new(Real::HOST);
    fresh.update(u04_second);
    assert_eq!(e.diags(), fresh.diags(), "u04 ambiguous-method differs from fresh");
    assert!(e.diags()[0].message.contains("`A` and `B`"), "{:?}", e.diags());

    // u04 part 2: conflicting-impls stays on the second impl in source order and names `T` (not `#0`).
    let c_first = "trait A {}\nimpl A for i32 {}\nfn main() {}\n";
    let c_second = "trait A {}\nimpl<T: Clone> A for T {}\nimpl A for i32 {}\nfn main() {}\n";
    let c_swapped = "trait A {}\nimpl A for i32 {}\nimpl<T: Clone> A for T {}\nfn main() {}\n";
    let mut e = Engine::new(Real::HOST);
    e.update(c_first);
    e.update(c_second);
    let mut fresh = Engine::new(Real::HOST);
    fresh.update(c_second);
    assert_eq!(e.diags(), fresh.diags(), "u04 conflicting-impls differs from fresh");
    assert!(e.diags()[0].message.contains("impl A for T") && !e.diags()[0].message.contains("#0"), "{:?}", e.diags());
    // Swapping the two impls moves the error to the new second impl, matching fresh.
    e.update(c_swapped);
    let mut fresh2 = Engine::new(Real::HOST);
    fresh2.update(c_swapped);
    assert_eq!(e.diags(), fresh2.diags(), "u04 swapped conflicting-impls differs from fresh");
}

#[test]
fn macro_edits() {
    let mut e = Engine::new(Real::HOST);
    let src = "macro_rules! make { ($n:ident,$v:expr)=>{fn $n()->i32{$v+1}} }\nmake!(a,1);\nmake!(b,2);\nfn main(){println!(\"{} {}\",a(),b());}";
    let one = src.replace("a,1", "a,3");
    let both = one.replace("+1", "+5");
    for (s, count) in [(src,3), (&one,1), (&both,2)] {
        assert_eq!(e.update(s).redone, count);
        assert!(e.diags().is_empty(), "{:?}", e.diags());
        closure_step(&mut e, s);
    }
    for broken in [src.replace("a,1","a,true"),src.replace("a,1","a,")] {
        e.update(&broken);
        assert_eq!(e.source().0, broken);
        let d = &e.diags()[0];
        assert!(d.message.contains("make!"), "{d:?}");
        assert!(broken[d.start as usize..d.end as usize].starts_with("make!"));
        closure_step(&mut e, src);
        assert!(e.diags().is_empty());
    }
}

/// Go through `base` with each of these edits and back, every state compared with a build from nothing.
fn there_and_back(base: &str, edits: &[(&str, &str)]) {
    let mut e = Engine::new(Real::HOST);
    closure_step(&mut e, base);
    assert_eq!(e.diags(), []);
    for (a, b) in edits {
        assert!(base.contains(a), "{a}");
        for text in [&*base.replace(a, b), base] { closure_step(&mut e, text); }
    }
}

/// A body may keep its callees, change a type argument, stop calling
/// a function, or call it from a closure. A changed signature also matters.
#[test]
fn provided_graph_after_an_edit() {
    let base = r#"fn id<T>(x: T) -> T { x }
fn value() -> i32 { 3 }
fn main() { println!("{} {}", id(7i32), value()); }"#;
    let mut e = Engine::new(Real::HOST);
    closure_step(&mut e, base);
    for (before, after) in [
        ("7i32", "8i32"),
        ("7i32", "7u64"),
        ("id(7i32)", "7i32"),
        ("id(7i32)", "(|| id(7i32))()"),
        ("-> i32", "-> u64"),
    ] {
        for text in [&*base.replace(before, after), base] {
            closure_step(&mut e, text);
            assert_eq!(e.diags(), [], "{text}");
        }
    }
}

/// With many types a function does not look at all that it reaches, but what it is made of may still depend on them.
#[test]
fn far_types_in_a_large_program() {
    let mut src = String::from("use std::cell::Cell;\nuse std::rc::Rc;\ntype Far = Vec<S21>;\n");
    for i in 0..40 {
        let next = if i == 20 { "Far".into() } else { format!("Vec<S{}>", (i + 1) % 40) };
        src += &format!("#[derive(Clone, Debug, PartialEq)]\nstruct S{i} {{ a: {next}, n{i}: i32 }}\n#[derive(Clone, Copy)]\nstruct L{i}<'a> {{ a: Option<&'a L{}<'a>>, m{i}: &'a str }}\n", (i + 1) % 40);
    }
    src += "fn made() -> S1 { S1 { a: vec![S2 { a: vec![], n2: 2 }], n1: 1 } }
fn two(s: &S1) -> Vec<S1> { let k = vec![s.clone(), s.clone()]; k }
fn show(s: &S1) { println!(\"{s:?} {}\", *s == made()); }
fn send<T: Send>(t: T) -> T { t }
fn sent() -> S1 { send(made()) }
fn shorter<'a>(l: &'a L1<'static>) -> &'a L1<'a> { l }
fn main() { let s = made(); two(&s); show(&sent()); println!(\"{}\", shorter(&L1 { a: None, m1: \"m\" }).m1); }
";
    there_and_back(&src, &[
        ("fn made()", "impl Drop for S20 { fn drop(&mut self) { println!(\"gone\"); } }\nfn made()"),
        ("#[derive(Clone, Debug, PartialEq)]\nstruct S20", "impl Clone for S20 { fn clone(&self) -> S20 { println!(\"copy\"); S20 { a: vec![], n20: 1 } } }\n#[derive(Debug, PartialEq)]\nstruct S20"),
        ("#[derive(Clone, Debug, PartialEq)]\nstruct S20", "impl std::fmt::Debug for S20 { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(\"mine\") } }\n#[derive(Clone, PartialEq)]\nstruct S20"),
        ("#[derive(Clone, Debug, PartialEq)]\nstruct S20", "#[derive(Clone, Debug)]\nstruct S20"),
        ("n20: i32", "n20: String"),
        ("n20: i32", "n20: Rc<i32>"),
        ("m20: &'a str", "m20: &'a Cell<&'a str>"),
        ("type Far = Vec<S21>", "type Far = Option<Box<S3>>"),
        ("type Far = Vec<S21>", "type Far = Rc<S3>"),
        ("struct S20 {", "struct S20b {"),
    ]);
}

/// What `impl Trait` hides is made of what the function calls, so whoever uses the result is redone when a
/// function changes that only the one with the `impl Trait` calls (o01).
#[test]
fn hidden_types_follow_what_they_are_made_of() {
    let list = "fn list() -> Vec<i32> { vec![1, 2] }";
    let others = [(list, "fn list() -> [i32; 3] { [1, 2, 3] }"), (list, "fn list() -> Option<i32> { Some(9) }"), (list, "fn list() -> Vec<i32> { vec![5] }")];
    // A chain over several functions.
    there_and_back(&format!("{list}
fn a() -> impl Iterator<Item = i32> {{ list().into_iter() }}
fn b() -> impl Iterator<Item = i32> {{ a().map(|x| x + 1) }}
fn c() -> impl Iterator<Item = i32> {{ b().chain(a()) }}
fn sum() -> i32 {{ c().sum() }}
fn main() {{ println!(\"{{}} {{}}\", sum(), c().count()); }}
"), &others);
    // Methods, and types with parameters.
    let raw = "fn raw(&self) -> Vec<T> { self.all.clone() }";
    there_and_back(&format!("struct Pile<T> {{ all: Vec<T> }}
impl<T: Clone> Pile<T> {{
    {raw}
    fn each(&self) -> impl Iterator<Item = T> {{ self.raw().into_iter() }}
}}
fn main() {{ for x in (Pile {{ all: vec!['a', 'b'] }}).each() {{ println!(\"{{x}}\"); }} println!(\"{{}}\", Pile {{ all: vec![1u8] }}.each().count()); }}
"), &[(raw, "fn raw(&self) -> Option<T> { self.all.first().cloned() }")]);
    let twice = "fn twice<T: Clone>(t: T) -> Vec<T> { vec![t.clone(), t] }";
    there_and_back(&format!("{twice}
fn each<T: Clone>(t: T) -> impl Iterator<Item = T> {{ twice(t).into_iter() }}
fn main() {{ for x in each(5) {{ println!(\"{{x}}\"); }} println!(\"{{}}\", each(\"a\").count()); }}
"), &[(twice, "fn twice<T: Clone>(t: T) -> Option<T> { Some(t) }")]);
    // Closures that keep a result, or call the function themselves.
    let size = "fn size(x: i32) -> i32 { x + 4 }";
    there_and_back(&format!("{size}
struct Held<F: Fn(i32) -> i32> {{ f: F }}
fn add() -> impl Fn(i32) -> i32 {{ let n = size(1); move |x| x + n as i32 }}
fn held() -> Held<impl Fn(i32) -> i32> {{ let n = size(2); Held {{ f: move |x| x * n as i32 }} }}
fn count() -> impl FnMut() -> i32 {{ let mut n = size(3); move || {{ n += 1; n as i32 }} }}
fn inner() -> impl Iterator<Item = i32> {{ (0..3).map(|x| size(x)).map(|x| x as i32) }}
fn main() {{
    let mut c = count();
    println!(\"{{}} {{}} {{}} {{}} {{:?}}\", add()(1), (held().f)(2), c(), c(), inner().collect::<Vec<_>>());
}}
"), &[(size, "fn size(x: i32) -> i64 { x as i64 + 4 }"), (size, "fn size(x: i32) -> u8 { x as u8 + 4 }")]);
    // A test that passed is not taken for passed when only that changed.
    let tests = format!("{list}\nfn a() -> impl Iterator<Item = i32> {{ list().into_iter() }}\n#[test]\nfn one() {{ assert_eq!(a().sum::<i32>(), 3); }}\n#[test]\nfn two() {{}}\n");
    let mut e = Engine::new(Real::HOST);
    e.update(&tests);
    assert_eq!(e.diags(), []);
    let at = e.generation();
    for t in e.tests(&given()) { e.record_pass(&t, at, &given()); }
    e.update(&tests.replace(others[0].0, others[0].1));
    assert_eq!(e.tests(&given()).iter().map(|t| t.cached).collect::<Vec<_>>(), [false, true]);
}

/// A file or a variable can have changed since a test passed, and nothing in the source says so (xl10).
#[test]
fn passes_count_only_without_anything_outside() {
    let outside = [
        "std::fs::read_to_string(\"x\").is_err()", "std::path::Path::new(\"x\").exists()", "std::fs::read_dir(\".\").is_ok()", "std::fs::write(\"x\", \"\").is_ok()",
        "std::env::var(\"X\").is_ok()", "std::env::vars().count() > 0", "std::env::args().count() > 0", "std::env::current_dir().is_ok()",
        "std::time::Instant::now().elapsed().as_secs() < 9", "std::time::SystemTime::now() > std::time::UNIX_EPOCH", "std::io::stdin().read_line(&mut String::new()).is_ok()",
        "std::process::Command::new(\"x\").status().is_err()", "std::process::id() > 0", "std::net::TcpStream::connect(\"127.0.0.1:1\").is_err()",
        "[1].iter().map(|_| deep()).all(|x| x)", "{ let f: Box<dyn Fn() -> bool> = Box::new(deep); f() }", "{ let l: &dyn Look = &1; l.look() }",
    ];
    let mut src = String::from("use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
fn deep() -> bool { std::env::var(\"X\").is_ok() }
trait Look { fn look(&self) -> bool; }
impl Look for i32 { fn look(&self) -> bool { std::fs::metadata(\"x\").is_ok() } }
#[test]
fn pure() -> Result<(), Box<dyn std::error::Error>> {
    println!(\"{:?}\", 1.5);
    eprintln!(\"{:>5}\", \"é\");
    let mut m: HashMap<String, Vec<i32>> = HashMap::new();
    m.entry(\"a\".to_string()).or_default().push(\"12\".parse()?);
    let (sorted, set): (BTreeMap<_, _>, HashSet<_>) = (m.iter().collect(), m.keys().cloned().collect());
    let mut s = String::new();
    write!(s, \"{sorted:?} {set:?} {:.2}\", \"2.5\".parse::<f64>()?.sqrt().sin())?;
    let add: Box<dyn Fn(usize) -> usize> = Box::new(move |x| x + m.len());
    let mut v: Vec<_> = s.chars().rev().collect();
    v.sort();
    assert_eq!(add(v.len()), s.chars().count() + 1, \"{v:?}\");
    Ok(())
}
#[test]
#[should_panic(expected = \"no\")]
fn panics() { let v: Vec<i32> = vec![]; let r: Result<i32, String> = Err(format!(\"no {v:?}\")); r.unwrap(); }
");
    for (i, o) in outside.iter().enumerate() { src += &format!("#[test]\nfn t{i}() {{ assert!({o}); }}\n"); }
    let mut e = Engine::new(Real::HOST);
    e.update(&src);
    assert_eq!(e.diags(), []);
    let at = e.generation();
    for t in e.tests(&given()) { e.record_pass(&t, at, &given()); }
    assert_eq!(e.tests(&given()).into_iter().filter(|t| t.cached).map(|t| t.name).collect::<Vec<_>>(), ["pure", "panics"]);
}

/// `use .. as` can make an `impl` one for another type or trait, without a change to its text (o02).
#[test]
fn an_impl_follows_the_use_in_its_header() {
    let base = "use std::collections::HashMap as M;
use A as T;
use Go as G;
struct A(i32);
struct B(i32);
trait Go { fn go(self) -> i32; fn len(self) -> usize; }
trait Run { fn run(&self) -> i32; }
trait Far { fn far(&self) -> i32 { 1 } }
impl Far for A {}
impl Go for &A { fn go(self) -> i32 { 1 } fn len(self) -> usize { 1 } }
impl Go for &B { fn go(self) -> i32 { 2 } fn len(self) -> usize { 2 } }
impl G for T { fn go(self) -> i32 { 3 } fn len(self) -> usize { 3 } }
impl Run for Vec<T> { fn run(&self) -> i32 { 4 } }
impl Run for [B] { fn run(&self) -> i32 { 5 } }
impl Run for [A] { fn run(&self) -> i32 { 6 } }
impl Go for M<i32, i32> { fn go(self) -> i32 { 7 } fn len(self) -> usize { 7 } }
fn a() -> i32 { A(1).go() }
fn b() -> i32 { B(1).go() }
fn lists() -> (i32, i32) { (vec![A(1)].run(), vec![B(1)].run()) }
fn map() -> usize { let m: std::collections::HashMap<i32, i32> = [(1, 2)].into_iter().collect(); m.len() }
fn tree() -> usize { let m: std::collections::BTreeMap<i32, i32> = [(1, 2)].into_iter().collect(); m.len() }
fn main() { println!(\"{} {} {:?} {} {}\", a(), b(), lists(), map(), tree()); }
";
    there_and_back(base, &[
        ("use A as T", "use B as T"), ("use A as T", "type T = B"), ("collections::HashMap as M", "collections::BTreeMap as M"),
        ("use Go as G", "use Far as G"), ("use A as T;", "use std::rc::Rc as T;"), ("use A as T;", ""),
    ]);
    // A `use` of what another one brings in.
    there_and_back("use std::fmt as m;
use m::Error as E;
trait Go { fn go(self) -> i32; }
impl Go for E { fn go(self) -> i32 { 1 } }
impl Go for &std::fmt::Error { fn go(self) -> i32 { 2 } }
fn one() -> i32 { std::fmt::Error.go() }
fn main() { println!(\"{}\", one()); }
", &[("std::fmt as m", "std::io as m")]);
    // Those that no `impl` names redo nothing but what has the name in it.
    let f = Front::default();
    let mut e = Engine::new(&f);
    let base = "use A as T;\nstruct A(i32);\nstruct B(i32);\ntrait Go { fn go(&self) -> i32 { 1 } }\nimpl Go for A {}\nfn a(a: &A) -> i32 { a.go() }\nfn t(t: &T) {}\nfn main() {}\n";
    real_step(&mut e, &f, base);
    assert_eq!(e.diags(), []);
    assert_eq!(real_step(&mut e, &f, &base.replace("A as T", "B as T")), "T t");
}

/// `write!` calls `write_fmt`, which its text does not say.
#[test]
fn write_follows_a_method_of_its_own() {
    there_and_back("use std::fmt::Write;
struct Out(String);
impl Write for Out { fn write_str(&mut self, s: &str) -> std::fmt::Result { self.0.push_str(s); Ok(()) } }
fn one(o: &mut Out) { write!(o, \"a{}\", 1).unwrap(); }
fn line(o: &mut Out) { writeln!(o, \"b\").unwrap(); }
fn main() { let mut o = Out(String::new()); one(&mut o); line(&mut o); println!(\"{}\", o.0); }
", &[
        ("struct Out(String);", "struct Out(String);\nimpl Out { fn write_fmt(&mut self, _: std::fmt::Arguments<'_>) -> std::fmt::Result { self.0.push('q'); Ok(()) } }"),
        ("struct Out(String);", "struct Out(String);\ntrait Other { fn write_fmt(&mut self, _: std::fmt::Arguments<'_>) -> std::fmt::Result { Ok(()) } }\nimpl Other for Out {}"),
    ]);
}

/// Making a function again that comes out as it was is no reason to make machine code again, for it or what has it inside.
#[test]
fn what_comes_out_the_same_keeps_its_code() {
    let base = "
use std::collections::BTreeMap;
struct P { x: i32 }
impl P { fn new(x: i32) -> P { P { x } } fn sum(&self) -> i32 { self.x + 1 } }
fn all(v: &[i32]) -> Vec<i32> { let k = 3; v.iter().map(|x| x * k).collect() }
fn main() { let mut m = BTreeMap::new(); for x in all(&[1, 2]) { m.insert(x, P::new(x).sum()); } println!(\"{m:?}\"); }
";
    let codes = |e: &Engine<Real>| e.fns.iter().map(|f| (f.sym, f.code.clone())).collect::<HashMap<_, _>>();
    for added in ["trait T { fn t(&self) -> i32; }\nimpl T for i32 { fn t(&self) -> i32 { 1 } }\n", "struct Q;\nimpl Q { fn sum(&self) -> i32 { 1 } fn new() -> Q { Q } }\n"] {
        let mut e = Engine::new(Real::HOST);
        e.update(base);
        let main = e.main().unwrap();
        assert!(e.optimize(main) > 5);
        let before = codes(&e);
        let stats = e.update(&format!("{base}{added}"));
        assert!(stats.redone > 1, "nothing was made again after {added}");
        assert_eq!(e.optimize(main), 0, "after {added}");
        let after = codes(&e);
        assert!(before.iter().all(|(s, c)| c.as_ref().map(Arc::as_ptr) == after[s].as_ref().map(Arc::as_ptr)), "after {added}");
        there_and_back(base, &[("struct P", &format!("{added}struct P"))]);
    }
}

/// The same when a method comes in front of the one that is called, whose name is not in the text of the users (o06).
#[test]
fn hidden_types_follow_the_method_that_is_found() {
    let own = "struct Zz;\nimpl Zz { fn items(&self) -> [i32; 3] { [1, 2, 3] } }";
    for (g, call) in [
        ("fn g() -> impl Iterator<Item = i32> { zz().items().into_iter() }", "g()"), ("fn g<T>(_: T) -> impl Iterator<Item = i32> { zz().items().into_iter() }", "g('a')"),
        ("struct G;\nimpl G { fn g(&self) -> impl Iterator<Item = i32> { zz().items().into_iter() } }", "G.g()"), ("fn g() -> impl Fn() -> i32 { let i = zz().items(); move || i[0] }", "[g()].iter().map(|g| g())"),
        ("fn f() -> impl Iterator<Item = i32> { zz().items().into_iter() }\nfn g() -> impl Iterator<Item = i32> { f().map(|x| x + 1) }", "g()"),
    ] {
        let base = format!("
trait Tr {{ fn items(&self) -> Vec<i32>; }}
struct Zz;
impl Tr for Zz {{ fn items(&self) -> Vec<i32> {{ vec![1, 2] }} }}
fn zz() -> Zz {{ Zz }}
{g}
fn sum() -> i32 {{ {call}.sum() }}
fn main() {{ println!(\"{{}} {{}}\", sum(), {call}.map(|x| x * 2).count()); }}
");
        there_and_back(&base, &[("struct Zz;", own)]);
    }
}

/// A method that is new in a type matters to all who have a value of the type, though they do not say so, and to nobody else.
#[test]
fn a_new_method_matters_to_those_who_know_its_type() {
    let base = "
use std::collections::BTreeMap;
use std::ops::Deref;
use std::rc::Rc;
trait Tag { fn tag(&self) -> i32; fn make() -> Self where Self: Sized; }
struct Zz(i32);
type Alias = Zz;
impl Tag for Zz { fn tag(&self) -> i32 { self.0 } fn make() -> Self { Zz(7) } }
impl Zz { fn within(&self) -> i32 { self.tag() + Self::make().0 } }
struct Other;
impl Tag for Other { fn tag(&self) -> i32 { 3 } fn make() -> Self { Other } }
struct Holds { z: Zz, all: Vec<Zz>, by: BTreeMap<i32, Rc<Zz>> }
struct Leads(Zz);
impl Deref for Leads { type Target = Zz; fn deref(&self) -> &Zz { &self.0 } }
struct Gen<T> { t: T }
impl<T> Gen<T> { fn get(&self) -> &T { &self.t } }
struct Walk(i32);
impl Iterator for Walk { type Item = Zz; fn next(&mut self) -> Option<Zz> { self.0 -= 1; if self.0 > 0 { Some(Zz(self.0)) } else { None } } }
fn make() -> Holds { Holds { z: Zz(1), all: vec![Zz(2)], by: BTreeMap::from([(1, Rc::new(Zz(3)))]) } }
fn boxed() -> Box<Zz> { Box::new(Zz(4)) }
fn pair() -> (i32, Option<Zz>) { (1, Some(Zz(5))) }
fn walks() -> impl Iterator<Item = Zz> { Walk(3) }
fn gen_() -> Gen<Zz> { Gen { t: Zz(6) } }
fn by_result() -> i32 { boxed().tag() }
fn by_field(h: &Holds) -> i32 { h.z.tag() + h.all[0].tag() + h.by[&1].tag() }
fn by_deref(l: &Leads) -> i32 { l.deref().tag() }
fn by_closure(h: &Holds) -> i32 { let f = |i: usize| h.all[i].tag(); f(0) + h.all.iter().map(|z| z.tag()).sum::<i32>() }
fn by_pattern() -> i32 { match pair() { (n, Some(z)) => n + z.tag(), _ => 0 } }
fn by_hidden() -> i32 { let mut n = 0; for z in walks() { n += z.tag(); } n }
fn by_generic() -> i32 { gen_().get().tag() }
fn by_alias() -> i32 { Alias::make().0 }
fn by_bound<T: Tag>(t: &T) -> i32 { t.tag() + T::make().tag() }
fn by_copy() -> i32 { by_bound(&*boxed()) }
fn not_at_all(o: &Other) -> i32 { o.tag() }
fn main() {
    println!(\"{} {} {}\", by_result(), by_field(&make()), by_deref(&Leads(Zz(8))));
    println!(\"{} {} {} {}\", by_closure(&make()), by_pattern(), by_hidden(), by_generic());
    println!(\"{} {} {} {}\", by_alias(), by_copy(), not_at_all(&Other), Zz(9).within());
}
";
    let (tag, make) = ("struct Other;\nimpl Zz { fn tag(&self) -> i32 { 100 } }", "struct Other;\nimpl Zz { fn make() -> Zz { Zz(200) } }");
    there_and_back(base, &[("struct Other;", tag), ("struct Other;", make), ("struct Other;", "struct Other;\nimpl Other { fn tag(&self) -> i32 { 9 } }"), ("struct Other;", "struct Other;\nimpl Leads { fn tag(&self) -> i32 { 9 } }")]);
    let f = Front::default();
    let mut e = Engine::new(&f);
    real_step(&mut e, &f, base);
    // An `impl` that stands at another place among the items is always looked at again.
    let moved = "<Leads as Deref> <Other as Tag> <Walk as Iterator>";
    assert_eq!(real_step(&mut e, &f, &base.replace("struct Other;", tag)), format!("{moved} <Zz as Tag> <Zz as Tag>::tag Zz::tag Zz::within by_closure by_deref by_field by_generic by_hidden by_pattern by_result"));
    real_step(&mut e, &f, base);
    assert_eq!(real_step(&mut e, &f, &base.replace("struct Other;", "struct Far;\nimpl Far { fn tag(&self) -> i32 { 1 } fn make() -> Far { Far } }\nstruct Other;")), format!("{moved} Far Far::make Far::tag"));
}

/// What `#![allow(..)]` and `#[allow(..)]` let be counts for all that is inside, constants too.
#[test]
fn what_is_allowed_counts_for_all_inside() {
    let base = "#![allow(overflowing_literals)]
mod m { pub const K: u8 = 300; pub fn f() -> u8 { 301 } }
struct S(u8);
impl S { fn g(&self) -> u8 { self.0 & 302 } }
fn main() { println!(\"{} {} {}\", m::K, m::f(), S(3).g()); }
";
    let all = "(overflowing_literals)";
    there_and_back(base, &[(all, "(unused)"), ("= 300", "= 299"), ("302", "303"), ("fn g", "#[allow(unused)] fn g")]);
    let each = base.replace(all, "(unused)").replace("mod m {", "#[allow(overflowing_literals)] mod m {").replace("impl S {", "impl S { #![allow(overflowing_literals)]");
    there_and_back(&each, &[("#[allow(overflowing_literals)] mod m {", "mod m {"), ("#[allow(overflowing_literals)] mod m {", "mod m { #![allow(overflowing_literals)]"), ("{ #![allow(overflowing_literals)]", "{"), ("(unused)", all)]);
}

/// Random edits of files that have one of several texts in each place, which `pon_fuzz incremental` goes through too:
/// results with an `impl Trait`, methods in front of those of traits, and what the header of an `impl` reaches through
/// `use`, aliases, constants, modules and macros. Often there are several edits in one step.
fn random_places(program: usize, mut seed: u64, steps: usize) {
    let text = include_str!("edits.txt").split("//#\n").nth(program).unwrap();
    let places: Vec<Vec<&str>> = text.split("//@\n").map(|p| p.split("//|\n").collect()).collect();
    let open: Vec<usize> = (0..places.len()).filter(|&i| places[i].len() > 1).collect();
    let mut rnd = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    let mut e = Engine::new(Real::HOST);
    let (mut now, mut turned, mut good) = (vec![0; places.len()], false, 0);
    let mut last = (now.clone(), turned);
    for _ in 0..steps {
        for _ in 0..[1, 1, 2, 4][rnd(4)] {
            // The names stand first, and matter most.
            let i = open[rnd(open.len()).min(rnd(open.len()))];
            now[i] = rnd(places[i].len());
        }
        turned ^= rnd(8) == 0;
        let mut texts: Vec<&str> = places.iter().zip(&now).map(|(p, &i)| p[i]).collect();
        if turned { texts.reverse() }
        closure_step(&mut e, &texts.concat());
        if e.diags().is_empty() { (last, good) = ((now.clone(), turned), good + 1) } else if rnd(4) > 0 { (now, turned) = last.clone() }
    }
    assert!(good > steps / 4, "only {good} of these were programs without errors");
}
#[test]
fn random_edits_of_uses_and_hidden_types() { random_places(0, 11, 120) }
#[test]
fn random_edits_of_names_in_headers() { random_places(1, 13, 100) }
#[test]
fn random_edits_of_names_in_modules() { random_places(2, 13, 60) }
#[test]
fn random_edits_of_names_of_values_and_for_tests() { random_places(3, 13, 300) }
#[test]
fn random_edits_of_names_that_hide_others() { random_places(4, 13, 150) }

/// A new name in a file with modules: only what uses it is looked at again, also when it hides one of the library.
#[test]
fn a_new_name_reaches_only_what_uses_it() {
    let base = "
mod m { pub type A = i32; pub fn f() -> i32 { 5 } }
struct S { v: Vec<i32> }
trait T { fn t(&self) -> i32; }
impl T for i32 { fn t(&self) -> i32 { *self } }
fn boxed() -> i32 { let b = Box::new(7); *b }
fn made() -> S { S { v: vec![1, 2] } }
fn plain() -> i32 { made().v.len() as i32 }
fn main() { println!(\"{} {} {}\", boxed(), plain().t(), m::f()); }
";
    there_and_back(base, &[("struct S", "type Zz = i32;\nstruct S"), ("struct S", "type Box<T> = std::rc::Rc<T>;\nstruct S"), ("struct S", "use std::rc::Rc as Box;\nstruct S"), ("pub type A", "type Own = i32; pub type A")]);
    // Declarations with a name that the compiler knows look the same when the program has another one of that name.
    let known = "
struct S;
trait Of { fn of(&self) -> i32; }
impl Of for Vec<i32> { fn of(&self) -> i32 { 1 } }
fn list(v: Vec<i32>) -> i32 { let _ = v; 1 }
fn may() -> Result<(), String> { Ok(()) }
fn show(f: &mut std::fmt::Formatter) -> Result<(), std::fmt::Error> { write!(f, \"x\") }
fn calls() { let _ = (list(vec![1]), may().is_ok(), vec![1].of(), show); }
fn main() { calls() }
";
    there_and_back(known, &[("struct S;", "struct S;\nstruct Vec<T>(T);"), ("struct S;", "struct S;\ntype Vec<T> = Option<T>;"), ("struct S;", "struct S;\nuse std::collections::VecDeque as Vec;"), ("struct S;", "struct S;\nuse std::fmt::Result;"),
        ("struct S;", "struct S;\ntype Result<T, E> = std::result::Result<E, T>;"), ("struct S;", "struct S;\nstruct String;"), ("struct S;", "struct S;\nmod m { pub struct Vec<T>(T); }\nuse m::Vec;"), ("struct S;", "struct S;\nmod m { pub struct Vec<T>(T); }")]);
    // What stands in a function of an `impl` can use its trait, and does not change itself when that is another one.
    let own = "
mod a { pub trait P { fn q(&self) -> i32 { 1 } } pub trait Q { fn q(&self) -> i32 { 2 } } }
struct S; struct V; impl a::P for V {} impl a::Q for V {}
impl a::Q for S { fn q(&self) -> i32 { fn g() -> i32 { fn h() -> i32 { V.q() } h() } g() } }
fn main() { println!(\"{}\", a::Q::q(&V)); }
";
    there_and_back(own, &[("impl a::Q for S", "impl a::P for S"), ("impl a::Q for S", "impl S"), ("struct V;", "struct V; use a::P as _;"), ("struct V;", "struct V; use a::Q as _;"), ("fn g()", "use a::P; fn g()")]);
    let f = Front::default();
    let mut e = Engine::new(&f);
    let mut step = |text: &str| real_step(&mut e, &f, text);
    step(base);
    assert_eq!(step(&format!("{base}type Zz = i32;\n")), "Zz");
    step(base);
    // An `impl` that stands at another place among the items is always looked at again.
    assert_eq!(step(&base.replace("struct S", "type Zz = i32;\nstruct S")), "<i32 as T> Zz");
    step(base);
    assert_eq!(step(&format!("{base}type Box<T> = std::rc::Rc<T>;\n")), "Box boxed");
}

/// Random trees of modules, and random edits of them. (seed, how many items at first, edits)
fn random_modules(mut seed: u64, size: usize, steps: usize) {
    let mut rnd = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    let mut tree = trees::Tree::new(&mut rnd, size, &mut |text| { let mut e = Engine::new(Real::HOST); e.update(text); e.diags().is_empty() });
    let (mut e, mut last, mut good) = (Engine::new(Real::HOST), tree.clone(), 0);
    for step in 0..=steps {
        if std::env::var_os("SHOW").is_some() { println!("//### {step}\n{}", tree.text()) }
        closure_step(&mut e, &tree.text());
        if e.diags().is_empty() { (last, good) = (tree.clone(), good + 1) } else if rnd(8) > 0 { tree = last.clone() }
        if step < steps { for _ in 0..[1, 1, 2, 4][rnd(4)] { tree.edit(&mut rnd); } }
    }
    assert!(good > steps / 8, "only {good} of these were programs without errors");
}
/// The same with modules in files of their own, which must make no difference to all of it in one file.
fn random_files(mut seed: u64, size: usize, steps: usize) {
    let mut rnd = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    let mut tree = trees::Tree::new(&mut rnd, size, &mut |text| { let mut e = Engine::new(Real::HOST); e.update(text); e.diags().is_empty() });
    tree.place(&mut rnd, true);
    let (mut e, mut last, mut good) = (Engine::new(Real::HOST), tree.clone(), 0);
    // Which of two such `impl` blocks comes second depends on the order of the files.
    let said = |e: &Engine<Real>| { let (text, _) = e.source(); let mut d: Vec<_> = e.diags().iter().map(|d| if d.code == "conflicting-impls" { (d.code, d.message.split(", by").next().unwrap_or("").to_string(), "".into()) } else { (d.code, d.message.clone(), text[d.start as usize..d.end as usize].to_string()) }).collect(); d.sort(); d };
    for step in 0..=steps {
        let (root, files) = tree.files();
        if std::env::var_os("SHOW").is_some() { println!("//### {step}\n{root}"); for (p, t) in &files { println!("//## {p}\n{t}") } }
        program_step(&mut e, &root, &mut Made(files.into_iter().map(|(p, t)| (p.into(), t.into())).collect()));
        if !tree.doubles() {
            let mut one = Engine::new(Real::HOST);
            one.update_owned(tree.text(), false);
            let (split, whole) = (said(&e), said(&one));
            // Where reading goes on after such an error depends on the lines.
            if split.iter().chain(&whole).any(|d| d.0 == "syntax") { assert!(!split.is_empty() && !whole.is_empty()) } else { assert_eq!(split, whole, "{}", tree.text()) }
        }
        if e.diags().is_empty() { (last, good) = (tree.clone(), good + 1) } else if rnd(8) > 0 { tree = last.clone() }
        if step < steps { for _ in 0..[1, 1, 2, 4][rnd(4)] { if rnd(5) == 0 { tree.place(&mut rnd, false) } else { tree.edit(&mut rnd); } } }
    }
    assert!(good > steps / 8, "only {good} of these were programs without errors");
}
/// What an edit in one module says to others that do not write what was edited. Each line has the text and what comes instead.
#[test]
fn what_a_name_means_in_a_module() {
    let base = "
struct S(i32);
#[derive(Clone, Copy)]
enum E { X = m::K as isize, Y }
pub trait P { fn p(&self) -> i32; }
pub trait Q { fn p(&self) -> i32; }
impl P for S { fn p(&self) -> i32 { 1 } }
impl Q for S { fn p(&self) -> i32 { 2 } }
mod m {
    use super::P;
    use super::a::*;
    pub const K: i32 = L + 1;
    pub fn method() -> i32 { super::S(1).p() }
    pub fn generic<X>(_: X) -> i32 { super::S(1).p() + f() }
    pub const fn fixed() -> i32 { L * 2 }
}
mod a { pub const L: i32 = 1; pub fn f() -> i32 { 10 } }
mod b { pub const L: i32 = 2; pub fn f() -> i32 { 20 } }
mod n { pub type T = super::a::T; pub use super::inner::N; pub fn local() -> i32 { use super::star::*; super::S(1).p() } }
mod star { pub use super::P; }
mod inner { pub const N: usize = 1; }
mod c { impl super::S { pub fn own(&self) -> i32 { near() } } fn near() -> i32 { 100 } }
mod d { fn near() -> i32 { 200 } pub fn d() -> i32 { near() } }
trait Of { fn of(&self) -> i32 { 5 } }
impl Of for [i32; n::N] {}
fn main() { println!(\"{} {} {} {} {} {} {} {}\", E::X as i32, m::method(), m::generic('a'), m::fixed(), n::local(), S(1).own(), d::d(), [1; n::N].of()); }
".replace("mod n { pub type T = super::a::T; ", "mod n { ");
    let own = "impl super::S { pub fn own(&self) -> i32 { near() } }";
    let moved = base.replace(&format!("mod c {{ {own}"), "mod c {").replace("mod d {", &format!("mod d {{ {own}"));
    assert!(moved != base);
    there_and_back(&base, &[
        ("    use super::P;", "    use super::Q;"), ("    use super::P;", "    use super::Q as _;"), ("    use super::P;", ""), ("    use super::P;", "    use super::{P, Q};"),
        ("use super::a::*;", "use super::b::*;"), ("use super::a::*;", "use super::a::*;\n    use super::b::*;"), ("use super::a::*;", "use super::a::*;\n    use super::b::{L, f};"), ("pub const L: i32 = 1;", "const L: i32 = 1;"),
        ("mod star { pub use super::P; }", "mod star { pub use super::Q; }"), ("mod star { pub use super::P; }", "mod star { use super::P; }"), ("mod star { pub use super::P; }", "mod star {}"),
        ("pub use super::inner::N;", "pub const N: usize = 2;"), ("mod inner { pub const N: usize = 1; }", "mod inner { pub const N: usize = 2; }"), ("pub fn own", "fn own"), ("mod b {", "mod b2 {"),
    ]);
    let mut e = Engine::new(Real::HOST);
    for text in [&base, &moved, &base] { closure_step(&mut e, text); assert_eq!(e.diags(), []) }
}
/// A trait of which several `*` bring one of the same name, and all that may be behind it.
#[test]
fn a_trait_that_several_stars_bring() {
    let base = "
struct S;
mod x { pub trait Q { fn x(&self) -> i32 { 1 } } impl Q for super::S {} }
mod y { pub trait Q { fn y(&self) -> i32 { 2 } } impl Q for super::S {} }
mod z { pub trait Q { fn z(&self) -> i32 { 3 } } impl Q for super::S {} }
mod u {
    use super::x::*;
    pub fn f() -> i32 { super::S.x() }
}
mod v { pub use super::u::*; pub mod w { pub use crate::x::*; } pub fn g() -> i32 { use w::*; crate::S.x() } }
fn main() { println!(\"{} {}\", u::f(), v::g()); }
";
    let two = base.replace("    use super::x::*;", "    use super::x::*;\n    use super::y::*;");
    let inner = base.replace("pub use crate::x::*;", "pub use crate::x::*; pub use crate::y::*;");
    there_and_back(base, &[("    use super::x::*;", "    use super::x::*;\n    use super::y::*;"), ("pub use crate::x::*;", "pub use crate::x::*; pub use crate::y::*;"), ("use w::*;", "use w::*; use crate::y::*;"), ("use w::*;", "use w::*; use crate::y::Q;")]);
    // These begin with an error.
    let from = |base: &str, edits: &[(&str, &str)]| {
        let mut e = Engine::new(Real::HOST);
        for text in edits.iter().flat_map(|(a, b)| { assert!(base.contains(a), "{a}"); [base.to_string(), base.replace(a, b)] }) { closure_step(&mut e, &text); }
    };
    from(&two, &[("use super::y::*;", "use super::z::*;"), ("use super::y::*;", "use super::y::*;\n    use super::z::*;"), ("use super::x::*;", "use super::z::*;"), ("    use super::x::*;", "    use super::x::*;\n    use super::x::Q;"), ("S.x() }\n}", "S.y() }\n}")]);
    from(&inner, &[("pub use crate::y::*;", "pub use crate::z::*;"), ("pub use crate::x::*; pub use crate::y::*;", "pub use crate::z::*; pub use crate::y::*;"), ("pub use crate::y::*;", "use crate::y::*;")]);
}
/// SEEDS=100..200 runs others. With SHOW=1 it prints the programs too.
#[test]
#[ignore]
fn random_edits_of_modules_more() {
    let seeds = std::env::var("SEEDS").unwrap_or("100..110".into());
    let (from, to) = seeds.split_once("..").unwrap();
    for seed in from.parse().unwrap()..to.parse().unwrap() { println!("seed {seed}"); random_modules(seed, 20 + seed as usize % 5 * 10, 60) }
}
#[test]
#[ignore]
fn random_edits_of_files_more() {
    let seeds = std::env::var("SEEDS").unwrap_or("100..110".into());
    let (from, to) = seeds.split_once("..").unwrap();
    for seed in from.parse().unwrap()..to.parse().unwrap() { println!("seed {seed}"); random_files(seed, 20 + seed as usize % 5 * 10, 60) }
}
/// Files with macros in several of them, where each has one of several texts or is not there. What is kept of each file
/// must never be used when a macro that it sees became another one, came, went or changed its place.
fn random_macros(mut seed: u64, steps: usize) {
    let mut rnd = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    // The first text of each is a program without errors, together with the first ones of the others.
    let files: [(&str, &[&str]); 8] = [
        ("main.rs", &[
            "#[macro_use] mod a;\nmod b;\nmod c;\nfn main() { println!(\"{} {} {}\", b::f(1), c::g(), one!(5)); }\n",
            "#[macro_use] mod a;\nmod c;\nmod b;\nfn main() { println!(\"{} {} {}\", b::f(2), c::g(), one!(5)); }\n",
            "#[macro_use] mod a;\nmacro_rules! one { ($x:expr) => { $x * 1000 } }\nmod b;\nmod c;\nfn main() { println!(\"{} {} {}\", b::f(1), c::g(), one!(5)); }\n",
            "mod b;\n#[macro_use] mod a;\nmod c;\nfn main() { println!(\"{} {}\", b::f(1), c::g()); }\n",
            "mod a;\nmod b;\nmod c;\nfn main() { println!(\"{} {}\", b::f(1), c::g()); }\n",
            "macro_rules! two { ($x:expr) => { $x + 7 } }\n#[macro_use] mod a;\nmod b;\nmod c;\nfn main() { println!(\"{} {} {}\", b::f(1), c::g(), one!(5)); }\n",
            "#[macro_use] mod a;\nmake!(made, 3);\nmod b;\nmod c;\nfn main() { println!(\"{} {} {}\", b::f(1), c::g(), made()); }\n",
        ]),
        ("a.rs", &[
            "#[macro_use] mod deep;\nmacro_rules! one { ($x:expr) => { $x + 1 } }\nmacro_rules! make { ($n:ident, $v:expr) => { pub fn $n() -> i32 { $v } } }\n",
            "#[macro_use] mod deep;\nmacro_rules! one { ($x:expr) => { two!($x) + 1 } }\nmacro_rules! make { ($n:ident, $v:expr) => { pub fn $n() -> i32 { $v } } }\n",
            "macro_rules! one { ($x:expr) => { two!($x) - 1 } }\n#[macro_use] mod deep;\nmacro_rules! make { ($n:ident, $v:expr) => { pub fn $n() -> i32 { $v + 1 } } }\n",
            "mod deep;\nmacro_rules! one { ($x:expr) => { $x + 1 } }\nmacro_rules! make { ($n:ident, $v:expr) => { pub fn $n() -> i32 { $v } } }\n",
            "\n\n// One line lower.\n#[macro_use] mod deep;\nmacro_rules! one { ($x:expr) => { $x + 1 } }\nmacro_rules! make { ($n:ident, $v:expr) => { pub fn $n() -> i32 { $v } } }\n",
        ]),
        ("a/deep.rs", &[
            "macro_rules! two { ($x:expr) => { $x * 2 } }\n",
            "macro_rules! two { ($x:expr) => { $x * 3 } }\n",
            "macro_rules! two { ($x:expr) => { { let v = $x; v + v / 0 } } }\n",
            "#[macro_export] macro_rules! two { ($x:expr) => { $x * 2 } }\n",
            "macro_rules! two { ($x:expr) => { $crate::b::h($x) } }\n",
            "macro_rules! other { () => { 1 } }\n",
        ]),
        ("b.rs", &[
            "pub fn f(x: i32) -> i32 { one!(x) + two!(x) }\npub fn h(x: i32) -> i32 { x }\n",
            "pub fn f(x: i32) -> i32 { one!(x) }\npub fn h(x: i32) -> i32 { x + 50 }\n",
            "macro_rules! one { ($x:expr) => { $x + 100 } }\npub fn f(x: i32) -> i32 { one!(x) + two!(x) }\npub fn h(x: i32) -> i32 { x }\n",
            "pub fn f(x: i32) -> i32 { x }\npub fn h(x: i32) -> i32 { x }\n",
            "use crate::two;\npub fn f(x: i32) -> i32 { two!(x) }\npub fn h(x: i32) -> i32 { x }\n",
            "make!(f0, 12);\npub fn f(x: i32) -> i32 { f0() + x }\npub fn h(x: i32) -> i32 { x }\n",
        ]),
        ("c.rs", &[
            "mod inner;\nmake!(own, 4);\npub fn g() -> i32 { inner::k() + own() }\n",
            "mod inner;\nmake!(own, line!() as i32);\npub fn g() -> i32 { inner::k() + own() }\n",
            "mod inner;\npub fn g() -> i32 { inner::k() + one!(one!(1)) }\n",
            "macro_rules! two { ($x:expr) => { $x - 9 } }\nmod inner;\npub fn g() -> i32 { inner::k() }\n",
            "mod inner;\nmacro_rules! two { ($x:expr) => { $x - 9 } }\npub fn g() -> i32 { inner::k() + two!(1) }\n",
        ]),
        ("c/inner.rs", &[
            "pub fn k() -> i32 { two!(3) }\n",
            "\n\npub fn k() -> i32 { two!(3) }\n",
            "pub fn k() -> i32 { println!(\"{} {}\", module_path!(), line!()); one!(3) }\n",
            "pub fn k() -> i32 { let _x = 5; two!(_x) }\n",
            "pub fn k() -> i32 { 3 }\n",
            "pub fn k() -> i32 { two!(\"no\") }\n",
        ]),
        ("a/deep/mod.rs", &["", "macro_rules! two { ($x:expr) => { $x } }\n"]),
        ("c/inner/mod.rs", &["", "pub fn k() -> i32 { one!(9) }\n"]),
    ];
    let (mut e, mut made) = (Engine::new(Real::HOST), Default::default());
    let (mut now, mut last, mut good) = ([0; 8], [0; 8], 0);
    for step in 0..=steps {
        let there: HashMap<_, _> = files.iter().zip(now).skip(1).filter(|(f, i)| *i < f.1.len() && !f.1[*i].is_empty()).map(|(f, i)| (f.0.into(), f.1[i].into())).collect();
        if std::env::var_os("SHOW").is_some() { println!("//### {step} {now:?}") }
        kept_step(&mut e, files[0].1[now[0]], &mut Made(there), &mut made);
        if e.diags().is_empty() { (last, good) = (now, good + 1) } else if rnd(3) > 0 { now = last }
        for _ in 0..[1, 1, 1, 2, 3][rnd(5)] {
            let i = rnd(files.len()).min(rnd(files.len() + 2));
            // One more than there are texts: the file is gone.
            let count = files[i].1.len() + (i > 0 && rnd(8) == 0) as usize;
            now[i] = if rnd(3) == 0 { 0 } else { rnd(count) };
        }
    }
    assert!(good > steps / 8, "only {good} of these were programs without errors");
}
#[test]
fn random_edits_of_macros_in_files_1() { for seed in 0..5 { random_macros(seed, 60) } }
#[test]
fn random_edits_of_macros_in_files_2() { for seed in 5..10 { random_macros(seed, 60) } }
#[test]
#[ignore]
fn random_edits_of_macros_in_files_more() {
    let seeds = std::env::var("SEEDS").unwrap_or("100..110".into());
    let (from, to) = seeds.split_once("..").unwrap();
    for seed in from.parse().unwrap()..to.parse().unwrap() { println!("seed {seed}"); random_macros(seed, 120) }
}
#[test]
fn random_edits_of_files_1() { for seed in 0..5 { random_files(seed, 40, 60) } }
#[test]
fn random_edits_of_files_2() { for seed in 5..10 { random_files(seed, 25, 60) } }
#[test]
fn random_edits_of_modules_1() { for seed in 0..6 { random_modules(seed, 40, 60) } }
#[test]
fn random_edits_of_modules_2() { for seed in 6..12 { random_modules(seed, 25, 60) } }
#[test]
fn random_edits_of_modules_3() { for seed in 12..18 { random_modules(seed, 60, 60) } }

/// What the header of an `impl` reaches through names, in any mixture, and all of it in one edit (j01 to j03).
#[test]
fn an_impl_follows_everything_its_header_reaches() {
    for (names, header) in [
        ("type T = Y;", "T"), ("use Y as T;\ntype A = T;", "A"), ("type A = Y;\nuse A as T;", "T"), ("type A = Y;\nuse A as B;\ntype C = B;\nuse C as T;", "T"),
        ("mod m { pub type T = super::Y; }", "m::T"), ("mod m { pub type T = super::Y; }\npub use m::T as Q;", "Q"), ("mod m { pub type T = super::Y; }\nmod n { pub use super::m::T as Q; }\ntype A = n::Q;", "A"),
        ("mod m { pub(crate) use super::Y as T; }", "m::T"),
    ] {
        let base = format!("
struct X(i32);
struct Y(i32);
{names}
impl Drop for {header} {{ fn drop(&mut self) {{ println!(\"drop {{}}\", self.0); }} }}
fn main() {{ let _x = X(5); println!(\"end\"); }}
");
        let other = names.replacen('Y', "X", 1);
        there_and_back(&base, &[(names, &other)]);
        let copies = base.replace("struct X", "#[derive(Clone)]\nstruct X").replace("struct Y", "#[derive(Clone)]\nstruct Y").replace(names, &other)
            .replace("{ fn drop(&mut self) { println!(\"drop {}\", self.0); } }", "{}").replace("Drop for", "Copy for").replace("println!(\"end\")", "let a = _x; let b = _x; println!(\"{} {}\", a.0, b.0)");
        let head = format!("impl Copy for {header} {{}}\n");
        there_and_back(&copies, &[(&other, names), (&head, "")]);
        // Both at once.
        let mut e = Engine::new(Real::HOST);
        for text in [&*copies, &copies.replace(&head, "").replace(&other, ""), &copies] { closure_step(&mut e, text); }
    }
    let base = "
trait One { fn one(&self) -> i32; }
trait Two { fn one(&self) -> i32; }
struct X;
struct G<A>(A);
type P = X;
type L<A> = Vec<A>;
use One as Q;
const K: usize = 2;
const J: usize = K;
trait Sub: Q { fn sub(&self) -> i32 { self.one() } }
trait Of<A> { fn of(&self) -> i32; }
impl One for X { fn one(&self) -> i32 { 1 } }
impl Two for X { fn one(&self) -> i32 { 2 } }
impl Sub for X {}
impl Of<P> for X { fn of(&self) -> i32 { 3 } }
impl<A: Q> Of<G<A>> for G<A> { fn of(&self) -> i32 { self.0.one() } }
impl<A> Of<A> for L<A> { fn of(&self) -> i32 { 4 } }
impl Of<i32> for [i32; J] { fn of(&self) -> i32 { 5 } }
fn bound<A: Q>(a: &A) -> i32 { a.one() }
fn has<A, B: Of<A>>(b: &B) -> i32 { b.of() }
fn arg() -> i32 { has::<X, X>(&X) }
fn deep() -> i32 { has::<G<X>, G<X>>(&G(X)) }
fn list() -> i32 { has::<i32, Vec<i32>>(&vec![1]) }
fn array() -> i32 { has::<i32, [i32; 2]>(&[1, 2]) }
fn main() { println!(\"{} {} {} {} {} {}\", X.sub(), bound(&X), arg(), deep(), list(), array()); }
";
    there_and_back(base, &[("type P = X;", "type P = i64;"), ("type L<A> = Vec<A>;", "type L<A> = Option<A>;"), ("use One as Q;", "use Two as Q;"), ("const K: usize = 2;", "const K: usize = 3;")]);
}

/// Changing a type from `f64` to `f32` and from `u64` to `u128` across callers, structs and formatting.
#[test]
fn edit_changes_f64_to_f32_and_u64_to_u128() {
    let base = "
type Flt = f64;
type Big = u64;
#[derive(Debug, Clone, Copy)]
struct Pair { f: Flt, u: Big }
fn step(p: Pair, k: Big) -> Pair { Pair { f: p.f * 1.5 + 0.25, u: p.u.wrapping_mul(3).wrapping_add(k) } }
fn sum_u(a: &[Big]) -> Big { let mut s: Big = 0; for &x in a { s = s.wrapping_add(x); } s }
fn sum_f(a: &[Flt]) -> Flt { let mut s: Flt = 0.0; for &x in a { s += x; } s }
fn main() {
    let p = step(Pair { f: 2.5, u: 100 }, 7);
    let us: [Big; 3] = [p.u, 42, 99];
    let fs: [Flt; 3] = [p.f, 0.5, -1.25];
    println!(\"{:?} {} {:.3} {:x}\", p, sum_u(&us), sum_f(&fs), sum_u(&us));
}
";
    there_and_back(base, &[
        ("type Flt = f64;", "type Flt = f32;"),
        ("type Big = u64;", "type Big = u128;"),
        ("type Flt = f64;\ntype Big = u64;", "type Flt = f32;\ntype Big = u128;"),
    ]);
}

/// How many constants wait for each other does not depend on their order, nor on which of them are known already.
#[test]
fn long_chains_of_constants_can_be_edited() {
    let each = |i: usize| format!("const A{i}: i32 = A{} + 1;\nimpl T for S{i} {{ const N: i32 = S{}::N + 1; }}\nstruct S{i};\n", i - 1, i - 1);
    let first = "trait T { const N: i32; }\nconst A0: i32 = 1;\nstruct S0;\nimpl T for S0 { const N: i32 = 0; }\nfn main() { println!(\"{} {}\", A99, S99::N); }\n";
    let edits = [("A98 + 1", "A98 + 2"), ("N: i32 = 0", "N: i32 = 3")];
    there_and_back(&format!("{first}{}", (1..100).map(each).collect::<String>()), &edits);
    there_and_back(&format!("{}{first}", (1..100).rev().map(each).collect::<String>()), &edits);
}

/// `tests/crates.txt`: programs of several crates. `//## NAME: DEPENDENCY, OTHER = DEPENDENCY`, the program first, then each before what it
/// depends on. Pon takes those that rustc takes; what begins with `stricter` it calls unsupported.
#[test]
fn crates_agree_with_rustc() {
    let dir = std::env::temp_dir().join(format!("pon-crates-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut wrong = vec![];
    for (n, program) in include_str!("../tests/crates.txt").split("//### ").skip(1).enumerate() {
        let mut parts = program.split("//## ");
        let title = parts.next().unwrap().trim();
        let all: Vec<(&str, Vec<(&str, &str)>, &str)> = parts.map(|p| {
            let (head, text) = p.split_once('\n').unwrap();
            let (name, needs) = head.split_once(':').unwrap_or((head, ""));
            (name.trim(), needs.split(',').map(str::trim).filter(|n| !n.is_empty()).map(|n| n.split_once(" = ").unwrap_or((n, n))).collect(), text)
        }).collect();
        // From the last on, each finds what it needs.
        let at = dir.join(n.to_string());
        std::fs::create_dir_all(&at).unwrap();
        let mut says = String::new();
        for (i, (name, needs, text)) in all.iter().enumerate().rev() {
            std::fs::write(at.join(format!("{name}.rs")), text).unwrap();
            let mut c = std::process::Command::new("rustc");
            c.current_dir(&at).args(["--edition=2024", "-Awarnings", "-L", ".", "--emit=metadata,link", &format!("{name}.rs"), "--crate-type", if i == 0 { "bin" } else { "rlib" }]);
            for (own, of) in needs { c.args(["--extern", &format!("{own}=lib{of}.rlib")]); }
            let made = c.output().expect("rustc");
            if !made.status.success() { says = String::from_utf8_lossy(&made.stderr).into(); break }
        }
        let number = |of: &str| all.iter().skip(1).position(|a| a.0 == of).unwrap() as u16;
        let names = |k: usize| all[k].1.iter().map(|(own, of)| (Box::from(*own), number(of))).collect::<Vec<_>>();
        let crates = crate::files::Crates { names: names(0), others: (1..all.len()).map(|k| crate::files::Crate { path: format!("{}{}", all[k].0, pon_front::files::CRATE).into(), file: format!("{}.rs", all[k].0).into(), names: names(k), is: crate::files::About { bare: true, shown: format!("{}.rs", all[k].0).into(), ..Default::default() } }).collect(), is: Default::default() };
        let mut files = Made(all.iter().map(|a| (format!("{}.rs", a.0).into(), Arc::from(a.2))).collect());
        let mut e = Engine::new(Real::HOST);
        e.update_program(all[0].2.into(), true, &mut Place { file: "app.rs", base: "".into(), files: &mut files, made: &mut Default::default(), crates: &crates, helps: false });
        let diags = e.diags();
        let fits = match title.starts_with("stricter") { true => says.is_empty() && diags.first().is_some_and(|d| d.code == "unsupported"), false => says.is_empty() == diags.is_empty() };
        if !fits { wrong.push(format!("{title}\n  rustc: {}\n  Pon: {diags:?}", says.lines().next().unwrap_or("fine"))) }
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn edits_that_change_how_library_calls_are_lowered() {
    let (plain, writer) = include_str!("writers.txt").split_once("//|\n").unwrap();
    let io = "struct W; impl std::io::Write for W { fn write(&mut self, s: &[u8]) -> std::io::Result<usize> { Ok(s.len()) } fn flush(&mut self) -> std::io::Result<()> { Ok(()) } }";
    let mut e = Engine::new(Real::HOST);
    for src in [plain, writer, plain, &format!("{io} {plain}"), &format!("mod inner {{ {io} }} {plain}"), plain] {
        closure_step(&mut e, src);
        assert_eq!(e.diags(), []);
    }
    let duration = r#"fn main() { println!("{:?}", std::time::Duration::from_secs(3).checked_sub(std::time::Duration::from_millis(1))); }"#;
    there_and_back(duration, &[("fn main", "trait Local { fn to_string(&self) -> i32; } fn main")]);
}

#[test]
fn first_trait_does_not_change_derived_method_precedence() {
    let src = r#"#[derive(Clone)] struct S(i32); impl S { fn clone(&mut self) -> S { S(99) } }
fn main() { let mut x = S(2); println!("{}", x.clone().0); }"#;
    there_and_back(src, &[("fn main", "trait Zork { fn zork(&self); } fn main"), ("fn main", "trait Empty {} fn main")]);
}

#[test]
fn unrelated_trait_edits_keep_library_copies() {
    let src = r#"fn main() { println!("{:?}", std::time::Duration::from_secs(3)); }"#;
    let mut e = Engine::new(Real::HOST);
    e.update(src);
    let versions = |e: &Engine<Real>| e.fns[e.items.len()..].iter().map(|f| f.version).collect::<Vec<_>>();
    let before = versions(&e);
    assert!(!before.is_empty());
    for ty in ["f64", "i32"] {
        let next = format!("{src} trait Shape {{ fn area(&self) -> {ty}; }}");
        assert_eq!(e.update(&next).redone, 0);
        assert_eq!(versions(&e), before);
    }
    assert_eq!(e.update(src).redone, 0);
    assert_eq!(versions(&e), before);
}

/// Threads that ask about functions that call each other get the same answers as one that asks alone.
#[test]
fn answers_are_the_same_in_all_threads() {
    use pon_opt::Known;
    let n = 40;
    let calls = |i: usize| format!("if d > 0 {{ t += f{}(d - 1) + f{}(d - 1); }}", (i + 1) % n, (i * 7 + 3) % n);
    let src: String = (0..n).map(|i| format!("fn f{i}(d: u32) -> u32 {{ let mut t = d ^ {i}; {} {} t }}\n", "t = t * 3 + d; ".repeat(i % 5 * 4), calls(i))).collect();
    let mut e = Engine::new(Real::HOST);
    e.update(&format!("{src}fn main() {{ println!(\"{{}}\", f0(2)); }}"));
    assert!(e.diags().is_empty(), "{:?}", e.diags());
    let syms: Vec<SymId> = e.fns.iter().map(|f| f.sym).collect();
    let alone = Answers::new(&e);
    let want: Vec<_> = syms.iter().map(|&s| (alone.size(s), alone.lent(s))).collect();
    for _ in 0..300 {
        let all = Answers::new(&e);
        std::thread::scope(|t| for k in 0..4 {
            let (all, syms, want) = (&all, &syms, &want);
            t.spawn(move || for i in 0..syms.len() {
                let i = (i + k * 11) % syms.len();
                assert_eq!((all.size(syms[i]), all.lent(syms[i])), want[i]);
            });
        });
    }
}
