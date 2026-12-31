//! Functions that no item stands for: copies of generic ones for certain types, closures, and
//! what types bring along. And the part of the library that is generic code, `std.pon`.
use crate::check::Plan;
use crate::consts::Tree;
use crate::run::{Machine, Stop};
use crate::{Body, FnSig, Helper, Known, Item, Lowered, Sig, Sigs, Type, scan};
use crate::written::{ANON, FIRST, LINK, Lt, deeper};
use pon_ir::{Platform, SymId};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, MutexGuard, OnceLock, atomic::{AtomicU8, AtomicUsize, Ordering::Relaxed}};

/// Numbers from here on belong to the items of `std.pon`, and those from `MADE` on to functions
/// that are made when something needs them.
pub const STD: u32 = 1 << 30;
/// Optional `std::net` symbols, loaded lazily only when a program names `std::net`.
pub const NET: u32 = 1 << 27;
const _: () = assert!(NET & (crate::pre::REF_TAG | crate::pre::REF_MUT_TAG) == 0);
pub const MADE: u32 = 1 << 31;
pub const NOBODY: SymId = SymId(u32::MAX);
pub fn is_std(sym: SymId) -> bool { sym.0 & (STD | MADE) == STD }
pub fn is_net(sym: SymId) -> bool { sym.0 & (STD | NET | MADE) == (STD | NET) }
pub fn is_made(sym: SymId) -> bool { sym.0 >= MADE }

/// What a function is made from. The types in it are closed, and those of the library have `::`
/// before their name.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Made {
    /// The function `of`, with these for its type parameters.
    Copy { of: SymId, args: Vec<Type> },
    /// What a type brings along: a declared one with arguments, or a closure.
    Helper { of: Type, which: Helper },
    Closure(Closure),
}
/// Closures are equal if nothing about them differs that those who are given one can see, and
/// they are the same one by number in the same function. So an edit in the body of that function leaves
/// what was made for its closures as it is; only their own code is made again.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Closure {
    /// The function that it stands in, and which one of its closures it is.
    pub within: SymId,
    pub number: u32,
    pub params: Vec<Type>,
    pub ret: Type,
    /// The types of what it keeps.
    pub fields: Vec<Type>,
    pub kind: Calls,
    /// See `Lambda::fixed`.
    pub fixed: bool,
}
/// How often a closure can be called, and whether that changes what it keeps.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Calls { Shared, Changing, Once }

#[derive(Default)]
pub struct Table { list: Vec<Arc<Made>>, levels: Vec<[u32; 2]>, numbers: HashMap<Arc<Made>, u32>, code: HashMap<u32, Lowered>, plans: HashMap<SymId, Arc<Plan>>, hidden: HashMap<SymId, Arc<Vec<Type>>>, fits: HashMap<SymId, bool>, values: HashMap<SymId, Arc<Worth>>, cells: HashMap<SymId, bool>, /** Constants that `beyond` found no value for. */ hopeless: HashSet<SymId>, lost: Option<String>, left: HashMap<SymId, (u32, u32)> }
/// The value of a constant that had to be run for, and what that depends on.
pub struct Worth { pub is: Arc<Tree>, pub uses: Vec<SymId> }
thread_local! { static FAILED: std::cell::RefCell<Vec<(SymId, bool)>> = const { std::cell::RefCell::new(vec![]) }; static BUSY: std::cell::RefCell<Vec<SymId>> = const { std::cell::RefCell::new(vec![]) }; static CYCLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Those of which `shows_cell` is asked.
    static CELLS: std::cell::RefCell<Vec<SymId>> = const { std::cell::RefCell::new(vec![]) };
    /// The last copy that could not be made, and why.
    static UNMADE: std::cell::RefCell<Option<(SymId, &'static str, String)>> = const { std::cell::RefCell::new(None) };
    /// Why there is no value for one that others need, where it does not say that itself: they only see that something is wrong.
    static WHY: std::cell::RefCell<Option<Stop>> = const { std::cell::RefCell::new(None) };
    /// Is this the thread of `beyond`? The constant that it must find first is in there then, if there is one.
    static AHEAD: std::cell::Cell<Option<Option<SymId>>> = const { std::cell::Cell::new(None) }; }
#[cold]
pub(crate) fn not_made(sym: SymId, why: &pon_ir::Diag) { UNMADE.set(Some((sym, why.code, why.message.clone()))) }
pub(crate) fn why_unmade(sym: SymId) -> Option<(&'static str, String)> { UNMADE.take().filter(|u| u.0 == sym).map(|u| (u.1, u.2)) }
/// How many values may need each other in a row.
const MOST_VALUES: usize = 64;
/// How much a thread of `beyond` has.
const STACK: usize = 8 << 20;
/// From so many on, `beyond` finds the value of a constant.
pub(crate) const MANY_VALUES: usize = 32;
/// Is there no room to look at one more, from inside of those that are busy? They may take three fifths of the stack that
/// this thread has. One alone needs far less than the rest, however deep its text is nested.
pub(crate) fn is_full() -> bool { has_less(4) }
/// Are fewer tenths of the stack of this thread left?
fn has_less(tenths: usize) -> bool {
    thread_local! { static ALL: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) }; }
    let mark = 0u8;
    let here = &raw const mark as usize;
    if ALL.get().1 == 0 { ALL.set(stack().unwrap_or((here.saturating_sub(1 << 20), 1 << 20))) }
    let (low, size) = ALL.get();
    here < low + size / 10 * tenths
}
/// Where the stack of this thread ends, and its size.
#[cfg(target_os = "macos")]
fn stack() -> Option<(usize, usize)> {
    unsafe extern "C" {
        fn pthread_self() -> usize;
        fn pthread_get_stackaddr_np(thread: usize) -> usize;
        fn pthread_get_stacksize_np(thread: usize) -> usize;
    }
    // SAFETY: these only read what is known of the running thread. The address is that of the upper end.
    let (top, size) = unsafe { (pthread_get_stackaddr_np(pthread_self()), pthread_get_stacksize_np(pthread_self())) };
    Some((top.checked_sub(size)?, size))
}
#[cfg(target_os = "linux")]
fn stack() -> Option<(usize, usize)> {
    unsafe extern "C" {
        fn pthread_self() -> usize;
        fn pthread_getattr_np(thread: usize, attr: *mut [u64; 16]) -> i32;
        fn pthread_attr_getstack(attr: *const [u64; 16], low: *mut usize, size: *mut usize) -> i32;
        fn pthread_attr_destroy(attr: *mut [u64; 16]) -> i32;
    }
    // `pthread_attr_t` has 56 or 64 bytes.
    let (mut attr, mut low, mut size) = ([0; 16], 0, 0);
    // SAFETY: all of these are places of this function, and `attr` is only read and given back after it was filled.
    let fine = unsafe { pthread_getattr_np(pthread_self(), &mut attr) == 0 && { let fine = pthread_attr_getstack(&attr, &mut low, &mut size) == 0; pthread_attr_destroy(&mut attr); fine } };
    fine.then_some((low, size))
}
#[cfg(windows)]
fn stack() -> Option<(usize, usize)> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
    }
    let (mut low, mut high) = (0, 0);
    // SAFETY: both are places of this function.
    unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
    Some((low, high.checked_sub(low)?))
}
/// Was the last answer of `revealed` None because a function hides something that depends on itself?
pub(crate) fn was_cycle() -> bool { CYCLE.get() }

impl Table {
    fn forget(&mut self) { self.plans.clear(); self.hidden.clear(); self.fits.clear(); self.values.clear(); self.cells.clear(); self.hopeless.clear(); self.lost = None }
    /// How many types stand in each other in those that this is made for, and how many closures. In a closure stand those
    /// that it keeps and those of the function around it.
    fn levels_of(&self, m: &Made) -> [u32; 2] {
        let closures = |sym: SymId| self.levels.get(sym.0.wrapping_sub(MADE) as usize).map_or(0, |n| n[1]);
        let most = |all: &[Type]| all.iter().fold([0; 2], |n, t| deeper(n, t.levels(&closures)));
        match m {
            Made::Copy { args, .. } => most(args),
            Made::Helper { of, .. } => most(std::slice::from_ref(of)),
            Made::Closure(c) => [1 + closures(c.within).max(most(&c.fields)[1]).max(most(&c.params)[1]).max(most(std::slice::from_ref(&c.ret))[1]); 2],
        }
    }
}

