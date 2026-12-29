//! How long borrows last, as rustc's NLL finds out.
//!
//! Every variable and value that holds a reference has a region: the set of loans
//! that may be in it, wherever in the function they were put there. A loan is active
//! from where it is made, along every path on which something that has it may still be
//! used, until its place gets a new value. Meanwhile its place must be left alone.
use super::*;

/// Regions that every function has: what it returns, and what must last for ever.
pub(super) const RET: u32 = 0;
pub(super) const ALWAYS: u32 = 1;
/// Where the owner of a region is not a declaration: what a `for` goes over.
pub(super) const LOOP: u32 = NONE - 1;
/// The mark of constants that the function keeps for its own time only. The others are
/// its parameters.
const FRAME: u16 = 1 << 8;

/// What happens to a place, as far as loans of it care.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum How {
    Read,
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
struct Loan { root: u32, steps: Steps, mutable: bool, waits: bool, at: (u32, u32) }

/// Where a reference must be good enough for more than this function.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Goal {
    Return,
    /// The parameter with this number.
    Param(u32),
    /// Text that must last for ever: written so, or because it goes into a field or element.
    Static, Kept,
    /// A part of the result that may borrow only from these parameters.
    Part(u8),
}

#[derive(Default)]
pub(super) struct Loans {
    loans: Vec<Loan>,
    accesses: Vec<Access>,
    steps: Vec<u32>,
    /// Whether the next region belongs to it: that of what is behind a reference to references,
    /// such as a `&&str`.
    pub pair: Vec<bool>,
    /// A declaration, `LOOP` or NONE.
    owner: Vec<u32>,
    marks: Vec<u16>,
    /// The loans that are made for a region.
    own: Vec<(u32, u32)>,
    /// Everything in the first region is also in the second.
    edges: Vec<(u32, u32)>,
    goals: Vec<(u32, Goal, (u32, u32))>,
    /// Values that are one of several: the region of the whole, that of this one, and
    /// where that stands.
    pub joins: Vec<(u32, u32, (u32, u32))>,
    /// The regions of the parameters, by number.
    params: Vec<u32>,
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
    pub fn region(&mut self, owner: u32, pair: bool) -> u32 {
        for p in if pair { &[true, false][..] } else { &[false] } {
            self.pair.push(*p);
            self.owner.push(owner);
            self.marks.push(0);
        }
        self.pair.len() as u32 - 1 - pair as u32
    }
    /// The region of parameter number `i`.
    pub fn param(&mut self, i: u32, r: u32, borrows: bool) {
        self.params.resize(self.params.len().max(i as usize + 1), NONE);
        self.params[i as usize] = r;
        if borrows { self.marks[r as usize] = 1 << i }
    }
    pub fn is_param(&self, i: u32) -> bool { self.params.get(i as usize).is_some_and(|r| *r != NONE) }
    pub fn owned_by(&mut self, r: u32, owner: u32) { self.owner[r as usize] = owner }
    pub fn frame(&mut self, r: u32) { self.marks[r as usize] |= FRAME }
    pub fn flow(&mut self, from: u32, to: u32) { if from != NONE && to != NONE && from != to { self.edges.push((from, to)) } }
    pub fn goal(&mut self, r: u32, goal: Goal, at: (u32, u32)) {
        if r == NONE { return }
        self.goals.push((r, goal, at));
        self.flow(r, match goal { Goal::Return | Goal::Part(_) => RET, Goal::Param(i) => self.params[i as usize], _ => ALWAYS });
    }
    pub fn loan(&mut self, r: u32, p: &Place, kind: Kind, at: (u32, u32)) -> u32 {
        let steps = self.add_steps(&p.steps[..p.called.map_or(p.steps.len(), |c| c as usize)]);
        self.loans.push(Loan { root: p.root, steps, mutable: kind != Kind::Shared, waits: kind == Kind::Waiting, at });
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
    fn overlap(&self, l: &Loan, root: u32, steps: Steps) -> bool { l.root == root && self.steps(l.steps).iter().zip(self.steps(steps)).all(|(a, b)| a == b) }
    /// Must the access not happen while the loan is active?
    fn forbids(&self, l: &Loan, a: &Access, begun: bool) -> bool {
        if !self.overlap(l, a.root, a.steps) { return false }
        match a.how {
            How::Read => l.mutable && (begun || !l.waits),
            How::Reserve => l.mutable,
            How::Take | How::Move => true,
            // What is behind a reference stays when the reference goes.
            How::Write | How::Dead => !self.steps(l.steps).get((a.steps.1 - a.steps.0) as usize..).is_some_and(|rest| rest.contains(&DEREF)),
        }
    }
}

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
        let sets = self.close();
        self.check_goals(&sets);
        if self.l.loans.is_empty() { return }
        let live = self.liveness();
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
            for r in self.universal() { put(&mut alive, r, true) }
            for r in bits(&alive) { for l in bits(sets.row(r as usize)) { holders[l as usize] += 1 } }
            for (l, h) in holders.iter().enumerate() { put(&mut active, l as u32, *h > 0) }
            for e in (self.blocks[b].start..self.blocks[b].end).rev() {
                kept.row_mut(e as usize).copy_from_slice(&active);
                let (r, on) = match self.events[e as usize] { Event::Def(r) => (r, false), Event::Use(r, _) => (r, true), _ => continue };
                for r in r..=r + self.l.pair[r as usize] as u32 {
                    if has(&alive, r) == on || !on && self.is_universal(r) { continue }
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
        // Which loans are active, and which of the two-phase ones have begun.
        let mut entry = Table::new(2 * self.blocks.len(), count);
        let (mut change, words) = (true, entry.words);
        let mut s = vec![0u64; 2 * words];
        while change {
            change = false;
            for i in 0..self.order.len() {
                let b = self.order[i] as usize;
                self.enter(b, &entry, &starts, &mut s);
                for e in self.blocks[b].start..self.blocks[b].end { self.advance(e, &kept, &mut s) }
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
                        if let Some(l) = clash { self.clash(l, a.how, a.at, (b, e), &sets, &mut told) }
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
                    _ => {}
                }
                self.advance(e, &kept, &mut s);
            }
        }
    }

