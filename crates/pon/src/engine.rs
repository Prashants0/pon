//! Incremental compilation of one program. After an edit, only functions are
//! compiled again whose text changed, or a declaration that they depend on.
use crate::files::{Gathered, Place, Shown, Source, Strip, gather};
use pon_front::files::Parts;
use pon_front::macros::{self, Maps};
use pon_front::{Expects, Item, Kept, Lowered, Sig, Word};
use pon_ir::{Code, CompiledFn, Diag, IrFn, Platform, Program, ProgramFn, Runtime, SymId};
use pon_opt::{HOT, Known, Lent, Size, Use};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

/// The compiler stages the engine drives. A trait so that tests can count calls.
pub trait Stages: Sync {
    type Sigs: Sync;
    fn new_sigs(&self) -> Self::Sigs;
    fn writer_modes(&self, _sigs: &Self::Sigs) -> [bool; 2] { [false; 2] }
    fn intern(&self, sigs: &mut Self::Sigs, name: &str) -> SymId;
    fn set(&self, sigs: &mut Self::Sigs, sym: SymId, sig: Option<Sig>);
    /// `made`: the text is what macros made.
    fn made(&self, _sigs: &mut Self::Sigs, _made: bool, _raw: bool, _file: &str) {}
    fn set_marks(&self, _sigs: &mut Self::Sigs, _sym: SymId, _item: &Item) {}
    /// Record an item's source position order in the current file.
    fn set_order(&self, _sigs: &mut Self::Sigs, _sym: SymId, _order: u32) {}
    fn scan(&self, src: &str, parts: &Parts, kept: &mut Kept) -> Result<Vec<Item>, Vec<Diag>>;
    fn lower(&self, text: &str, item: &Item, sigs: &Self::Sigs) -> Result<Lowered, Vec<Diag>>;
    fn compile(&self, f: &IrFn) -> CompiledFn;
    /// Is this a function that the program uses without having written it?
    fn is_provided(&self, sym: SymId, sigs: &Self::Sigs) -> bool;
    fn provide(&self, sym: SymId, sigs: &Self::Sigs) -> Option<Provided>;
    /// Quick code for one of those.
    fn compile_provided(&self, f: &IrFn) -> Arc<CompiledFn> { Arc::new(self.compile(f)) }
    /// For a closure, the function that it stands in, with which it is lowered.
    fn closure_in(&self, sym: SymId, sigs: &Self::Sigs) -> Option<SymId> { let _ = (sym, sigs); None }
    /// The item that a copy of a generic function, or a closure, was written in.
    fn origin(&self, sym: SymId, sigs: &Self::Sigs) -> Option<SymId> { let _ = (sym, sigs); None }
    /// The item that a provided function counts lines from, and how many lines above it starts.
    fn origin_line(&self, sym: SymId, sigs: &Self::Sigs) -> Option<(SymId, u32)> { self.origin(sym, sigs).map(|s| (s, 0)) }
    /// Why a function of a program without errors could not be provided, and which one of the program is at fault.
    /// If a function could not be made and that is a fault of the compiler: which.
    fn lost(&self, sigs: &Self::Sigs) -> Option<String> { let _ = sigs; None }
    /// What to say of an item that failed though nothing was reported.
    fn left(&self, sym: SymId, sigs: &Self::Sigs) -> Option<Diag> { let _ = (sym, sigs); None }
    fn unmade<'s>(&self, sym: SymId, sigs: &'s Self::Sigs) -> (Option<&'s str>, Diag) { let _ = (sym, sigs); (None, Diag { code: "", message: String::new(), start: 0, end: 0, fix: None }) }
    /// What is wrong if a program `needs` some provided functions together, and the one whose call shows it.
    fn together(&self, needs: &dyn Fn(SymId) -> bool) -> Option<(SymId, Diag)> { let _ = needs; None }
    /// What other items can change meaning when `item` is added, removed, or changes signature.
    /// Returns `true` when every item and provided function must be checked again.
    fn affects<'a>(&self, _sigs: &'a Self::Sigs, item: &'a Item, words: &mut Vec<Word<'a>>, _syms: &mut Vec<SymId>) -> bool {
        let mut own = vec![];
        item.own_words(&mut own);
        words.extend(own.into_iter().map(|w| (w, None)));
        false
    }
    /// The items that are types with one of the `changed` somewhere in them, where functions do not name all of those.
    fn leading(&self, _sigs: &Self::Sigs, _items: &[Item], _src: &str, _changed: &[SymId]) -> Vec<usize> { vec![] }
    /// The functions of a trait, if that is what a name in the table of modules means.
    fn brought<'a>(&self, _sigs: &'a Self::Sigs, _is: &str, _words: &mut Vec<&'a str>) {}
    /// What profilers and debuggers call it. Several may have the same name.
    fn label(&self, sym: SymId, sigs: &Self::Sigs) -> String { let _ = sigs; format!("pon_fn_{}", sym.0) }
    /// Is this function never put in place of a call? Then its callers know nothing about it.
    fn alone(&self, _sym: SymId) -> bool { false }
    /// Release code for `f`, and every function whose body it depends on.
    /// `uses`: what all calls in the program say about a function. `known`: what its callers need to know about it.
    fn optimize<'a>(&self, f: &'a IrFn, body: &dyn Fn(SymId) -> Option<&'a IrFn>, uses: &dyn Fn(SymId) -> Use, known: &dyn Known) -> (CompiledFn, Asked);
}

fn release() -> pon_opt::Options { pon_opt::Options { overflow_checks: false, ..Default::default() } }
/// What release code depends on besides the function itself.
#[derive(Default)]
pub struct Asked {
    /// Every body the optimizer looked at.
    pub bodies: Vec<SymId>,
    /// What it asked about others, and the answers.
    pub sizes: Vec<(SymId, Size)>,
    pub lent: Vec<Lent>,
}
/// Answers for the program as it is now, by the numbers of functions.
struct Answers<'e, S: Stages> { engine: &'e Engine<S>, kept: Vec<OnceLock<u32>>, sizes: Vec<OnceLock<Size>>, sizing: Mutex<()> }
impl<'e, S: Stages> Answers<'e, S> {
    fn new(engine: &'e Engine<S>) -> Self { let n = engine.fns.len(); Answers { engine, kept: vec![OnceLock::new(); n], sizes: vec![OnceLock::new(); n], sizing: Mutex::new(()) } }
    fn at(&self, s: SymId) -> Option<usize> { self.engine.index.get(&s).map(|&i| i as usize) }
    fn facts(&self, s: SymId) -> Option<Arc<pon_opt::Facts>> {
        if self.engine.stages.alone(s) { return None }
        let f = &self.engine.fns[self.at(s)?];
        let ir = f.ir.as_deref()?;
        Some(f.facts.get_or_init(|| Arc::new(pon_opt::facts(ir))).clone())
    }
}
impl<S: Stages> Known for Answers<'_, S> {
    fn lent(&self, sym: SymId) -> Lent {
        // Another thread may be faster, with the same answer.
        pon_opt::lent(sym, &|s| self.facts(s), &|s| self.kept[self.at(s)?].get().copied(), &mut |s, k| if let Some(i) = self.at(s) { let _ = self.kept[i].set(k); })
    }
    fn size(&self, sym: SymId) -> Size {
        let known = |s: SymId| self.sizes[self.at(s)?].get().copied();
        if let Some(n) = known(sym) { return n }
        // Of functions that call each other nobody sees the sizes before all are there.
        let _one = self.sizing.lock().unwrap_or_else(|e| e.into_inner());
        pon_opt::size(sym, release().tail(), &|s| self.facts(s), &known, &mut |s, k| if let Some(i) = self.at(s) { let _ = self.sizes[i].set(k); })
    }
}

/// A function of the library, or one that copies, frees, compares or prints a struct.
#[derive(Clone)]
pub struct Provided {
    ir: Arc<IrFn>,
    callees: Vec<SymId>,
    uses: Vec<SymId>,
}

