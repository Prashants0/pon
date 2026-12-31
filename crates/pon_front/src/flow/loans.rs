//! How long borrows last, as rustc's NLL finds out.
//!
//! Every variable and value that holds a reference has a region: the set of loans
//! that may be in it, wherever in the function they were put there. A loan is active
//! from where it is made, along every path on which something that has it may still be
//! used, until its place gets a new value. Meanwhile its place must be left alone.
use super::*;

/// The region of what lasts for ever, `'static`. It is the first in the pool too.
pub(super) const ALWAYS: u32 = 0;
/// From here on, instead of a region: a lifetime that is a new one for each call, by number.
pub(super) const EACH: u32 = 1 << 31;
/// Where the owner of a region is not a declaration: what a `for` goes over.
pub(super) const LOOP: u32 = NONE - 1;
pub(super) const MAX_LIVES: usize = 60;
/// While a type is looked at: a lifetime that a function type in it declares, so that nothing is known or asked of it.
pub(super) const NOBODY: u32 = u32::MAX - 1;

/// What happens to a place, as far as loans of it care.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum How {
    Read,
    /// Look at the length of a slice.
    Length,
    /// The start of a two-phase borrow.
    Reserve,
    /// Borrowed as `&mut`.
    Take,
    Move,
    /// Given a new value.
    Write,
    /// Its variable or temporary value goes away.
    Dead,
}
/// The steps of a place are part of `Loans::steps`.
type Steps = (u32, u32);
struct Access { root: u32, steps: Steps, how: How, at: (u32, u32) }
struct Loan {
    root: u32, steps: Steps, mutable: bool, waits: bool, shallow: bool, at: (u32, u32),
    /// After so many steps, there is a value with a `drop` that may use all that it leads to.
    within: Option<u32>,
}

/// A lifetime in the header of the function, which lasts longer than the function: its region,
/// the first parameter that has it, and what it is allowed to have in it.
pub(super) struct Outer { pub region: u32, pub param: u32, allowed: u64 }

#[derive(Default)]
pub(super) struct Loans {
    loans: Vec<Loan>,
    accesses: Vec<Access>,
    steps: Vec<u32>,
    /// The regions of values, one after another.
    pub pool: Vec<u32>,
    /// A declaration, `LOOP` or NONE.
    owner: Vec<u32>,
    marks: Vec<u64>,
    /// The loans that are made for a region.
    own: Vec<(u32, u32)>,
    /// Everything in the first region is also in the second, because of what is at this place.
    edges: Vec<(u32, u32, (u32, u32))>,
    /// What is returned, and where.
    pub returned: Vec<(Val, (u32, u32))>,
    /// Values that are one of several: the whole, this one, and where that stands.
    pub joins: Vec<(Val, Val, (u32, u32))>,
    outer: Vec<Outer>,
    /// The regions of what the result hides, which are for the caller too.
    pub hidden: Vec<u32>,
    /// Regions in the type of something hidden whose bound says that it lasts for longer: whoever uses it, or asks how long it
    /// lasts, asks nothing of them. In all else they are like others.
    quiet: std::collections::HashSet<u32>,
    /// The regions of lifetimes that can be any, and where they are needed.
    pub any: Vec<(u32, (u32, u32))>,
}

/// Bits of a row in a table with `words` words for each.
fn bits(row: &[u64]) -> impl Iterator<Item = u32> + '_ {
    row.iter().enumerate().flat_map(|(i, &w)| std::iter::successors(Some(w), |w| Some(w & w.wrapping_sub(1))).take_while(|w| *w != 0)
        .map(move |w| i as u32 * 64 + w.trailing_zeros()))
}
fn has(row: &[u64], i: u32) -> bool { row[i as usize / 64] >> (i % 64) & 1 != 0 }
fn put(row: &mut [u64], i: u32, on: bool) {
    if on { row[i as usize / 64] |= 1 << (i % 64) } else { row[i as usize / 64] &= !(1 << (i % 64)) }
}