    fn universal(&self) -> impl Iterator<Item = u32> + '_ { std::iter::once(RET).chain(self.l.params.iter().copied().filter(|r| *r != NONE)) }
    fn is_universal(&self, r: u32) -> bool { r == RET || self.l.params.contains(&r) }

    fn enter(&self, b: usize, entry: &Table, starts: &Table, s: &mut [u64]) {
        for (k, half) in s.chunks_mut(entry.words).enumerate() {
            for (i, w) in half.iter_mut().enumerate() { *w = entry.row(2 * b + k)[i] & starts.row(b)[i] }
        }
    }
    fn advance(&self, e: u32, kept: &Table, s: &mut [u64]) {
        let (active, begun) = s.split_at_mut(kept.words);
        match self.events[e as usize] {
            Event::Issue(l) => { put(active, l, true); put(begun, l, false) }
            Event::Start(l) => put(begun, l, true),
            Event::Check(a) => {
                let a = &self.l.accesses[a as usize];
                // Whatever was borrowed from what was there is not there any more.
                if a.how == How::Dead || a.how == How::Write && a.steps.0 == a.steps.1 {
                    for (l, loan) in self.l.loans.iter().enumerate() { if loan.root == a.root { put(active, l as u32, false) } }
                }
            }
            _ => {}
        }
        for (i, k) in kept.row(e as usize).iter().enumerate() { active[i] &= k; begun[i] &= k }
    }

    /// The loans in each region, and the marks.
    fn close(&mut self) -> Table {
        let mut sets = Table::new(self.l.pair.len(), self.l.loans.len());
        for &(r, l) in &self.l.own { put(sets.row_mut(r as usize), l, true) }
        let mut change = true;
        while change {
            change = false;
            for &(from, to) in &self.l.edges {
                let marks = self.l.marks[to as usize] | self.l.marks[from as usize];
                change |= marks != std::mem::replace(&mut self.l.marks[to as usize], marks);
                for w in 0..sets.words {
                    let (a, b) = (sets.rows[from as usize * sets.words + w], &mut sets.rows[to as usize * sets.words + w]);
                    change |= a & !*b != 0;
                    *b |= a;
                }
            }
        }
        sets
    }

    /// For each block, the regions that may be used from its start on.
    fn liveness(&self) -> Table {
        let regions = self.l.pair.len();
        let (mut live, mut defs) = (Table::new(self.blocks.len(), regions), Table::new(self.blocks.len(), regions));
        for &b in &self.order {
            for e in self.blocks[b as usize].start..self.blocks[b as usize].end {
                let (r, on) = match self.events[e as usize] { Event::Def(r) => (r, false), Event::Use(r, _) => (r, true), _ => continue };
                for r in r..=r + self.l.pair[r as usize] as u32 {
                    if !on { put(defs.row_mut(b as usize), r, true) } else if !has(defs.row(b as usize), r) { put(live.row_mut(b as usize), r, true) }
                }
            }
        }
        let mut change = true;
        while change {
            change = false;
            for &b in self.order.iter().rev() {
                for t in self.blocks[b as usize].to {
                    if t == NONE { continue }
                    for w in 0..live.words {
                        let new = live.rows[t as usize * live.words + w] & !defs.rows[b as usize * live.words + w];
                        let old = &mut live.rows[b as usize * live.words + w];
                        change |= new & !*old != 0;
                        *old |= new;
                    }
                }
            }
        }
        live
    }