impl Sigs {
    fn table(&self) -> MutexGuard<'_, Table> { self.made.lock().unwrap_or_else(|e| e.into_inner()) }
    /// Transfer the private symbol table of a library copy after preparation.
    /// Hidden types and closures would also need their own side tables.
    pub(crate) fn into_copy_symbols(self) -> Option<Vec<Arc<Made>>> {
        let t = self.made.into_inner().ok()?;
        if !t.hidden.is_empty() || !t.code.is_empty() || t.lost.is_some() || !t.left.is_empty()
            || !t.values.is_empty() || !t.hopeless.is_empty() { return None }
        Some(t.list)
    }
    /// The number of a function that is made from this.
    pub(crate) fn make(&self, from: Made) -> SymId { self.make_deep(from).0 }
    /// The same, and how many types stand in each other in those that this is made for.
    pub(crate) fn make_deep(&self, from: Made) -> (SymId, u32) {
        let mut t = self.table();
        if let Some(i) = t.numbers.get(&from) { return (SymId(MADE | i), t.levels[*i as usize][0]) }
        let (levels, from, i) = (t.levels_of(&from), Arc::new(from), t.list.len() as u32);
        t.levels.push(levels);
        t.list.push(from.clone());
        t.numbers.insert(from, i);
        (SymId(MADE | i), levels[0])
    }
    pub(crate) fn made_from(&self, sym: SymId) -> Option<Arc<Made>> {
        if !is_made(sym) { return None }
        self.table().list.get((sym.0 - MADE) as usize).cloned()
    }
    /// The compiler itself is at fault: some function cannot be made because of this.
    #[cold]
    pub(crate) fn lose(&self, why: String) { self.table().lost.get_or_insert(why); }
    /// Something is wrong at `at` in this item, which another report should say.
    pub(crate) fn leave(&self, sym: SymId, at: (u32, u32)) { self.table().left.insert(sym, at); }
    /// What to say of an item with something wrong in it if nothing was reported anywhere.
    pub fn left(&self, sym: SymId) -> Option<pon_ir::Diag> {
        let at = *self.table().left.get(&sym)?;
        Some(crate::diag("unsupported", at.0, at.1, "the types here are too involved to see what they ask of their lifetimes; write them out, or leave a bound out that is not needed".into()))
    }
    /// Why a function of a program without errors could not be made, if that is a fault of the compiler.
    pub fn lost(&self) -> Option<String> { self.table().lost.clone() }
    /// The code of a closure, which is made together with the function around it.
    pub(crate) fn keep_code(&self, sym: SymId, code: Lowered) { self.table().code.insert(sym.0, code); }
    pub(crate) fn has_code(&self, sym: SymId) -> bool { self.table().code.contains_key(&sym.0) }
    pub(crate) fn code_of(&self, sym: SymId) -> Option<Lowered> { self.table().code.get(&sym.0).cloned() }
    /// What checking a generic function has found out.
    pub(crate) fn keep_plan(&self, of: SymId, plan: Plan) { self.table().plans.insert(of, Arc::new(plan)); }
    pub(crate) fn forget_plans(&mut self) { self.made.get_mut().unwrap_or_else(|e| e.into_inner()).forget() }
    /// What the result of `of`, with these for its type parameters, hides. None if that is wrong or depends on itself.
    pub(crate) fn revealed(&self, of: SymId, args: Vec<Type>) -> Option<Arc<Vec<Type>>> {
        let sym = self.make(Made::Copy { of, args: args.clone() });
        if let Some(h) = self.table().hidden.get(&sym) { return Some(h.clone()) }
        if BUSY.with_borrow(|b| { if b.is_empty() { CYCLE.set(false); FAILED.take(); } b.contains(&sym) }) { CYCLE.set(true); return None }
        // Whoever asks for something that is wrong may do so more than once, and so may those who ask for that.
        if let Some(cycle) = FAILED.with_borrow(|f| f.iter().find(|f| f.0 == sym).map(|f| f.1)) { if cycle { CYCLE.set(true) } return None }
        // One that needs ever larger types has no end either.
        if is_full() || BUSY.with_borrow(|b| b.len() > crate::MAX_LEVELS as usize) { CYCLE.set(true); return None }
        struct Checking;
        impl Drop for Checking {
            fn drop(&mut self) {
                BUSY.with_borrow_mut(|b| { b.pop(); });
                if std::thread::panicking() { CYCLE.set(false) }
            }
        }
        BUSY.with_borrow_mut(|b| b.push(sym));
        let _checking = Checking;
        // Whoever asks why must not hear of another one.
        why_unmade(sym);
        let found = crate::copy(sym, of, &args, self).and_then(|_| self.table().hidden.get(&sym).cloned());
        if found.is_none() { FAILED.with_borrow_mut(|f| f.push((sym, CYCLE.get()))) }
        found
    }
    /// The value of the constant `of`, which `find` finds if nobody has asked before.
    /// `NOBODY` is a value without a name, such as the length of an array.
    pub(crate) fn worth(&self, of: SymId, find: impl FnOnce(&mut Machine) -> Result<Arc<Tree>, Stop>) -> Result<Arc<Worth>, Stop> {
        if BUSY.with_borrow(Vec::is_empty) { WHY.take(); }
        let stop = |why: Stop| { WHY.set(Some(why.clone())); Err(why) };
        if let Some(w) = self.known_worth(of) { return Ok(w) }
        if of != NOBODY && BUSY.with_borrow(|b| b.contains(&of)) { return stop(Stop::Cycle) }
        if of != NOBODY && (has_less(7) || BUSY.with_borrow(|b| b.len() >= MANY_VALUES)) {
            match self.beyond(of) { Some(true) => if let Some(w) = self.known_worth(of) { return Ok(w) }, Some(false) => {} None => return Err(Stop::Blocked) }
        }
        if is_full() || BUSY.with_borrow(|b| b.len() >= MOST_VALUES) { return stop(Stop::Cannot("it is built from too many levels of other declarations".into())) }
        BUSY.with_borrow_mut(|b| b.push(of));
        let mut m = Machine::new(self);
        let (mut is, missed) = crate::types::missed_in(|| find(&mut m));
        BUSY.with_borrow_mut(|b| b.pop());
        // What was missed is asked again, and then says itself what is wrong.
        if missed && is.is_err() { WHY.take(); return Err(Stop::Blocked) }
        match &is {
            Err(Stop::Blocked) => if let Some(why) = WHY.with_borrow(Clone::clone) { is = Err(why) },
            // Nobody else looks at it with these types.
            Err(why) if is_made(of) => WHY.set(Some(why.clone())),
            _ => {}
        }
        m.uses.sort_unstable_by_key(|s| s.0);
        m.uses.dedup();
        let w = Arc::new(Worth { is: is?, uses: m.uses });
        if of != NOBODY && !missed { self.table().values.insert(of, w.clone()); }
        Ok(w)
    }
    /// Many constants already wait for the value of this one, so find it on a stack of its own, and keep it. For those that
    /// it needs in turn, there is no other stack: the first of them that is as far away is found before this one. So there
    /// may be any number of them in a row, in whatever order they stand. False if there is no value, or a loop. None if it
    /// has to wait, so that everything around it must end without one.
    #[cold]
    pub(crate) fn beyond(&self, of: SymId) -> Option<bool> {
        if self.known_worth(of).is_some() { return Some(true) }
        if self.table().hopeless.contains(&of) { return Some(false) }
        if let Some(first) = AHEAD.get() { AHEAD.set(Some(first.or(Some(of)))); return None }
        let all = || {
            let mut todo = vec![of];
            while let Some(&sym) = todo.last() {
                let (of, args) = match self.made_from(sym).as_deref() { Some(Made::Copy { of, args }) => (*of, args.clone()), _ => (sym, vec![]) };
                // One that was missed is not kept, and not without hope either.
                crate::types::as_needed(|| {
                    AHEAD.set(Some(None));
                    // What had to wait before may work now.
                    FAILED.take();
                    let mut tt = crate::types::Types::new(self);
                    tt.tests = self.sees_tests(of);
                    let env: Vec<_> = args.iter().map(|t| tt.known(t)).collect();
                    // One of a trait or `impl` is like a function.
                    let _ = if let Some(Sig::Const(_)) = self.signature(of) { tt.constant(of) } else { tt.value_of(of, &env) };
                });
                if self.known_worth(sym).is_some() { todo.pop(); continue }
                match AHEAD.get().flatten() { Some(next) if !todo.contains(&next) => todo.push(next), _ => break }
            }
            self.table().hopeless.extend(&todo);
            todo.is_empty()
        };
        Some(std::thread::scope(|s| std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, all).is_ok_and(|t| t.join().unwrap_or(false))))
    }
    pub(crate) fn keep_worth(&self, of: SymId, worth: Worth) { self.table().values.insert(of, Arc::new(worth)); }
    pub(crate) fn known_worth(&self, of: SymId) -> Option<Arc<Worth>> { self.table().values.get(&of).cloned() }
    /// Could there be a cell in the constant `of`, whose type allows one? For one of a trait, rustc looks only at the type,
    /// and for others at the expression that gives the value, which `consts::shows_cell` has done.
    pub(crate) fn shows_cell(&self, of: SymId) -> bool {
        let name = self.name(of);
        if name.starts_with('<') || matches!(self.look(crate::owner(name), is_std(of)), Some((_, Sig::Trait(_)))) { return true }
        let known = |s: &Self| s.table().cells.get(&of).copied();
        if let Some(is) = known(self) { return is }
        // It may stand for itself by way of others.
        if is_full() || CELLS.with_borrow(|b| b.contains(&of) || b.len() > 16) { return true }
        CELLS.with_borrow_mut(|b| b.push(of));
        match self.function(of).and_then(|f| f.fixed.as_ref()) {
            Some(f) if self.function(of).is_some_and(|f| f.body.is_none()) => { crate::of_text(of, &f.text, self); }
            _ => { self.plan(of); }
        }
        CELLS.with_borrow_mut(|b| b.pop());
        known(self).unwrap_or(true)
    }
    pub(crate) fn keep_cell(&self, of: SymId, shows: bool) { self.table().cells.insert(of, shows); }
    pub(crate) fn keep_hidden(&self, of: SymId, hidden: Vec<Type>) { self.table().hidden.insert(of, Arc::new(hidden)); }
    /// Is what an `impl` says as its trait wants it? Its own item reports what is not, and nothing else may rely on it.
    pub(crate) fn fits(&self, of: SymId) -> bool {
        if is_std(of) { return true }
        let known = self.table().fits.get(&of).copied();
        known.unwrap_or_else(|| {
            let fits = crate::block::fits(of, self);
            self.keep_fits(of, fits);
            fits
        })
    }
    pub(crate) fn keep_fits(&self, of: SymId, fits: bool) { self.table().fits.insert(of, fits); }
    /// The plan of a function that may not be checked yet. None if there is something wrong with it.
    pub(crate) fn plan(&self, of: SymId) -> Option<Arc<Plan>> {
        if is_net(of) {
            let ns = &net_std().sigs;
            let known = ns.table().plans.get(&of).cloned();
            if known.is_some() { return known }
            let found = self.template(of)?;
            let plan = Arc::new(found.ok()?);
            ns.table().plans.insert(of, plan.clone());
            return Some(plan);
        }
        if is_std(of) && let Some(p) = crate::pre::get() {
            return p.plan((of.0 - STD) as usize);
        }
        // Those of the library are the same for all programs.
        let of_std = if is_std(of) { Some(std().sigs.table()) } else { None };
        let known = of_std.as_ref().map_or_else(|| self.table().plans.get(&of).cloned(), |t| t.plans.get(&of).cloned());
        drop(of_std);
        if known.is_some() { return known }
        let found = self.template(of)?;
        #[cfg(debug_assertions)]
        if let (true, Err(e)) = (is_std(of), &found) { panic!("std.pon: `{}`: {e:?}", self.name(of)) }
        let plan = Arc::new(found.ok()?);
        let at = if is_std(of) { &std().sigs } else { self };
        at.table().plans.insert(of, plan.clone());
        Some(plan)
    }
    #[cfg(test)]
    pub(crate) fn template_live(&self, of: SymId) -> Option<Result<Plan, Vec<pon_ir::Diag>>> { self.template(of) }
    pub(crate) fn template_sig(&self, of: SymId, sig: &Sig) -> Option<Result<Plan, Vec<pon_ir::Diag>>> { crate::types::as_needed(|| self.template_once(of, sig)) }
    fn template_once(&self, of: SymId, sig: &Sig) -> Option<Result<Plan, Vec<pon_ir::Diag>>> {
        let Sig::Fn(FnSig { body: Some(body), .. }) = sig else { return None };
        let name = if is_std(of) { format!("::{}", self.name(of)) } else { self.name(of).to_string() };
        let (p, start, _, line) = crate::begin(&body.text, &name, sig, self);
        if !matches!(start, Some(crate::item::Start::Fn | crate::item::Start::Const)) { return None }
        let mut tt = crate::types::Types::new(self);
        (tt.frame.std, tt.tests) = (is_std(of), self.sees_tests(of));
        let what = crate::Source { name: &name, line, col: body.col, is_test: false };
        Some(crate::function(p, tt, what, of, line - 1, crate::Mode::Template).map(|f| f.1))
    }
    /// Check a generic function. None if it is none.
    fn template(&self, of: SymId) -> Option<Result<Plan, Vec<pon_ir::Diag>>> {
        let sig = self.signature(of)?;
        self.template_sig(of, sig)
    }

    /// What a name in a declaration or body stands for. `std`: in the library's own.
    pub(crate) fn look(&self, name: &str, std: bool) -> Option<(SymId, &Sig)> {
        if let Some(n) = name.strip_prefix("::") { return std_item(n) }
        if std { return std_item(name) }
        let name = &*self.real(name, |_| {});
        if name.starts_with("std::") { return std_item(crate::names::find(name)?) }
        self.lookup(name).or_else(|| if crate::names::is_prelude(name) { std_item(name) } else { None })
    }
    #[inline]
    pub(crate) fn signature(&self, sym: SymId) -> Option<&Sig> {
        if is_net(sym) { return net_std().sigs.own(SymId(sym.0 - (STD | NET))) }
        if is_std(sym) {
            if let Some(p) = crate::pre::get() { return p.sig((sym.0 - STD) as usize) }
            return std().sigs.own(SymId(sym.0 - STD));
        }
        if sym.0 < crate::LIBRARY && !self.is_library() { return crate::library::signature(sym) }
        self.own(sym)
    }
    /// The declaration of a function, or of the one that it is a copy of.
    pub(crate) fn function(&self, sym: SymId) -> Option<&FnSig> {
        let sym = match self.made_from(sym).as_deref() { Some(Made::Copy { of, .. }) => *of, Some(_) => return None, None => sym };
        match self.signature(sym) { Some(Sig::Fn(f)) => Some(f), _ => None }
    }
}

