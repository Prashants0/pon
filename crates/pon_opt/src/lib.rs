//! `IrFn` to optimized SSA. See "Optimizer" in docs/DESIGN.md.
//!
//! Properties of the result that `pon_emit` can use, beyond `pon_ssa::verify`:
//! - Constants are in the entry block, once each, however far away they are
//!   used. They are meant to be folded into instructions or made again.
//! - A constant operand is on the right, except of Sub, Div, Rem and shifts.
//!   `x - 5` is a Sub, never an Add of -5 (but F64 is left as it is written).
//! - Comparisons of two variables are Eq, Ne, Lt or Le; with a constant they
//!   are Eq, Ne, Lt or Ge, or for F64 any of the six.
//! - Loops are in one piece, and blocks that only lead to a panic come last.
//! - Values are numbered in the order they appear.
use pon_ir::{IrFn, Platform, SymId};
use pon_ssa::Func;

mod among;
mod build;
mod bytes;
mod carry;
mod cfg;
mod clean;
mod hoist;
mod group;
mod inline;
mod known;
mod lend;
mod lookup;
mod lower;
mod mem;
mod pairs;
mod peel;
mod print;
mod promote;
mod select;
mod settle;
mod sums;
mod thread;
mod walk;
pub use known::{Facts, Known, Size, facts, lent, size};
pub use mem::Lent;
pub use print::print;

/// Bits of `Options::passes`. SSA construction and the final block order are always on.
pub mod pass {
    /// Replace calls of small functions by their bodies.
    pub const INLINE: u32 = 1;
    /// Test a loop's condition at its end.
    pub const ROTATE: u32 = 2;
    /// Folding, value numbering and facts from branches.
    pub const SIMPLIFY: u32 = 4;
    /// Integer ranges, which remove checks. Part of SIMPLIFY.
    pub const RANGES: u32 = 8;
    /// Dead code and control flow.
    pub const CLEAN: u32 = 16;
    /// Small branches to selects.
    pub const SELECT: u32 = 32;
    /// Move computations out of loops.
    pub const HOIST: u32 = 64;
    /// Division and remainder by constants.
    pub const DIVISION: u32 = 128;
    /// Multiplication by constants near a power of two.
    pub const STRENGTH: u32 = 256;
    /// Tail recursion to loops.
    pub const TAIL: u32 = 512;
    /// Slots to SSA values.
    pub const PROMOTE: u32 = 1024;
    /// Reuse of what was read from memory or written to it, and removal of
    /// writes that others cover. Part of SIMPLIFY and CLEAN.
    pub const MEMORY: u32 = 2048;
    /// Places in memory that a loop works on to SSA values. Needs PROMOTE.
    pub const CARRY: u32 = 4096;
    /// Make the first turn of a loop before it, where that saves checks and
    /// reads in the turns that follow. Needs HOIST, SIMPLIFY, CLEAN and MEMORY.
    pub const PEEL: u32 = 8192;
    /// Lead ways that decide a branch around it.
    pub const THREAD: u32 = 16384;
    /// Vector groups, and unrolling with ordered additions.
    pub const GROUP: u32 = 32768;
    /// Put results together where they go.
    pub const SETTLE: u32 = 65536;
    /// Copy short counted loops before folding their tests and loads.
    pub const UNROLL: u32 = 131072;
    /// Read and write the bytes of a number at once.
    pub const BYTES: u32 = 262144;
    /// Combine two values as soon as both are there.
    pub const SOON: u32 = 524288;
    /// Fewer tests for a number that is to be one of several.
    pub const AMONG: u32 = 1048576;
    /// Read memory only behind the branch that asks for what is there.
    pub const LATE: u32 = 2097152;
    /// The same operation on several floating-point numbers at once, also for as long as a loop runs.
    pub const PAIRS: u32 = 4194304;
    /// Constants that a number decides between, from a table.
    pub const LOOKUP: u32 = 8388608;
    pub const ALL: [(u32, &str); 24] = [
        (INLINE, "inline"), (ROTATE, "rotate"), (SIMPLIFY, "simplify"), (RANGES, "ranges"), (CLEAN, "clean"),
        (SELECT, "select"), (HOIST, "hoist"), (DIVISION, "division"), (STRENGTH, "strength"), (TAIL, "tail"),
        (PROMOTE, "promote"), (MEMORY, "memory"), (CARRY, "carry"), (PEEL, "peel"),
        (THREAD, "thread"), (GROUP, "group"), (SETTLE, "settle"), (UNROLL, "unroll"), (BYTES, "bytes"), (SOON, "soon"), (AMONG, "among"), (LATE, "late"), (PAIRS, "pairs"),
        (LOOKUP, "lookup"),
    ];
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Options {
    /// true: panic on overflow, as rustc debug builds do. false: wrap, as `rustc -O` does.
    pub overflow_checks: bool,
    /// Bit set of enabled passes, for finding faults and measuring each pass.
    pub passes: u32,
}
impl Options {
    /// Whether tail recursion becomes a loop, and with overflow checks or not.
    pub fn tail(self) -> Option<bool> { (self.passes & pass::TAIL != 0).then_some(self.overflow_checks) }
}
impl Default for Options { fn default() -> Self { Options { overflow_checks: true, passes: u32::MAX } } }

fn hoist_budget(platform: Platform) -> ([u32; 2], [u32; 2]) {
    match platform {
        Platform::MacArm64 | Platform::LinuxArm64 => ([20, 20], [8, 8]),
        // Pon's own convention on Windows is that of the others.
        Platform::MacX64 | Platform::LinuxX64 | Platform::WinX64 => ([10, 14], [4, 0]),
    }
}

pub struct Optimized {
    pub func: Func,
    /// Every function whose body was looked at, whether or not it was inlined.
    /// The result must be redone when any of these bodies changes.
    pub consulted: Vec<SymId>,
    /// What was asked about functions that are called. The same holds when one of these answers changes.
    pub sizes: Vec<(SymId, Size)>,
    pub lent: Vec<Lent>,
}

/// Pure, deterministic and thread-safe. `body` gives the IR of other functions.
pub fn optimize<'a>(f: &'a IrFn, body: &dyn Fn(SymId) -> Option<&'a IrFn>, o: Options) -> Optimized {
    optimize_traced(f, body, o, &mut |_, _| {})
}