impl Loans {
    /// Forget everything, but keep the memory.
    pub fn clear(&mut self) {
        let Loans { loans, accesses, steps, pool, owner, marks, own, edges, returned, joins, outer, hidden, quiet, any } = self;
        (loans.clear(), accesses.clear(), steps.clear(), pool.clear(), owner.clear(), marks.clear(), own.clear());
        (edges.clear(), returned.clear(), joins.clear(), outer.clear(), hidden.clear(), quiet.clear(), any.clear());
    }
    pub fn region(&mut self, owner: u32) -> u32 {
        self.owner.push(owner);
        self.marks.push(0);
        self.marks.len() as u32 - 1
    }
    /// The region of a lifetime in the header.
    pub fn outer(&mut self, param: u32) -> u32 {
        let region = self.region(NONE);
        self.marks[region as usize] = 1 << self.outer.len();
        self.outer.push(Outer { region, param, allowed: 0 });
        region
    }
    /// The region of a lifetime that can be any, or None if there are too many.
    pub fn any_life(&mut self, at: (u32, u32)) -> Option<u32> {
        if self.outer.len() > MAX_LIVES { return None }
        let r = self.outer(NONE);
        let ever = self.outer.first().filter(|o| o.region == ALWAYS).map_or(0, |o| o.allowed);
        if let Some(o) = self.outer.last_mut() { o.allowed = self.marks[r as usize] | ever }
        self.any.push((r, at));
        Some(r)
    }
    /// Which of them last longer than others is all that is known so far.
    pub fn allow(&mut self) {
        self.outer.insert(0, Outer { region: ALWAYS, param: NONE, allowed: 0 });
        let marks = self.marks.clone();
        self.close(&mut Table::new(self.marks.len(), 0));
        // What lasts for ever lasts as long as anything.
        for o in &mut self.outer { o.allowed = self.marks[o.region as usize] | self.marks[ALWAYS as usize] }
        self.marks = marks;
    }
    /// Does nothing lead where it must not?
    pub fn all_allowed(&mut self) -> bool {
        self.close(&mut Table::new(self.marks.len(), 0));
        self.outer.iter().all(|o| self.marks[o.region as usize] & !o.allowed == 0) && self.any.iter().all(|a| self.marks[..a.0 as usize].iter().all(|m| m & self.marks[a.0 as usize] == 0))
    }
    /// Every use of a place, in order.
    pub fn accesses(&self) -> impl Iterator<Item = (u32, &[u32], How, (u32, u32))> { self.accesses.iter().map(|a| (a.root, self.steps(a.steps), a.how, a.at)) }
    /// Is still being said which of them last longer?
    pub fn is_open(&self) -> bool { self.outer.first().is_none_or(|o| o.region != ALWAYS) }
    pub fn is_outer(&self, r: u32) -> bool { r == ALWAYS || self.hidden.contains(&r) || self.outer.iter().any(|o| o.region == r) }
    /// The parameter that a region of the header is for.
    pub fn param_with(&self, region: u32) -> u32 { self.outer.iter().find(|o| o.region == region).map_or(NONE, |o| o.param) }
    /// What gets from one region of the header to another although nothing says that it may, and where.
    pub fn passed(&self) -> Vec<(u32, u32, (u32, u32))> {
        let mut all = vec![];
        for o in &self.outer {
            for i in bits(&[self.marks[o.region as usize] & !o.allowed]) {
                let edge = self.edges.iter().find(|e| e.1 == o.region && e.2 != (0, 0) && self.marks[e.0 as usize] >> i & 1 != 0);
                if let Some(from) = self.outer.get(i as usize + 1) { all.push((from.region, o.region, edge.map_or((0, 0), |e| e.2))) }
            }
        }
        all
    }
    pub fn hush(&mut self, r: u32) { if r != ALWAYS && r < NOBODY { self.quiet.insert(r); } }
    pub fn is_quiet(&self, r: u32) -> bool { !self.quiet.is_empty() && self.quiet.contains(&r) }
    pub fn owned_by(&mut self, r: u32, owner: u32) { self.owner[r as usize] = owner }
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn flow(&mut self, from: u32, to: u32, at: (u32, u32)) {
        debug_assert!(from.max(to) < EACH || from.max(to) == NOBODY, "a lifetime that is new for each call has no region");
        if from != to && from != NOBODY && to != NOBODY { self.edges.push((from, to, at)) } }
    /// How much has been asked for so far.
    pub fn asked(&self) -> usize { self.edges.len() }
    /// Of what was asked for since then, keep only which of these must last for ever.
    pub fn only_ever(&mut self, from: usize, lives: &[u32]) {
        let new = self.edges.split_off(from);
        for l in lives {
            let (mut all, mut i) = (vec![*l], 0);
            while let Some(&r) = all.get(i) {
                i += 1;
                for e in &new { if e.0 == r && !all.contains(&e.1) { all.push(e.1) } }
            }
            if all.contains(&ALWAYS) { self.edges.push((*l, ALWAYS, new[0].2)) }
        }
    }
    /// Find out what is in each region, going round until nothing changes.
    fn close(&mut self, sets: &mut Table) {
        let mut change = true;
        while change {
            change = false;
            for &(from, to, _) in &self.edges {
                let marks = self.marks[to as usize] | self.marks[from as usize];
                change |= marks != std::mem::replace(&mut self.marks[to as usize], marks);
                for w in 0..sets.words {
                    let (a, b) = (sets.rows[from as usize * sets.words + w], &mut sets.rows[to as usize * sets.words + w]);
                    change |= a & !*b != 0;
                    *b |= a;
                }
            }
        }
    }
    pub fn loan(&mut self, r: u32, p: &Place, kind: Kind, at: (u32, u32)) -> u32 {
        let steps = self.add_steps(&p.steps[..p.called.map_or(p.steps.len(), |c| c as usize)]);
        self.loans.push(Loan { root: p.root, steps, mutable: !matches!(kind, Kind::Shared | Kind::Shallow), waits: kind == Kind::Waiting, shallow: kind == Kind::Shallow, at, within: p.within.map(|w| w.1) });
        let loan = self.loans.len() as u32 - 1;
        self.own.push((r, loan));
        loan
    }
    pub fn access(&mut self, root: u32, steps: &[u32], how: How, at: (u32, u32)) -> u32 {
        let steps = self.add_steps(steps);
        self.accesses.push(Access { root, steps, how, at });
        self.accesses.len() as u32 - 1
    }
    fn add_steps(&mut self, steps: &[u32]) -> Steps {
        let from = self.steps.len() as u32;
        self.steps.extend_from_slice(steps);
        (from, from + steps.len() as u32)
    }
    fn steps(&self, (from, to): Steps) -> &[u32] { &self.steps[from as usize..to as usize] }
    fn overlap(&self, l: &Loan, root: u32, steps: Steps) -> bool {
        if l.root != root { return false }
        let (held, accessed) = (self.steps(l.steps), self.steps(steps));
        // That of what a pattern has tested is not about the parts of it, which have their own if they are tested as well.
        if l.shallow && accessed.len() > held.len() { return false }
        held.iter().zip(accessed).all(|(a, b)| meet(*a, *b))
    }
    /// Must the access not happen while the loan is active?
    fn forbids(&self, l: &Loan, a: &Access, begun: bool) -> bool {
        if !self.overlap(l, a.root, a.steps) { return false }
        match a.how {
            // It stands beside the address, so nobody who has borrowed an element minds.
            How::Length if l.steps.1 - l.steps.0 > a.steps.1 - a.steps.0 => false,
            How::Read | How::Length => l.mutable && (begun || !l.waits),
            How::Reserve => l.mutable,
            How::Take => true,
            How::Move => !l.shallow,
            // What is behind a reference stays when the reference goes.
            How::Write | How::Dead => {
                if a.how == How::Dead && l.shallow { return false }
                let n = a.steps.1 - a.steps.0;
                l.within.is_some_and(|w| w >= n) || !self.steps(l.steps).get(n as usize..).is_some_and(|rest| rest.contains(&DEREF))
            }
        }
    }
}