/// The items of `std.pon`, and the traits in it that the compiler knows.
pub(crate) struct Std {
    pub(crate) sigs: Sigs,
    pub(crate) known: Vec<SymId>,
    pub(crate) calls: [SymId; 3],
    pub(crate) operators: Vec<SymId>,
    pub(crate) sized: SymId,
    pub(crate) box_sym: SymId,
    pub(crate) cell_sym: SymId,
    pub(crate) pointer_sym: SymId,
    impls: OnceLock<Impls>,
}
pub(crate) struct StdOrigin { pub(crate) file: &'static str, pub(crate) line: u32 }
pub(crate) fn build_std_from(files: &[(&'static str, &str)]) -> Result<(Std, Vec<StdOrigin>), Vec<String>> {
    let items = scan_files(files)?;
    let mut sigs = Sigs::for_library();
    let mut origins = vec![];
    for (i, file, line) in items {
        let s = sigs.intern(&i.name);
        if origins.len() <= s.0 as usize { origins.resize_with(s.0 as usize + 1, || StdOrigin { file: "", line: 0 }); }
        origins[s.0 as usize] = StdOrigin { file, line };
        sigs.set(s, Some(i.sig));
    }
    let mut find = |name: &str| SymId(sigs.intern(name).0 | STD);
    let known = Known::NAMES.iter().map(|n| find(n)).collect();
    let calls = ["Fn", "FnMut", "FnOnce"].map(&mut find);
    let operators = ["", "Assign"].iter().flat_map(|end| OPERATORS.iter().map(move |o| format!("{}{end}", o.0))).chain(["Neg".into(), "Not".into()]).map(|n| find(&n)).collect();
    let sized = find("Sized");
    let [box_sym, cell_sym, pointer_sym] = ["Box", "RefCell", "FnPointer"].map(|n| sigs.lookup(n).map_or(SymId(0), |(s, _)| SymId(s.0 | STD)));
    Ok((Std { sigs, known, calls, operators, sized, box_sym, cell_sym, pointer_sym, impls: OnceLock::new() }, origins))
}
static TARGET_PLATFORM: AtomicU8 = AtomicU8::new(Platform::host() as u8);
pub fn set_target(platform: Platform) { TARGET_PLATFORM.store(platform as u8, Relaxed); }
#[inline]
pub(crate) fn target_platform() -> Platform {
    match TARGET_PLATFORM.load(Relaxed) {
        0 => Platform::MacArm64,
        1 => Platform::MacX64,
        2 => Platform::LinuxArm64,
        3 => Platform::LinuxX64,
        4 => Platform::WinX64,
        _ => Platform::host(),
    }
}
#[inline]
pub(crate) fn is_host_platform() -> bool { TARGET_PLATFORM.load(Relaxed) == Platform::host() as u8 }
#[cfg(test)]
pub(crate) fn build_std_live() -> Std {
    build_std_from(STD_FILES).unwrap_or_else(|e| panic!("library scan failed:\n{}", e.join("\n"))).0
}
fn std() -> &'static Std {
    match target_platform() {
        Platform::MacArm64 => {
            static ALL: OnceLock<Std> = OnceLock::new();
            ALL.get_or_init(|| build_std_from(STD_FILES_MAC_ARM64).unwrap_or_else(|e| panic!("library scan failed:\n{}", e.join("\n"))).0)
        }
        Platform::MacX64 => {
            static ALL: OnceLock<Std> = OnceLock::new();
            ALL.get_or_init(|| build_std_from(STD_FILES_MAC_X64).unwrap_or_else(|e| panic!("library scan failed:\n{}", e.join("\n"))).0)
        }
        Platform::LinuxArm64 => {
            static ALL: OnceLock<Std> = OnceLock::new();
            ALL.get_or_init(|| build_std_from(STD_FILES_LINUX_ARM64).unwrap_or_else(|e| panic!("library scan failed:\n{}", e.join("\n"))).0)
        }
        Platform::LinuxX64 => {
            static ALL: OnceLock<Std> = OnceLock::new();
            ALL.get_or_init(|| build_std_from(STD_FILES_LINUX_X64).unwrap_or_else(|e| panic!("library scan failed:\n{}", e.join("\n"))).0)
        }
        Platform::WinX64 => {
            static ALL: OnceLock<Std> = OnceLock::new();
            ALL.get_or_init(|| build_std_from(STD_FILES_WIN_X64).unwrap_or_else(|e| panic!("library scan failed:\n{}", e.join("\n"))).0)
        }
    }
}
struct NetStd { sigs: Sigs, impls: Impls }
// Plans refer to target-specific standard library symbols. The daemon can
// switch targets between requests, so each target must own its plans.
fn net_cache() -> &'static OnceLock<NetStd> {
    static NET: [OnceLock<NetStd>; 5] = [const { OnceLock::new() }; 5];
    &NET[target_platform() as usize]
}
fn net_files() -> Vec<(&'static str, &'static str)> {
    let platform = match target_platform() {
        // This is all that Windows needs.
        Platform::WinX64 => ("crates/pon_front/src/sys_windows_net.pon", include_str!("sys_windows_net.pon")),
        Platform::LinuxArm64 | Platform::LinuxX64 => ("crates/pon_front/src/sys_linux_net.pon", include_str!("sys_linux_net.pon")),
        Platform::MacArm64 | Platform::MacX64 => ("crates/pon_front/src/sys_darwin_net.pon", include_str!("sys_darwin_net.pon")),
    };
    let mut files = vec![
        platform,
        ("crates/pon_front/src/sys_net.pon", include_str!("sys_net.pon")),
        ("crates/pon_front/src/net.pon", include_str!("net.pon")),
    ];
    if target_platform() == Platform::WinX64 { files.remove(1); }
    files
}
fn build_net_live() -> NetStd {
    let files = net_files();
    let items = scan_files(&files).unwrap_or_else(|e| panic!("net library scan failed:\n{}", e.join("\n")));
    let mut sigs = Sigs::for_library();
    for (i, _, _) in items {
        let s = sigs.intern(&i.name);
        sigs.set(s, Some(i.sig));
    }
    let look_any = |n: &str| -> Option<(SymId, &Sig)> {
        let n = n.strip_prefix("::").unwrap_or(n);
        if let Some((s, sig)) = sigs.lookup(n) { return Some((SymId(s.0 | STD | NET), sig)); }
        std_item_core(n)
    };
    let mut all = Impls::default();
    for (i, s) in sigs.syms.iter().enumerate() {
        let sym = SymId(i as u32 | STD | NET);
        if let Some(Sig::Trait(t)) = &s.sig {
            for m in &t.methods { all.methods.entry(m.name.clone()).or_default().push(sym); }
        }
        let Some(Sig::Impl(imp)) = &s.sig else { continue };
        let Some((of, _)) = look_any(&imp.of.name) else { continue };
        all.of.entry(of).or_default().push(sym);
    }
    all.std_written = vec![WrittenTraits::default(); sigs.syms.len()];
    for k in 0..Known::NAMES.len() {
        let trait_sym = known_sym(k);
        let Some(list) = all.of.get(&trait_sym).cloned() else { continue };
        for imp in list {
            let Some(Sig::Impl(sig)) = sigs.own(SymId(imp.0 - (STD | NET))) else { continue };
            let (name, args) = match &sig.around.this {
                Type::Named(n) => (&**n, &[][..]),
                Type::Of(o) => (&*o.name, &o.args[..]),
                _ => continue,
            };
            let Some((target, target_sig)) = look_any(name) else { continue };
            if !is_net(target) { continue; }
            if sig.of.args.iter().any(|a| *a != sig.around.this) { continue; }
            let Some(entry) = all.std_written.get_mut((target.0 - (STD | NET)) as usize) else { continue };
            let is_known = |tn: &str| look_any(tn).filter(|f| matches!(f.1, Sig::Trait(_))).map(|f| f.0) == Some(trait_sym);
            let asks = |b: &crate::Bound| args.contains(&b.ty) && b.of.args.is_empty() && is_known(&b.of.name);
            let any_size = |idx: usize| matches!(target_sig, Sig::Struct(s) if s.generics.as_ref().is_some_and(|g| g.is_loose(idx)));
            let simple = args.iter().enumerate().all(|(idx, a)| {
                matches!(a, Type::Param(p) if sig.around.gen_.is_loose(*p as usize) || !any_size(idx)) && !args[..idx].contains(a)
            }) && sig.around.gen_.bounds.iter().all(asks);
            if !simple || entry.custom >> k & 1 != 0 || !sig.around.gen_.is_quiet() || is_for_some(&lifetimes_named(&sigs, true, &sig.around.this)) { entry.special |= 1 << k }
            entry.custom |= 1 << k;
            entry.needs[k] = 0;
            for (a, t) in args.iter().enumerate() {
                let asks = |b: &crate::Bound| b.ty == *t && is_known(&b.of.name);
                if sig.around.gen_.bounds.iter().any(asks) { entry.needs[k] |= 1 << a }
            }
        }
    }
    NetStd { sigs, impls: all }
}
pub(crate) fn load_net() { let _ = net_cache().get_or_init(build_net_live); }
fn net_std() -> &'static NetStd { net_cache().get_or_init(build_net_live) }
/// What differs between the machines in `sys_linux.pon`.
macro_rules! linux_arch {
    (arm64) => { "fn sys_nr_affinity() -> i64 { 123 }\nfn sys_nr_futex() -> i64 { 98 }\nfn sys_nr_prctl() -> i64 { 167 }\nfn sys_stat_mode_off() -> usize { 16 }\nfn sys_o_dir_nofollow() -> i32 { 0x8c000 }\nfn sys_nr_newfstatat() -> i64 { 79 }\nfn sys_nr_fstat() -> i64 { 80 }\nfn sys_nr_statx() -> i64 { 291 }\npub const ENV_ARCH: &str = \"aarch64\";\nfn hash_group() -> usize { 8 }\n" };
    (x64) => { "fn sys_nr_affinity() -> i64 { 204 }\nfn sys_nr_futex() -> i64 { 202 }\nfn sys_nr_prctl() -> i64 { 157 }\nfn sys_stat_mode_off() -> usize { 24 }\nfn sys_o_dir_nofollow() -> i32 { 0xb0000 }\nfn sys_nr_newfstatat() -> i64 { 262 }\nfn sys_nr_fstat() -> i64 { 5 }\nfn sys_nr_statx() -> i64 { 332 }\npub const ENV_ARCH: &str = \"x86_64\";\nfn hash_group() -> usize { 16 }\n" };
}
const LINUX_ARCH_ARM64: &str = linux_arch!(arm64);
const LINUX_ARCH_X64: &str = linux_arch!(x64);
// The two Darwin ABIs share stat and dirent layouts when the Intel
// linker uses the INODE64 entry points. Only the architecture string differs.
macro_rules! darwin_arch {
    (arm64) => { "pub const ENV_ARCH: &str = \"aarch64\";\nfn hash_group() -> usize { 8 }\n" };
    (x64) => { "pub const ENV_ARCH: &str = \"x86_64\";\nfn hash_group() -> usize { 16 }\n" };
}
const fn darwin_files(arch: &'static str) -> [(&'static str, &'static str); 14] {
    [
        ("crates/pon_front/src/std.pon", include_str!("std.pon")),
        ("crates/pon_front/src/collections.pon", include_str!("collections.pon")),
        ("crates/pon_front/src/process.pon", include_str!("process.pon")),
        ("crates/pon_front/src/sys_darwin.pon", include_str!("sys_darwin.pon")),
        ("crates/pon_front/src/sys_darwin_arch.pon", arch),
        ("crates/pon_front/src/unix.pon", include_str!("unix.pon")),
        ("crates/pon_front/src/fs.pon", include_str!("fs.pon")),
        ("crates/pon_front/src/time.pon", include_str!("time.pon")),
        ("crates/pon_front/src/io.pon", include_str!("io.pon")),
        ("crates/pon_front/src/extras.pon", include_str!("extras.pon")),
        ("crates/pon_front/src/shared.pon", include_str!("shared.pon")),
        ("crates/pon_front/src/atomic.pon", include_str!("atomic.pon")),
        ("crates/pon_front/src/pointer.pon", include_str!("pointer.pon")),
        ("crates/pon_front/src/threads.pon", include_str!("threads.pon")),
    ]
}
const STD_FILES_MAC_ARM64: &[(&str, &str)] = &darwin_files(darwin_arch!(arm64));
const STD_FILES_MAC_X64: &[(&str, &str)] = &darwin_files(darwin_arch!(x64));
const STD_FILES_LINUX_ARM64: &[(&str, &str)] = &[
    ("crates/pon_front/src/std.pon", include_str!("std.pon")),
    ("crates/pon_front/src/collections.pon", include_str!("collections.pon")),
    ("crates/pon_front/src/process.pon", include_str!("process.pon")),
    ("crates/pon_front/src/sys_linux.pon", include_str!("sys_linux.pon")),
    ("crates/pon_front/src/unix.pon", include_str!("unix.pon")),
    ("crates/pon_front/src/sys_linux_arm64.pon", LINUX_ARCH_ARM64),
    ("crates/pon_front/src/fs.pon", include_str!("fs.pon")),
    ("crates/pon_front/src/time.pon", include_str!("time.pon")),
    ("crates/pon_front/src/io.pon", include_str!("io.pon")),
    ("crates/pon_front/src/extras.pon", include_str!("extras.pon")),
    ("crates/pon_front/src/shared.pon", include_str!("shared.pon")),
    ("crates/pon_front/src/atomic.pon", include_str!("atomic.pon")),
    ("crates/pon_front/src/pointer.pon", include_str!("pointer.pon")),
    ("crates/pon_front/src/threads.pon", include_str!("threads.pon")),
];
const STD_FILES_LINUX_X64: &[(&str, &str)] = &[
    ("crates/pon_front/src/std.pon", include_str!("std.pon")),
    ("crates/pon_front/src/collections.pon", include_str!("collections.pon")),
    ("crates/pon_front/src/process.pon", include_str!("process.pon")),
    ("crates/pon_front/src/sys_linux.pon", include_str!("sys_linux.pon")),
    ("crates/pon_front/src/unix.pon", include_str!("unix.pon")),
    ("crates/pon_front/src/sys_linux_x64.pon", LINUX_ARCH_X64),
    ("crates/pon_front/src/fs.pon", include_str!("fs.pon")),
    ("crates/pon_front/src/time.pon", include_str!("time.pon")),
    ("crates/pon_front/src/io.pon", include_str!("io.pon")),
    ("crates/pon_front/src/extras.pon", include_str!("extras.pon")),
    ("crates/pon_front/src/shared.pon", include_str!("shared.pon")),
    ("crates/pon_front/src/atomic.pon", include_str!("atomic.pon")),
    ("crates/pon_front/src/pointer.pon", include_str!("pointer.pon")),
    ("crates/pon_front/src/threads.pon", include_str!("threads.pon")),
];
const STD_FILES_WIN_X64: &[(&str, &str)] = &[
    ("crates/pon_front/src/std.pon", include_str!("std.pon")),
    ("crates/pon_front/src/collections.pon", include_str!("collections.pon")),
    ("crates/pon_front/src/process.pon", include_str!("process.pon")),
    ("crates/pon_front/src/sys_windows.pon", include_str!("sys_windows.pon")),
    ("crates/pon_front/src/sys_windows_thread.pon", include_str!("sys_windows_thread.pon")),
    ("crates/pon_front/src/threads.pon", include_str!("threads.pon")),
    ("crates/pon_front/src/windows.pon", include_str!("windows.pon")),
    ("crates/pon_front/src/fs.pon", include_str!("fs.pon")),
    ("crates/pon_front/src/time.pon", include_str!("time.pon")),
    ("crates/pon_front/src/io.pon", include_str!("io.pon")),
    ("crates/pon_front/src/extras.pon", include_str!("extras.pon")),
    ("crates/pon_front/src/shared.pon", include_str!("shared.pon")),
    ("crates/pon_front/src/atomic.pon", include_str!("atomic.pon")),
    ("crates/pon_front/src/pointer.pon", include_str!("pointer.pon")),
];
pub(crate) const fn std_files(target: Platform) -> &'static [(&'static str, &'static str)] {
    match target {
        Platform::MacArm64 => STD_FILES_MAC_ARM64,
        Platform::MacX64 => STD_FILES_MAC_X64,
        Platform::LinuxArm64 => STD_FILES_LINUX_ARM64,
        Platform::LinuxX64 => STD_FILES_LINUX_X64,
        Platform::WinX64 => STD_FILES_WIN_X64,
    }
}
#[cfg(test)]
pub(crate) const STD_FILES: &[(&str, &str)] = std_files(Platform::host());