/// What all calls in a program say about a function. Only the inliner decides with it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Use {
    /// There is only one call of it.
    pub once: bool,
    /// How deep in loops it is called, counting those of the functions around it, up to `HOT`.
    pub heat: u8,
    /// It may be called again before it returns.
    pub recursive: bool,
}
/// Calls so deep in loops are worth more code.
pub const HOT: u8 = 2;

/// The same with what is known about the program. The result must be redone when `uses` changes for
/// `f`, or `once` for one of `consulted`. Without it, every function is taken for one that runs often
/// and has more calls, and recursion is looked for.
pub fn optimize_in_program<'a>(f: &'a IrFn, body: &dyn Fn(SymId) -> Option<&'a IrFn>, uses: &dyn Fn(SymId) -> Use, o: Options) -> Optimized {
    run(f, body, Some(uses), None, o, Platform::MacArm64, &mut |_, _| {})
}
/// Like `optimize_in_program`, tuned for `platform`'s register file.
pub fn optimize_in_program_for<'a>(
    f: &'a IrFn, body: &dyn Fn(SymId) -> Option<&'a IrFn>, uses: &dyn Fn(SymId) -> Use, o: Options, platform: Platform,
) -> Optimized {
    run(f, body, Some(uses), None, o, platform, &mut |_, _| {})
}
/// The same where the answers are kept for the whole program, with those of `size` for the `tail` of these options. The bodies
/// behind them are not among those `consulted`: these are only the ones that were inlined.
pub fn optimize_with<'a>(
    f: &'a IrFn, body: &dyn Fn(SymId) -> Option<&'a IrFn>, uses: &dyn Fn(SymId) -> Use, known: &dyn Known, o: Options, platform: Platform,
) -> Optimized {
    run(f, body, Some(uses), Some(known), o, platform, &mut |_, _| {})
}
/// Functions with more instructions are never inlined.
pub const MAX_INLINED: usize = inline::MAX_INSTS;