/// What a panic finds: a way in `Flow::ways`, those on it that have a value and a `drop` that may use what
/// is in that, and the regions of these.
#[derive(PartialEq)]
pub(super) struct Left { way: u32, who: Vec<u32>, regions: Vec<u32> }

/// What holds at one place in the graph.
struct Table { words: usize, rows: Vec<u64> }
impl Table {
    fn new(rows: usize, bits: usize) -> Table { let words = bits.div_ceil(64); Table { words, rows: vec![0; rows * words] } }
    fn row(&self, i: usize) -> &[u64] { &self.rows[i * self.words..][..self.words] }
    fn row_mut(&mut self, i: usize) -> &mut [u64] { &mut self.rows[i * self.words..][..self.words] }
    /// Add a row to another. Did that change it?
    fn join(&mut self, i: usize, from: &[u64]) -> bool {
        let mut change = false;
        for (to, from) in self.row_mut(i).iter_mut().zip(from) { change |= from & !*to != 0; *to |= from }
        change
    }
}

impl Flow<'_, '_, '_> {
    /// Check every use of a place against the loans that are active there.
    pub(super) fn solve_loans(&mut self) {
        let mut sets = Table::new(self.l.marks.len(), self.l.loans.len());
        for &(r, l) in &self.l.own { put(sets.row_mut(r as usize), l, true) }
        self.l.close(&mut sets);
        if self.within.is_some() { self.check_closure() } else { self.check_outer() }
        if self.l.loans.is_empty() { return }
        // A panic matters only if a `drop` may then use a loan. What is lent to the caller is looked at in the end.
        let panics = self.ways.iter().any(|w| self.ended(w.0) != NO);
        if !panics { self.no_panics() }
        // For each block, the regions of variables that have no value at its end.
        let empty = if panics || self.events.iter().any(|e| matches!(e, Event::End(..))) { self.settle_ends() } else { Table::new(self.blocks.len(), 0) };
        let live = self.liveness(&empty);
        // After each event, the loans that something has which is still used.
        let count = self.l.loans.len();
        let mut kept = Table::new(self.events.len() + 1, count);
        // The same at the start of each block.
        let mut starts = Table::new(self.blocks.len(), count);
        // How many regions with each loan are alive, and what follows from that.
        let (mut holders, mut alive, mut active) = (vec![0u32; count], vec![0u64; live.words], vec![0u64; kept.words]);
        for i in 0..self.order.len() {
            let b = self.order[i] as usize;
            holders.fill(0);
            alive.fill(0);
            for t in self.blocks[b].to { if t != NONE { for (a, l) in alive.iter_mut().zip(live.row(t as usize)) { *a |= l } } }
            for (a, e) in alive.iter_mut().zip(empty.row(b)) { *a &= !e }
            for r in self.l.outer.iter().map(|o| o.region).chain(self.l.hidden.iter().copied()) { put(&mut alive, r, true) }
            for r in bits(&alive) { for l in bits(sets.row(r as usize)) { holders[l as usize] += 1 } }
            for (l, h) in holders.iter().enumerate() { put(&mut active, l as u32, *h > 0) }
            for e in (self.blocks[b].start..self.blocks[b].end).rev() {
                kept.row_mut(e as usize).copy_from_slice(&active);
                let (regions, on) = self.touched(e);
                for &r in regions {
                    if has(&alive, r) == on || !on && self.l.is_outer(r) { continue }
                    put(&mut alive, r, on);
                    for l in bits(sets.row(r as usize)) {
                        let h = &mut holders[l as usize];
                        if on { *h += 1 } else { *h -= 1 }
                        put(&mut active, l, *h > 0);
                    }
                }
            }
            starts.row_mut(b).copy_from_slice(&active);
        }
        // The loans of each variable.
        let mut of: Vec<(u32, u32)> = self.l.loans.iter().enumerate().map(|(l, loan)| (loan.root, l as u32)).collect();
        of.sort_unstable();
        // Which loans are active, and which of the two-phase ones have begun.
        let mut entry = Table::new(2 * self.blocks.len(), count);
        let (mut change, words) = (true, entry.words);
        let mut s = vec![0u64; 2 * words];
        while change {
            change = false;
            for i in 0..self.order.len() {
                let b = self.order[i] as usize;
                self.enter(b, &entry, &starts, &mut s);
                for e in self.blocks[b].start..self.blocks[b].end { self.advance(e, (&kept, &of), &mut s) }
                for t in self.blocks[b].to {
                    if t != NONE { for k in 0..2 { change |= entry.join(2 * t as usize + k, &s[k * words..][..words]) } }
                }
            }
        }
        let mut told = vec![];
        for i in 0..self.order.len() {
            let b = self.order[i];
            self.enter(b as usize, &entry, &starts, &mut s);
            for e in self.blocks[b as usize].start..self.blocks[b as usize].end {
                match self.events[e as usize] {
                    Event::Check(a) => {
                        let a = &self.l.accesses[a as usize];
                        let clash = bits(&s[..words]).find(|&l| self.l.forbids(&self.l.loans[l as usize], a, has(&s[words..], l)));
                        if clash.is_some() && let Some(node) = self.kept(a.root, self.sure) { self.keeps.push(node) }
                        else if let Some(l) = clash { self.clash(l, a.how, a.at, (b, e), &sets, &mut told) }
                    }
                    Event::Start(l) => {
                        let this = &self.l.loans[l as usize];
                        let other = bits(&s[..words]).find(|&o| o != l && self.l.overlap(&self.l.loans[o as usize], this.root, this.steps));
                        if let Some(o) = other {
                            let (this, other) = (this.at, self.l.loans[o as usize].at);
                            if other.0 < this.0 { self.clash(o, How::Take, this, (b, e), &sets, &mut told) } else {
                                let m = format!("`{}` is borrowed mutably for the same call, so it cannot be borrowed again here", self.text(this));
                                self.diags.push(diag("borrow-conflict", other.0, other.1, m));
                            }
                        }
                    }
                    Event::Leave(i) if s[..words].iter().any(|w| *w != 0) => {
                        for (l, at) in self.left_lent(i, &s[..words], &sets) {
                            if let Some(node) = self.kept(self.l.loans[l as usize].root, self.sure) { self.keeps.push(node); continue }
                            self.clash(l, How::Dead, at, (b, e.wrapping_sub(1)), &sets, &mut told);
                            break;
                        }
                    }
                    _ => {}
                }
                self.advance(e, (&kept, &of), &mut s);
            }
        }
        // A lifetime from outside goes on wherever the body is left, also where it panics or never ends: nothing in here lasts for that.
        if is_constant(self.tt, self.sym) { return }
        let mut given = vec![0u64; words];
        for r in self.l.outer.iter().map(|o| o.region).chain(self.l.hidden.iter().copied()).chain([ALWAYS]) { for (g, w) in given.iter_mut().zip(sets.row(r as usize)) { *g |= w } }
        for l in bits(&given) {
            let loan = &self.l.loans[l as usize];
            let root = loan.root;
            if root == NONE || !self.l.forbids(loan, &Access { root, steps: (0, 0), how: How::Dead, at: (0, 0) }, true) { continue }
            if let Some(node) = self.kept(root, self.sure) { self.keeps.push(node) } else { self.clash(l, How::Dead, (0, 0), (NONE, 0), &sets, &mut told) }
        }
    }
    /// Nothing depends on where a panic may happen, and most places are such.
    fn no_panics(&mut self) {
        // The blocks have their events one after another, in this order.
        let (mut from, mut to) = (0, 0);
        let mut keep = |events: &mut [Event], end: u32| {
            while from < end as usize {
                if !matches!(events[from], Event::Panic(_)) { events[to] = events[from]; to += 1 }
                from += 1;
            }
            to as u32
        };
        for i in &self.order {
            let b = &mut self.blocks[*i as usize];
            if b.end < b.start { continue }
            (b.start, b.end) = (keep(&mut self.events, b.start), keep(&mut self.events, b.end));
        }
        let end = self.events.len() as u32;
        let all = keep(&mut self.events, end);
        self.events.truncate(all as usize);
    }
    /// The regions that get a value or are used by this event, and whether they are used.
    fn touched(&self, e: u32) -> (&[u32], bool) {
        match &self.events[e as usize] {
            Event::Def(r) => (std::slice::from_ref(r), false),
            Event::Use(r, _) => (std::slice::from_ref(r), true),
            Event::Leave(i) => (&self.left[*i as usize].regions, true),
            _ => (&[], true),
        }
    }
    /// Of the active loans, one of something that goes away after a panic while what has the loan may still be
    /// looked at: by its own `drop` or by one that comes later.
    fn left_lent(&self, i: u32, active: &[u64], sets: &Table) -> Vec<(u32, (u32, u32))> {
        let left = &self.left[i as usize];
        let next = |w: u32| Some(w).filter(|n| *n != NONE);
        let chain: Vec<u32> = std::iter::successors(next(left.way), |w| next(self.ways[*w as usize].1)).map(|w| self.ways[w as usize].0).collect();
        bits(active).filter_map(|l| {
            let loan = &self.l.loans[l as usize];
            let from = chain.iter().position(|v| *v == loan.root).unwrap_or(chain.len());
            let dead = Access { root: loan.root, steps: (0, 0), how: How::Dead, at: (0, 0) };
            let holds = |r: &u32| has(sets.row(*r as usize), l);
            let used = || chain[from..].iter().any(|v| left.who.contains(v) && self.regions_of(self.ended(*v)).iter().any(holds));
            (self.l.forbids(loan, &dead, true) && used()).then(|| (l, self.held_by(loan.root).1))
        }).collect()
    }

    fn enter(&self, b: usize, entry: &Table, starts: &Table, s: &mut [u64]) {
        for (k, half) in s.chunks_mut(entry.words).enumerate() {
            for (i, w) in half.iter_mut().enumerate() { *w = entry.row(2 * b + k)[i] & starts.row(b)[i] }
        }
    }
    fn advance(&self, e: u32, (kept, of): (&Table, &[(u32, u32)]), s: &mut [u64]) {
        let (active, begun) = s.split_at_mut(kept.words);
        match self.events[e as usize] {
            Event::Issue(l) => { put(active, l, true); put(begun, l, false) }
            Event::Start(l) => put(begun, l, true),
            Event::Check(a) => {
                let a = &self.l.accesses[a as usize];
                // Whatever was borrowed from what was there is not there any more.
                if a.how == How::Dead || a.how == How::Write && a.steps.0 == a.steps.1 {
                    for (_, l) in of[of.partition_point(|o| o.0 < a.root)..].iter().take_while(|o| o.0 == a.root) { put(active, *l, false) }
                }
            }
            _ => {}
        }
        for (i, k) in kept.row(e as usize).iter().enumerate() { active[i] &= k; begun[i] &= k }
    }

    /// Make a use of each `End` at which the variable may still have its value, and find out for each `Panic` which
    /// may. As in rustc, its regions matter only where it may have one: gives those that do not at the end of each block.
    fn settle_ends(&mut self) -> Table {
        // In order, each once: most have several ends.
        let mut seen: Vec<u64> = vec![];
        for v in self.events.iter().filter_map(|e| if let Event::End(_, v) = e { Some(*v) } else { None }).chain(self.ways.iter().map(|w| w.0).filter(|v| self.ended(*v) != NO)) {
            if seen.len() <= v as usize / 64 { seen.resize(v as usize / 64 + 1, 0) }
            put(&mut seen, v, true);
        }
        let roots: Vec<u32> = bits(&seen).collect();
        // By the first region of each.
        let mut first: Vec<(u32, u32)> = roots.iter().enumerate().map(|(i, v)| (self.regions_of(self.held_by(*v).0)[0], i as u32)).collect();
        first.sort_unstable();
        let index = |v: u32| roots.binary_search(&v).ok().map(|i| i as u32);
        let step = |e: Event, s: &mut [u64]| match e {
            Event::Def(r) => for f in &first[first.partition_point(|f| f.0 < r)..] { if f.0 == r { put(s, f.1, true) } else { break } },
            Event::Gone(v) => if let Some(i) = index(v) { put(s, i, false) },
            _ => {}
        };
        let mut has_value = Table::new(self.blocks.len(), roots.len());
        // Parameters have one from the start.
        let mut defined = vec![false; self.l.marks.len()];
        for e in &self.events { if let Event::Def(r) = e { defined[*r as usize] = true } }
        for (r, i) in &first { if self.l.is_outer(*r) || !defined[*r as usize] { put(has_value.row_mut(0), *i, true) } }
        let (mut change, mut s) = (true, vec![0u64; has_value.words]);
        while change {
            change = false;
            for &i in &self.order {
                let b = &self.blocks[i as usize];
                s.copy_from_slice(has_value.row(i as usize));
                for e in b.start..b.end { step(self.events[e as usize], &mut s) }
                for t in b.to { if t != NONE { change |= has_value.join(t as usize, &s) } }
            }
        }
        let mut empty = Table::new(self.blocks.len(), self.l.marks.len());
        let mut left: Vec<Left> = vec![];
        let mut last: HashMap<u32, u32> = HashMap::new();
        for i in 0..self.order.len() {
            let b = self.order[i] as usize;
            s.copy_from_slice(has_value.row(b));
            for e in self.blocks[b].start..self.blocks[b].end {
                let e = e as usize;
                match self.events[e] {
                    Event::End(r, v) => self.events[e] = if index(v).is_some_and(|i| has(&s, i)) { Event::Use(r, self.held_by(v).1) } else { Event::Gone(v) },
                    Event::Panic(way) => {
                        let (mut who, mut at) = (vec![], way);
                        while at != NONE {
                            let (v, next) = self.ways[at as usize];
                            if index(v).is_some_and(|i| has(&s, i)) { who.push(v) }
                            at = next;
                        }
                        // Mostly the same as at the last one on this way.
                        let k = match last.get(&way) { Some(k) if left[*k as usize].who == who => *k, _ => {
                            let regions = who.iter().flat_map(|v| self.regions_of(self.ended(*v)).to_vec()).collect();
                            left.push(Left { way, who, regions });
                            left.len() as u32 - 1
                        } };
                        last.insert(way, k);
                        self.events[e] = Event::Leave(k);
                    }
                    other => step(other, &mut s),
                }
            }
            for (i, v) in roots.iter().enumerate() {
                if !has(&s, i as u32) { for r in self.regions_of(self.held_by(*v).0) { put(empty.row_mut(b), *r, true) } }
            }
        }
        self.left = left;
        empty
    }
    /// For each block, the regions that may be used from its start on.
    fn liveness(&self, empty: &Table) -> Table {
        let regions = self.l.marks.len();
        let (mut live, mut defs) = (Table::new(self.blocks.len(), regions), Table::new(self.blocks.len(), regions));
        for &b in &self.order {
            for e in self.blocks[b as usize].start..self.blocks[b as usize].end {
                let (regions, on) = self.touched(e);
                for &r in regions { if !on { put(defs.row_mut(b as usize), r, true) } else if !has(defs.row(b as usize), r) { put(live.row_mut(b as usize), r, true) } }
            }
        }
        let mut change = true;
        while change {
            change = false;
            for &b in self.order.iter().rev() {
                for t in self.blocks[b as usize].to {
                    if t == NONE { continue }
                    for w in 0..live.words {
                        let new = live.rows[t as usize * live.words + w] & !defs.rows[b as usize * live.words + w] & !empty.row(b as usize).get(w).unwrap_or(&0);
                        let old = &mut live.rows[b as usize * live.words + w];
                        change |= new & !*old != 0;
                        *old |= new;
                    }
                }
            }
        }
        live
    }

    /// The node of this temporary value, if it lasts for ever when it must. One that is changed does not.
    fn kept(&self, root: u32, sure: u32) -> Option<u32> {
        let node = self.made[self.made.binary_search_by_key(&root, |v| v.0).ok()?].1;
        let changed = || self.l.loans.iter().any(|l| l.root == root && l.mutable);
        (self.lasts_anyway(node, sure) && (!changed() || self.is_empty(node))).then_some(node)
    }

    // -------------------------------------------- Reporting

    /// The line of the file that `at` is on.
    fn line(&self, at: u32) -> u32 { self.first_line + self.p.lx.lines.partition_point(|&l| l <= at) as u32 }

    /// The parameter that has the first of these lifetimes.
    fn param_of(&self, marks: u64) -> u32 { self.l.outer.get(marks.trailing_zeros() as usize + 1).map_or(NONE, |o| o.param) }
    pub(super) fn param_name(&self, param: u32) -> String { self.c.decls.get(param as usize).map_or("a parameter".into(), |d| format!("`{}`", self.text((d.start, d.end)))) }

    /// Which of the values that the one with region `r` may be is it about?
    fn origin(&self, mut r: u32, mut at: (u32, u32), is: impl Fn(u32) -> bool) -> (u32, u32) {
        // What is put into a place can come from there.
        for _ in 0..32 {
            let from = |j: &(Val, Val, (u32, u32))| {
                let i = self.regions_of(j.0).iter().position(|x| *x == r)?;
                self.regions_of(j.1).get(i).copied().filter(|r| is(*r)).map(|r| (r, j.2))
            };
            if let Some(j) = self.l.joins.iter().find_map(from) { (r, at) = j } else { break }
        }
        at
    }

    /// The regions that get what is in these, without going through some.
    fn reached(&self, mut all: Vec<u32>, stop: impl Fn(u32) -> bool) -> Vec<u32> {
        let mut i = 0;
        while let Some(&r) = all.get(i) {
            i += 1;
            if !stop(r) { for e in &self.l.edges { if e.0 == r && !all.contains(&e.1) { all.push(e.1) } } }
        }
        all
    }

    /// The regions whose loans get into this one.
    pub(super) fn sources(&self, to: u32) -> Vec<u32> {
        let (mut all, mut i) = (vec![to], 0);
        while let Some(&r) = all.get(i) {
            i += 1;
            for e in &self.l.edges { if e.1 == r && !all.contains(&e.0) { all.push(e.0) } }
        }
        all
    }

    /// Check what gets a lifetime of the header, for which a loan of this function's own is not
    /// good enough, nor another lifetime that may be shorter.
    fn check_outer(&mut self) {
        for i in 0..self.l.outer.len() {
            let Outer { region, param, allowed } = self.l.outer[i];
            let bad = self.l.marks[region as usize] & !allowed;
            if bad == 0 { continue }
            let mut found = false;
            for k in 0..=self.l.edges.len() {
                // If no place says it, say it for the whole.
                let (from, to, at) = if let Some(e) = self.l.edges.get(k) { *e } else if !found { let at = self.span(self.body).0; (region, region, (at, at + 1)) } else { break };
                if to != region || at == (0, 0) || self.l.marks[from as usize] & bad == 0 { continue }
                found = true;
                let bad = self.l.marks[from as usize] & bad;
                let returned = self.l.returned.iter().any(|r| r.1 == at && self.regions_of(r.0).contains(&from));
                let of = self.l.outer.iter().skip(1).enumerate().filter(|(i, _)| bad >> i & 1 != 0).map(|(_, o)| o.region).collect();
                let reached = self.reached(of, |r| r == region);
                let at = self.origin(from, at, |r| self.l.marks[r as usize] & bad != 0 && reached.contains(&r));
                let borrows = format!("this is borrowed from {}", self.param_name(self.param_of(bad)));
                let (code, m) = if region == ALWAYS && !returned {
                    ("borrowed-too-short", format!("{borrows}, but a `'static` reference must last for ever, as a literal does"))
                } else if returned {
                    let allowed = if region == ALWAYS { "lasts for ever".into() } else { format!("is borrowed from {}", self.param_name(param)) };
                    ("wrong-lifetime", format!("{borrows}, but the function says that what it returns {allowed}; give the result and that parameter the same lifetime"))
                } else {
                    ("wrong-lifetime", format!("{borrows}, which may not last as long as what {} refers to; give both the same lifetime, or use a new variable", self.param_name(param)))
                };
                let fix = if returned { self.name_lifetime(bad) } else { None };
                if !self.diags.iter().any(|d| d.code == code && (d.start, d.end) == at) { self.diags.push(diag_fix(code, at.0, at.1, m, fix)) }
            }
        }
        // What was there before cannot be about a lifetime that is any.
        for &(r, at) in &self.l.any {
            let own = self.l.marks[r as usize];
            if self.l.marks[..r as usize].iter().any(|m| m & own != 0) && !self.diags.iter().any(|d| (d.start, d.end) == at) {
                self.diags.push(diag("wrong-lifetime", at.0, at.1, "the function that is called needs this for every lifetime, but here it is only so for one".into()));
            }
        }
        // What is hidden has lifetimes of its own, each of which must be one that the header has.
        for &r in &self.l.hidden {
            let marks = self.l.marks[r as usize];
            if self.l.outer.iter().any(|o| marks & !o.allowed == 0) { continue }
            let at = self.l.edges.iter().find(|e| e.1 == r && e.2 != (0, 0) && self.l.marks[e.0 as usize] != 0).map_or_else(|| { let at = self.span(self.body).0; (at, at + 1) }, |e| e.2);
            let m = format!("one part of this is borrowed from {} and from others; give them the same lifetime", self.param_name(self.param_of(marks)));
            self.diags.push(diag("wrong-lifetime", at.0, at.1, m));
        }
    }
    /// Give the parameter in `marks` the lifetime of the result, if that has a name and the
    /// parameter has none.
    fn name_lifetime(&self, marks: u64) -> Option<Fix> {
        let decl = self.c.decls.get(self.param_of(marks) as usize)?;
        let src = std::str::from_utf8(self.p.lx.src).ok()?;
        let result = src[..self.span(self.body).0 as usize].rsplit_once("->")?.1.trim_start().strip_prefix("&'")?;
        let name = &result[..result.find(|c: char| !c.is_alphanumeric() && c != '_')?];
        let ty = src[decl.end as usize..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('&')?;
        if name == "static" || marks.count_ones() != 1 || ty.trim_start().starts_with('\'') { return None }
        Some(insert((src.len() - ty.len()) as u32, &format!("'{name} "), "give it the lifetime of the result"))
    }

    /// The next use of something that has the loan, after an event of a block; none after the end of all.
    fn next_use(&self, loan: u32, (b, e): (u32, u32), sets: &Table) -> Option<(u32, (u32, u32))> {
        if b == NONE { return None }
        // A panic last: that it matters is the least expected.
        let mut panic = None;
        let mut seen = vec![false; self.blocks.len()];
        let mut work = std::collections::VecDeque::from([(b, e.wrapping_add(1))]);
        while let Some((b, from)) = work.pop_front() {
            for e in from..self.blocks[b as usize].end {
                if let Event::Use(r, at) = self.events[e as usize] && has(sets.row(r as usize), loan) { return Some((r, at)) }
                if panic.is_none() && let Event::Leave(i) = self.events[e as usize] {
                    let who = self.left[i as usize].who.iter();
                    panic = who.filter_map(|v| self.regions_of(self.ended(*v)).iter().find(|r| has(sets.row(**r as usize), loan)).map(|r| (*r, self.held_by(*v).1))).next();
                }
            }
            for t in self.blocks[b as usize].to {
                if t != NONE && !std::mem::replace(&mut seen[t as usize], true) { work.push_back((t, self.blocks[t as usize].start)) }
            }
        }
        panic
    }

    fn clash(&mut self, loan: u32, how: How, at: (u32, u32), event: (u32, u32), sets: &Table, told: &mut Vec<(u32, u32)>) {
        let l = &self.l.loans[loan as usize];
        // Once for each place in the text, and once for each loan of what ends too soon.
        let key = if how == How::Dead { (NONE, loan) } else { at };
        // Assigning to `v[0]` first borrows `v`.
        if told.contains(&key) || how == How::Write && told.iter().any(|t| t.0 == at.0) { return }
        told.push(key);
        let (root, borrow, mutable) = (l.root, l.at, l.mutable);
        let given = self.l.returned.iter().find_map(|(v, at)| self.regions_of(*v).iter().find(|r| has(sets.row(**r as usize), loan)).map(|r| (*r, *at)));
        let returned = given.is_some();
        let next = self.next_use(loan, event, sets);
        let place = self.c.decls.get(root as usize).map(|d| self.text((d.start, d.end)));
        // What a closure keeps lasts longer than each call.
        let keep = self.within.as_ref().and_then(|w| {
            let i = self.c.inner[w.number].keeps.iter().map(|k| k.decl).find(|d| self.regions_of(self.held[*d as usize]).iter().any(|r| self.l.is_outer(*r) && has(sets.row(*r as usize), loan)))?;
            Some(self.text((self.c.decls[i as usize].start, self.c.decls[i as usize].end)))
        });
        // How the borrow is used later.
        let later = match next {
            _ if returned => "and may be returned".to_string(),
            Some((r, _)) if self.l.owner[r as usize] == LOOP => format!("by the loop on line {} until it ends", self.line(self.span_of_loop(r).0)),
            Some((_, u)) if u.0 <= at.0 && u.1 >= at.1 => "by the call, macro, operator or `match` around it".to_string(),
            Some((r, u)) => {
                let holder = self.c.decls.get(self.l.owner[r as usize] as usize).map_or(String::new(), |d| format!(" through `{}`", self.text((d.start, d.end))));
                format!("and used again{holder} on line {}", self.line(u.0))
            }
            None => match &keep { Some(k) => format!("by `{k}`, which the closure keeps"), None => "by a parameter".to_string() },
        };
        let by_loop = next.is_some_and(|(r, _)| self.l.owner[r as usize] == LOOP) && !returned;
        let held = self.text(borrow);
        if how == How::Dead {
            // Not what has it by way of the header, whose lifetimes get all that is returned.
            let reached = self.reached(self.l.own.iter().filter(|o| o.1 == loan).map(|o| o.0).collect(), |r| self.l.is_outer(r));
            let goal = given.map(|(r, at)| self.origin(r, at, |r| reached.contains(&r)));
            let constant = is_constant(self.tt, self.sym);
            let (code, at, m) = match (place, goal) {
                // Rust gives some of those a place that lasts.
                (None, _) if constant => ("unsupported", borrow, "in a constant, `&` of a temporary value is only supported where the reference is itself a part of the value".into()),
                (None, _) if self.kept(root, crate::consts::IN_RUST).is_some() =>
                    ("unsupported", borrow, "Rust keeps this value for ever, but Pon only does so for numbers, text and what is made of them, with no statement or branch in it; put it into a variable that lasts long enough, or write the `&` right before the value, as in `{ f(); &2 }` instead of `&{ f(); 2 }`".into()),
                (None, _) if self.p.nodes.iter().any(|n| n.kind == K::Ref && (n.start, n.end) == borrow && crate::consts::formats(self.p, self.node(n.a))) && self.only_literals(borrow) =>
                    ("unsupported", borrow, "Rust keeps some of what `format_args!` makes for ever, but Pon does not; print it right away, or make a `String` of it with `format!`".into()),
                (Some(p), Some(g)) if returned => ("returns-local-reference", g, format!("this returns a reference to `{p}`, which is gone when the function ends; return the value itself")),
                (None, Some(g)) if returned => ("returns-local-reference", g, "this returns a reference to a temporary value, which is gone when the function ends; return the value itself".into()),
                (Some(p), _) if next.is_none() && reached.contains(&ALWAYS) => ("borrowed-too-short", borrow, format!("`{p}` does not live long enough: it goes away at the end of the block it is declared in, but a `'static` reference to it is needed here, which lasts for ever, as a literal does")),
                (Some(p), _) => ("borrowed-too-short", borrow, format!("`{p}` does not live long enough: it goes away at the end of the block it is declared in, but is borrowed here {later}; {}", if next.is_some() || returned { "declare it further out" } else if keep.is_some() { "declare it outside of the closure" } else { "use a new variable instead of the parameter" })),
                // In Rust it lasts.
                (None, _) if self.p.nodes.iter().any(|n| n.kind == K::Ref && (n.start, n.end) == borrow && n.op & SOMETIMES != 0) =>
                    ("unsupported", borrow, super::ONLY_SOMETIMES.into()),
                (None, _) => ("borrowed-too-short", borrow, format!("this value is temporary and goes away at the end of the statement, but is borrowed {later}; put it into a variable first, with `let`")),
            };
            self.diags.push(diag(code, at.0, at.1, m));
            return;
        }
        if self.c.coarse.iter().any(|c| *c == borrow || *c == at) { return self.diags.push(diag("unsupported", at.0, at.1, format!("{}; put the part that it uses into a variable before it", super::MORE))) }
        let name = self.text(at);
        let since = if by_loop { String::new() } else { format!(" on line {}", self.line(borrow.0)) };
        let (code, m) = if how == How::Write {
            let place = place.unwrap_or(held);
            ("assign-while-borrowed", format!("this changes `{place}`, which is borrowed{since} {later}"))
        } else {
            let how = match how { How::Move => "moved", How::Take if !mutable => "changed", _ => "used" };
            ("borrow-conflict", format!("`{name}` cannot be {how} here, because `{held}` is borrowed{since} {later}"))
        };
        self.diags.push(diag(code, at.0, at.1, m));
    }
    /// Are all values literals that the `format_args!` with this closure borrows? rustc makes them a part of its text, and Pon does too, but not
    /// where a macro gave them.
    fn only_literals(&self, closure: (u32, u32)) -> bool {
        let child = |i: u32| self.node(self.p.extra[i as usize]);
        let Some(values) = self.p.nodes.iter().filter(|n| n.kind == K::Call && n.c == 2).find_map(|n| {
            let last = child(n.b + 1);
            (last.kind == K::Ref && (last.start, last.end) == closure).then(|| child(n.b)).filter(|v| v.kind == K::Ref).map(|v| self.node(v.a))
        }) else { return false };
        values.kind == K::Tuple && (values.a..values.a + values.b).all(|i| { let v = child(i); v.kind == K::Ref && matches!(self.node(v.a).kind, K::Str | K::Lit) })
    }
    /// Where the head of the loop stands that a region is for.
    fn span_of_loop(&self, r: u32) -> (u32, u32) {
        self.events.iter().find_map(|e| match e { Event::Use(u, at) if *u == r => Some(*at), _ => None }).unwrap_or_default()
    }
}