/// Bodies in the prepared file can refer to byte offsets in this text.
/// The generator and reader must agree on the text for the target.
pub(crate) const fn std_text(target: Platform) -> &'static str {
    match target {
        Platform::MacArm64 | Platform::MacX64 => STD_TEXT_MAC,
        Platform::LinuxArm64 => STD_TEXT_LINUX_ARM64,
        Platform::LinuxX64 => STD_TEXT_LINUX_X64,
        Platform::WinX64 => STD_TEXT_WIN,
    }
}
pub(crate) const STD_TEXT: &str = std_text(Platform::host());
const STD_TEXT_WIN: &str = concat!(
    include_str!("std.pon"),
    include_str!("collections.pon"),
    include_str!("process.pon"),
    include_str!("sys_windows.pon"),
    include_str!("sys_windows_thread.pon"),
    include_str!("pointer.pon"),
    include_str!("threads.pon"),
    include_str!("windows.pon"),
    include_str!("fs.pon"),
    include_str!("time.pon"),
    include_str!("io.pon"),
    include_str!("extras.pon"),
    include_str!("shared.pon"),
    include_str!("atomic.pon"),
);
const STD_TEXT_MAC: &str = concat!(
    include_str!("std.pon"),
    include_str!("collections.pon"),
    include_str!("process.pon"),
    include_str!("sys_darwin.pon"),
    darwin_arch!(arm64), darwin_arch!(x64),
    include_str!("unix.pon"),
    include_str!("fs.pon"),
    include_str!("time.pon"),
    include_str!("io.pon"),
    include_str!("extras.pon"),
    include_str!("shared.pon"),
    include_str!("atomic.pon"),
    include_str!("pointer.pon"),
    include_str!("threads.pon"),
);
const STD_TEXT_LINUX_ARM64: &str = concat!(
    include_str!("std.pon"),
    include_str!("collections.pon"),
    include_str!("process.pon"),
    include_str!("sys_linux.pon"),
    include_str!("unix.pon"),
    linux_arch!(arm64),
    include_str!("fs.pon"),
    include_str!("time.pon"),
    include_str!("io.pon"),
    include_str!("extras.pon"),
    include_str!("shared.pon"),
    include_str!("atomic.pon"),
    include_str!("pointer.pon"),
    include_str!("threads.pon"),
);
const STD_TEXT_LINUX_X64: &str = concat!(
    include_str!("std.pon"),
    include_str!("collections.pon"),
    include_str!("process.pon"),
    include_str!("sys_linux.pon"),
    include_str!("unix.pon"),
    linux_arch!(x64),
    include_str!("fs.pon"),
    include_str!("time.pon"),
    include_str!("io.pon"),
    include_str!("extras.pon"),
    include_str!("shared.pon"),
    include_str!("atomic.pon"),
    include_str!("pointer.pon"),
    include_str!("threads.pon"),
);
/// Format a diagnostic inside `text` at byte `start` against a `.pon` file.
pub(crate) fn format_pon_diag(file: &str, line: u32, col_off: u32, text: &str, d: &pon_ir::Diag) -> String {
    let at = (d.start as usize).min(text.len());
    let rel = text[..at].bytes().filter(|&b| b == b'\n').count() as u32;
    let ls = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let le = text[at..].find('\n').map_or(text.len(), |i| at + i);
    let col = text[ls..at].chars().count() as u32 + 1 + if rel == 0 { col_off } else { 0 };
    format!("error[{}]: {}\n --> {file}:{}:{col}\n  | {}", d.code, d.message, line + rel, &text[ls..le])
}
/// The items in `files`, in order, with each item's source `.pon` file and 1-based start line.
fn scan_files(files: &[(&'static str, &str)]) -> Result<Vec<(Item, &'static str, u32)>, Vec<String>> {
    let mut parts: Vec<(&'static str, &str, u32, OnceLock<Result<Vec<(Item, &'static str, u32)>, Vec<String>>>)> = vec![];
    for &(file, mut rest) in files {
        let mut base_line = 1u32;
        while !rest.is_empty() {
            // An empty line inside of a block has an indented one after it.
            let end = rest.get(PART..).and_then(|r| r.match_indices("\n\n").find(|(i, _)| !r[i + 2..].starts_with([' ', '\n']))).map_or(rest.len(), |(i, _)| PART + i + 2);
            let chunk = &rest[..end];
            parts.push((file, chunk, base_line, OnceLock::new()));
            base_line += chunk.bytes().filter(|&b| b == b'\n').count() as u32;
            rest = &rest[end..];
        }
    }
    let next = AtomicUsize::new(0);
    let work = || while let Some((file, part, base_line, out)) = parts.get(next.fetch_add(1, Relaxed)) {
        let (text, line_map) = with_ints_mapped(part, *base_line);
        let res = match scan::scan(&text, true) {
            Ok(mut found) => {
                let mut mapped = Vec::with_capacity(found.len());
                let (mut prev_off, mut exp_line) = (0usize, 0usize);
                for i in &mut found {
                    if let Sig::Fn(f) = &mut i.sig {
                        f.body.get_or_insert_with(|| Arc::new(Body { text: text[i.start as usize..i.end as usize].into(), col: i.col }));
                    }
                    let start = (i.start as usize).min(text.len());
                    if start >= prev_off {
                        exp_line += text[prev_off..start].bytes().filter(|&b| b == b'\n').count();
                    } else {
                        exp_line = text[..start].bytes().filter(|&b| b == b'\n').count();
                    }
                    prev_off = start;
                    let orig_line = line_map.get(exp_line).copied().unwrap_or(*base_line);
                    mapped.push((i.clone(), *file, orig_line));
                }
                Ok(mapped)
            }
            Err(diags) => Err(diags.iter().map(|d| {
                let at = (d.start as usize).min(text.len());
                let exp_line = text[..at].bytes().filter(|&b| b == b'\n').count();
                let orig_line = line_map.get(exp_line).copied().unwrap_or(*base_line);
                let ls = text[..at].rfind('\n').map_or(0, |i| i + 1);
                let le = text[at..].find('\n').map_or(text.len(), |i| at + i);
                let col = text[ls..at].chars().count() as u32 + 1;
                format!("error[{}]: {}\n --> {file}:{orig_line}:{col}\n  | {}", d.code, d.message, &text[ls..le])
            }).collect()),
        };
        let _ = out.set(res);
    };
    std::thread::scope(|s| {
        for _ in 0..3 { let _ = std::thread::Builder::new().spawn_scoped(s, work); }
        work();
    });
    let (mut all, mut errs) = (vec![], vec![]);
    for (_, _, _, cell) in parts {
        match cell.into_inner().unwrap() {
            Ok(v) => all.extend(v),
            Err(e) => errs.extend(e),
        }
    }
    if !errs.is_empty() { return Err(errs); }
    Ok(all)
}
const PART: usize = 12_000;
/// Expand `@int`/`@small`/`@signed`/`@unsigned`/`@into`/`@tries`/`@part`/`@only` directives,
/// tracking the original 1-based line number of each output line.
fn with_ints_mapped(text: &str, base_line: u32) -> (String, Vec<u32>) {
    const ALL: [&str; 12] = ["i8", "i16", "u8", "u16", "i32", "i64", "isize", "u32", "u64", "usize", "i128", "u128"];
    let mut out = String::with_capacity(text.len() * 2);
    let mut map: Vec<u32> = Vec::with_capacity(text.len() / 24 + 16);
    let push_lines = |out: &mut String, map: &mut Vec<u32>, s: &str, orig: u32| {
        let added = s.bytes().filter(|&b| b == b'\n').count();
        out.push_str(s);
        map.resize(map.len() + added, orig);
    };
    let mut lines = text.lines().enumerate();
    while let Some((idx, l)) = lines.next() {
        let orig = base_line + idx as u32;
        if l == "@tries" {
            let sure: Vec<(&str, &str)> = include_str!("std.pon").lines().filter_map(|l| l.strip_prefix("@into ")?.split_once(": ")).flat_map(|(a, all)| all.split(' ').map(move |b| (a, b))).collect();
            for a in ALL { for b in ALL { if a != b && !sure.contains(&(a, b)) {
                push_lines(&mut out, &mut map, &format!("impl TryFrom<{a}> for {b} {{ type Error = TryFromIntError; fn try_from(x: {a}) -> Result<{b}, TryFromIntError> {{ let y = x as {b}; if y as {a} == x && (y < 0) == (x < 0) {{ Ok(y) }} else {{ Err(TryFromIntError(if x < 0 {{ Overflow::NegOverflow }} else {{ Overflow::PosOverflow }})) }} }} }}\n"), orig);
            } } }
            continue;
        }
        if let Some((a, all)) = l.strip_prefix("@into ").and_then(|l| l.split_once(": ")) {
            for b in all.split(' ') { push_lines(&mut out, &mut map, &format!("impl From<{a}> for {b} {{ fn from(x: {a}) -> {b} {{ x as {b} }} }}\n"), orig); }
            continue;
        }
        if let Some((back, l)) = l.strip_prefix("@part ").map(|l| (true, l)).or_else(|| l.strip_prefix("@only ").map(|l| (false, l))) && let [name, of, item, part] = l.split("; ").collect::<Vec<_>>()[..] {
            let params = &name[name.find('<').unwrap_or(0)..];
            let step = |f: &str| format!("fn {f}(&mut self) -> Option<{item}> {{ match self.of.{f}() {{ Some((k, v)) => Some({part}), None => None }} }}");
            push_lines(&mut out, &mut map, &format!("pub struct {name} {{ of: {of} }}\nimpl{params} Iterator for {name} {{ type Item = {item}; {} fn size_hint(&self) -> (usize, Option<usize>) {{ self.of.size_hint() }} }}\nimpl{params} ExactSizeIterator for {name} {{}}\n", step("next")), orig);
            if back { push_lines(&mut out, &mut map, &format!("impl{params} DoubleEndedIterator for {name} {{ {} }}\n", step("next_back")), orig); }
            continue;
        }
        let Some((kind, l)) = l.strip_prefix('@').and_then(|l| l.split_once(' ')) else {
            out.push_str(l);
            out.push('\n');
            map.push(orig);
            continue;
        };
        let mut part = l.to_string();
        if l.ends_with('{') { for (_, l) in lines.by_ref() { part.push('\n'); part += l; if l == "}" { break } } }
        for (i, t) in ALL.iter().enumerate() {
            let (signed, size) = (t.starts_with('i'), &t[1..]);
            if match kind { "small" => i >= 4, "int64" => size == "128", "int128" => size != "128", "signed" => !signed, "unsigned" => signed, _ => false } { continue }
            let with = |c: char| format!("{c}{size}");
            let mut expanded = part.replace("AtomicINT", &format!("Atomic{}{size}", if signed { "I" } else { "U" })).replace("NonZeroINT", &format!("NonZero{}{size}", if signed { "I" } else { "U" })).replace("NonZeroUINT", &format!("NonZeroU{size}")).replace("UINT", &with('u')).replace("INT", t).replace("OTHER", &with(if signed { 'u' } else { 'i' })).replace("BITS", if size == "size" { "64" } else { size });
            expanded.push('\n');
            push_lines(&mut out, &mut map, &expanded, orig);
        }
    }
    (out, map)
}
/// Library method lookup uses the spelling in the expanded source, for
/// both x.method() and T::method(). Include calls with explicit type
/// arguments and the networking library even if it has not been loaded.
pub(crate) fn library_calls(name: &str) -> bool {
    use crate::lex::{Lexer, T};
    static CALLS: [OnceLock<HashSet<Box<str>>>; 5] = [const { OnceLock::new() }; 5];
    CALLS[target_platform() as usize].get_or_init(|| {
        let files = std_files(target_platform());
        // The parser also turns write! and writeln! into write_fmt.
        let mut names = HashSet::from([Box::<str>::from("write_fmt")]);
        for (_, file) in files.iter().copied().chain(net_files()) {
            let (src, _) = with_ints_mapped(file, 1);
            let mut lx = Lexer::new(&src, false);
            let mut qualified = false;
            lx.next();
            while lx.tok != T::Eof {
                let (tok, start, end) = (lx.tok, lx.start, lx.end);
                lx.next();
                if tok == T::Ident && (qualified || matches!(lx.tok, T::LParen | T::PathSep)) {
                    let word = &src[start as usize..end as usize];
                    if !names.contains(word) { names.insert(Box::<str>::from(word)); }
                }
                qualified = matches!(tok, T::Dot | T::PathSep);
            }
        }
        names
    }).contains(name)
}

fn std_item_core(name: &str) -> Option<(SymId, &'static Sig)> {
    if let Some(p) = crate::pre::get() {
        let i = p.find(name.as_bytes(), crate::lex::hash(name.as_bytes()))?;
        return Some((SymId(i as u32 | STD), p.sig(i)?));
    }
    std().sigs.lookup(name).map(|(s, sig)| (SymId(s.0 | STD), sig))
}
pub fn std_item(name: &str) -> Option<(SymId, &'static Sig)> {
    if let Some(found) = std_item_core(name) { return Some(found); }
    if let Some(net) = net_cache().get() {
        return net.sigs.lookup(name).map(|(s, sig)| (SymId(s.0 | STD | NET), sig));
    }
    None
}
/// The field of a `Box` that is not in it, but where its address leads.
pub const BOXED: u32 = 1;
pub fn is_box(sym: SymId) -> bool {
    if !is_std(sym) { return false }
    if let Some(p) = crate::pre::get() { return p.box_sym == sym }
    std().box_sym == sym
}
/// `Box` and `RefCell`, which are asked for too often to compare names.
pub fn often() -> [SymId; 2] {
    if let Some(p) = crate::pre::get() { return [p.box_sym, p.cell_sym] }
    let s = std();
    [s.box_sym, s.cell_sym]
}
/// The library's types whose contents change behind a `&`.
pub fn is_atomic(name: &str) -> bool { name.starts_with("Atomic") && name != "AtomicOrdering" }
pub fn is_cell(sym: SymId, sigs: &Sigs) -> bool { is_std(sym) && { let name = sigs.name(sym); matches!(name, "Cell" | "RefCell" | "UnsafeCell" | "OnceCell" | "LazyCell" | "OnceLock" | "LazyLock" | "SyncOnce" | "RwLock" | "Mutex" | "Barrier" | "Condvar") || is_atomic(name) } }
/// The type of pointers to functions.
pub fn pointer_sym() -> SymId {
    if let Some(p) = crate::pre::get() { return p.pointer_sym }
    std().pointer_sym
}
/// What the library has in its `impl` blocks for a type, such as `i32`, `[]` or `str`.
pub fn std_members(owner: &str) -> impl Iterator<Item = &'static str> {
    let owner = format!("{owner}::");
    let count = crate::pre::get().map_or_else(|| std().sigs.syms.len(), |p| p.sym_count());
    let net_count = net_cache().get().map_or(0, |n| n.sigs.syms.len());
    (0..count + net_count).filter_map(move |i| {
        let name = if i < count {
            crate::pre::get().map_or_else(|| std().sigs.name_at(i), |p| p.name_at(i))
        } else {
            net_cache().get().unwrap().sigs.name_at(i - count)
        };
        name.strip_prefix(&*owner)
    })
}
/// The names in the library that stand for another type.
pub const ALIASES: [&str; 24] = [
    "LockResult", "TryLockResult", "ThreadResult", "ArrayEnv", "SysFd", "SysKind", "IoResult", "FmtResult", "ParseIntError", "ParseFloatError", "ParseBoolError", "ParseCharError",
    "NonZeroI8", "NonZeroI16", "NonZeroI32", "NonZeroI64", "NonZeroI128", "NonZeroIsize", "NonZeroU8", "NonZeroU16", "NonZeroU32", "NonZeroU64", "NonZeroU128", "NonZeroUsize",
];
pub fn std_name(sym: SymId) -> &'static str {
    if is_net(sym) { return net_std().sigs.name_at((sym.0 - (STD | NET)) as usize) }
    if let Some(p) = crate::pre::get() { return p.name_at((sym.0 - STD) as usize) }
    std().sigs.name_at((sym.0 - STD) as usize)
}
/// The traits of `+` and the others up to `>>`, and their functions.
pub const OPERATORS: [(&str, &str); 10] = [
    ("Add", "add"), ("Sub", "sub"), ("Mul", "mul"), ("Div", "div"), ("Rem", "rem"), ("BitAnd", "bitand"), ("BitOr", "bitor"), ("BitXor", "bitxor"), ("Shl", "shl"), ("Shr", "shr"),
];
/// Which operator a trait of the library is for, or that number and 10 for `+=` and the others.
pub fn operator(sym: SymId) -> Option<usize> {
    if !is_std(sym) { return None }
    let list = if let Some(p) = crate::pre::get() { &p.operators[..] } else { &std().operators[..] };
    list.iter().position(|k| *k == sym)
}
/// References forward a comparison to the referents, tuples to the last
/// element after an equal prefix. The default `lt`, for example, would
/// call `partial_cmp` even when the program supplies its own `lt`.
pub fn forwarded(name: &str, args: &[Type], text: &str) -> Option<String> {
    if matches!(args, [Type::Tuple(_), Type::Tuple(_)]) {
        let op = match name {
            "PartialOrd::lt" => "<", "PartialOrd::le" => "<=",
            "PartialOrd::gt" => ">", "PartialOrd::ge" => ">=",
            _ => return None,
        };
        let head = text.split_once('{')?.0;
        return Some(format!("{head}{{ *self {op} *other }}"));
    }
    if !matches!(args, [Type::Ref(..), Type::Ref(..)] | [Type::RefMut(..), Type::RefMut(..)]) { return None }
    let head = match name {
        "PartialEq::ne" | "PartialOrd::lt" | "PartialOrd::le" | "PartialOrd::gt" | "PartialOrd::ge" => text.split_once('{')?.0,
        // The raw order operation expects the same layout on both sides.
        "PartialOrd::partial_cmp" if args[0] != args[1] => text.strip_suffix(';')?,
        _ => return None,
    };
    Some(format!("{head}{{ {name}(&**self, &**other) }}"))
}