/// Rounds of `thread`. Tests of a number by halves go through 256 in 8.
pub(crate) fn off(bit: u32) -> bool { static OFF: std::sync::OnceLock<u32> = std::sync::OnceLock::new(); OFF.get_or_init(|| std::env::var("PON_OFF").ok().and_then(|x| x.parse().ok()).unwrap_or(0)) & bit != 0 }
const MAX_THREAD: usize = 8;
/// Rounds that look at the branches behind.
const MAX_FAR: usize = 2;
/// Functions with more nodes than this are only simplified and cleaned.
const LARGE: usize = 100_000;

/// The function after one more walk, and the smallest and largest number that the walk takes each value for.
/// For tests, which run it and look at every value.
#[doc(hidden)]
pub fn claims(f: &Func) -> (Func, Vec<(i128, i128)>) {
    let mut f = f.clone();
    let ranges = walk::walk(&mut f, &[], true, false);
    (f, ranges.iter().map(|r| (r.lo, r.hi)).collect())
}

/// Like `optimize`, and shows the function after each pass.
pub fn optimize_traced<'a>(
    f: &'a IrFn, body: &dyn Fn(SymId) -> Option<&'a IrFn>, o: Options, trace: &mut dyn FnMut(&'static str, &Func),
) -> Optimized {
    run(f, body, None, None, o, Platform::MacArm64, trace)
}

