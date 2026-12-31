//! Compile whole programs through the front end, check the IR against its
//! contract, and run it in the interpreter of `tovi_ssa`.
#![allow(dead_code)]
use tovi_front::{Item, Sigs, lower_fn, scan};
use tovi_ir::*;
use tovi_ssa::interp::Stop;
use tovi_ssa::ir::Interp;

/// What the lines of `bodies.txt` use.
pub const HELPERS: &str = "
fn id(x: i32) -> i32 { x }
fn say(x: i32) -> i32 { print!(\"<{x}>\"); x }
fn yes(x: i32) -> bool { print!(\"[{x}]\"); true }
fn no(x: i32) -> bool { print!(\"[{x}]\"); false }
fn big() -> i32 { 2147483647 }
fn u(x: u32) -> u32 { x }
fn w(x: u64) -> u64 { x }
fn nothing(_: ()) {}
fn six(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) { println!(\"{a} {b} {c} {d} {e} {f}\"); }
#[derive(Clone, Copy, PartialEq, Debug)] struct P { x: i32, y: i32 }
impl P { fn new(x: i32, y: i32) -> P { P { x, y } } fn sum(&self) -> i32 { self.x + self.y } fn add(&mut self, k: i32) -> i32 { self.x += k; self.x } fn plus(self, k: i32) -> P { P { x: self.x + k, y: self.y } } }
fn inc(x: &mut i32) -> i32 { *x += 1; *x }
fn at(i: usize) -> usize { print!(\"@{i}\"); i }
fn get(v: &[i32], i: usize) -> i32 { v[i] }
fn set(v: &mut [i32], i: usize, x: i32) { v[i] = x; }
fn show(v: &[i32]) { for i in 0..v.len() { print!(\"{} \", v[i]); } println!(); }
fn d(x: f64) -> f64 { x }
struct E {}
fn put(v: &mut [P]) { v[1] = { print!(\"put \"); v[0] }; v[2] = { print!(\"late \"); P::new(5, 6) }; }
fn wide(x: i32) -> [i32; 10] { [x; 10] }
fn shrink(mut v: [i32; 10]) -> i32 { v[9] = 0; v[0] += 1; let mut t = 0; for i in 0..10 { t += v[i]; } t }
";

pub struct Program { pub src: String, pub items: Vec<Item>, pub fns: Vec<IrFn>, pub sigs: Sigs }

/// Diagnostics come back with byte offsets into the whole file.
pub fn compile(src: &str) -> Result<Program, Vec<Diag>> { compile_as(src, false) }
/// As for `tovi test`: all code sees the traits and `impl` blocks that are there only for tests, as in `rustc --test`.
pub fn compile_for_tests(src: &str) -> Result<Program, Vec<Diag>> { compile_as(src, true) }

fn compile_as(src: &str, tests: bool) -> Result<Program, Vec<Diag>> {
    // As the engine does it: attributes that nobody else knows are errors first.
    compile_text(src, tests, false).or_else(|ds| match tovi_front::stripped(src, false, tests) {
        Ok(None) if src.contains("macro_rules") => compile_text(src, tests, true),
        Ok(None) => Err(ds),
        Ok(Some((text, _))) => compile_text(&text, tests, true),
        Err(d) => Err(tovi_front::clearer(ds, d)),
    })
}
fn compile_text(src: &str, tests: bool, strips: bool) -> Result<Program, Vec<Diag>> {
    if let Some((mut text, map)) = tovi_front::macros::expand(src)? {
        if strips { match tovi_front::stripped_made(&text, false, tests) { Ok(None) => {} Ok(Some((t, _))) => text = t, Err(d) => { let mut ds = vec![d]; map.report(&mut ds); return Err(ds) } } }
        return compile_expanded(&text, Some(&map), tests).map_err(|mut ds| { map.report(&mut ds); ds });
    }
    compile_expanded(src, None, tests)
}

fn compile_expanded(src: &str, map: Option<&tovi_front::macros::Maps>, tests: bool) -> Result<Program, Vec<Diag>> {
    let made = map.is_some();
    let items = if made { tovi_front::scan_made(src)? } else { scan(src)? };
    let mut sigs = Sigs::new();
    sigs.marked = made;
    if tests { sigs.see_tests() }
    for i in &items {
        let s = sigs.intern(&i.name);
        sigs.set(s, Some(i.sig.clone()));
        sigs.set_marks(s, i);
    }
    let (mut fns, mut diags, mut blocked) = (Vec::new(), Vec::new(), false);
    let mut needed = vec![];
    // Not all of the program may use these. Of two with one name, the first counts.
    let apart: std::collections::HashMap<_, _> = items.iter().rev().filter(|i| i.testing).filter_map(|i| Some((sigs.lookup(&i.name)?.0, i))).collect();
    for i in &items {
        let lowered = std::panic::catch_unwind(|| lower_fn(&src[i.start as usize..i.end as usize], i, &sigs));
        match lowered.unwrap_or_else(|_| panic!("the front end crashed on `{}` of\n{src}", i.name)) {
            Ok(mut l) => {
                if let Some(map) = map { map.positions(src, i, &mut l.ir) }
                let text = &src[i.start as usize..i.end as usize];
                let used = l.callees.iter().chain(&l.uses).filter_map(|s| apart.get(s));
                diags.extend(used.filter_map(|u| u.tests_only(i, text)).next());
                needed.extend(l.callees);
                fns.push(l.ir)
            }
            Err(d) => {
                blocked |= d.is_empty();
                diags.extend(d.into_iter().map(|mut d| {
                    d.start += i.start;
                    d.end += i.start;
                    if let Some(f) = &mut d.fix { f.start += i.start; f.end += i.start }
                    d
                }));
            }
        }
    }
    for (f, i) in fns.iter().zip(&items) { verify(f, if diags.is_empty() { &fns } else { &[] }, &i.name) }
    for d in &diags { check_diag(src, d) }
    assert!(!blocked || !diags.is_empty(), "an error must come with a diagnostic somewhere: {src}");
    if diags.is_empty() {
        // And what these functions need from the library and their structs.
        if let Some(sym) = tovi_front::complete(&mut fns, &sigs) {
            assert!(sigs.lost().is_none(), "{:?}: {src}", sigs.lost());
            let (name, d) = tovi_front::unmade(sym, &sigs);
            let at = items.iter().find(|i| Some(&*i.name) == name).map_or((0, 0), |i| (i.start, i.end));
            return Err(vec![Diag { start: at.0 + d.start, end: if d.end == 0 { at.1 } else { at.0 + d.end }, ..d }])
        }
        for f in &fns[items.len()..] { verify(f, &fns, sigs.name(f.sym)) }
        // As the engine does it, of the program as a whole.
        if let Some((_, d)) = tovi_front::together(|sym| needed.contains(&sym) || fns.iter().any(|f| f.sym == sym), src) { return Err(vec![d]) }
        Ok(Program { src: src.into(), items, fns, sigs })
    } else { Err(diags) }
}

pub fn check_diag(src: &str, d: &Diag) {
    let ok = |s: u32, e: u32| s <= e && src.get(s as usize..e as usize).is_some();
    assert!(ok(d.start, d.end), "bad range {d:?} in {src:?}");
    if let Some(f) = &d.fix { assert!(ok(f.start, f.end), "bad fix range {d:?} in {src:?}") }
    assert!(!d.message.is_empty() && d.code.bytes().all(|c| c.is_ascii_lowercase() || c == b'-'), "{d:?}");
}

pub fn apply(src: &str, f: &Fix) -> String {
    format!("{}{}{}", &src[..f.start as usize], f.replacement, &src[f.end as usize..])
}

/// Check every rule stated in tovi_ir. Calls are checked against `others`, if
/// the function called is among them.
pub fn verify(f: &IrFn, others: &[IrFn], name: &str) {
    let n = f.insts.len() as u32;
    let mut types: Vec<Option<Ty>> = vec![None; n as usize];
    let mut owner = vec![u32::MAX; n as usize];
    assert!(!f.locals.contains(&Ty::Unit), "{name}: unit local");
    assert!(!f.blocks.is_empty() && f.param_count as usize <= f.locals.len());
    let str_ok = |s: u32| assert!(!f.strs[s as usize].contains('\0'), "{name}: NUL in string");
    for p in &f.promises {
        assert!(p.param < f.param_count && f.locals[p.param as usize] == Ty::Usize && p.size > 0, "{name}: {p:?}");
    }
    for s in &f.slots { assert!(matches!(s.align, 1 | 2 | 4 | 8 | 16) && s.size % s.align == 0, "{name}: {s:?}") }
    for (bi, b) in f.blocks.iter().enumerate() {
        assert!(b.start <= b.end && b.end <= n, "{name}: block range");
        for i in b.start..b.end {
            assert_eq!(owner[i as usize], u32::MAX, "{name}: overlapping blocks");
            owner[i as usize] = bi as u32;
        }
        for i in b.start..=b.end {
            let use_ = |v: Value, want: Ty| {
                assert!(v.0 >= b.start && v.0 < i, "{name}: value {v:?} used at {i} outside its block or before it exists");
                assert_eq!(types[v.0 as usize], Some(want), "{name}: type of {v:?} used at {i}");
            };
            if i == b.end {
                let target = |t: BlockId| assert!((t.0 as usize) < f.blocks.len(), "{name}: target");
                match &b.term {
                    Term::Jump(t) => target(*t),
                    Term::Branch { cond, then, els } => { use_(*cond, Ty::Bool); target(*then); target(*els) }
                    Term::Return(v) => {
                        assert_eq!(v.is_none(), f.ret == Ty::Unit, "{name}: return");
                        if let Some(v) = v { use_(*v, f.ret) }
                    }
                    Term::Panic { msg, .. } => str_ok(*msg),
                    Term::Unreachable => {}
                }
                break;
            }
            let some = |t: Ty| (t != Ty::Unit).then_some(t);
            let t = match &f.insts[i as usize] {
                Inst::Const { ty, bits } => {
                    assert!(*ty != Ty::Unit && (ty.bits() == 64 || bits >> ty.bits() == 0), "{name}: constant bits");
                    Some(*ty)
                }
                Inst::Checked => Some(Ty::Bool),
                Inst::Get(l) => Some(f.locals[l.0 as usize]),
                Inst::Set(l, v) => { use_(*v, f.locals[l.0 as usize]); None }
                Inst::Bin { op, ty, a, b, trap, pos } => {
                    use_(*a, *ty);
                    use_(*b, if matches!(op, BinOp::Shl | BinOp::Shr) { Ty::U64 } else { *ty });
                    let logic = matches!(op, BinOp::And | BinOp::Or | BinOp::Xor);
                    assert!(ty.is_int() || *ty == Ty::Bool && logic || ty.is_float() && !logic && !matches!(op, BinOp::Shl | BinOp::Shr) && !trap);
                    assert!(!trap || pos.col > 0 || *pos == tovi_ir::Pos::LIBRARY, "{name}: position");
                    Some(*ty)
                }
                Inst::Cmp { ty, a, b, .. } => {
                    assert!(*ty != Ty::Unit);
                    use_(*a, *ty);
                    use_(*b, *ty);
                    Some(Ty::Bool)
                }
                Inst::Not { ty, a } => { assert!(ty.is_int() || *ty == Ty::Bool); use_(*a, *ty); Some(*ty) }
                Inst::Neg { ty, a, trap, .. } => { assert!(ty.is_signed() || ty.is_float() && !trap); use_(*a, *ty); Some(*ty) }
                Inst::Cast { from, to, a } => {
                    use_(*a, *from);
                    let ok = to.is_int() && *from != Ty::Unit || to.is_float() && (from.is_int() || from.is_float());
                    assert!(ok, "{name}: cast {from:?} to {to:?}");
                    Some(*to)
                }
                Inst::Float { ty, a, .. } => { use_(*a, *ty); Some(*ty) }
                Inst::Fma { ty, a, b, c } => { assert!(ty.is_float()); use_(*a, *ty); use_(*b, *ty); use_(*c, *ty); Some(*ty) }
                Inst::Bit { op, ty, a } => {
                    assert!(ty.is_int());
                    use_(*a, *ty);
                    Some(match op {
                        BitOp::LeadingZeros | BitOp::TrailingZeros | BitOp::CountOnes => Ty::U32,
                        BitOp::SwapBytes | BitOp::ReverseBits => *ty,
                    })
                }
                Inst::Rotate { ty, a, b, .. } => { assert!(ty.is_int()); use_(*a, *ty); use_(*b, Ty::U32); Some(*ty) }
                Inst::MulHi { ty, a, b } => { assert!(ty.is_int() && ty.bits() >= 32); use_(*a, *ty); use_(*b, *ty); Some(*ty) }
                Inst::Call { callee, args, ret, .. } => {
                    for a in args { use_(*a, types[a.0 as usize].expect("an argument with a value")) }
                    let floats = args.iter().filter(|a| types[a.0 as usize].is_some_and(Ty::is_float)).count();
                    assert!(floats <= 8 && args.len() - floats <= 8, "{name}: too many arguments");
                    if let Some(g) = others.iter().find(|g| g.sym == *callee) {
                        assert_eq!(g.param_count as usize, args.len(), "{name}: argument count");
                        for (a, t) in args.iter().zip(&g.locals) { use_(*a, *t) }
                        assert_eq!(*ret, g.ret);
                    }
                    some(*ret)
                }
                Inst::FnAddr(_) => Some(Ty::Usize),
                Inst::CallAt { args, ret } => {
                    for a in args { use_(*a, types[a.0 as usize].expect("an argument with a value")) }
                    use_(*args.last().expect("the address"), Ty::Usize);
                    assert!(args.iter().filter(|a| !types[a.0 as usize].is_some_and(Ty::is_float)).count() <= 8, "{name}: too many arguments");
                    some(*ret)
                }
                Inst::Atomic { op, ty, args } => {
                    assert!(op.valid(*ty, &args.iter().map(|a| types[a.0 as usize].unwrap()).collect::<Vec<_>>()));
                    some(op.ret(*ty))
                }
                Inst::CallC { f, args } => {
                    let (want, ret) = f.sig();
                    assert_eq!(want.len(), args.len());
                    for (a, t) in args.iter().zip(want) { use_(*a, *t) }
                    some(ret)
                }
                Inst::SlotAddr(s) => { assert!((s.0 as usize) < f.slots.len()); Some(Ty::Usize) }
                Inst::StrAddr(s) => { assert!((*s as usize) < f.strs.len(), "{name}"); Some(Ty::Usize) }
                Inst::TableAddr(n) => { assert!((*n as usize) < f.tables.len()); Some(Ty::Usize) }
                Inst::Load { ty, addr, off } => { assert!(*off >= 0 && *ty != Ty::Unit); use_(*addr, Ty::Usize); Some(*ty) }
                Inst::Store { ty, addr, off, a } => { assert!(*off >= 0); use_(*addr, Ty::Usize); use_(*a, *ty); None }
                Inst::Copy { to, from, .. } => { use_(*to, Ty::Usize); use_(*from, Ty::Usize); None }
                Inst::Bounds { index, len, pos } => { use_(*index, Ty::Usize); use_(*len, Ty::Usize); assert!(pos.col > 0 || *pos == tovi_ir::Pos::LIBRARY); None }
                Inst::PrintStr(s) => { str_ok(*s); None }
                Inst::PrintVal { ty, a } => { assert!(*ty != Ty::Unit); use_(*a, *ty); None }
                Inst::PrintFixed { a, .. } => { use_(*a, Ty::F64); None }
                Inst::PrintBytes { addr, len } => { use_(*addr, Ty::Usize); use_(*len, Ty::Usize); None }
                Inst::Format { ty, a, buf, .. } => { assert!(*ty != Ty::Unit); use_(*a, *ty); use_(*buf, Ty::Usize); Some(Ty::Usize) }
                Inst::FormatFixed { a, buf, .. } => { use_(*a, Ty::F64); use_(*buf, Ty::Usize); Some(Ty::Usize) }
                Inst::PanicBytes { addr, len, pos } => {
                    use_(*addr, Ty::Usize);
                    use_(*len, Ty::Usize);
                    assert!((pos.col > 0 || *pos == tovi_ir::Pos::LIBRARY) && i + 1 == b.end && b.term == Term::Unreachable, "{name}: panic");
                    None
                }
            };
            types[i as usize] = t;
        }
    }
    assert!(owner.iter().all(|&o| o != u32::MAX), "{name}: instruction outside every block");
}

#[derive(Debug, PartialEq, Clone)]
pub enum End {
    Done,
    /// 1-based line in the file, column, message.
    Panic(u32, u32, String),
    Exit(i32),
    /// Ran too long or too deep.
    GaveUp,
}

/// Run in the interpreter that defines what the IR means: what is printed, on
/// stderr too, and how it ends. A program that ends normally must have freed everything.
pub fn run_all(p: &Program, main: &str, fuel: u64) -> (String, String, End) {
    let mut m = Interp::new(&p.fns, true, fuel);
    let end = match m.call(p.sigs.lookup(main).expect("no main").0, &[]) {
        Ok(_) => {
            if !p.src.contains(".leak()") && !p.src.contains("::leak(") { assert_eq!(m.state.mem.leaks(), 0, "memory was not freed in\n{}", p.src) }
            End::Done
        }
        Err(Stop::Panic(m, at)) => match p.items.get(p.fns.iter().position(|f| f.sym == at.func).unwrap()) {
            Some(i) => End::Panic(i.line + at.pos.line, at.pos.col, m),
            // In the library.
            None => End::Panic(0, 0, m),
        },
        Err(Stop::Limit) => End::GaveUp,
        Err(Stop::Exit(code)) => End::Exit(code),
        Err(Stop::Broken(why)) => panic!("wrong IR: {why} in\n{}", p.src),
    };
    (m.state.stdout, m.state.stderr, end)
}
pub fn run(p: &Program, main: &str, fuel: u64) -> (String, End) {
    let (out, _, end) = run_all(p, main, fuel);
    (out, end)
}

// ------------------------------------------------ rustc

/// The same end, if positions inside of a library do not count.
pub fn same_end(ours: &End, theirs: &End) -> bool {
    match (ours, theirs) {
        (End::Panic(a, _, m), End::Panic(b, _, n)) if *a == 0 || *b == 0 => m == n,
        _ => ours == theirs,
    }
}

use std::path::PathBuf;
use std::process::Command;

pub fn have_rustc() -> bool {
    let ok = Command::new("rustc").arg("--version").output().is_ok_and(|o| o.status.success());
    if !ok { eprintln!("rustc not found: comparison skipped") }
    ok
}

pub fn temp_dir(name: &str) -> PathBuf {
    let d = PathBuf::from(option_env!("CARGO_TARGET_TMPDIR").expect("run through cargo test")).join("front").join(name); // the folder is shared with other crates
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Run rustc. For a very long type it leaves a file with the whole name next to its output,
/// and those can fill the disk: they are removed.
pub fn rustc(c: &mut Command, dir: &std::path::Path) -> std::process::Output {
    let out = c.output().unwrap();
    for f in std::fs::read_dir(dir).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().contains(".long-type-")) { let _ = std::fs::remove_file(f.path()); }
    out
}

/// Does rustc accept this program? Returns its errors if not.
pub fn rustc_accepts(src: &str, dir: &PathBuf, id: usize) -> Result<(), String> {
    rustc_check(src, dir, id, false)
}

fn rustc_check(src: &str, dir: &PathBuf, id: usize, tests: bool) -> Result<(), String> {
    let file = dir.join(format!("s{id}.rs"));
    std::fs::write(&file, src).unwrap();
    let mut command = Command::new("rustc");
    if tests { command.arg("--test"); }
    let out = rustc(command
        .args(["--edition", "2024", "--emit=metadata", "-Awarnings", "-Aarithmetic_overflow", "-Aunconditional_panic", "-o"])
        .arg(dir.join(format!("s{id}.rmeta")))
        .arg(&file), dir);
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).into_owned()) }
}

/// Does rustc build this program?
pub fn rustc_builds(src: &str, dir: &std::path::Path) -> bool {
    let file = dir.join("built.rs");
    std::fs::write(&file, src).unwrap();
    rustc(Command::new("rustc").args(["--edition", "2024", "-Cdebuginfo=0", "-Awarnings", "-o"]).arg(dir.join("built")).arg(&file), dir).status.success()
}

/// A batched program lives in its own module. Rewrite crate paths even
/// when edits left whitespace before `::`, without changing string literals.
fn in_module(src: &str, module: &str) -> String {
    if !src.contains("crate") { return src.to_owned() }
    let mut out = String::new();
    let mut start = 0;
    for pair in tokens(src).windows(2) {
        let [(a, b), (c, _)] = [pair[0], pair[1]];
        if &src[a..b] == "crate" && src[c..].starts_with("::") {
            out.push_str(&src[start..c + 2]);
            out.push_str(module);
            start = c;
        }
    }
    out.push_str(&src[start..]);
    out
}

/// Which of the programs rustc rejects, with its first error for each.
pub fn rustc_rejects(srcs: &[String], dir: &std::path::Path) -> Vec<Option<String>> {
    batch_errors(srcs, dir, false, false)
}
/// The same for errors that only come when rustc makes the functions, as for an operation that always fails.
pub fn rustc_rejects_late(srcs: &[String], dir: &std::path::Path) -> Vec<Option<String>> {
    batch_errors(srcs, dir, false, true)
}

/// The same for `rustc --test`.
pub fn rustc_test_rejects(srcs: &[String], dir: &std::path::Path) -> Vec<Option<String>> { batch_errors(srcs, dir, true, false) }

fn batch_errors(srcs: &[String], dir: &std::path::Path, tests: bool, late: bool) -> Vec<Option<String>> {
    let mut errors: Vec<Option<String>> = vec![None; srcs.len()];
    // A file each, so that bad syntax in one does not hide the others.
    for (i, s) in srcs.iter().enumerate() { std::fs::write(dir.join(format!("m{i}.rs")), in_module(s, &format!("m{i}"))).unwrap() }
    // Later phases only run once earlier ones pass, so drop what failed and repeat.
    loop {
        if errors.iter().all(Option::is_some) { return errors }
        let mut text = format!("#![allow(warnings{})]\nfn main() {{}}\n", if late { "" } else { ", arithmetic_overflow, unconditional_panic" });
        for i in (0..srcs.len()).filter(|&i| errors[i].is_none()) { text += &format!("mod m{i};\n") }
        let file = dir.join("check.rs");
        std::fs::write(&file, text).unwrap();
        let mut command = Command::new("rustc");
        if tests { command.arg("--test"); }
        let out = rustc(command.args(["--edition", "2024", if late { "--emit=mir" } else { "--emit=metadata" }, "--error-format=short", "-o"])
            .arg(dir.join("check.rmeta")).arg(&file), dir);
        if out.status.success() { return errors }
        let mut news = 0;
        for l in String::from_utf8_lossy(&out.stderr).lines() {
            let Some((at, e)) = l.split_once(": error") else { continue };
            let Some(i) = at.rsplit("/m").next().and_then(|m| m.split_once(".rs:")?.0.parse::<usize>().ok()) else { continue };
            if errors[i].is_none() { errors[i] = Some(e.to_string()); news += 1 }
        }
        // Some errors come without a place, so the program must be found that has them.
        if news == 0 && let text = String::from_utf8_lossy(&out.stderr) && let Some(e) = text.lines().find(|l| l.starts_with("error[E")) {
            let left: Vec<_> = (0..srcs.len()).filter(|&i| errors[i].is_none()).collect();
            if let [i] = left[..] { errors[i] = Some(e.to_string()); return errors }
            for chunk in left.chunks(left.len().div_ceil(2)) {
                let group = chunk.iter().map(|&i| srcs[i].clone()).collect::<Vec<_>>();
                for (&i, e) in chunk.iter().zip(batch_errors(&group, dir, tests, late)) { errors[i] = e }
            }
            return errors;
        }
        assert!(news > 0, "{}", String::from_utf8_lossy(&out.stderr));
        // Some parse errors stop rustc after one file. Bound the work of
        // reading the remaining modules again by halving a slow batch.
        if news == 1 && srcs.len() > 16 {
            let left: Vec<_> = (0..srcs.len()).filter(|&i| errors[i].is_none()).collect();
            for chunk in left.chunks(srcs.len() / 2) {
                let group = chunk.iter().map(|&i| srcs[i].clone()).collect::<Vec<_>>();
                for (&i, e) in chunk.iter().zip(batch_errors(&group, dir, tests, late)) { errors[i] = e }
            }
            return errors;
        }
    }
}

/// Run many programs, each with its own `main`, in one rustc debug build.
/// Panic positions are given in the coordinates of each program, or as 0, 0 if they are in
/// Rust's library.
pub fn rustc_run_all(srcs: &[String], dir: &PathBuf) -> Vec<(String, End)> {
    use std::fmt::Write;
    if srcs.is_empty() { return vec![] }
    // What ends the process ends all programs after it too, so it runs alone.
    if srcs.len() > 1 && srcs.iter().any(|s| s.contains("process::exit")) {
        let rest: Vec<_> = srcs.iter().filter(|s| !s.contains("process::exit")).cloned().collect();
        let mut together = rustc_run_all(&rest, dir).into_iter();
        return srcs.iter().map(|s| if s.contains("process::exit") { rustc_run_all(std::slice::from_ref(s), dir).remove(0) } else { together.next().unwrap() }).collect();
    }
    let mut text = String::from("#![allow(warnings, arithmetic_overflow, unconditional_panic)]\n");
    let mut firsts = Vec::new();
    for (i, s) in srcs.iter().enumerate() {
        writeln!(text, "mod s{i} {{").unwrap();
        firsts.push(text.matches('\n').count() as u32);
        // As a module here, the program is no longer what `crate` means.
        let s = in_module(s, &format!("s{i}"));
        writeln!(text, "{s}\npub fn start__() {{ if format!(\"{{:?}}\", std::process::Termination::report(main())) != format!(\"{{:?}}\", std::process::ExitCode::SUCCESS) {{ print!(\"\\u{{4}}exit\\u{{4}}\") }} }}\n}}").unwrap();
    }
    text += "fn main() {\n std::panic::set_hook(Box::new(|i| {
        let l = i.location().unwrap();
        let m = i.payload().downcast_ref::<String>().cloned().or(i.payload().downcast_ref::<&str>().map(|s| s.to_string()));
        let line = if l.file().ends_with(\"all.rs\") { l.line() } else { 0 };
        print!(\"\\u{1}panic\\u{1}{line}\\u{2}{}\\u{2}{}\", l.column(), m.unwrap());
    }));\n";
    for i in 0..srcs.len() { writeln!(text, " let _ = std::panic::catch_unwind(s{i}::start__); print!(\"\\u{{3}}end\\u{{3}}\");").unwrap() }
    text += "}\n";
    let (file, exe) = (dir.join("all.rs"), dir.join("all"));
    std::fs::write(&file, text).unwrap();
    let out = rustc(Command::new("rustc").args(["--edition", "2024", "-Cdebuginfo=0", "-o"]).arg(&exe).arg(&file), dir);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let out = if cfg!(target_os = "linux") && std::env::var_os("TOVI_FUZZ_SEED").is_some() {
        Command::new("timeout").arg("10").arg(&exe).output().unwrap()
    } else { Command::new(&exe).output().unwrap() };
    let text = String::from_utf8(out.stdout).unwrap();
    if let [s] = srcs && s.contains("process::exit") && !text.ends_with("\u{3}end\u{3}") && let Some(code) = out.status.code() { return vec![(text, End::Exit(code))] }
    let runs: Vec<&str> = text.split_terminator("\u{3}end\u{3}").collect();
    assert_eq!(runs.len(), srcs.len(), "rustc build stopped early: {}", String::from_utf8_lossy(&out.stderr));
    runs.iter().zip(firsts).map(|(r, first)| match r.split_once("\u{1}panic\u{1}").filter(|x| x.1.contains('\u{2}')) {
        // `main` gave an error.
        None => match r.strip_suffix("\u{4}exit\u{4}") { Some(out) => (out.to_string(), End::Exit(1)), None => (r.to_string(), End::Done) },
        Some((out, p)) => {
            let mut f = p.splitn(3, '\u{2}');
            let mut num = || f.next().unwrap().parse::<u32>().unwrap();
            let (line, col) = match (num(), num()) { (0, _) => (0, 0), (line, col) => (line - first, col) };
            (out.to_string(), End::Panic(line, col, f.next().unwrap().to_string()))
        }
    }).collect()
}

mod hunt;
#[allow(unused_imports)]
pub use hunt::*;