/// What the compiler itself writes for a function of a trait of the library that has no body there.
pub fn built(name: &str) -> &'static str {
    match name {
        "Clone::clone" => "{ cloned(self) }",
        "Display::fmt" => "{ shown(self, f) }", "Debug::fmt" => "{ shown_debug(self, f) }",
        "Default::default" => "{ default_of() }", "Hash::hash" => "{ hashed(self, state) }",
        "PartialEq::eq" => "{ *self == *other }",
        "Ord::cmp" => "{ total(self, other) }",
        "PartialOrd::partial_cmp" => "{ let o = order(self, other); if o > 1 { None } else { Some(ordering(o)) } }",
        "Add::add" => "{ self + other }", "Sub::sub" => "{ self - other }", "Mul::mul" => "{ self * other }", "Div::div" => "{ self / other }", "Rem::rem" => "{ self % other }",
        "BitAnd::bitand" => "{ self & other }", "BitOr::bitor" => "{ self | other }", "BitXor::bitxor" => "{ self ^ other }", "Shl::shl" => "{ self << other }", "Shr::shr" => "{ self >> other }",
        "AddAssign::add_assign" => "{ *self += other }", "SubAssign::sub_assign" => "{ *self -= other }", "MulAssign::mul_assign" => "{ *self *= other }",
        "DivAssign::div_assign" => "{ *self /= other }", "RemAssign::rem_assign" => "{ *self %= other }", "BitAndAssign::bitand_assign" => "{ *self &= other }",
        "BitOrAssign::bitor_assign" => "{ *self |= other }", "BitXorAssign::bitxor_assign" => "{ *self ^= other }",
        "ShlAssign::shl_assign" => "{ *self <<= other }", "ShrAssign::shr_assign" => "{ *self >>= other }",
        "Neg::neg" => "{ -self }", "Not::not" => "{ !self }",
        _ => "",
    }
}
/// The trait of the library that this is, if the compiler knows it.
pub fn known(sym: SymId) -> Option<Known> {
    if !is_std(sym) || is_net(sym) { return None }
    if let Some(p) = crate::pre::get() { return p.by_sym.get((sym.0 - STD) as usize).copied().flatten() }
    std().known.iter().position(|k| *k == sym).map(|i| Known::ALL[i])
}
pub fn known_sym(k: usize) -> SymId {
    if let Some(p) = crate::pre::get() { return p.known[k] }
    std().known[k]
}
/// Is it the trait `Sized`, which nobody can implement?
pub fn is_sized(sym: SymId) -> bool { is_std(sym) && sized_sym() == sym }
pub fn sized_sym() -> SymId {
    if let Some(p) = crate::pre::get() { return p.sized }
    std().sized
}
/// For `Fn`, `FnMut` and `FnOnce`, what they promise.
pub fn calls(sym: SymId) -> Option<Calls> {
    if !is_std(sym) { return None }
    let list = if let Some(p) = crate::pre::get() { &p.calls } else { &std().calls };
    list.iter().position(|k| *k == sym).map(|i| [Calls::Shared, Calls::Changing, Calls::Once][i])
}

pub fn calls_sym(kind: Calls) -> SymId {
    if let Some(p) = crate::pre::get() { return p.calls[kind as usize] }
    std().calls[kind as usize]
}

/// What `impl KnownTrait for Type` says for one type: which known traits have written impls,
/// which of those are not simple blanket impls over the type's parameters, and which type
/// parameters must implement each trait.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct WrittenTraits {
    pub custom: u16,
    pub special: u16,
    pub needs: [u32; Known::NAMES.len()],
}
impl Default for WrittenTraits {
    fn default() -> Self { Self { custom: 0, special: 0, needs: [u32::MAX; Known::NAMES.len()] } }
}
impl WrittenTraits {
    pub(crate) fn merge(self, more: Self) -> Self {
        if self.custom == 0 { return more }
        if more.custom == 0 { return self }
        let mut out = self;
        out.special |= more.special | (self.custom & more.custom);
        out.custom |= more.custom;
        for k in 0..Known::NAMES.len() {
            if more.custom >> k & 1 != 0 { out.needs[k] = more.needs[k] }
        }
        out
    }
}

/// The implementations of each trait, which traits have a function of a name, and the indexed
/// known-trait implementations by target symbol.
#[derive(Default)]
pub struct Impls {
    pub(crate) of: HashMap<SymId, Vec<SymId>>,
    /// Those of the program with the heads of the type and of the first argument of the trait.
    heads: HashMap<SymId, Vec<(SymId, Heads)>>,
    /// Built-in trait answers can also come from written_traits_of without impls_for.
    foreign_receiver: bool,
    pub(crate) methods: HashMap<Box<str>, Vec<SymId>>,
    written: HashMap<SymId, WrittenTraits>,
    pub(crate) std_written: Vec<WrittenTraits>,
    ref_written: u16,
    /// One of them is for a `Box` or `dyn`, or only for some arguments of a type of the program. See `Types::custom_for_some`.
    for_some: bool,
    /// A type has a `Drop`.
    drops: bool,
    /// Those with `fn(A)` or `dyn Fn(A)` in their header.
    pub(crate) by_call: Vec<SymId>,
}

/// `t` with these lifetimes and types for those that its declaration has as parameters.
pub(crate) fn subst_type(t: &Type, lives: &[Lt], args: &[Type]) -> Type {
    let subst_type = |t: &Type, args: &[Type]| subst_type(t, lives, args);
    // One that is left out is left out in what it stands for.
    let life = |l: Lt| if (FIRST..LINK).contains(&l) { lives.get((l - FIRST) as usize).copied().unwrap_or(ANON) } else { l };
    let trait_ref = |of: &crate::TraitRef| crate::TraitRef {
        name: of.name.clone(),
        lives: of.lives.iter().map(|l| life(*l)).collect(),
        args: of.args.iter().map(|a| subst_type(a, args)).collect(),
        assoc: of.assoc.iter().map(|(n, u)| (n.clone(), subst_type(u, args))).collect(),
    };
    match t {
        Type::Param(i) => args.get(*i as usize).cloned().unwrap_or_else(|| t.clone()),
        Type::Of(o) => Type::Of(Box::new(crate::Of {
            name: o.name.clone(),
            lives: o.lives.iter().map(|l| life(*l)).collect(),
            args: o.args.iter().map(|a| subst_type(a, args)).collect(),
        })),
        Type::Array(a) => {
            let len = match &a.1 {
                crate::Len::Param(i) => match args.get(*i as usize) {
                    Some(Type::Number(n)) => (**n).clone(),
                    _ => a.1.clone(),
                },
                other => other.clone(),
            };
            Type::Array(Box::new((subst_type(&a.0, args), len)))
        }
        Type::Slice(u) => Type::Slice(Box::new(subst_type(u, args))),
        Type::Ref(l, u) => Type::Ref(life(*l), Box::new(subst_type(u, args))),
        Type::RefMut(l, u) => Type::RefMut(life(*l), Box::new(subst_type(u, args))),
        Type::Vec(u) => Type::Vec(Box::new(subst_type(u, args))),
        Type::Option(u) => Type::Option(Box::new(subst_type(u, args))),
        Type::Result(b) => Type::Result(Box::new((subst_type(&b.0, args), subst_type(&b.1, args)))),
        Type::Tuple(parts) => Type::Tuple(parts.iter().map(|p| subst_type(p, args)).collect()),
        Type::Dyn(of) => Type::Dyn(Box::new((trait_ref(&of.0), life(of.1), of.2.clone(), of.3))),
        Type::Pointer(of) => Type::Pointer(Box::new(trait_ref(of))),
        Type::Assoc(a) => Type::Assoc(Box::new((subst_type(&a.0, args), a.1.as_ref().map(trait_ref), a.2.clone()))),
        Type::Number(n) => match **n {
            crate::Len::Param(i) => args.get(i as usize).cloned().unwrap_or_else(|| t.clone()),
            _ => t.clone(),
        },
        _ => t.clone(),
    }
}