fn run<'a>(
    f: &'a IrFn, body: &dyn Fn(SymId) -> Option<&'a IrFn>, uses: Option<&dyn Fn(SymId) -> Use>, known: Option<&dyn Known>, o: Options, platform: Platform, trace: &mut dyn FnMut(&'static str, &Func),
) -> Optimized {
    let mut passes = o.passes;
    let (mut func, consulted, sizes, lent, begins) = build::build(f, body, uses, known, o.overflow_checks, passes & pass::INLINE != 0, passes & pass::ROTATE != 0, passes & pass::TAIL != 0);
    trace("build", &func);
    if func.nodes.len() > LARGE { passes &= pass::SIMPLIFY | pass::RANGES | pass::CLEAN }
    let on = |p: u32| passes & p != 0;
    if on(pass::PROMOTE) && lend::lend(&mut func, &lent) { trace("lend", &func) }
    let mut ranges = vec![];
    let simplify = |func: &mut Func, ranges: &mut Vec<walk::Range>, trace: &mut dyn FnMut(&'static str, &Func)| {
        if on(pass::SIMPLIFY) { *ranges = walk::walk(func, &lent, on(pass::RANGES), on(pass::MEMORY)); trace("simplify", func) }
        if on(pass::CLEAN) { if on(pass::MEMORY) { clean::overwritten(func, &lent) } clean::dead(func); clean::control(func); trace("clean", func) }
    };
    // Folding can make offsets constant, and removing code can remove the use
    // that kept a slot in memory, so there is a second chance. `carry` makes
    // new slots for it.
    for round in 0..2 {
        // Not in the first: a slot is free sooner once reads of it are replaced by what was written, and
        // once it is known that what was moved out of it needs no drop.
        let settled = round > 0 && on(pass::SETTLE) && settle::settle(&mut func, &lent);
        if settled { trace("settle", &func) }
        // Once they are values, the slots are gone.
        if on(pass::PROMOTE) && promote::promote(&mut func, if round == 0 { &begins } else { &[] }) { trace("promote", &func) } else if round > 0 && !settled { break }
        simplify(&mut func, &mut ranges, trace);
        // Each round can decide the next branch of a `match`.
        for _ in 0..MAX_THREAD {
            if !on(pass::THREAD) || !thread::thread(&mut func, false) { break }
            trace("thread", &func);
            simplify(&mut func, &mut ranges, trace);
        }
        if round == 0 && on(pass::UNROLL) && !o.overflow_checks && on(pass::SIMPLIFY) && on(pass::CLEAN) {
            let mut left = peel::UNROLL_BUDGET;
            for _ in 0..peel::UNROLL_ROUNDS {
                if !peel::unroll(&mut func, &mut left) { break }
                trace("unroll", &func);
                simplify(&mut func, &mut ranges, trace);
                if on(pass::PROMOTE) && promote::promote(&mut func, &[]) {
                    trace("promote", &func);
                    simplify(&mut func, &mut ranges, trace);
                }
            }
        }
        if round == 0 && on(pass::BYTES) && !o.overflow_checks && bytes::bytes(&mut func) {
            trace("bytes", &func);
            simplify(&mut func, &mut ranges, trace);
        }
        if round == 0 && on(pass::CARRY) && on(pass::PROMOTE) && carry::carry(&mut func, &lent, &ranges) { trace("carry", &func) }
    }
    for _ in 0..MAX_FAR {
        if off(1) || !on(pass::THREAD) || !thread::thread(&mut func, true) { break }
        trace("far", &func);
        simplify(&mut func, &mut ranges, trace);
    }
    clean::unmark(&mut func);
    if on(pass::LATE) && clean::late(&mut func) { trace("late", &func) }
    if on(pass::LOOKUP) && lookup::lookup(&mut func, &ranges) { trace("lookup", &func) }
    if on(pass::SELECT) && select::select(&mut func, &lent, &ranges) { trace("select", &func) }
    // On ARM64 one instruction adds a test to the one before it.
    let x64 = !matches!(platform, Platform::MacArm64 | Platform::LinuxArm64);
    // Fewer tests can be few enough to do them all.
    for _ in 0..3 {
        if !on(pass::AMONG) || !among::among(&mut func, x64) { break }
        trace("among", &func);
        if !on(pass::SELECT) || !select::select(&mut func, &lent, &ranges) { break }
        trace("select", &func);
    }
    // Reuse the graph for final block ordering until a pass changes edges.
    let mut layout = None;
    let mut again = vec![];
    let (hoist_room, hoist_calls) = hoist_budget(platform);
    if on(pass::HOIST) && hoist::hoist(&mut func, &lent, &ranges, &mut again, &mut layout, hoist_room, hoist_calls) { trace("hoist", &func) }
    if on(pass::PEEL) && on(pass::SIMPLIFY) && on(pass::CLEAN) && on(pass::MEMORY) && peel::peel(&mut func, &again) {
        layout = None;
        trace("peel", &func);
        simplify(&mut func, &mut ranges, trace);
        // Addresses found in the first turn are now the same all through the loop.
        if on(pass::CARRY) && on(pass::PROMOTE) && carry::carry(&mut func, &lent, &ranges) {
            trace("carry", &func);
            if promote::promote(&mut func, &[]) { trace("promote", &func) }
            simplify(&mut func, &mut ranges, trace);
        }
        if hoist::hoist(&mut func, &lent, &ranges, &mut again, &mut layout, hoist_room, hoist_calls) { trace("hoist", &func) }
    }
    if (on(pass::DIVISION) || on(pass::STRENGTH)) && lower::lower(&mut func, &ranges, on(pass::DIVISION), on(pass::STRENGTH)) { trace("lower", &func) }
    if on(pass::GROUP) && !o.overflow_checks && group::rows(&mut func) { layout = None; trace("rows", &func) }
    if on(pass::THREAD) && thread::tails(&mut func) { layout = None; trace("tails", &func) }
    if on(pass::THREAD) && !o.overflow_checks && thread::states(&mut func) {
        layout = None;
        if !off(2) { clean::still(&mut func); }
        clean::dead(&mut func);
        trace("states", &func)
    }
    if on(pass::GROUP) && !o.overflow_checks && group::group(&mut func, x64) { layout = None; trace("group", &func) }
    if on(pass::PAIRS) && !o.overflow_checks && sums::sums(&mut func, &lent, x64, layout.is_some()) { layout = None; trace("sums", &func) }
    if on(pass::PAIRS) && !o.overflow_checks && pairs::pairs(&mut func, &lent, x64) { trace("pairs", &func) }
    if on(pass::SOON) && clean::soon(&mut func) { trace("soon", &func) }
    cfg::finish(&mut func, layout);
    trace("finish", &func);
    Optimized { func, consulted, sizes, lent }
}