pub struct Real { pub platform: Platform }
impl Default for Real {
    fn default() -> Self { Real { platform: Platform::host() } }
}
impl Real {
    pub const HOST: Real = Real { platform: Platform::host() };
    pub fn for_platform(platform: Platform) -> Self { Real { platform } }
}
impl Stages for Real {
    type Sigs = pon_front::Sigs;
    fn writer_modes(&self, sigs: &Self::Sigs) -> [bool; 2] { sigs.writer_modes() }
    fn new_sigs(&self) -> Self::Sigs {
        crate::install_pre();
        pon_front::set_target(self.platform);
        pon_front::Sigs::new()
    }
    fn intern(&self, sigs: &mut Self::Sigs, name: &str) -> SymId { sigs.intern(name) }
    fn set(&self, sigs: &mut Self::Sigs, sym: SymId, sig: Option<Sig>) { sigs.set(sym, sig) }
    fn made(&self, sigs: &mut Self::Sigs, made: bool, raw: bool, file: &str) { (sigs.marked, sigs.raw) = (made, raw); sigs.name_program(file) }
    fn set_marks(&self, sigs: &mut Self::Sigs, sym: SymId, item: &Item) { sigs.set_marks(sym, item) }
    fn set_order(&self, sigs: &mut Self::Sigs, sym: SymId, order: u32) { sigs.set_order(sym, order) }
    fn scan(&self, src: &str, parts: &Parts, kept: &mut Kept) -> Result<Vec<Item>, Vec<Diag>> { pon_front::scan_files(src, parts, kept) }
    fn lower(&self, text: &str, item: &Item, sigs: &Self::Sigs) -> Result<Lowered, Vec<Diag>> {
        pon_front::lower_fn(text, item, sigs)
    }
    fn compile(&self, f: &IrFn) -> CompiledFn { pon_codegen::compile_fn_for(f, self.platform) }
    fn is_provided(&self, sym: SymId, sigs: &Self::Sigs) -> bool { pon_front::is_provided(sym, sigs) }
    fn provide(&self, sym: SymId, sigs: &Self::Sigs) -> Option<Provided> {
        let make = || pon_front::provide_for_driver(sym, sigs).map(|low| Provided { ir: Arc::new(low.ir), callees: low.callees, uses: low.uses });
        if self.platform != Platform::host() { return make(); }
        // The library is the same for every program, so this and its code are made once per process.
        static LIBRARY: [OnceLock<Option<Provided>>; pon_front::LIBRARY as usize] = [const { OnceLock::new() }; pon_front::LIBRARY as usize];
        if pon_ir::cleanup() { return make() }
        match LIBRARY.get(sym.0 as usize) { Some(slot) => slot.get_or_init(make).clone(), None => make() }
    }
    fn compile_provided(&self, f: &IrFn) -> Arc<CompiledFn> {
        if pon_ir::cleanup() || self.platform != Platform::host() { return Arc::new(self.compile(f)); }
        static LIBRARY: [OnceLock<Arc<CompiledFn>>; pon_front::LIBRARY as usize] = [const { OnceLock::new() }; pon_front::LIBRARY as usize];
        let make = || Arc::new(self.compile(f));
        match LIBRARY.get(f.sym.0 as usize) { Some(slot) => slot.get_or_init(make).clone(), None => make() }
    }
    fn closure_in(&self, sym: SymId, sigs: &Self::Sigs) -> Option<SymId> { pon_front::closure_in(sym, sigs) }
    fn lost(&self, sigs: &Self::Sigs) -> Option<String> { sigs.lost() }
    fn left(&self, sym: SymId, sigs: &Self::Sigs) -> Option<Diag> { sigs.left(sym) }
    fn unmade<'s>(&self, sym: SymId, sigs: &'s Self::Sigs) -> (Option<&'s str>, Diag) { pon_front::unmade(sym, sigs) }
    fn together(&self, needs: &dyn Fn(SymId) -> bool) -> Option<(SymId, Diag)> { pon_front::together(needs) }
    fn affects<'a>(&self, sigs: &'a Self::Sigs, item: &'a Item, words: &mut Vec<Word<'a>>, syms: &mut Vec<SymId>) -> bool {
        sigs.affects(item, words, syms)
    }
    fn brought<'a>(&self, sigs: &'a Self::Sigs, is: &str, words: &mut Vec<&'a str>) { sigs.brought(is, words) }
    fn leading(&self, sigs: &Self::Sigs, items: &[Item], src: &str, changed: &[SymId]) -> Vec<usize> {
        pon_front::leading(items, |i| &src[items[i].start as usize..items[i].end as usize], sigs, changed.iter().copied())
    }
    fn label(&self, sym: SymId, sigs: &Self::Sigs) -> String { pon_front::label(sym, sigs) }
    fn origin(&self, sym: SymId, sigs: &Self::Sigs) -> Option<SymId> { pon_front::origin(sym, sigs) }
    fn origin_line(&self, sym: SymId, sigs: &Self::Sigs) -> Option<(SymId, u32)> { pon_front::origin_line(sym, sigs) }
    fn alone(&self, sym: SymId) -> bool { pon_front::stays_alone(sym) }
    fn optimize<'a>(&self, f: &'a IrFn, body: &dyn Fn(SymId) -> Option<&'a IrFn>, uses: &dyn Fn(SymId) -> Use, known: &dyn Known) -> (CompiledFn, Asked) {
        let f = pon_front::in_release(f.sym).unwrap_or(f);
        let body = |sym| if self.alone(sym) { None } else { body(sym) };
        let o = pon_opt::optimize_with(f, &body, uses, known, release(), self.platform);
        (pon_emit::emit_for(&o.func, self.platform), Asked { bodies: o.consulted, sizes: o.sizes, lent: o.lent })
    }
}

/// Less source than this is compiled on the calling thread, because starting
/// threads would take longer than the work.
const PARALLEL_BYTES: usize = 32 * 1024;
/// Only when a program needs so many functions that are not its own does anyone ask whether they come to an end.
const MANY_MADE: usize = 1 << 14;
/// About as much source as this makes for the work of a provided function.
const PROVIDED_BYTES: usize = 300;
/// So many instructions of functions to optimize are worth one more thread.
const PARALLEL_INSTS: usize = 2000;
/// Functions with more are not inlined.
const SURE: usize = pon_opt::MAX_INLINED;
/// Smaller ones, or up to twice as large with one call, are not begun before they are needed: most
/// of them end up in their callers.
const LIKELY: usize = 150;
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
    /// What `ir` says to those that call it, once somebody asks.
    facts: OnceLock<Arc<pon_opt::Facts>>,
    callees: Vec<SymId>,
    /// Structs and constants that it depends on, directly or not.
    uses: Vec<SymId>,
    /// Positions are relative to the item.
    diags: Vec<Diag>,
    /// Last generation in which this function, or one it can reach, changed.
    affected: u64,
    /// If this is a test: how it passed the last time.
    passed: Option<Box<Passed>>,
}

/// All that decides whether a test passes, but for what `CFn::is_the_same_everywhere` leaves out: it need not run again
/// as long as nothing of this changed. Whatever else comes to decide it belongs here as well. (The compiler is always the
/// same: each has a background process of its own.)
struct Passed {
    /// Of the code.
    generation: u64,
    expects: pon_front::Expects,
    given: Given,
}
/// What the command decides about its tests.
#[derive(Clone, PartialEq, Debug)]
pub struct Given {
    /// No test may take longer.
    pub time: std::time::Duration,
    /// What the system allows them, as `pon_link::limits_of` has it.
    pub limits: Vec<u8>,
    /// With `--release` a program can do something else.
    pub release: bool,
}
impl Passed {
    fn still(&self, affected: u64, expects: &pon_front::Expects, given: &Given) -> bool {
        // Who was fast enough for this limit is so for every longer one.
        self.generation >= affected && self.expects == *expects && self.given.time <= given.time && (&self.given.limits, self.given.release) == (&given.limits, given.release)
    }
}

impl FnState {
    /// Is this what it was made of before? Nothing else goes into machine code, so that and the version stay.
    fn is_the_same(&self, ir: &IrFn) -> bool { self.done && self.ir.as_deref() == Some(ir) }
    fn has_code(&self, ir: &IrFn) -> bool { self.code.is_some() && self.is_the_same(ir) }
}

struct Optimized {
    /// How the function itself was called.
    own: Use,
    code: Arc<CompiledFn>,
    /// The function itself and every body that is in the code, each with its version.
    used: Vec<(SymId, u64)>,
    /// Of functions that it calls or that are inlined: the size, and whether there is only one call.
    sizes: Vec<(SymId, Size, bool)>,
    /// What the functions it calls do with addresses.
    lent: Vec<Lent>,
}

/// With the depth of loops around a call: only the address is taken, which counts as many calls.
const HELD: u8 = 128;

/// Functions to optimize, the largest first, and those that are done.
struct Todo {
    list: std::collections::BinaryHeap<(usize, usize)>,
    /// Those that are needed.
    seen: Vec<bool>,
    done: Vec<(usize, Option<Optimized>)>,
    /// How many are needed and not done.
    open: usize,
    /// Not known to be needed, the largest last: for threads that would wait.
    likely: Vec<usize>,
    early: HashMap<usize, Early>,
}
/// Begun before it was needed.
enum Early { Running, Done(Option<Optimized>) }

/// The functions that machine code refers to.
fn called(code: &CompiledFn) -> impl Iterator<Item = SymId> {
    code.relocs.iter().filter_map(|r| if let pon_ir::Target::Func(s) = r.target { Some(s) } else { None }).chain(code.tables.iter().flat_map(|t| t.funcs.iter().map(|f| f.1)))
}
/// What stands for the code of a function that is inlined wherever it is called, in a program of this kind.
fn never(runtime: &[(Runtime, CompiledFn)]) -> &'static CompiledFn {
    static ARM64: LazyLock<CompiledFn> = LazyLock::new(|| CompiledFn { code: Code::Arm64(vec![0xd4200000]), ..CompiledFn::default() }); // brk
    static X64: LazyLock<CompiledFn> = LazyLock::new(|| CompiledFn { code: Code::X64(vec![0x0f, 0x0b]), ..CompiledFn::default() }); // ud2
    if runtime.first().is_some_and(|(_, c)| c.code.arch() == pon_ir::Arch::X64) { &X64 } else { &ARM64 }
}
/// Those of which only the line is needed, for panics in what was inlined.
fn located(code: &CompiledFn) -> impl Iterator<Item = SymId> {
    code.relocs.iter().filter_map(|r| if let pon_ir::Target::FnLineOf(s) = r.target { Some(s) } else { None })
        .chain(code.callers.iter().map(|c| c.func))
}

pub struct Engine<S: Stages> {
    pub cleanup_request: pon_ir::Cleanup,
    /// Is there a `#[repr(align(..))]`?
    placed: (bool, bool),
    cleanup: pon_ir::Cleanup,
    last_request: pon_ir::Cleanup,
    stages: S,
    sigs: S::Sigs,
    /// The last source that scanned without errors. `items` points into it and
    /// `fns` runs parallel to `items`, followed by the provided functions that these use.
    src: Option<Source>,
    kept: Kept,
    /// How the files of the newest source are called.
    shown: Shown,
    /// What was written, if macros or `#[cfg(..)]` make another text of it, and the way back from that. `src` and `broken` have the new one.
    written: Option<Source>,
    newest: Option<Arc<Maps>>,
    /// The way back for `src`, which is an older text while the file is broken.
    map: Option<Arc<Maps>>,
    items: Vec<Item>,
    fns: Vec<FnState>,
    index: HashMap<SymId, u32, Fast>,
    /// A newer source that failed to scan, with its errors.
    broken: Option<(Source, Vec<Diag>)>,
    generation: u64,
    /// Functions compiled since `affected` was last brought up to date.
    pending: Vec<SymId>,
    /// See the function of this name.
    pub for_tests: Option<Box<Engine<S>>>,
    /// Where the file is, and the variables that its author sees, if that is known.
    pub outside: pon_front::macros::Outside,
    /// The way to build that `#[cfg(..)]` asks for: with `--release`, and `rustc --test`.
    pub release: bool,
    testing: bool,
    /// Has the program `#[cfg(..)]` or the like that is only read by taking parts out? `apart`: other parts are there for tests.
    strips: bool,
    apart: bool,
    strip: Strip,
    /// Did `broken` not even come to the scanner?
    early: bool,
}

/// `total` and `redone` count functions only.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stats { pub total: usize, pub redone: usize, /** For the other files. */ pub read_ns: u64, pub scan_ns: u64, pub compile_ns: u64 }