fn type_nodes(t: &Type) -> usize {
    let mut n = 0;
    t.walk(&mut |_| n += 1);
    n
}

/// Follow top-level type aliases to the underlying written type.
pub(crate) fn expand_alias<'a>(sigs: &Sigs, std: bool, t: &'a Type) -> std::borrow::Cow<'a, Type> {
    let mut cur = std::borrow::Cow::Borrowed(t);
    let mut seen: Vec<(SymId, usize)> = Vec::new();
    loop {
        let (name, lives, args) = match cur.as_ref() {
            Type::Named(n) => (&**n, &[][..], &[][..]),
            Type::Of(o) => (&*o.name, &o.lives[..], &o.args[..]),
            _ => break,
        };
        let found = if std {
            let n = name.strip_prefix("::").unwrap_or(name);
            sigs.lookup(n).map(|(sym, sig)| (SymId(sym.0 | STD), sig))
        } else {
            sigs.look(name, false)
        };
        let Some((sym, Sig::Alias(alias))) = found else { break };
        let size = type_nodes(cur.as_ref());
        if seen.iter().any(|&(s, prev)| s == sym && size >= prev) { break }
        seen.push((sym, size));
        cur = std::borrow::Cow::Owned(subst_type(&alias.ty, lives, args));
    }
    cur
}

/// Is a type with these lifetimes only one of those that differ in them?
pub(crate) fn is_for_some(lives: &[Lt]) -> bool { lives.iter().enumerate().any(|(i, l)| *l == crate::written::STATIC || *l != ANON && lives[..i].contains(l)) }
/// So deep and at so many types is looked in one, which is more than a type may have: an alias may stand for something
/// with itself in it, and that is an error elsewhere.
const MOST: (u32, u32) = (256, 1 << 16);
/// The lifetimes that a type names, also those in aliases.
pub(crate) fn lifetimes_named(sigs: &Sigs, std: bool, t: &Type) -> Vec<Lt> { named_in(sigs, std, t, (MOST.0, &mut { MOST.1 })) }
fn named_in(sigs: &Sigs, std: bool, t: &Type, (depth, left): (u32, &mut u32)) -> Vec<Lt> {
    if *left == 0 || depth == 0 { return vec![] }
    *left -= 1;
    let t = expand_alias(sigs, std, t);
    let mut all = vec![];
    match t.as_ref() {
        Type::Named(_) => {}
        Type::Of(o) => { all.extend(&o.lives); for a in &o.args { all.extend(named_in(sigs, std, a, (depth - 1, left))) } }
        Type::Ref(l, u) | Type::RefMut(l, u) => { all.push(*l); all.extend(named_in(sigs, std, u, (depth - 1, left))) }
        Type::Slice(u) | Type::Vec(u) | Type::Option(u) => all.extend(named_in(sigs, std, u, (depth - 1, left))),
        Type::Array(a) => all.extend(named_in(sigs, std, &a.0, (depth - 1, left))),
        Type::Result(b) => for u in [&b.0, &b.1] { all.extend(named_in(sigs, std, u, (depth - 1, left))) },
        Type::Tuple(parts) => for u in parts { all.extend(named_in(sigs, std, u, (depth - 1, left))) },
        Type::Dyn(of) => { if of.1 != LINK { all.push(of.1) } all.extend(&of.0.lives); for u in of.0.parts() { all.extend(named_in(sigs, std, u, (depth - 1, left))) } }
        Type::Pointer(of) => for u in of.parts() { all.extend(named_in(sigs, std, u, (depth - 1, left))) },
        t => all = t.lifetimes(),
    }
    all
}

/// What must last as long as a type does: the lifetimes in it, and the parameters and associated types.
pub(crate) fn components(sigs: &Sigs, std: bool, t: &Type, lives: &mut Vec<Lt>, types: &mut Vec<Type>) { components_in(sigs, std, t, lives, types, (MOST.0, &mut { MOST.1 })) }
fn components_in(sigs: &Sigs, std: bool, t: &Type, lives: &mut Vec<Lt>, types: &mut Vec<Type>, (depth, left): (u32, &mut u32)) {
    if *left == 0 || depth == 0 { return }
    *left -= 1;
    let t = expand_alias(sigs, std, t);
    t.walk_if(&mut |u| match u {
        Type::Param(_) | Type::Assoc(_) => { types.push(u.clone()); false }
        Type::Ref(l, _) | Type::RefMut(l, _) => { lives.push(*l); true }
        Type::Of(of) if !std::ptr::eq(u, t.as_ref()) && matches!(sigs.look(&of.name, std), Some((_, Sig::Alias(_)))) => { components_in(sigs, std, u, lives, types, (depth - 1, left)); false }
        Type::Named(_) if !std::ptr::eq(u, t.as_ref()) => { components_in(sigs, std, u, lives, types, (depth - 1, left)); false }
        Type::Of(of) => { lives.extend(&of.lives); true }
        Type::Dyn(of) => { lives.extend(Some(of.1).filter(|l| *l != LINK)); lives.extend(&of.0.lives); true }
        _ => true,
    });
}

fn record_written(sigs: &Sigs, std: bool, k: usize, trait_sym: SymId, imp: SymId, all: &mut Impls) {
    let sig = if std { sigs.own(SymId(imp.0 - STD)) } else { sigs.signature(imp) };
    let Some(Sig::Impl(sig)) = sig else { return };
    let this = expand_alias(sigs, std, &sig.around.this);
    if !std && matches!(this.as_ref(), Type::Ref(..) | Type::RefMut(..)) {
        all.ref_written |= 1 << k;
        return;
    }
    let (name, args) = match this.as_ref() {
        Type::Named(n) => (&**n, &[][..]),
        Type::Of(o) => (&*o.name, &o.args[..]),
        Type::Dyn(of) => (&*of.0.name, &of.0.args[..]),
        _ => return,
    };
    let look = |n: &str| -> Option<(SymId, &Sig)> {
        if std {
            let n = n.strip_prefix("::").unwrap_or(n);
            sigs.lookup(n).map(|(s, sig)| (SymId(s.0 | STD), sig))
        } else {
            sigs.look(n, false)
        }
    };
    let Some((target, _)) = look(name) else { return };
    if sig.of.args.iter().any(|a| *a != sig.around.this && expand_alias(sigs, std, a).as_ref() != this.as_ref()) { return }
    let entry = if std {
        let Some(e) = is_std(target).then(|| all.std_written.get_mut((target.0 - STD) as usize)).flatten() else { return };
        e
    } else {
        all.written.entry(target).or_default()
    };
    let is_known = |tn: &str| look(tn).filter(|f| matches!(f.1, Sig::Trait(_))).map(|f| f.0) == Some(trait_sym);
    let asks = |b: &crate::Bound| args.contains(&b.ty) && b.of.args.is_empty() && is_known(&b.of.name);
    let target_sig = if std && is_std(target) { sigs.own(SymId(target.0 - STD)) } else { sigs.signature(target) };
    let any_size = |idx: usize| matches!(target_sig, Some(Sig::Struct(s)) if s.generics.as_ref().is_some_and(|g| g.is_loose(idx)));
    let simple = args.iter().enumerate().all(|(idx, a)| {
        matches!(a, Type::Param(p) if sig.around.gen_.is_loose(*p as usize) || !any_size(idx)) && !args[..idx].contains(a)
    }) && sig.around.gen_.bounds.iter().all(asks);
    if !simple || entry.custom >> k & 1 != 0 || !sig.around.gen_.is_quiet() || is_for_some(&lifetimes_named(sigs, std, &sig.around.this)) { entry.special |= 1 << k }
    entry.custom |= 1 << k;
    entry.needs[k] = 0;
    for (a, t) in args.iter().enumerate() {
        let asks = |b: &crate::Bound| b.ty == *t && is_known(&b.of.name);
        if sig.around.gen_.bounds.iter().any(asks) { entry.needs[k] |= 1 << a }
    }
}

/// What a type is at its outside, as a number: two that differ stand for different types, whatever is inside. `ANY_HEAD`
/// if that is not known. With many `impl`s of one trait, most are left out by this.
pub(crate) type Heads = [u64; 2];
pub(crate) const ANY_HEAD: u64 = 0;
fn compatible(a: Heads, b: Heads) -> bool {
    let same = |a: u64, b: u64| a == b || a == ANY_HEAD || b == ANY_HEAD;
    same(a[0], b[0]) && same(a[1], b[1])
}
pub(crate) const fn head(what: HeadOf, number: u32) -> u64 { (what as u64) << 32 | number as u64 }
#[derive(Clone, Copy)]
pub(crate) enum HeadOf { Prim = 1, Struct, Kind, Object, Closure }
fn head_written(sigs: &Sigs, t: &Type) -> u64 {
    use crate::types::Kind;
    let kind = |k: Kind| head(HeadOf::Kind, k as u32);
    match expand_alias(sigs, false, t).as_ref() {
        Type::Prim(p) => head(HeadOf::Prim, *p as u32),
        t @ (Type::Named(_) | Type::Of(_)) => {
            let name = match t { Type::Of(o) => &o.name, Type::Named(n) => n, _ => return ANY_HEAD };
            match sigs.look(name, false) { Some((s, Sig::Struct(_))) => head(HeadOf::Struct, s.0), _ => ANY_HEAD }
        }
        Type::Dyn(_) => head(HeadOf::Object, 0),
        Type::Ref(_, t) if **t == Type::Str => kind(Kind::RefStr),
        Type::RefMut(..) => kind(Kind::RefMut), Type::Vec(_) => kind(Kind::Vec), Type::Array(_) => kind(Kind::Array), Type::String => kind(Kind::String),
        Type::Tuple(_) => kind(Kind::Tuple), Type::Option(_) => kind(Kind::Option), Type::Result(_) => kind(Kind::Result),
        _ => ANY_HEAD,
    }
}

