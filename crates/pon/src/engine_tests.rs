//! Engine tests with a toy language: one function per line, written
//! `fn NAME PARAM_COUNT = CALLEE CALLEE ..`. A `!` in the body is an error, a
//! line starting with `?` breaks the scan, and `#[test]` goes on its own line.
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
    fn scan(&self, src: &str) -> Result<Vec<Item>, Vec<Diag>> {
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
                    line: n as u32 + 1, col: 0, is_test: test_at.is_some(),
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
        let insts = callees.iter().map(|&callee| pon_ir::Inst::Call { callee, args: vec![], ret: Ty::Unit }).collect();
        let ir = IrFn { sym: SymId(0), locals: vec![], param_count: 0, ret: Ty::Unit, insts, blocks: vec![], slots: vec![], promises: vec![], strs };
        Ok(Lowered { ir, callees, uses: vec![] })
    }
    /// The "code" is everything the result may depend on.
    fn compile(&self, f: &IrFn) -> CompiledFn {
        CompiledFn { strs: f.strs.iter().map(|s| s.clone().into_bytes()).collect(), ..Default::default() }
    }
    fn is_provided(&self, _: SymId, _: &FakeSigs) -> bool { false }
    fn provide(&self, _: SymId, _: &FakeSigs) -> Option<Provided> { None }
    /// "Inlines" the bodies of direct callees, which follow the function's own text in `strs`.
    fn optimize<'a>(&self, f: &'a IrFn, body: &dyn Fn(SymId) -> Option<&'a IrFn>) -> (CompiledFn, Vec<SymId>) {
        self.optimized.fetch_add(1, Relaxed);
        let mut strs: Vec<Vec<u8>> = f.strs.iter().map(|s| s.clone().into_bytes()).collect();
        let looked_at: Vec<SymId> = f.insts.iter().filter_map(|i| match i { pon_ir::Inst::Call { callee, .. } => Some(*callee), _ => None }).collect();
        for c in &looked_at { strs.push(body(*c).map_or(b"none".to_vec(), |b| b.strs[0].clone().into_bytes())); }
        (CompiledFn { strs, ..Default::default() }, looked_at)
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
    assert_eq!(codes(&e), "test-called@17");
    step(&mut e, &f, "fn t 0 =\nfn u 0 = t");
    assert_eq!(codes(&e), "");
    step(&mut e, &f, "#[test]\nfn main 0 =");
    assert!(e.main().is_none() && e.missing_main().is_some());
}

fn cached(e: &mut Engine<&Fake>) -> String {
    e.tests().iter().filter(|t| t.cached).map(|t| t.name.clone()).collect::<Vec<_>>().join(" ")
}
fn pass_all(e: &mut Engine<&Fake>) {
    let g = e.generation();
    for t in e.tests() { e.record_pass(t.sym, g); }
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
    let (old, t) = (e.generation(), e.tests()[0].sym);
    step(&mut e, &f, &src(" "));
    e.record_pass(t, old);
    assert_eq!(cached(&mut e), "");
    e.record_pass(t, e.generation());
    assert_eq!(cached(&mut e), "t");
    // Removed and added again: a new function, so no pass is remembered.
    step(&mut e, &f, "fn x 0 =");
    step(&mut e, &f, &src(" "));
    assert_eq!(cached(&mut e), "");
}

#[test]
fn snapshot_has_only_what_main_reaches() {
    engine!(f, e, "fn unused 0 = a\nfn a 0 = b\nfn b 0 = a\nfn main 0 = a main\n#[test]\nfn t 0 = b");
    let s = e.snapshot(false);
    let main = e.main().unwrap();
    let lines = |sym| s.program(sym, "f", &[]).funcs.iter().map(|f| f.line).collect::<Vec<_>>();
    assert_eq!(lines(main), [2, 3, 4]);
    assert_eq!(lines(e.tests()[0].sym), [2, 3, 6]);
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
    fn new_sigs(&self) -> Self::Sigs { Real.new_sigs() }
    fn intern(&self, sigs: &mut Self::Sigs, name: &str) -> SymId { Real.intern(sigs, name) }
    fn set(&self, sigs: &mut Self::Sigs, sym: SymId, sig: Option<Sig>) { Real.set(sigs, sym, sig) }
    fn scan(&self, src: &str) -> Result<Vec<Item>, Vec<Diag>> { Real.scan(src) }
    fn lower(&self, text: &str, item: &Item, sigs: &Self::Sigs) -> Result<Lowered, Vec<Diag>> {
        self.redone.lock().unwrap().push(item.name.clone());
        let mut low = Real.lower(text, item, sigs)?;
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
    fn is_provided(&self, sym: SymId, sigs: &Self::Sigs) -> bool { Real.is_provided(sym, sigs) }
    fn provide(&self, sym: SymId, sigs: &Self::Sigs) -> Option<Provided> {
        let mut p = Real.provide(sym, sigs)?;
        let mut ir = (*p.ir).clone();
        ir.strs.extend(p.callees.iter().map(|&c| sigs.name(c).to_string()));
        p.code = Arc::new(self.compile(&ir));
        Some(p)
    }
    fn optimize<'a>(&self, _: &'a IrFn, _: &dyn Fn(SymId) -> Option<&'a IrFn>) -> (CompiledFn, Vec<SymId>) { unreachable!() }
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
    let found = |e: &Engine<&Front>| e.diags().iter().map(|d| format!("{} {}", d.code, &e.src.as_ref().unwrap()[d.start as usize..d.end as usize])).collect::<Vec<_>>();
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
    let mut seed = 99u64;
    let mut rnd = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    for (base, swaps) in [(SHAPES, &shapes[..]), (OWNERS, &owners)] {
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