    // -------------------------------------------- Reporting

    /// The line of the file that `at` is on.
    fn line(&self, at: u32) -> u32 { self.first_line + self.p.lx.lines.partition_point(|&l| l <= at) as u32 }

    /// The name of the parameter with the lowest number in `marks`.
    fn param_name(&self, marks: u16) -> String {
        let d = self.c.decls[marks.trailing_zeros() as usize];
        self.text((d.start, d.end))
    }

    /// Which of the values that the one in region `r` may be is it about?
    fn origin(&self, mut r: u32, mut at: (u32, u32), is: impl Fn(u32) -> bool) -> (u32, u32) {
        // What is put into a place can come from there.
        for _ in 0..32 { if let Some(j) = self.l.joins.iter().find(|j| j.0 == r && is(j.1)) { (r, at) = (j.1, j.2) } else { break } }
        at
    }

    /// Check what goes to where a loan of this function's own would not be good enough.
    fn check_goals(&mut self, sets: &Table) {
        for i in 0..self.l.goals.len() {
            let (r, goal, at) = self.l.goals[i];
            let marks = self.l.marks[r as usize];
            let allowed = match goal {
                Goal::Return => self.c.from as u16,
                // Which of several lifetimes in it would be meant is not known.
                Goal::Param(i) => self.c.same[i as usize] as u16 & !((self.c.mixed as u16) & 1 << i) | FRAME,
                _ => 0,
            };
            let bad = match goal {
                // That it is outside of the whole result is told for that.
                Goal::Part(from) => marks & self.c.from as u16 & !(from as u16),
                _ => marks & !allowed,
            };
            let loan = bits(sets.row(r as usize)).next().filter(|_| matches!(goal, Goal::Static | Goal::Kept));
            if bad == 0 && loan.is_none() { continue }
            let at = self.origin(r, at, |r| if loan.is_some() { has(sets.row(r as usize), loan.unwrap_or(0)) } else { self.l.marks[r as usize] & bad != 0 });
            let from = match loan {
                _ if bad & (FRAME - 1) != 0 => Some(self.param_name(bad)),
                Some(l) => { let l = &self.l.loans[l as usize]; self.c.decls.get(l.root as usize).map(|d| self.text((d.start, d.end))) }
                None => None,
            };
            let borrows = from.map_or("this is only borrowed".to_string(), |n| format!("this is borrowed from `{n}`"));
            let (code, m) = match goal {
                Goal::Kept => ("unsupported", format!("{borrows}, and only text that lasts for ever, such as a literal, can be kept as `&str` in a field, array or vector, or behind a `&mut`; keep a `String` instead, made with `.to_string()`")),
                Goal::Static => ("borrowed-too-short", format!("{borrows}, but a `&'static str` must last for ever, as a literal does")),
                Goal::Part(_) => ("unsupported", format!("{borrows}, but may become a part of the result with another lifetime; that is only looked at where the result is put together, as in `(a, b)` or `Err(e)`; do that at the end, or give both parts the same lifetime")),
                Goal::Return if bad == FRAME => ("unsupported", "returning a reference to a constant is not supported; return the value itself".into()),
                Goal::Return => {
                    let allowed = if self.c.from == 0 { "lasts for ever".to_string() } else { format!("is borrowed from `{}`", self.param_name(self.c.from as u16)) };
                    ("wrong-lifetime", format!("{borrows}, but the function says that what it returns {allowed}; give the result and that parameter the same lifetime"))
                }
                Goal::Param(i) => ("wrong-lifetime", format!("{borrows}, which may not last as long as what `{}` refers to; give both the same lifetime, or use a new variable", self.param_name(1 << i))),
            };
            let fix = if goal == Goal::Return && bad & FRAME == 0 { self.name_lifetime(bad) } else { None };
            if !self.diags.iter().any(|d| d.code == code && (d.start, d.end) == at) { self.diags.push(diag_fix(code, at.0, at.1, m, fix)) }
        }
    }
    /// Give the parameter in `marks` the lifetime of the result, if that has a name and the
    /// parameter has none.
    fn name_lifetime(&self, marks: u16) -> Option<Fix> {
        let decl = self.c.decls[marks.trailing_zeros() as usize];
        let src = std::str::from_utf8(self.p.lx.src).ok()?;
        let result = src[..self.span(self.body).0 as usize].rsplit_once("->")?.1.trim_start().strip_prefix("&'")?;
        let name = &result[..result.find(|c: char| !c.is_alphanumeric() && c != '_')?];
        let ty = src[decl.end as usize..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('&')?;
        if name == "static" || marks.count_ones() != 1 || ty.trim_start().starts_with('\'') { return None }
        Some(insert((src.len() - ty.len()) as u32, &format!("'{name} "), "give it the lifetime of the result"))
    }

    /// The next use of something that has the loan, after an event of a block.
    fn next_use(&self, loan: u32, (b, e): (u32, u32), sets: &Table) -> Option<(u32, (u32, u32))> {
        let mut seen = vec![false; self.blocks.len()];
        let mut work = std::collections::VecDeque::from([(b, e + 1)]);
        while let Some((b, from)) = work.pop_front() {
            for e in from..self.blocks[b as usize].end {
                if let Event::Use(r, at) = self.events[e as usize] && has(sets.row(r as usize), loan) { return Some((r, at)) }
            }
            for t in self.blocks[b as usize].to {
                if t != NONE && !std::mem::replace(&mut seen[t as usize], true) { work.push_back((t, self.blocks[t as usize].start)) }
            }
        }
        None
    }

    fn clash(&mut self, loan: u32, how: How, at: (u32, u32), event: (u32, u32), sets: &Table, told: &mut Vec<(u32, u32)>) {
        let l = &self.l.loans[loan as usize];
        // Once for each place in the text, and once for each loan of what ends too soon.
        let key = if how == How::Dead { (NONE, loan) } else { at };
        // Assigning to `v[0]` first borrows `v`.
        if told.contains(&key) || how == How::Write && told.iter().any(|t| t.0 == at.0) { return }
        told.push(key);
        let (root, borrow, mutable) = (l.root, l.at, l.mutable);
        let returned = has(sets.row(RET as usize), loan);
        let next = self.next_use(loan, event, sets);
        let place = self.c.decls.get(root as usize).map(|d| self.text((d.start, d.end)));
        // How the borrow is used later.
        let later = match next {
            _ if returned => "and may be returned".to_string(),
            Some((r, _)) if self.l.owner[r as usize] == LOOP => format!("by the loop on line {} until it ends", self.line(self.span_of_loop(r).0)),
            Some((_, u)) if u.0 <= at.0 && u.1 >= at.1 => "by the call, macro or operator around it".to_string(),
            Some((r, u)) => {
                let holder = self.c.decls.get(self.l.owner[r as usize] as usize).map_or(String::new(), |d| format!(" through `{}`", self.text((d.start, d.end))));
                format!("and used again{holder} on line {}", self.line(u.0))
            }
            None => "by a parameter".to_string(),
        };
        let by_loop = next.is_some_and(|(r, _)| self.l.owner[r as usize] == LOOP) && !returned;
        let held = self.text(borrow);
        if how == How::Dead {
            let goal = self.l.goals.iter().find(|g| g.1 == Goal::Return && has(sets.row(g.0 as usize), loan));
            let goal = goal.map(|g| self.origin(g.0, g.2, |r| has(sets.row(r as usize), loan)));
            let (code, at, m) = match (place, goal) {
                (Some(p), Some(g)) if returned => ("returns-local-reference", g, format!("this returns a reference to `{p}`, which is gone when the function ends; return the value itself")),
                (None, Some(g)) if returned => ("returns-local-reference", g, "this returns a reference to a temporary value, which is gone when the function ends; return the value itself".into()),
                (Some(p), _) => ("borrowed-too-short", borrow, format!("`{p}` does not live long enough: it goes away at the end of the block it is declared in, but is borrowed here {later}; {}", if next.is_some() || returned { "declare it further out" } else { "use a new variable instead of the parameter" })),
                // In Rust it lasts.
                (None, _) if self.p.nodes.iter().any(|n| n.kind == K::Ref && (n.start, n.end) == borrow && n.op & SOMETIMES != 0) =>
                    ("unsupported", borrow, "a temporary value that is only made in some cases cannot be kept by a reference; put it into a variable first, with `let`".into()),
                (None, _) => ("borrowed-too-short", borrow, format!("this value is temporary and goes away at the end of the statement, but is borrowed {later}; put it into a variable first, with `let`")),
            };
            self.diags.push(diag(code, at.0, at.1, m));
            return;
        }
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
    /// Where the head of the loop stands that a region is for.
    fn span_of_loop(&self, r: u32) -> (u32, u32) {
        self.events.iter().find_map(|e| match e { Event::Use(u, at) if *u == r => Some(*at), _ => None }).unwrap_or_default()
    }
}