fn internal(what: &str) -> Vec<Diag> {
    vec![Diag { code: "internal-error", message: format!("internal compiler error: {what}"), start: 0, end: 0, fix: None }]
}

/// True when `word` occurs in `text` as a whole identifier (not inside a longer one).
fn contains_word(text: &str, word: &str) -> bool {
    if word.is_empty() { return false; }
    let b = text.as_bytes();
    let is_id = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut from = 0;
    while let Some(rel) = text[from..].find(word) {
        let i = from + rel;
        let end = i + word.len();
        if (i == 0 || !is_id(b[i - 1])) && (end == b.len() || !is_id(b[end])) { return true; }
        from = i + 1;
    }
    false
}

impl Engine<Real> {
    pub fn one_shot_check(stages: Real) -> Self {
        let mut engine = Self::new(stages);
        engine.sigs.omit_call_sites();
        engine
    }
    /// Is there a trait or an `impl` that is there only for tests? Then ordinary functions can mean something else for
    /// `rustc --test`, or nothing, so `for_tests` runs the tests.
    pub fn needs_another(&mut self) -> bool {
        let needs = self.apart || self.sigs.has_some_for_tests();
        if !needs { self.for_tests = None }
        needs
    }
    /// Does the program name variables of `Outside` that nobody has given yet? Then nothing here is of the last text.
    pub fn asks(&self) -> bool { self.outside.asked.load(Relaxed) }
    /// Is another text checked for tests than for the program?
    pub fn is_apart(&self) -> bool { self.apart }
    /// The engine that checks this file, which has no errors, as `rustc --test` does, and what it did.
    pub fn for_tests(&mut self, place: &mut Place) -> (&mut Self, Stats) {
        let (text, parts) = self.source();
        // The other files are still known as they were read.
        let src = if parts.list.is_empty() { text } else { &text[parts.range(0, text)] }.to_string();
        // Where that changes, everything begins anew, and then it would see no tests.
        let placed = self.placed;
        self.for_tests.take_if(|e| e.placed != placed);
        let engine = self.for_tests.get_or_insert_with(|| {
            let mut engine = Self::new(Real::HOST);
            engine.sigs.see_tests();
            (engine.testing, engine.placed) = (true, placed);
            Box::new(engine)
        });
        engine.outside = self.outside.clone();
        (engine.release, engine.strips) = (self.release, self.strips);
        let stats = engine.update_program(src, !self.release, place);
        (engine, stats)
    }
}

impl<S: Stages> Engine<S> {
    pub fn new(stages: S) -> Self {
        let sigs = stages.new_sigs();
        Engine {
            cleanup_request: pon_ir::Cleanup::Off, placed: (false, false), cleanup: pon_ir::Cleanup::Off, last_request: pon_ir::Cleanup::Off,
            stages, sigs, src: None, kept: Kept::default(), shown: Shown { names: vec![], lacks: false }, written: None, newest: None, map: None, items: vec![], fns: vec![], index: HashMap::default(),
            broken: None, early: false, generation: 0, pending: vec![], for_tests: None, outside: Default::default(),
            release: false, testing: false, strips: false, apart: false, strip: Strip::default(),
        }
    }

    /// Bring everything up to date with `src`.
    #[cfg(test)]
    pub fn update(&mut self, src: &str) -> Stats {
        self.update_owned(src.to_string(), true)
    }