/// `tests`: also what is there only for them.
fn list_impls(sigs: &Sigs, std: bool, known: Option<&[SymId]>, tests: bool) -> Impls {
    let mut all = Impls::default();
    let mut aliases = false;
    for (i, s) in sigs.syms.iter().enumerate().filter(|s| tests || !s.1.testing) {
        let sym = SymId(i as u32 | if std { STD } else { 0 });
        if let Some(Sig::Trait(t)) = &s.sig { for m in &t.methods { all.methods.entry(m.name.clone()).or_default().push(sym) } }
        if let Some(Sig::Alias(a)) = &s.sig { aliases |= crate::block::has_call(&a.ty) }
        let Some(Sig::Impl(s)) = &s.sig else { continue };
        if !std && crate::block::by_call(s, crate::block::has_call) { all.by_call.push(sym) }
        let Some((of, _)) = (if std {
            let n = s.of.name.strip_prefix("::").unwrap_or(&s.of.name);
            sigs.lookup(n).map(|(id, sig)| (SymId(id.0 | STD), sig))
        } else {
            sigs.look(&s.of.name, false)
        }) else { continue };
        all.of.entry(of).or_default().push(sym);
    }
    if !std {
        if aliases {
            let named = |i: &SymId| matches!(sigs.signature(*i), Some(Sig::Impl(s)) if crate::block::by_call(s, |t| crate::block::names_call(sigs, t, 0)));
            all.by_call = all.of.values().flatten().copied().filter(named).collect();
        }
        for v in all.methods.values_mut() { v.sort_by_key(|&s| sigs.order(s)); }
        for (of, v) in &mut all.of {
            v.sort_by_key(|&s| sigs.order(s));
            all.heads.insert(*of, v.iter().map(|&i| (i, match sigs.signature(i) {
                Some(Sig::Impl(s)) => [head_written(sigs, &s.around.this), s.of.args.first().map_or(ANY_HEAD, |a| head_written(sigs, a))],
                _ => [ANY_HEAD; 2],
            })).collect());
        }
    }
    if !std {
        // An impl such as Display for Mine cannot apply to a closed library
        // receiver. References, blanket impls and uncertain heads stay live.
        all.foreign_receiver = all.heads.iter().any(|(&of, list)| self::known(of).is_some() && list.iter().any(|(_, [receiver, _])| {
            *receiver != head(HeadOf::Struct, *receiver as u32) || is_std(SymId(*receiver as u32))
        }));
    }
    if std {
        let known = known.expect("known traits required for std");
        all.std_written = vec![WrittenTraits::default(); sigs.syms.len()];
        for (k, &trait_sym) in known.iter().enumerate() {
            let Some(list) = all.of.get(&trait_sym).cloned() else { continue };
            for imp in list { record_written(sigs, true, k, trait_sym, imp, &mut all); }
        }
    } else if all.of.keys().any(|&k| is_std(k)) {
        for k in 0..Known::NAMES.len() {
            let trait_sym = known_sym(k);
            let Some(list) = all.of.get(&trait_sym).cloned() else { continue };
            for imp in list { record_written(sigs, false, k, trait_sym, imp, &mut all); }
        }
        let not_drop = !Known::Drop.bit();
        all.drops = all.written.iter().any(|(s, w)| w.custom & !not_drop != 0 && !is_std(*s));
        all.for_some = all.written.iter().any(|(s, w)| w.special & not_drop != 0 && !is_std(*s) || w.custom & not_drop != 0 && (is_box(*s) || matches!(sigs.signature(*s), Some(Sig::Trait(_)))));
    }
    all
}
pub(crate) fn build_std_impls_live(sigs: &Sigs, known: &[SymId]) -> Impls {
    list_impls(sigs, true, Some(known), true)
}
fn std_impls() -> &'static Impls {
    let st = std();
    st.impls.get_or_init(|| build_std_impls_live(&st.sigs, &st.known))
}
impl Sigs {
    fn own_impls(&self, tests: bool) -> &Impls { if tests { self.known_impls.get_or_init(|| list_impls(self, false, None, true)) } else { self.known_impls_without.get_or_init(|| list_impls(self, false, None, false)) } }
    /// Is code that was made without this program right for it, as far as no body shows it? That is so if it ends at its
    /// first panic, has one thread and uses no network. pon_opt and pon_emit too make other code where `cleanup` or `threads` is set.
    pub(crate) fn is_plain(&self) -> bool { net_cache().get().is_none() && !pon_ir::cleanup() }
    /// Nor may a value of its own have a `drop`, or an address say how something is aligned.
    pub(crate) fn can_use_closed_copies(&self) -> bool {
        if !self.is_plain() || self.asks_for_place() { return false }
        if !self.has_impls() { return true }
        let own = self.own_impls(true);
        !own.foreign_receiver && !own.for_some && own.ref_written == 0 && !own.drops
    }
    pub(crate) fn permits_closed_copy(&self, queries: &[(SymId, Heads)], methods: &[Box<str>]) -> bool {
        if !self.has_impls() { return true }
        let own = self.own_impls(true);
        if methods.iter().any(|name| own.methods.contains_key(name)) { return false }
        !queries.iter().any(|(of, heads)| {
            own.heads.get(of).is_some_and(|list| list.iter().any(|(_, h)| compatible(*h, *heads)))
        })
    }
    /// The implementations of the file for types such as `fn(A)` and `dyn Fn(A)`, or for what has one in it.
    pub(crate) fn impls_by_call(&self) -> &[SymId] { &self.own_impls(true).by_call }
    /// The traits that have a function of this name.
    pub(crate) fn traits_with(&self, name: &str, tests: bool) -> impl Iterator<Item = SymId> + 'static {
        let own = if self.has_impls() { self.own_impls(tests).methods.get(name).cloned() } else { None };
        let (pre_it, live_it) = match crate::pre::get() {
            Some(p) => (Some(p.traits_with(name)), None),
            None => (None, Some(std_impls().methods.get(name).map_or(&[][..], |v| &v[..]).iter().copied())),
        };
        let net_it = net_cache().get().and_then(|n| n.impls.methods.get(name)).map(|v| v.iter().copied());
        own.into_iter().flatten().chain(pre_it.into_iter().flatten()).chain(live_it.into_iter().flatten()).chain(net_it.into_iter().flatten())
    }
    /// Has a trait of the file a function of this name?
    pub(crate) fn own_traits_with(&self, name: &str, tests: bool) -> bool {
        crate::pre::copies::asked_method(name);
        self.has_impls() && self.own_impls(tests).methods.contains_key(name)
    }
    /// Has the file an implementation of this trait?
    pub(crate) fn has_own_impl(&self, of: SymId, tests: bool) -> bool { self.has_impls() && self.own_impls(tests).heads.contains_key(&of) }
    /// Those of the file first.
    pub(crate) fn impls_of(&self, of: SymId, tests: bool) -> impl Iterator<Item = SymId> + '_ { self.impls_for(of, tests, None, [ANY_HEAD; 2]) }
    /// Those that can be for a type like that.
    pub(crate) fn impls_for(&self, of: SymId, tests: bool, owner: Option<SymId>, heads: Heads) -> impl Iterator<Item = SymId> + '_ {
        let own = if self.has_impls() { self.own_impls(tests).heads.get(&of) } else { None };
        let (pre_it, live_it) = if is_std(of) && !is_net(of) {
            match crate::pre::get() {
                Some(p) => (Some(p.impls_of(of, owner)), None),
                None => {
                    crate::pre::copies::asked(of, heads);
                    (None, Some(std_impls().of.get(&of).map_or(&[][..], |v| &v[..]).iter().copied()))
                }
            }
        } else { (None, None) };
        let net_it = if is_std(of) {
            net_cache().get().and_then(|n| n.impls.of.get(&of)).map(|v| v.iter().copied())
        } else { None };
        let own = own.into_iter().flatten().filter(move |i| compatible(i.1, heads)).map(|i| i.0);
        own.chain(pre_it.into_iter().flatten()).chain(live_it.into_iter().flatten()).chain(net_it.into_iter().flatten())
    }
    /// Does the file implement known trait `k` directly for any reference type?
    pub(crate) fn has_ref_impl(&self, k: Known, tests: bool) -> bool {
        self.has_impls() && (self.own_impls(tests).ref_written >> k as usize & 1 != 0)
    }
    /// Has the file something to write to, which can see the pieces in which a text comes?
    pub(crate) fn sees_pieces(&self, tests: bool) -> bool {
        let names = ["FmtWrite", "IoWrite"];
        crate::pre::copies::asked_about_writers(names);
        self.has_impls() && names.iter().any(|name| std_item(name).is_some_and(|(of, _)| self.own_impls(tests).heads.contains_key(&of)))
    }
    /// Does the file implement this trait for a `dyn` that lasts for ever, as `dyn T` in an `impl` does?
    #[cold]
    pub(crate) fn only_for_ever(&self, k: Known, tests: bool) -> bool {
        let Some((of, _)) = std_item(Known::NAMES[k as usize]) else { return false };
        self.impls_of(of, tests).filter(|i| !is_std(*i)).any(|i| {
            let mut fixed = false;
            if let Some(Sig::Impl(s)) = self.signature(i) { s.around.this.walk(&mut |t| fixed |= matches!(t, Type::Dyn(d) if matches!(d.1, LINK | crate::written::STATIC))) }
            fixed
        })
    }
    /// Which of the known traits the file itself implements for `sym`.
    pub(crate) fn written_by_program(&self, sym: SymId, tests: bool) -> u16 { if self.has_impls() { self.own_impls(tests).written.get(&sym).map_or(0, |w| w.custom) } else { 0 } }
    /// Does a type of the file have a `Drop`?
    pub(crate) fn has_droppers(&self, tests: bool) -> bool { self.has_impls() && self.own_impls(tests).drops }
    /// Is one of those that the file implements of a kind that must be looked at closely wherever it is used?
    pub(crate) fn written_for_some(&self, tests: bool) -> bool { self.has_impls() && self.own_impls(tests).for_some }
    /// What a declared type may lead to, whatever its arguments are: `Known::bit` of each trait that some type in it has an
    /// `impl` of, `LOUD` if it shows when one goes away, and `OPEN` if that depends on more. For types that a function did not complete.
    #[inline(never)]
    pub(crate) fn leads_to(&self, sym: SymId, tests: bool) -> u32 {
        if let Some(bits) = self.all_leads().get(&(sym, tests)) { return *bits }
        // All that are not known yet and that this one reaches, and who leads to which of them.
        let (mut all, mut place, mut from) = (vec![(sym, 0)], HashMap::from([(sym, 0)]), vec![vec![]]);
        let mut i = 0;
        while let Some(&(sym, _)) = all.get(i) {
            let written = self.written_traits_of(sym, tests).custom as u32;
            let mut own = written;
            if if is_std(sym) { is_loud_name(self.name(sym)) } else { written & Known::Drop.bit() as u32 != 0 } { own |= LOUD }
            let (mut to, std) = (vec![], is_std(sym));
            match self.signature(sym) {
                Some(Sig::Struct(s)) => {
                    // Where the bytes are copied nothing in it is asked. See `Types::clone_copies`.
                    let copies = !std && s.derives & crate::CLONE_COPIES != 0;
                    let mask = if copies { !(Known::Clone.bit() as u32) } else { u32::MAX };
                    for f in s.fields.iter().chain(s.variants.iter().flatten().flat_map(|v| &v.fields)) { self.leads_in(&f.ty, std, mask, tests, &mut to, &mut own, (MOST.0, &mut { MOST.1 })) }
                }
                Some(Sig::Alias(a)) => self.leads_in(&a.ty, std, u32::MAX, tests, &mut to, &mut own, (MOST.0, &mut { MOST.1 })),
                _ => own = !LOUD,
            }
            for (next, mask) in to {
                if let Some(bits) = self.all_leads().get(&(next, tests)) { own |= bits & mask; continue }
                let k = *place.entry(next).or_insert_with(|| { all.push((next, 0)); from.push(vec![]); all.len() - 1 });
                from[k].push((i, mask));
            }
            all[i].1 = own;
            i += 1;
        }
        let mut todo: Vec<usize> = (0..all.len()).filter(|&i| all[i].1 != 0).collect();
        while let Some(i) = todo.pop() {
            for &(to, mask) in &from[i] {
                let more = all[to].1 | all[i].1 & mask;
                if more != all[to].1 { all[to].1 = more; todo.push(to) }
            }
        }
        let found = all[0].1;
        self.all_leads().extend(all.into_iter().map(|(s, bits)| ((s, tests), bits)));
        found
    }
    /// The declared types in one that is written, and which of the bits of each count.
    fn leads_in(&self, t: &Type, std: bool, mask: u32, tests: bool, to: &mut Vec<(SymId, u32)>, own: &mut u32, (depth, left): (u32, &mut u32)) {
        // Nobody knows what else it leads to.
        if *left == 0 || depth == 0 { *own |= mask & !LOUD; return }
        *left -= 1;
        // An alias without arguments is looked at once, like a type of its own: it may be in a circle, or lead to the next one twice.
        if let Type::Named(name) = t && let Some((sym, Sig::Alias(_))) = self.look(name, std) { to.push((sym, mask)); return }
        let t = expand_alias(self, std, t);
        // An alias may stand for something that is larger each time.
        if let std::borrow::Cow::Owned(t) = &t { *left = left.saturating_sub(type_nodes(t) as u32) }
        let t = &*t;
        let mut inner = |t: &Type, mask: u32| self.leads_in(t, std, mask, tests, to, own, (depth - 1, left));
        match t {
            // A reference goes away quietly, and a copy of it is no copy of what it leads to.
            Type::Ref(_, t) | Type::RefMut(_, t) => inner(t, mask & !(LOUD | OPEN | Known::Clone.bit() as u32)),
            Type::Slice(t) | Type::Vec(t) | Type::Option(t) => inner(t, mask),
            Type::Array(a) => inner(&a.0, mask),
            Type::Tuple(parts) => for p in parts { inner(p, mask) },
            Type::Result(both) => { inner(&both.0, mask); inner(&both.1, mask) }
            Type::Pointer(of) => for p in of.parts() { inner(p, mask) },
            Type::Named(_) | Type::Of(_) => {
                let (name, args) = match t { Type::Of(o) => (&o.name, &o.args[..]), Type::Named(n) => (n, &[][..]), _ => return };
                let found = self.look(name, std);
                // What is in one of these stays when it goes away.
                let mask = if let Some((sym, _)) = found && crate::types::Role::of(sym, self) == crate::types::Role::Keeper { mask & !(LOUD | OPEN) } else { mask };
                for a in args { inner(a, mask) }
                match found { Some((sym, Sig::Struct(_))) => to.push((sym, mask)), _ => *own |= mask & !LOUD }
            }
            Type::Prim(_) | Type::Param(_) | Type::String | Type::Str | Type::Fault(_) | Type::Open | Type::Number(_) => {}
            // Whoever is behind it may show itself in its own way.
            Type::Dyn(of) => { for p in of.0.parts() { inner(p, mask) } *own |= if of.0.is_call() { LOUD } else { !OPEN } & mask }
            // It depends on the arguments what that is.
            Type::Assoc(_) | Type::Opaque(_) | Type::Hidden(_) | Type::Closure(_) => *own |= mask & !LOUD,
        }
    }
    /// Indexed known-trait implementations targeting `sym`, merging file impls then std impls.
    pub(crate) fn written_traits_of(&self, sym: SymId, tests: bool) -> WrittenTraits {
        let own = if self.has_impls() { self.own_impls(tests).written.get(&sym).copied().unwrap_or_default() } else { WrittenTraits::default() };
        let more = if is_net(sym) {
            net_std().impls.std_written.get((sym.0 - (STD | NET)) as usize).copied().unwrap_or_default()
        } else if is_std(sym) {
            if let Some(p) = crate::pre::get() { p.written_traits((sym.0 - STD) as usize) } else { std_impls().std_written.get((sym.0 - STD) as usize).copied().unwrap_or_default() }
        } else { WrittenTraits::default() };
        own.merge(more)
    }
}
/// Can it be seen when one of these types of the library goes away?
pub(crate) fn is_loud_name(name: &str) -> bool {
    matches!(name, "Arc" | "ArcWeak" | "MutexGuard" | "RwLockReadGuard" | "RwLockWriteGuard" | "FinishOnce" | "Sender" | "SyncSender" | "Receiver" | "JoinHandle" | "Rc" | "Weak" | "Ref" | "RefMut" | "BufWriter" | "LineWriter" | "File" | "Child" | "ReadDir" | "SysActions" | "SysAttrs" | "CopyState" | "PeekMut" | "Gap" | "HashGap" | "Hole" | "Later" | "Mend" | "Keep" | "Rest" | "StdinLock" | "StdoutLock" | "StderrLock")
}
/// See `Types::is_loud`.
pub(crate) const LOUD: u32 = 1 << 31;
pub(crate) const OPEN: u32 = 1 << 30;
pub(crate) fn endless(name: &str) -> String { format!("what the result of `{name}` hides depends on itself or on too many others, so there is no such type") }