    /// Bring everything up to date with `src`, skipping tier-1 codegen when
    /// `compile_debug` is false (for `check` and `--release`).
    #[cfg(test)]
    pub fn update_owned(&mut self, src: String, compile_debug: bool) -> Stats {
        self.update_program(src, compile_debug, &mut Place { file: "", base: Default::default(), files: &mut crate::files::Disk::default(), made: &mut Default::default(), helps: false })
    }
    /// Bring everything up to date with a program whose first file has the text `src`.
    pub fn update_program(&mut self, src: String, compile_debug: bool, place: &mut Place) -> Stats {
        if self.strips { return self.update_stripped(src, compile_debug, place, None) }
        self.apart = false;
        let Ok(stats) = self.attempt(src, compile_debug, place, None) else { return Stats::default() };
        if self.outside.asked.load(Relaxed) { return stats }
        let fine = self.broken.is_none() && self.fns.iter().all(|f| f.diags.is_empty());
        // What an attribute says that the rest of the compiler does not know is an error so far.
        let (text, parts) = self.source();
        if fine || !text.contains('#') && !text.contains("cfg!") { return stats }
        let src = text[parts.range(0, text)].to_string();
        self.update_stripped(src, compile_debug, place, Some(stats))
    }
    /// The same with `#[cfg(..)]` and the like taken out. `before`: what was done without that, which gave errors.
    fn update_stripped(&mut self, src: String, compile_debug: bool, place: &mut Place, before: Option<Stats>) -> Stats {
        // A macro may have made some.
        let made = before.is_some() && self.newest.is_some();
        let (why, new, shown) = match self.attempt(src.clone(), compile_debug, place, Some(made)) {
            Ok(mut stats) => {
                self.strips = true;
                if let Some(b) = before { stats.redone = stats.redone.max(b.redone); stats.scan_ns += b.scan_ns; stats.compile_ns += b.compile_ns }
                return stats
            }
            Err(e) => *e,
        };
        let before = match (before, &why) {
            (None, None) => None,
            (None, Some(d)) if d.code == "syntax" => None,
            (None, _) => Some((Stats::default(), vec![])),
            (Some(b), _) => Some((b, self.diags())),
        };
        self.strips &= before.is_some();
        let Some((stats, said)) = before else { return self.update_program(src, compile_debug, place) };
        // What was said before stays if it is clearer, or if there is nothing that could be taken out.
        if let Some(d) = why && let all = pon_front::clearer(said.clone(), d) && (said.is_empty() || all != said) {
            (self.newest, self.written, self.early, self.shown) = (None, None, true, shown);
            self.broken = Some((new, all));
        }
        stats
    }
    /// The text that the scanner reads, with all calls of macros replaced. None after an error, which is in `broken` then.
    fn prepare(&mut self, g: Gathered, strips: bool, kept: &mut macros::Expanded) -> Option<Source> {
        (self.written, self.newest, self.apart, self.shown) = (None, None, g.apart, g.shown);
        let Gathered { source, stripped, folders, .. } = g;
        let text = stripped.as_ref().unwrap_or(&source.text);
        // For each file what macros make of it, and the way back.
        let made: Result<Vec<macros::Became>, (usize, Diag)> = if source.parts.list.is_empty() {
            match macros::expand_file(text, &self.shown.names[0], &self.outside) {
                Ok(None) => Ok(vec![]),
                Ok(Some((text, map))) => Ok(vec![macros::Became { text: Some(text.into()), map: Some(Arc::new(map)) }]),
                Err(mut ds) => Err((0, ds.swap_remove(0))),
            }
        } else {
            let parts = &source.parts;
            let files: Vec<macros::Given> = folders.into_iter().enumerate().map(|(n, folder)| {
                let (all, from) = (parts.range(n, text), parts.start(n));
                let asks = parts.mods.iter().filter(|m| all.contains(&(m.0 as usize))).map(|m| (m.0 - from, m.1 as usize)).collect();
                macros::Given { text: &text[all], name: &self.shown.names[n], folder: Some(folder), asks }
            }).collect();
            macros::expand_files(&files, &self.outside, kept)
        };
        let mut made = match made {
            Ok(made) => made,
            Err((n, mut d)) => {
                let from = source.parts.start(n);
                (d.start, d.end, d.fix) = (d.start + from, d.end + from, None);
                (self.broken, self.early) = (Some((source, vec![d])), true);
                return None
            }
        };
        if made.iter().all(|m| m.map.is_none()) {
            let Some(text) = stripped else { return Some(source) };
            let parts = source.parts.clone();
            self.written = Some(source);
            return Some(Source { text, parts })
        }
        if strips {
            for (n, m) in made.iter_mut().enumerate() {
                let Some(text) = m.text.as_ref().filter(|t| t.contains('#') || t.contains("cfg")) else { continue };
                match pon_front::stripped_made(text, self.release, self.testing) {
                    Ok(None) => {}
                    Ok(Some((text, apart))) => { self.apart |= apart; m.text = Some(text.into()) }
                    Err(mut d) => {
                        let maps = Maps { list: vec![(0, source.parts.start(n), m.map.clone())] };
                        maps.report(std::slice::from_mut(&mut d));
                        (self.broken, self.early) = (Some((source, vec![d])), true);
                        return None
                    }
                }
            }
        }
        // All of it once more, with what was made.
        let old = &source.parts;
        let mut new = Source { text: String::with_capacity(text.len() * 2), parts: Parts { mods: vec![], wrong: vec![], list: Vec::with_capacity(old.list.len()), made: made.iter().map(|m| m.map.is_some()).collect() } };
        let mut maps = Vec::with_capacity(made.len());
        for (n, m) in made.into_iter().enumerate() {
            if n > 0 { new.text.push('\n') }
            let (all, was, from) = (old.range(n, text), old.start(n), new.text.len() as u32);
            new.text.push_str(m.text.as_deref().unwrap_or(&text[all.clone()]));
            maps.push((from, was, m.map));
            if old.list.is_empty() { break }
            new.parts.list.push((from, new.text.len() as u32));
            // Where each `mod name;` is now. Macros make none.
            let places = |text: &str| pon_front::files::asks(text).into_iter().map(|a| a.at.0).collect::<Vec<_>>();
            let to = m.text.as_ref().map(|t| (places(&text[all.clone()]), places(t)));
            let moved = |at: u32| from + to.as_ref().map_or(at - was, |(a, b)| a.iter().position(|a| *a == at - was).and_then(|i| b.get(i)).copied().unwrap_or(0));
            new.parts.mods.extend(old.mods.iter().filter(|m| all.contains(&(m.0 as usize))).map(|m| (moved(m.0), m.1)));
            new.parts.wrong.extend(old.wrong.iter().filter(|w| all.contains(&(w.0 as usize))).map(|w| { let at = moved(w.0); (at, Diag { start: at, end: at + w.1.end - w.1.start, ..w.1.clone() }) }));
        }
        (self.written, self.newest) = (Some(source), Some(Arc::new(Maps { list: maps })));
        Some(new)
    }
    /// `strip`: take out what `#[cfg(..)]` says, also if only macros can have made some. Err if there is nothing to take out in what was
    /// written, or if that cannot be done, with the reason; nothing has changed then.
    fn attempt(&mut self, src: String, compile_debug: bool, place: &mut Place, strip: Option<bool>) -> Result<Stats, Box<(Option<Diag>, Source, Shown)>> {
        // In a program of one file, `mod name;` is an error. So its text is searched for that only after one.
        let mut several = self.broken.iter().map(|b| &b.0).chain(&self.src).any(|s| !s.parts.list.is_empty());
        let mut text = src;
        self.strip.set(self.release, self.testing);
        let (src, map, items, mut body, read_ns, scan_ns) = loop {
            let t0 = std::time::Instant::now();
            let g = gather(text, several, place, if strip.is_some() { Some(&mut self.strip) } else { None });
            let read_ns = if g.source.parts.list.is_empty() { 0 } else { t0.elapsed().as_nanos() as u64 };
            let t0 = std::time::Instant::now();
            if g.wrong.is_some() || strip == Some(false) && g.stripped.is_none() { return Err(Box::new((g.wrong, g.source, g.shown))) }
            let made = self.prepare(g, strip.is_some(), &mut place.made[self.testing as usize]);
            // The same text comes again with the variables that it asks for.
            if self.outside.asked.load(Relaxed) { return Ok(Stats::default()) }
            let src = match made {
                Some(src) => src,
                // Macros of other files may have been missing.
                None if !several && let Some((src, _)) = self.broken.take_if(|b| !pon_front::files::asks(&b.0.text).is_empty()) => { (several, text) = (true, src.text); continue }
                None => return Ok(Stats { read_ns, ..Stats::default() }),
            };
            let map = self.newest.clone();
            if !self.early && self.broken.as_ref().is_some_and(|(s, _)| *s == src) { return Ok(Stats::default()) }
            let unchanged = Stats { total: self.items.iter().filter(|i| i.is_fn()).count(), read_ns, ..Stats::default() };
            if self.src.as_ref() == Some(&src) && self.last_request == self.cleanup_request && !Maps::differs(map.as_deref(), self.map.as_deref()) {
                self.cleanup.select();
                self.broken = None;
                return Ok(unchanged);
            }
            if !self.early && self.broken.is_none() && map.is_none() && self.map.is_none()
                && src.parts == Parts::ONE
                && let Some(old) = &self.src && old.parts == Parts::ONE
                && let Some((items, body)) = pon_front::changed_body(&old.text, &src.text, &mut self.items)
            {
                break (src, map, items, body, read_ns, t0.elapsed().as_nanos() as u64);
            }
            let scanned = self.stages.scan(&src.text, &src.parts, &mut self.kept);
            let scan_ns = t0.elapsed().as_nanos() as u64;
            self.early = false;
            match scanned {
                Ok(items) => {
                    debug_assert!(several || pon_front::files::asks(&src.text).is_empty());
                    break (src, map, items, None, read_ns, scan_ns);
                }
                Err(_) if !several && !pon_front::files::asks(&src.text).is_empty() => (several, text) = (true, self.written.take().unwrap_or(src).text),
                Err(diags) => {
                    let diags = if diags.is_empty() { internal("scan failed without an error") } else { diags };
                    self.broken = Some((src, diags));
                    return Ok(Stats { read_ns, scan_ns, ..Stats::default() });
                }
            }
        };
        let cleanup = match self.cleanup_request {
            pon_ir::Cleanup::Observable { release } => pon_front::panic_policy(&src.text, &items, release),
            other => other,
        };
        // What the program can see of how Pon lays things out: through `align(..)`, and through raw pointers.
        let placed = (pon_front::asks_for_place(&items), src.text.contains("unsafe"));
        if cleanup != self.cleanup || placed != self.placed {
            // Even unchanged callers and provided functions need new frames.
            self.sigs = self.stages.new_sigs();
            self.src = None;
            self.items.clear();
            self.fns.clear();
            self.index.clear();
            self.pending.clear();
            body = None;
            (self.cleanup, self.placed) = (cleanup, placed);
        }
        self.last_request = self.cleanup_request;
        cleanup.select();
        self.broken = None;
        // Unique in this process, so a result from a dropped engine for the same
        // file is always older than anything in its replacement.
        static NEXT: AtomicU64 = AtomicU64::new(1);
        self.generation = NEXT.fetch_add(1, Relaxed);
        let t1 = std::time::Instant::now();

        let old = self.src.take().unwrap_or_default();
        let whole = src;
        // Reused declarations already have their new byte ranges.
        let old_src = if body.is_some() { &whole.text } else { &old.text };
        let src = &whole.text;
        let old_map = std::mem::replace(&mut self.map, map.clone());
        let previous = std::mem::take(&mut self.items);
        let old_items = if body.is_some() { &items } else { &previous };
        let same_order = body.is_some() || !old_items.is_empty()
            && items.len() == old_items.len()
            && items.iter().zip(old_items).all(|(a, b)| a.name == b.name);

        // What was there before and is gone or changed. What that affects only the old signatures can tell.
        let differs = |a: &Item, b: &Item| a.sig != b.sig || marks(a) != marks(b);
        let was_changed: Vec<bool> = if body.is_some() { vec![false; items.len()] } else if same_order { items.iter().zip(old_items).map(|(a, b)| differs(a, b)).collect() } else {
            let by_name: pon_front::Map<&str, &Item> = if old_items.is_empty() { Default::default() } else { items.iter().map(|i| (&*i.name, i)).collect() };
            old_items.iter().map(|o| by_name.get(&*o.name).is_none_or(|n| differs(n, o))).collect()
        };
        let is_table = |i: &Item| matches!(i.sig, Sig::Modules(_));
        let mut changed_old: Vec<usize> = (0..old_items.len()).filter(|&o| was_changed[o] && !is_table(&old_items[o])).collect();
        let mut extra_syms: Vec<SymId> = vec![];
        // What the names in the modules mean. Without a table on one side there is nothing to compare.
        let (renamed, mut redo_all) = match (pon_front::table(old_items), pon_front::table(&items)) {
            (Some(a), Some(b)) if !old_items.is_empty() => (a.renamed(b), false),
            (a, b) => (Default::default(), !old_items.is_empty() && a.is_some() != b.is_some()),
        };
        let mut old_words: Vec<Word> = vec![];
        let mut plain: Vec<&str> = vec![];
        for is in &renamed.means { self.stages.brought(&self.sigs, is, &mut plain) }
        old_words.extend(plain.into_iter().map(|w| (w, None)));
        let of_table = old_words.len();
        // Declarations with code in them mean something else too then. All others say what they mean in full.
        let open = |items: &[Item], src: &str, more: &[Word], changed: &mut Vec<usize>, all: &mut Vec<usize>| {
            let hidden = pon_front::Names::new(if old_items.is_empty() { &[][..] } else { &changed[..] }.iter().filter_map(|&i| pon_front::hides_built_in(&items[i])));
            if renamed.names.is_empty() && renamed.moved.is_empty() && hidden.is_empty() { return }
            let names = pon_front::Names::new(renamed.names.iter().map(|n| &**n).chain(more.iter().map(|w| w.0)));
            let hit = |i: &Item| renamed.moved.iter().any(|m| i.is_in(m)) || names.stand_in(&src[i.start as usize..i.end as usize]);
            for (i, item) in items.iter().enumerate() {
                if renamed.moved.iter().any(|m| item.is_in(m)) { all.push(i) }
                if item.has_open_names() && hit(item) || !hidden.is_empty() && pon_front::shows(item, &src[item.start as usize..item.end as usize], &hidden) { changed.push(i) }
            }
            changed.sort_unstable();
            changed.dedup();
        };
        open(old_items, old_src, &old_words, &mut changed_old, &mut vec![]);
        changed_old.extend(pon_front::reached(old_items, |i| &old_src[old_items[i].start as usize..old_items[i].end as usize], &changed_old));
        changed_old.sort_unstable();
        changed_old.dedup();
        for &o in &changed_old { redo_all |= self.stages.affects(&self.sigs, &old_items[o], &mut old_words, &mut extra_syms); }
        let old_words: Vec<(String, Option<(SymId, String)>)> = old_words.into_iter().map(|(w, of)| (w.into(), of.map(|(s, n)| (s, n.into())))).collect();

        let writers = (!old_items.is_empty()).then(|| self.stages.writer_modes(&self.sigs));
        // Update signatures, noting every name that was added, removed or changed.
        self.stages.made(&mut self.sigs, map.is_some(), self.placed.1, place.file);
        let mut changed_sigs: HashSet<SymId, Fast> = HashSet::default();
        let mut changed_new: Vec<usize> = vec![];
        let mut redo = vec![];
        let (mut fns, old_extras) = if old_items.is_empty() {
            // Fresh build: every item is new, so skip name matching and change tracking.
            let mut fns: Vec<FnState> = Vec::with_capacity(items.len());
            redo.reserve(items.len());
            for (i, item) in items.iter().enumerate() {
                let sym = self.stages.intern(&mut self.sigs, &item.name);
                self.stages.set(&mut self.sigs, sym, Some(item.sig.clone()));
                self.stages.set_marks(&mut self.sigs, sym, item);
                self.stages.set_order(&mut self.sigs, sym, i as u32);
                redo.push(i);
                fns.push(FnState {
                    sym, done: false, code: None, ir: None, version: 0, optimized: None, facts: OnceLock::new(), callees: vec![], uses: vec![], diags: vec![],
                    affected: 0, passed: None,
                });
            }
            (fns, vec![])
        } else if same_order {
            let mut fns = std::mem::take(&mut self.fns);
            let old_extras = fns.split_off(old_items.len());
            for (i, (item, old)) in items.iter().zip(old_items).enumerate() {
                let state = &mut fns[i];
                if was_changed[i] {
                    self.stages.set(&mut self.sigs, state.sym, Some(item.sig.clone()));
                    self.stages.set_marks(&mut self.sigs, state.sym, item);
                    if !is_table(item) { changed_sigs.insert(state.sym); changed_new.push(i) }
                }
                if let Some(changed) = body {
                    if !state.done || i == changed { redo.push(i) }
                    continue;
                }
                if !state.done || marks(old) != marks(item) || old.col != item.col || Maps::moved(map.as_deref(), item, old_map.as_deref(), old) || old_src[old.start as usize..old.end as usize] != src[item.start as usize..item.end as usize] {
                    redo.push(i);
                }
            }
            (fns, old_extras)
        } else {
            let mut old_fns: Vec<Option<FnState>> = std::mem::take(&mut self.fns).into_iter().map(Some).collect();
            let old_extras: Vec<FnState> = old_fns.split_off(old_items.len()).into_iter().flatten().collect();
            let by_name: pon_front::Map<&str, usize> = old_items.iter().enumerate().map(|(i, it)| (&*it.name, i)).collect();
            let mut fns: Vec<FnState> = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                let text = &src[item.start as usize..item.end as usize];
                match by_name.get(&*item.name).copied().and_then(|o| Some((o, &old_items[o], old_fns[o].take()?))) {
                    Some((o, old, state)) => {
                        self.stages.set_order(&mut self.sigs, state.sym, i as u32);
                        if was_changed[o] {
                            self.stages.set(&mut self.sigs, state.sym, Some(item.sig.clone()));
                            self.stages.set_marks(&mut self.sigs, state.sym, item);
                            if !is_table(item) { changed_sigs.insert(state.sym); changed_new.push(i) }
                        }
                        if !state.done || marks(old) != marks(item) || old.col != item.col || Maps::moved(map.as_deref(), item, old_map.as_deref(), old) || (o != i && matches!(item.sig, Sig::Impl(_))) || old_src[old.start as usize..old.end as usize] != *text { redo.push(i); }
                        fns.push(state);
                    }
                    None => {
                        let sym = self.stages.intern(&mut self.sigs, &item.name);
                        self.stages.set(&mut self.sigs, sym, Some(item.sig.clone()));
                        self.stages.set_marks(&mut self.sigs, sym, item);
                        self.stages.set_order(&mut self.sigs, sym, i as u32);
                        changed_sigs.insert(sym);
                        changed_new.push(i);
                        redo.push(i);
                        fns.push(FnState {
                            sym, done: false, code: None, ir: None, version: 0, optimized: None, facts: OnceLock::new(), callees: vec![], uses: vec![], diags: vec![],
                            affected: 0, passed: None,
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
        let mut words: Vec<Word> = old_words.iter().map(|(w, of)| (&**w, of.as_ref().map(|(s, n)| (*s, &**n)))).collect();
        let mut plain: Vec<&str> = vec![];
        for is in &renamed.means { self.stages.brought(&self.sigs, is, &mut plain) }
        let more: Vec<Word> = words[..of_table].iter().copied().chain(plain.into_iter().map(|w| (w, None))).collect();
        words.extend(more.iter().copied().chain(renamed.names.iter().map(|n| (&**n, None))));
        let text = |i: usize| &src[items[i].start as usize..items[i].end as usize];
        let mut moved = vec![];
        open(&items, src, &more, &mut changed_new, &mut moved);
        changed_new.extend(pon_front::reached(&items, text, &changed_new));
        changed_new.sort_unstable();
        changed_new.dedup();
        changed_sigs.extend(changed_new.iter().map(|&i| fns[i].sym));
        redo.extend(moved);
        redo.sort_unstable();
        redo.dedup();
        for &i in &changed_new { redo_all |= self.stages.affects(&self.sigs, &items[i], &mut words, &mut extra_syms); }
        // Compare after names and imports have settled on each side of the edit.
        redo_all |= writers.is_some_and(|old| old != self.stages.writer_modes(&self.sigs));
        let trait_edit = || changed_old.iter().any(|&i| matches!(old_items[i].sig, Sig::Trait(_)))
            || changed_new.iter().any(|&i| matches!(items[i].sig, Sig::Trait(_)));
        let redo_provided = redo_all || !old_extras.is_empty() && trait_edit() && pon_front::library_methods_changed(old_items, &items);
        changed_sigs.extend(extra_syms);
        let changed: Vec<SymId> = changed_sigs.iter().copied().collect();
        changed_sigs.extend(self.stages.leading(&self.sigs, &items, &src, &changed).into_iter().map(|i| fns[i].sym));
        words.sort_unstable();
        words.dedup();
        if redo_all {
            redo = (0..fns.len()).collect();
        } else {
            let mut look = !changed_sigs.is_empty() || !words.is_empty();
            loop {
                // What a result hides may be another type now, without a change of the declaration.
                for &i in &redo { if items[i].hides() { look |= changed_sigs.insert(fns[i].sym) } }
                if !std::mem::take(&mut look) { break }
                // `redo` is sorted, so merge by walking both in order.
                let mut listed = redo.iter().copied().peekable();
                let names = pon_front::Names::new(words.iter().map(|w| w.0));
                let places = if names.is_empty() { vec![] } else { names.places(src) };
                let stale = |i: usize| {
                    let matters = |&(_, of): &Word| of.is_none_or(|(sym, name)| fns[i].uses.contains(&sym) || contains_word(text(i), name) || contains_word(&items[i].name, name));
                    fns[i].callees.iter().chain(&fns[i].uses).any(|c| changed_sigs.contains(c))
                        || places[places.partition_point(|p| p.0 < items[i].start)..].iter().take_while(|p| p.0 < items[i].end).any(|(_, w)| words[words.partition_point(|o| o.0 < *w)..].iter().take_while(|o| o.0 == *w).any(matters))
                };
                redo = (0..fns.len()).filter(|&i| listed.next_if_eq(&i).is_some() || stale(i)).collect();
                words.clear();
            }
        }

        let results = if let Some(map) = &map {
            // Only the expansion path needs a pass over positions before codegen.
            let mut results = compile_all(&self.stages, &self.sigs, src, &items, &fns, &redo, false);
            for (&i, result) in redo.iter().zip(&mut results) {
                if let Ok((code, low)) = result {
                    map.positions(src, &items[i], &mut low.ir);
                    if compile_debug && items[i].is_fn() { *code = Some(self.stages.compile(&low.ir)) }
                }
            }
            results
        } else {
            compile_all(&self.stages, &self.sigs, src, &items, &fns, &redo, compile_debug)
        };
        // The roots of the provided call graph are the callees of the
        // program's functions. If they did not change, the graph and its
        // order still hold. Closures can change code without changing names.
        let keep_provided = if let [i] = redo.as_slice() {
            !old_extras.is_empty() && !redo_provided && changed_sigs.is_empty()
            && same_order && map.is_none() && old_map.is_none()
            && items[*i].is_fn() && fns[*i].done
            && results[0].as_ref().is_ok_and(|(_, low)| low.callees == fns[*i].callees)
            && old_extras.iter().all(|f| f.done && self.stages.closure_in(f.sym, &self.sigs) != Some(fns[*i].sym))
        } else { false };
        for (&i, result) in redo.iter().zip(results) {
            let f = &mut fns[i];
            let same = result.as_ref().is_ok_and(|(_, low)| f.is_the_same(&low.ir));
            if same && let Ok((code, low)) = result {
                if f.code.is_none() { f.code = code.map(Arc::new) }
                (f.callees, f.uses) = (low.callees, low.uses);
                continue;
            }
            f.version = self.generation;
            f.facts = OnceLock::new();
            f.done = result.is_ok();
            (f.code, f.ir, f.callees, f.uses, f.diags) = match result {
                Ok((code, low)) => (code.map(Arc::new), items[i].is_fn().then(|| Arc::new(low.ir)), low.callees, low.uses, vec![]),
                Err(diags) => (None, None, vec![], vec![], diags),
            };
            self.pending.push(f.sym);
        }
        if !same_order || self.index.is_empty() {
            self.index = fns.iter().enumerate().map(|(i, f)| (f.sym, i as u32)).collect();
        } else if !keep_provided {
            for f in &old_extras { self.index.remove(&f.sym); }
        }
        let no_new_provided = same_order
            && old_extras.is_empty()
            && changed_sigs.is_empty()
            && !redo_all
            && redo.iter().all(|&i| fns[i].callees.iter().all(|&c| !self.stages.is_provided(c, &self.sigs)));
        self.src = Some(whole);
        self.items = items;
        if keep_provided {
            fns.extend(old_extras);
        } else if !no_new_provided {
            let redone = redo.iter().map(|&i| fns[i].sym).collect();
            for &i in &redo {
                if !self.items[i].is_fn() { changed_sigs.insert(fns[i].sym); }
            }
            self.add_provided(&mut fns, old_extras, (redo_provided, &changed_sigs), (&redone, map.is_some() || old_map.is_some()), compile_debug);
        }
        self.fns = fns;
        let redone = redo.iter().filter(|&&i| self.items[i].is_fn()).count();
        let total = self.items.iter().filter(|i| i.is_fn()).count();
        Ok(Stats { total, redone, read_ns, scan_ns, compile_ns: t1.elapsed().as_nanos() as u64 })
    }

    /// Compile tier-1 machine code for any functions that were lowered without it
    /// (e.g. by a prior `check` or `--release` run).
    pub fn ensure_debug_code(&mut self) {
        let missing: Vec<usize> = (0..self.fns.len()).filter(|&i| self.fns[i].done && self.fns[i].code.is_none() && self.fns[i].ir.is_some()).collect();
        if missing.is_empty() { return; }
        let bytes = |i: usize| self.items.get(i).map_or(PROVIDED_BYTES, |i| (i.end - i.start) as usize);
        let codes = fan_out_weighted(
            missing.len(), missing.iter().map(|&i| bytes(i)).sum::<usize>() >= PARALLEL_BYTES, 2048, |n| bytes(missing[n]),
            |n| {
                let ir = self.fns[missing[n]].ir.as_deref().unwrap();
                if missing[n] < self.items.len() { Arc::new(self.stages.compile(ir)) } else { self.stages.compile_provided(ir) }
            },
        );
        for (i, code) in missing.into_iter().zip(codes) { self.fns[i].code = Some(code); }
    }

    /// Add what the functions use beyond the file, directly or not, in an order that
    /// depends on nothing but the source. `redone` are the functions of the file that were lowered again. Of the `old`
    /// ones, those that depend on something `changed` are made again, or all. `macros`: the file has some, or had.
    fn add_provided(&mut self, fns: &mut Vec<FnState>, old: Vec<FnState>, (all, changed): (bool, &HashSet<SymId, Fast>), (redone, macros): (&HashSet<SymId, Fast>, bool), compile_debug: bool) {
        // A failed specialization has no dependencies to invalidate it.
        // Retry it after an edit instead of caching the failure forever.
        let known = old.into_iter().filter(|f| f.done).map(|f| (f.sym, f));
        let (mut again, mut old): (HashMap<SymId, FnState, Fast>, HashMap<SymId, FnState, Fast>) =
            known.partition(|(_, f)| all || f.uses.iter().chain(&f.callees).any(|s| changed.contains(s)));
        // With macros the places in the same text can be others.
        if macros {
            let moved: Vec<SymId> = old.keys().copied().filter(|&s| self.stages.origin_line(s, &self.sigs).is_some_and(|o| redone.contains(&o.0))).collect();
            again.extend(moved.iter().filter_map(|s| old.remove_entry(s)));
        }
        // A closure keeps its number when the function around it is lowered again, but may have other code then.
        let is_new = |f: SymId| redone.contains(&f) || self.stages.is_provided(f, &self.sigs) && !old.contains_key(&f);
        let around_new: Vec<SymId> = old.keys().copied().filter(|&s| self.stages.closure_in(s, &self.sigs).is_some_and(is_new)).collect();
        again.extend(around_new.iter().filter_map(|s| old.remove_entry(s)));
        let (mut from, mut enough) = (0, MANY_MADE);
        let blank = |sym: SymId, version: u64| FnState {
            sym, done: false, code: None, ir: None, version, optimized: None, facts: OnceLock::new(), callees: vec![], uses: vec![], diags: vec![],
            affected: 0, passed: None,
        };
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
            if from + wanted.len() > enough {
                enough *= 2;
                if let Some(sym) = self.endless(wanted.iter().map(|w| w.0)) {
                    fns.push(blank(sym, self.generation));
                    fns.extend(wanted.iter().filter(|w| w.0 != sym).map(|w| blank(w.0, self.generation)));
                    self.index.extend(fns.iter().enumerate().skip(from).map(|(i, f)| (f.sym, i as u32)));
                    return;
                }
            }
            let made = fan_out(wanted.len(), wanted.len() >= 256, |i| {
                if wanted[i].1.is_some() { return None }
                let mut p = self.stages.provide(wanted[i].0, &self.sigs)?;
                if let Some(map) = &self.map && let Some((of, above)) = self.stages.origin_line(wanted[i].0, &self.sigs) && let Some(item) = self.index.get(&of).and_then(|&i| self.items.get(i as usize)) {
                    let (src, ir) = (self.src.as_ref().map_or("", |s| &s.text), Arc::make_mut(&mut p.ir));
                    if self.stages.origin(wanted[i].0, &self.sigs).is_some() { map.positions(src, item, ir) } else { map.derived_positions(src, item, above, ir) }
                }
                let has_code = again.get(&wanted[i].0).is_some_and(|f| f.has_code(&p.ir));
                Some(((compile_debug && !has_code).then(|| self.stages.compile_provided(&p.ir)), p))
            });
            for ((sym, old), mut new) in wanted.into_iter().zip(made) {
                // What did not change needs no new release code, nor does what has it inside.
                let old = old.or_else(|| {
                    let mut f = again.remove(&sym)?;
                    let (code, p) = new.take_if(|(_, p)| f.is_the_same(&p.ir))?;
                    if f.code.is_none() { f.code = code }
                    (f.callees, f.uses) = (p.callees, p.uses);
                    Some(f)
                });
                fns.push(old.unwrap_or_else(|| {
                    self.pending.push(sym);
                    let mut f = blank(sym, self.generation);
                    if let Some((code, p)) = new { (f.done, f.code, f.ir, f.callees, f.uses) = (true, code, Some(p.ir), p.callees, p.uses) }
                    f
                }));
            }
        }
    }

    /// Functions that need each other for ever larger types come to an end where the types are too large. If each needs
    /// several, there are too many before that, all of them shallow. So go to the bottom from a few, one after the other.
    /// Gives one that cannot be made.
    fn endless(&self, wanted: impl Iterator<Item = SymId>) -> Option<SymId> {
        let (mut left, mut seen): (Vec<SymId>, HashSet<SymId, Fast>) = (wanted.collect(), HashSet::default());
        while let Some(sym) = left.pop() {
            if seen.len() == MANY_MADE / 4 { break }
            if !seen.insert(sym) { continue }
            let Some(p) = self.stages.provide(sym, &self.sigs) else { return Some(sym) };
            left.extend(p.callees.into_iter().filter(|c| self.stages.is_provided(*c, &self.sigs) && !self.index.contains_key(c)));
        }
        None
    }

    /// How each function is called in what the `roots` can reach, or None where it cannot get. Recursion comes from
    /// Tarjan's strongly connected components, with a stack of its own even for a very long chain of calls.
    /// A path to an indirect call can also lead back to any of its callers.
    fn uses(&self, roots: &[SymId]) -> Vec<Option<Use>> {
        let n = self.fns.len();
        let mut uses: Vec<Option<Use>> = vec![None; n];
        let roots: Vec<usize> = roots.iter().filter_map(|r| self.index.get(r).map(|&i| i as usize)).collect();
        let mut sites: Vec<Vec<(u32, u8)>> = vec![vec![]; n];
        let (mut number, mut low, mut indirect) = (vec![0usize; n], vec![0usize; n], vec![false; n]);
        let (mut active, mut dfs, mut order, mut serial) = (vec![], vec![], vec![], 0);
        let mut left = roots.iter();
        loop {
            let Some(&mut (i, ref mut next)) = dfs.last_mut() else {
                match left.next() { Some(&r) if number[r] == 0 => dfs.push((r, 0)), Some(_) => {} None => break }
                continue;
            };
            if number[i] == 0 {
                serial += 1;
                (number[i], low[i]) = (serial, serial);
                active.push(i);
                (sites[i], indirect[i]) = self.sites(i);
            }
            if let Some(&(j, _)) = sites[i].get(*next) {
                *next += 1;
                let j = j as usize;
                if number[j] == 0 { dfs.push((j, 0)); continue }
                if uses[j].is_none() { low[i] = low[i].min(number[j]) }
                indirect[i] |= indirect[j];
                continue;
            }
            dfs.pop();
            if low[i] == number[i] {
                let recursive = indirect[i] || active.last() != Some(&i) || sites[i].iter().any(|s| s.0 as usize == i);
                while let Some(j) = active.pop() {
                    uses[j] = Some(Use { recursive, ..Use::default() });
                    indirect[j] = indirect[i];
                    order.push(j);
                    if j == i { break }
                }
            }
            if let Some(&(parent, _)) = dfs.last() {
                low[parent] = low[parent].min(low[i]);
                indirect[parent] |= indirect[i];
            }
        }
        // Callers come after what they call, except in recursion, where heat can take more turns.
        let mut place = number;
        for (k, &i) in order.iter().enumerate() { place[i] = k }
        let mut calls = vec![0u32; n];
        for r in roots { calls[r] = 2 }
        for &i in &order { for &(j, depth) in &sites[i] { calls[j as usize] += 1 + (depth & HELD != 0) as u32 } }
        let mut again = true;
        while std::mem::take(&mut again) {
            for &i in order.iter().rev() {
                let heat = uses[i].map_or(0, |u| u.heat);
                for &(j, depth) in &sites[i] {
                    let to = (heat + (depth & !HELD)).min(HOT);
                    if let Some(u) = &mut uses[j as usize] && u.heat < to { u.heat = to; again |= place[j as usize] >= place[i] }
                }
            }
        }
        for &i in &order { if let Some(u) = &mut uses[i] { u.once = calls[i] == 1 } }
        uses
    }

    /// What a function calls and how deep in its loops, with `HELD` if it only takes the address, and
    /// whether it calls what it does not know.
    fn sites(&self, i: usize) -> (Vec<(u32, u8)>, bool) {
        let Some(ir) = &self.fns[i].ir else { return (vec![], false) };
        let (mut sites, mut indirect) = (vec![], false);
        let mut add = |s: &SymId, depth| if let Some(&j) = self.index.get(s) { sites.push((j, depth)) };
        for b in &ir.blocks {
            let depth = b.loop_depth.min(HOT as u32) as u8;
            for x in &ir.insts[b.start as usize..b.end as usize] {
                match x {
                    pon_ir::Inst::Call { callee, .. } => add(callee, depth),
                    pon_ir::Inst::FnAddr(s) => add(s, HOT | HELD),
                    pon_ir::Inst::CallAt { .. } => indirect = true,
                    _ => {}
                }
            }
        }
        for t in &ir.tables { for (_, s) in &t.funcs { add(s, HOT | HELD) } }
        (sites, indirect)
    }

    /// Bring release code up to date for everything that is left to call once small functions
    /// stand in their callers, and return how many functions were optimized. Call only when there are no errors.
    pub fn optimize(&mut self, main: SymId) -> usize { self.optimize_from(&[main]) }
    /// The same for all tests, which share their functions.
    pub fn optimize_tests(&mut self) -> usize {
        let tests: Vec<SymId> = self.items.iter().zip(&self.fns).filter(|(i, _)| i.is_test).map(|(_, f)| f.sym).collect();
        self.optimize_from(&tests)
    }
    fn optimize_from(&mut self, roots: &[SymId]) -> usize {
        let uses = self.uses(roots);
        let body = |sym: SymId| self.fns[*self.index.get(&sym)? as usize].ir.as_deref();
        let known = Answers::new(self);
        let one = |i: usize| {
            let f = &self.fns[i];
            let (code, asked) = self.stages.optimize(f.ir.as_deref()?, &body, &|s| self.index.get(&s).and_then(|&i| uses[i as usize]).unwrap_or_default(), &known);
            let used = std::iter::once(f.sym).chain(asked.bodies).map(|s| (s, self.version(s))).collect();
            let sizes = asked.sizes.into_iter().map(|(s, n)| (s, n, self.once(s, &uses))).collect();
            Some(Optimized { own: uses[i].unwrap_or_default(), code: Arc::new(code), used, sizes, lent: asked.lent })
        };
        let size = |i: usize| self.fns[i].ir.as_deref().map_or(0, |ir| ir.insts.len());
        // Only what is out of date counts, for the threads too: after most edits that is next to nothing.
        // What a function calls is known when it is done. Those too large to stand in others will
        // be needed for certain, so nobody has to wait for them to be found. A thread that would
        // wait begins with one that is likely needed; if it is not, what it made is dropped.
        let mut likely: Vec<usize> = (0..uses.len()).filter(|&i| uses[i].is_some() && !self.current(i, &uses, &known)).collect();
        // The small ones count only the first time: later, those without release code stand in their callers.
        let first = roots.iter().all(|r| self.index.get(r).is_none_or(|&i| self.fns[i as usize].optimized.is_none()));
        let total: usize = likely.iter().map(|&i| size(i)).filter(|&n| first || n >= LIKELY).sum();
        likely.retain(|&i| size(i) >= if uses[i].is_some_and(|u| u.once) { 2 * LIKELY } else { LIKELY });
        likely.sort_unstable_by_key(|&i| size(i));
        let sure = likely.split_off(likely.partition_point(|&i| size(i) <= SURE));
        let mut todo = Todo { list: Default::default(), seen: vec![false; self.fns.len()], done: vec![], open: 0, likely, early: HashMap::new() };
        for i in sure.into_iter().chain(roots.iter().filter_map(|r| self.index.get(r).map(|&i| i as usize))) { self.need(&mut todo, vec![i], &uses, &known) }
        let todo = (Mutex::new(todo), std::sync::Condvar::new());
        let work = || {
            let mut t = todo.0.lock().unwrap();
            while t.open > 0 {
                let next = t.list.pop().map(|(_, i)| i).or_else(|| {
                    while let Some(i) = t.likely.pop() {
                        if !t.seen[i] { t.early.insert(i, Early::Running); return Some(i) }
                    }
                    None
                });
                let Some(i) = next else { t = todo.1.wait(t).unwrap(); continue };
                drop(t);
                // The others must not wait for one that panics.
                let o = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| one(i)));
                t = todo.0.lock().unwrap();
                let o = match o {
                    Ok(o) => o,
                    Err(p) => { t.open = 0; todo.1.notify_all(); drop(t); std::panic::resume_unwind(p) }
                };
                if t.open == 0 { break }
                if !t.seen[i] { t.early.insert(i, Early::Done(o)); continue }
                let before = t.list.len();
                let next = o.iter().flat_map(|o| self.callees_of(o)).collect();
                t.done.push((i, o));
                t.open -= 1;
                self.need(&mut t, next, &uses, &known);
                if t.open == 0 { todo.1.notify_all() }
                for _ in before + 1..t.list.len() { todo.1.notify_one() }
            }
        };
        let threads = if total < PARALLEL_INSTS { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).min(total / PARALLEL_INSTS + 1) };
        if let Some(p) = run_threads(threads, &work) { std::panic::resume_unwind(p) }
        let done = todo.0.into_inner().unwrap().done;
        let count = done.len();
        for (i, o) in done { self.fns[i].optimized = o; }
        count
    }

    fn callees_of(&self, o: &Optimized) -> impl Iterator<Item = usize> { called(&o.code).filter_map(|s| self.index.get(&s).map(|&i| i as usize)) }

    /// 0 if there is no such function.
    fn version(&self, sym: SymId) -> u64 { self.index.get(&sym).map_or(0, |&i| self.fns[i as usize].version) }
    fn once(&self, sym: SymId, uses: &[Option<Use>]) -> bool { self.index.get(&sym).is_some_and(|&i| uses[i as usize].is_some_and(|u| u.once)) }

    /// Is there release code that is up to date?
    fn current(&self, i: usize, uses: &[Option<Use>], known: &dyn Known) -> bool {
        self.fns[i].optimized.as_ref().is_some_and(|o| o.own == uses[i].unwrap_or_default() && o.used.iter().all(|(s, v)| self.version(*s) == *v)
            && o.sizes.iter().all(|(s, n, once)| self.once(*s, uses) == *once && known.size(*s) == *n) && o.lent.iter().all(|l| known.lent(l.sym) == *l))
    }

    /// Put functions on the list, if they have no release code that is up to date, or what that calls.
    fn need(&self, t: &mut Todo, mut work: Vec<usize>, uses: &[Option<Use>], known: &dyn Known) {
        while let Some(i) = work.pop() {
            if std::mem::replace(&mut t.seen[i], true) { continue }
            if self.current(i, uses, known) { work.extend(self.fns[i].optimized.iter().flat_map(|o| self.callees_of(o))); continue }
            match t.early.remove(&i) {
                Some(Early::Done(o)) => { work.extend(o.iter().flat_map(|o| self.callees_of(o))); t.done.push((i, o)) }
                Some(Early::Running) => t.open += 1,
                None => { t.open += 1; t.list.push((self.fns[i].ir.as_deref().map_or(0, |ir| ir.insts.len()), i)) }
            }
        }
    }

    /// Every error in the current source, in file order, with positions in the file.
    pub fn diags(&self) -> Vec<Diag> {
        let mut ds = self.expanded_diags();
        if let Some(map) = &self.newest { map.report(&mut ds) }
        ds
    }
    fn expanded_diags(&self) -> Vec<Diag> {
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
        if self.items.iter().any(|i| i.testing) { self.not_for_all(&mut out); }
        // An item without errors of its own can fail because of another's.
        if out.is_empty() && let Some((item, mut d)) = self.items.iter().zip(&self.fns).filter(|(_, f)| !f.done).find_map(|(i, f)| Some((i, self.stages.left(f.sym, &self.sigs)?))) {
            (d.start, d.end) = (item.start + d.start, if d.end == 0 { item.end } else { item.start + d.end });
            return vec![d];
        }
        if out.is_empty() && let Some((item, _)) = self.items.iter().zip(&self.fns).find(|(_, f)| !f.done) { return internal(&format!("`{}` failed without an error{}", item.name, self.stages.lost(&self.sigs).map_or(String::new(), |w| format!(": {w}")))); }
        if out.is_empty() && let Some(f) = self.fns[self.items.len()..].iter().find(|f| !f.done) {
            if let Some(why) = self.stages.lost(&self.sigs) { return internal(&why) }
            let (name, mut d) = self.stages.unmade(f.sym, &self.sigs);
            let mut at = self.items.iter().find(|i| Some(&*i.name) == name).map_or((0, 0), |i| (i.start, i.end));
            // For one of the library, the place in it says nothing: what counts is where the program calls it.
            if name.is_none() && d.end != 0 && let Some(called) = self.calls_it(f.sym) { (at, d.start, d.end) = (called, 0, 0) }
            (d.start, d.end, d.fix) = (at.0 + d.start, if d.end == 0 { at.1 } else { at.0 + d.end }, None);
            out.push(d);
        }
        if out.is_empty() && let Some((sym, mut d)) = self.stages.together(&|s| self.index.contains_key(&s)) {
            (d.start, d.end) = self.calls_it(sym).unwrap_or_default();
            out.push(d);
        }
        out.sort_by_key(|d| (d.start, d.end));
        out
    }

    /// Where the program calls a function that is not its own: its name there, else the item that needs it.
    fn calls_it(&self, sym: SymId) -> Option<(u32, u32)> {
        let (mut all, mut i) = (vec![sym], 0);
        while i < all.len() {
            let needs = |f: &&FnState| f.callees.iter().chain(&f.uses).any(|s| *s == all[i]);
            let found: Vec<SymId> = self.fns.iter().filter(needs).map(|f| self.stages.origin(f.sym, &self.sigs).unwrap_or(f.sym)).collect();
            if let Some(item) = found.iter().find_map(|s| self.items.get(*self.index.get(s)? as usize)) {
                let text = self.src.as_ref()?.text.get(item.start as usize..item.end as usize)?;
                let name = self.stages.label(all[i], &self.sigs);
                let word = |i: &usize| !text[..*i].ends_with(|c: char| c.is_alphanumeric() || c == '_') && !text[*i + name.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_');
                let at = text.match_indices(&*name).map(|m| m.0).find(word).filter(|_| !name.is_empty());
                return Some(at.map_or((item.start, item.end), |i| (item.start + i as u32, item.start + (i + name.len()) as u32)));
            }
            for s in found { if !all.contains(&s) { all.push(s) } }
            i += 1;
        }
        None
    }

    /// Items for tests are known only to tests.
    fn not_for_all(&self, out: &mut Vec<Diag>) {
        let src = self.src.as_ref().map_or("", |s| &*s.text);
        for (item, f) in self.items.iter().zip(&self.fns) {
            let used = f.callees.iter().chain(&f.uses).filter_map(|s| self.items.get(*self.index.get(s)? as usize));
            let text = &src[item.start as usize..item.end as usize];
            out.extend(used.filter_map(|u| u.tests_only(item, text)).next());
        }
    }

    /// Error for a program that cannot be run or built because it has no `main`.
    pub fn missing_main(&self) -> Option<Diag> {
        if self.broken.is_some() || self.main().is_some() { return None; }
        let (text, parts) = self.source();
        let end = text[parts.range(0, text)].trim_end().len() as u32;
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
    pub fn tests(&mut self, given: &Given) -> Vec<TestInfo> {
        self.spread_changes();
        // Files, variables, the clock and all else that is not in the source can have changed.
        if self.fns.iter().any(|f| f.passed.as_ref().is_some_and(|p| p.generation >= f.affected)) {
            let outside = |r: &pon_ir::Reloc| matches!(r.target, pon_ir::Target::Import(pon_ir::Import::C(c)) if !c.is_the_same_everywhere());
            let mut work: Vec<u32> = (0..self.fns.len() as u32).filter(|&i| { let f = &self.fns[i as usize]; f.code.iter().chain(f.optimized.iter().map(|o| &o.code)).any(|c| c.relocs.iter().any(outside)) }).collect();
            let (callers, mut seen) = (self.callers(), vec![false; self.fns.len()]);
            while let Some(i) = work.pop() {
                if std::mem::replace(&mut seen[i as usize], true) { continue }
                self.fns[i as usize].passed = None;
                work.extend(&callers[i as usize]);
            }
        }
        self.items.iter().zip(&self.fns).filter(|(i, _)| i.is_test)
            .map(|(i, f)| TestInfo { name: pon_front::item_path(&i.name), sym: f.sym, file: self.file(i), line: i.line, expects: i.expects.clone(), cached: f.passed.as_ref().is_some_and(|p| p.still(f.affected, &i.expects, given)) })
            .collect()
    }

    pub fn generation(&self) -> u64 { self.generation }

    /// The most recent source as it was written, also if it could not be scanned.
    pub fn source(&self) -> (&str, &Parts) {
        static ONE: Parts = Parts::ONE;
        self.written.as_ref().or(self.broken.as_ref().map(|b| &b.0)).or(self.src.as_ref()).map_or(("", &ONE), |s| (&s.text, &s.parts))
    }
    /// The names of its files.
    pub fn shown(&self) -> &Shown { &self.shown }
    /// The file that an item stands in.
    fn file(&self, i: &Item) -> u32 { self.src.as_ref().map_or(0, |s| s.parts.file(i.start) as u32) }

    /// Record that a test, as it was then, passed with the code of `generation`, which may be an old one.
    pub fn record_pass(&mut self, test: &TestInfo, generation: u64, given: &Given) {
        let Some(&i) = self.index.get(&test.sym) else { return };
        let f = &mut self.fns[i as usize];
        if f.passed.as_ref().is_some_and(|p| p.generation > generation) { return }
        f.passed = Some(Passed { generation, expects: test.expects.clone(), given: given.clone() }.into());
    }

    /// For each function those that refer to it.
    fn callers(&self) -> Vec<Vec<u32>> {
        let mut callers: Vec<Vec<u32>> = vec![vec![]; self.fns.len()];
        for (i, f) in self.fns.iter().enumerate() {
            for c in &f.callees { if let Some(&c) = self.index.get(c) { callers[c as usize].push(i as u32); } }
        }
        callers
    }

    /// Mark everything that can reach a function in `pending` as affected.
    ///
    /// Following today's calls is enough even after several updates: a caller
    /// whose own calls changed was compiled again, so it is in `pending` too.
    fn spread_changes(&mut self) {
        let mut work: Vec<u32> = self.pending.drain(..).filter_map(|s| self.index.get(&s).copied()).collect();
        if work.is_empty() { return; }
        let callers = self.callers();
        while let Some(i) = work.pop() {
            let f = &mut self.fns[i as usize];
            if f.affected == self.generation { continue; }
            f.affected = self.generation;
            work.extend(&callers[i as usize]);
        }
    }

    /// The file and the line where function `i` begins, from which its panics count. One of the library has no place in a file.
    fn place(&self, i: usize) -> (u32, u32) {
        let (item, above) = if i < self.items.len() { (Some(i), 0) } else {
            self.stages.origin_line(self.fns[i].sym, &self.sigs)
                .and_then(|(s, above)| self.index.get(&s).map(|&i| (Some(i as usize), above)))
                .unwrap_or((None, 0))
        };
        item.and_then(|i| self.items.get(i)).map_or((0, 1), |it| (self.file(it), it.line.saturating_sub(above)))
    }

    /// The compiled program as it is now, unaffected by later updates.
    /// Call only when there are no errors. For `release`, call `optimize` first;
    /// functions that `main` cannot reach then still have their quick code.
    pub fn snapshot(&self, release: bool) -> Snapshot {
        let code = |f: &FnState| match &f.optimized {
            Some(o) if release => o.code.clone(),
            _ => f.code.clone().unwrap_or_default(),
        };
        let funcs = self.fns.iter().enumerate().map(|(i, f)| (f.sym, self.place(i), code(f))).collect();
        let (mut ends, mut calls, mut lines) = (Vec::with_capacity(self.fns.len()), vec![], vec![]);
        let at = |c: SymId| self.index.get(&c).copied();
        for f in &self.fns {
            match &f.optimized {
                Some(o) if release => { calls.extend(called(&o.code).filter_map(at)); lines.push(located(&o.code).filter_map(at).collect()) }
                _ => { calls.extend(f.callees.iter().copied().filter_map(at)); if release { lines.push(vec![]) } }
            }
            ends.push(calls.len());
        }
        Snapshot { funcs, ends, calls, lines }
    }

    /// Call `f` with the reachable `Program` borrowed straight from `self.fns`,
    /// along with the index of each function, for `labels`.
    /// Avoids cloning `Arc<CompiledFn>`s and `CompiledFn` bodies on `run` and `build`.
    pub fn with_program<R>(
        &self, main: SymId, release: bool, runtime: &[(Runtime, CompiledFn)],
        f: impl FnOnce(&Program, &[u32]) -> R,
    ) -> R {
        static EMPTY: CompiledFn = CompiledFn { callers: vec![], unwind: vec![], frames: vec![], code: Code::Arm64(vec![]), relocs: vec![], strs: vec![], tables: vec![] };
        let never = never(runtime);
        let mut seen = vec![false; self.fns.len()];
        let mut lines = vec![];
        let mut work = Vec::with_capacity(64);
        if let Some(&i) = self.index.get(&main) { work.push(i); }
        while let Some(i) = work.pop() {
            let i = i as usize;
            if std::mem::replace(&mut seen[i], true) { continue; }
            let mut add = |c: SymId| if let Some(&j) = self.index.get(&c) && !seen[j as usize] { work.push(j) };
            match &self.fns[i].optimized {
                Some(o) if release => { called(&o.code).for_each(&mut add); lines.extend(located(&o.code)) }
                _ => self.fns[i].callees.iter().copied().for_each(&mut add),
            }
        }
        // Functions that are inlined everywhere have no code, only a line.
        let mut inlined = vec![false; self.fns.len()];
        for s in lines { if let Some(&i) = self.index.get(&s) && !std::mem::replace(&mut seen[i as usize], true) { inlined[i as usize] = true } }
        let count = seen.iter().filter(|&&s| s).count();
        let mut funcs = Vec::with_capacity(count);
        let mut sym_nums = Vec::with_capacity(count);
        for (i, (st, &keep)) in self.fns.iter().zip(&seen).enumerate() {
            if !keep { continue; }
            let code: &CompiledFn = match &st.optimized {
                _ if inlined[i] => never,
                Some(o) if release => &o.code,
                _ => st.code.as_deref().unwrap_or(&EMPTY),
            };
            let (file, line) = self.place(i);
            funcs.push(ProgramFn { sym: st.sym, file, line, code });
            sym_nums.push(i as u32);
        }
        let prog = Program { files: self.shown.names.iter().map(|n| &**n).collect(), funcs, runtime, main };
        f(&prog, &sym_nums)
    }

    /// Names for the symbols of a program, from what `with_program` gives. They depend on the source alone.
    pub fn labels(&self, nums: &[u32]) -> Vec<String> { nums.iter().map(|&i| self.stages.label(self.fns[i as usize].sym, &self.sigs)).collect() }
}

/// Only functions have code.
type Compiled = Result<(Option<CompiledFn>, Lowered), Vec<Diag>>;

/// What `Sigs::set_marks` keeps of an item.
fn marks(i: &Item) -> (bool, bool, u16) { (i.is_test, i.testing, i.allows) }

/// `fns` are what was known of the items.
fn compile_all<S: Stages>(stages: &S, sigs: &S::Sigs, src: &str, items: &[Item], fns: &[FnState], redo: &[usize], compile_debug: bool) -> Vec<Compiled> {
    let one = |i: usize| {
        let item = &items[i];
        let low = stages.lower(&src[item.start as usize..item.end as usize], item, sigs)?;
        Ok(((compile_debug && item.is_fn() && !fns[i].has_code(&low.ir)).then(|| stages.compile(&low.ir)), low))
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
    // Small release builds have only a few dozen functions, often with
    // most of the work in the caller. Start it early and limit thread setup.
    let limit = if big_threshold == 0 { 4 } else { count };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(count).min(limit);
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
    if let Some(p) = run_threads(threads, &work) {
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

/// Do `work` on so many threads, this one included. Gives what one of them panicked with.
fn run_threads(threads: usize, work: &(impl Fn() + Sync)) -> Option<Box<dyn std::any::Any + Send>> {
    std::thread::scope(|s| {
        let policy = pon_ir::Cleanup::current();
        let handles: Vec<_> = (1..threads)
            .filter_map(|_| std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, move || { policy.select(); work() }).ok()).collect();
        work();
        // Join each thread by hand: the scope alone does not wait for the
        // threads to be fully gone, and we are about to fork.
        let mut panic_payload = None;
        for h in handles {
            if let Err(p) = h.join() && panic_payload.is_none() { panic_payload = Some(p); }
        }
        panic_payload
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestInfo { pub name: String, pub sym: SymId, pub file: u32, pub line: u32, pub expects: Expects, pub cached: bool }

pub struct Snapshot {
    /// Name, place and code of every item, in file order, and then of the provided
    /// functions. What is not a function has no code, and nothing calls it.
    funcs: Vec<(SymId, (u32, u32), Arc<CompiledFn>)>,
    /// `calls[ends[i-1]..ends[i]]` are the functions `i` calls.
    ends: Vec<usize>,
    calls: Vec<u32>,
    /// Those of which release code of `i` needs only the line, as they stand in it.
    lines: Vec<Vec<u32>>,
}
impl Snapshot {
    /// Lay out only what `main` can reach.
    pub fn program<'a>(&'a self, main: SymId, files: &'a [String], runtime: &'a [(Runtime, CompiledFn)]) -> Program<'a> {
        let mut seen = vec![false; self.funcs.len()];
        let mut work: Vec<u32> = self.funcs.iter().position(|f| f.0 == main).map(|i| i as u32).into_iter().collect();
        while let Some(i) = work.pop() {
            let i = i as usize;
            if std::mem::replace(&mut seen[i], true) { continue; }
            let from = if i == 0 { 0 } else { self.ends[i - 1] };
            work.extend(&self.calls[from..self.ends[i]]);
        }
        let mut inlined = vec![false; seen.len()];
        for (lines, _) in self.lines.iter().zip(&seen).filter(|(_, s)| **s) { for &i in lines { inlined[i as usize] = !seen[i as usize] } }
        let funcs = self.funcs.iter().zip(seen.iter().zip(&inlined)).filter(|(_, (s, i))| **s || **i)
            .map(|((sym, (file, line), code), (_, i))| ProgramFn { sym: *sym, file: *file, line: *line, code: if *i { never(runtime) } else { code } }).collect();
        Program { files: files.iter().map(|n| &**n).collect(), funcs, runtime, main }
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