#[cfg(test)]
mod tests {
    use super::*;
    fn target_of_test() {
        if let Ok(p) = std::env::var("PON_TEST_TARGET") { TARGET_PLATFORM.store(p.parse().unwrap(), Relaxed) }
    }
    /// All functions in `std.pon` are right, whatever types they are used with.
    #[test]
    fn library_is_right() {
        target_of_test();
        let (sigs, mut wrong) = (Sigs::default(), 0);
        for i in 0..std().sigs.syms.len() as u32 {
            let of = SymId(i | STD);
            if sigs.name(of).starts_with("::") { continue }
            let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sigs.template(of)));
            let e = match found { Ok(Some(Err(e))) => e, Ok(_) => continue, Err(_) => { println!("{} crashes the compiler", sigs.name(of)); wrong += 1; continue } };
            let Some(Sig::Fn(FnSig { body: Some(b), .. })) = sigs.signature(of) else { continue };
            for d in e { println!("{}: {}: {}\n    {}", sigs.name(of), d.code, d.message, &b.text[d.start as usize..d.end as usize]); }
            wrong += 1;
        }
        assert_eq!(wrong, 0);
    }

    #[test]
    fn net_library_is_right() {
        target_of_test();
        load_net();
        let (sigs, mut wrong) = (Sigs::default(), 0);
        for i in 0..net_std().sigs.syms.len() as u32 {
            let of = SymId(i | STD | NET);
            if sigs.name(of).starts_with("::") { continue }
            let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sigs.template(of)));
            let e = match found { Ok(Some(Err(e))) => e, Ok(_) => continue, Err(_) => { println!("{} crashes the compiler", sigs.name(of)); wrong += 1; continue } };
            let Some(Sig::Fn(FnSig { body: Some(b), .. })) = sigs.signature(of) else { continue };
            for d in e { println!("{}: {}: {}\n    {}", sigs.name(of), d.code, d.message, &b.text[d.start as usize..d.end as usize]); }
            wrong += 1;
        }
        assert_eq!(wrong, 0);
        let mut tt = crate::types::Types::new(&sigs);
        for i in 0..net_std().sigs.syms.len() as u32 {
            let sym = SymId(i | STD | NET);
            let (mut k1, mut k2) = (0u16, 0u16);
            let (mut n1, mut n2) = ([u32::MAX; Known::NAMES.len()], [u32::MAX; Known::NAMES.len()]);
            let r1 = tt.written_traits(sym, &mut k1, &mut n1);
            let r2 = tt.written_traits_slow(sym, &mut k2, &mut n2);
            assert_eq!((r1, k1, n1), (r2, k2, n2), "net sym {}", sigs.name(sym));
        }
    }

    #[test]
    fn written_traits_index_matches_slow() {
        let src = r#"
            struct Plain(i32);
            impl PartialEq for Plain { fn eq(&self, other: &Self) -> bool { self.0 == other.0 } }
            struct Pair<A, B>(A, B);
            impl<A: Clone, B: Clone> Clone for Pair<A, B> { fn clone(&self) -> Self { Pair(self.0.clone(), self.1.clone()) } }
            impl PartialEq for Pair<i32, i32> { fn eq(&self, _other: &Self) -> bool { true } }
            impl PartialEq for Pair<u32, u32> { fn eq(&self, _other: &Self) -> bool { true } }
            struct Loose<T: ?Sized>(Box<T>);
            impl<T> Clone for Loose<T> { fn clone(&self) -> Self { panic!() } }
            trait Show {}
            impl std::fmt::Display for dyn Show { fn fmt(&self, _f: &mut std::fmt::Formatter) -> std::fmt::Result { Ok(()) } }
            impl std::fmt::Debug for dyn Show { fn fmt(&self, _f: &mut std::fmt::Formatter) -> std::fmt::Result { Ok(()) } }
            struct Aliased(i32);
            type Alias1 = Aliased;
            type Alias2 = Alias1;
            impl std::fmt::Display for Alias2 { fn fmt(&self, _f: &mut std::fmt::Formatter) -> std::fmt::Result { Ok(()) } }
            struct Gen<T>(T);
            type GenI = Gen<i32>;
            impl std::fmt::Display for GenI { fn fmt(&self, _f: &mut std::fmt::Formatter) -> std::fmt::Result { Ok(()) } }
        "#;
        let items = crate::scan(src).expect("scan");
        let mut sigs = Sigs::new();
        for item in &items {
            let s = sigs.intern(&item.name);
            sigs.set(s, Some(item.sig.clone()));
        }
        let mut tt = crate::types::Types::new(&sigs);
        for i in 0..std().sigs.syms.len() as u32 {
            let sym = SymId(i | STD);
            let (mut k1, mut k2) = (0u16, 0u16);
            let (mut n1, mut n2) = ([u32::MAX; Known::NAMES.len()], [u32::MAX; Known::NAMES.len()]);
            let r1 = tt.written_traits(sym, &mut k1, &mut n1);
            let r2 = tt.written_traits_slow(sym, &mut k2, &mut n2);
            assert_eq!((r1, k1, n1), (r2, k2, n2), "std sym {}", sigs.name(sym));
        }
        for name in ["Plain", "Pair", "Loose", "Show", "Aliased", "Gen"] {
            let sym = sigs.lookup(name).unwrap().0;
            let (mut k1, mut k2) = (0u16, 0u16);
            let (mut n1, mut n2) = ([u32::MAX; Known::NAMES.len()], [u32::MAX; Known::NAMES.len()]);
            let r1 = tt.written_traits(sym, &mut k1, &mut n1);
            let r2 = tt.written_traits_slow(sym, &mut k2, &mut n2);
            assert_eq!((r1, k1, n1), (r2, k2, n2), "user sym {name}");
        }
    }

    // Checks that `sys_kind` in the host's `sys_*.pon` matches Rust's `std::io::ErrorKind`.
    #[test]
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn io_error_kinds_match_rust() {
        let src = "fn check(code: i32) -> String { format!(\"{:?}\", std::io::Error::from_raw_os_error(code).kind()) }\n";
        let items = crate::scan(src).expect("scan");
        let mut sigs = Sigs::new();
        for item in &items {
            let s = sigs.intern(&item.name);
            sigs.set(s, Some(item.sig.clone()));
        }
        let check_sym = sigs.lookup("check").unwrap().0;
        let lowered = crate::lower_fn(src, &items[0], &sigs).expect("lower check");
        let mut funcs = vec![lowered.ir];
        assert_eq!(crate::complete(&mut funcs, &sigs), None);
        let mut interp = pon_ssa::ir::Interp::new(&funcs, true, 1_000_000);
        let out = interp.state.mem.malloc(24).unwrap();
        let max_code = if cfg!(target_os = "linux") { 133 } else { 106 };
        for code in 1..=max_code {
            interp.call(check_sym, &[out, code as u32 as u64]).unwrap();
            let ptr = u64::from_le_bytes(interp.state.mem.read(out, 8).unwrap().try_into().unwrap());
            let len = u64::from_le_bytes(interp.state.mem.read(out + 8, 8).unwrap().try_into().unwrap());
            let got = std::str::from_utf8(interp.state.mem.read(ptr, len).unwrap()).unwrap();
            let want = format!("{:?}", std::io::Error::from_raw_os_error(code).kind());
            assert_eq!(got, want, "errno {code}");
        }
    }

    #[test]
    fn linux_stdlib_scans_and_checks_cleanly() {
        for files in [STD_FILES_LINUX_ARM64, STD_FILES_LINUX_X64] {
            let (st, _) = build_std_from(files).expect("sys_linux.pon scans cleanly");
            assert!(st.sigs.lookup("sys_kind").is_some());
            assert!(st.sigs.lookup("sys_open").is_some());
            assert!(st.sigs.lookup("sys_stat").is_some());
            assert!(st.sigs.lookup("sys_spawn").is_some());
            assert!(st.sigs.lookup("current_exe").is_some());
            assert!(st.sigs.lookup("temp_dir").is_some());
            assert!(st.sigs.lookup("sys_stat_mode_off").is_some());
            for name in ["sys_nr_newfstatat", "sys_nr_statx", "sys_canonicalize", "ENV_ARCH"] { assert!(st.sigs.lookup(name).is_some(), "{name}") }
        }
    }

    /// The parts for other systems than this one: each in a process of its own, since all tests of one share the target.
    #[test]
    fn library_is_right_on_other_systems() {
        let all = [Platform::MacArm64, Platform::LinuxArm64, Platform::LinuxX64, Platform::WinX64].into_iter().filter(|p| *p != Platform::host());
        let running: Vec<_> = all.map(|p| {
            let mut c = std::process::Command::new(std::env::current_exe().unwrap());
            c.env("PON_TEST_TARGET", (p as u8).to_string()).args(["--exact", "instance::tests::library_is_right", "instance::tests::net_library_is_right"]);
            (p, c.stdout(std::process::Stdio::piped()).spawn().unwrap())
        }).collect();
        for (p, child) in running {
            let out = child.wait_with_output().unwrap();
            assert!(out.status.success(), "{p:?}: {}", String::from_utf8_lossy(&out.stdout));
        }
    }

    #[test]
    fn heads_of_the_library_are_known_by_name() {
        let std = &std().sigs;
        for (i, s) in std.syms.iter().enumerate() {
            match &s.sig {
                Some(Sig::Alias(_)) => assert!(ALIASES.contains(&std.name_at(i)), "`{}` belongs in `ALIASES`", std.name_at(i)),
                Some(Sig::Impl(im)) => for t in [&im.around.this].into_iter().chain(&im.of.args) {
                    if let Type::Named(n) = t { assert!(!n.contains("::"), "{n}") } else if let Type::Of(o) = t { assert!(!o.name.contains("::"), "{}", o.name) }
                },
                _ => {}
            }
        }
        for a in ALIASES { assert!(matches!(std_item(a), Some((_, Sig::Alias(_)))), "{a}") }
    }

    #[test]
    fn expand_alias_handles_long_chains_and_cycles() {
        let mut src = String::from("struct X;\ntype A0 = X;\n");
        for i in 1..25 {
            src.push_str(&format!("type A{i} = A{};\n", i - 1));
        }
        src.push_str(
            "type Id<T> = T;\n\
             type Deep = Id<Id<Id<Id<Id<Id<Id<Id<Id<Id<Id<Id<Id<Id<Id<Id<Id<Id<Id<Id<X>>>>>>>>>>>>>>>>>>>>;\n\
             type SelfLoop = SelfLoop;\n\
             type CycA = CycB;\n\
             type CycB = CycA;\n\
             type Grow<T> = Grow<Vec<T>>;\n\
             type GrowUse = Grow<i32>;\n",
        );
        let items = crate::scan(&src).expect("scan");
        let mut sigs = Sigs::new();
        for item in &items {
            let s = sigs.intern(&item.name);
            sigs.set(s, Some(item.sig.clone()));
        }
        assert_eq!(expand_alias(&sigs, false, &Type::Named("A24".into())).as_ref(), &Type::Named("X".into()));
        assert_eq!(expand_alias(&sigs, false, &Type::Named("Deep".into())).as_ref(), &Type::Named("X".into()));
        assert_eq!(expand_alias(&sigs, false, &Type::Named("SelfLoop".into())).as_ref(), &Type::Named("SelfLoop".into()));
        assert_eq!(expand_alias(&sigs, false, &Type::Named("CycA".into())).as_ref(), &Type::Named("CycA".into()));
        assert_ne!(expand_alias(&sigs, false, &Type::Named("GrowUse".into())).as_ref(), &Type::Named("X".into()));
    }
}
