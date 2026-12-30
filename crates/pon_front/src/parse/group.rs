//! Groups without brackets, contexts and local definitions of macros in the
//! text that macros made, see `marks`. Nothing here runs for other text.
use super::*;
use crate::marks::{self, Group};

pub struct Made {
    /// The last expression that was a group of its own, and where that begins. What goes on from
    /// it begins there as well, for rustc at the `$x`.
    group: (u32, u32),
    /// Where the same begins as the right side of an operator, unless that is where the expression itself does.
    right: u32,
    /// Is it a call in the file? And is what the group became not all that the expression is now?
    outer: bool,
    through: bool,
    /// Expressions, from where to where, that are at another place for rustc than where they begin. It joins the places
    /// of their parts one after the other, and the first that a macro made is that of all.
    places: std::collections::BTreeMap<(u32, u32), u32>,
    /// Expressions that are all of a fragment, or (true) of what a call became.
    wholes: std::collections::BTreeMap<u32, bool>,
    /// Would that expression end a statement, as `match` does?
    ends: bool,
    /// The groups with statements that the innermost block is in.
    open: Vec<Group>,
    /// How many groups that are expressions this is in.
    within: u32,
    /// Expressions so deep that a node has no room for it, and in none of these: where they begin, and how deep.
    high: Vec<(u32, u16)>,
    /// Where the last call in braces ended.
    braces: u32,
    /// Texts with a context, which the names in their `{}` have: from, to, context.
    texts: Vec<(u32, u32, u32)>,
    /// From where on a context means another one.
    defined: Vec<(u32, u32, u32)>,
    /// Look for the end of a statement only.
    pub(super) matching: bool,
    /// Only see whether this is a fragment, and where it ends: names have no meaning yet.
    pub checking: bool,
    /// Was the last item with `const` a function? And where does the block of the last function begin?
    pub(super) function: bool,
    pub(super) body: u32,
    /// Walk over a whole file for its `#[cfg(..)]`.
    pub(super) strip: Option<Box<super::strip::Strip>>,
}
impl Default for Made {
    fn default() -> Self { Made { group: (NONE, 0), right: NONE, outer: false, through: false, places: Default::default(), wholes: Default::default(), ends: false, open: vec![], within: 0, high: vec![], braces: 0, texts: vec![], defined: vec![], matching: false, checking: false, function: false, body: NONE, strip: None } }
}

impl Parser<'_> {
    /// Is this too deep also for what macros in macros made?
    #[cold]
    pub(super) fn no_room(&self) -> bool { self.nest > MAX_NEST + MORE * (self.made.within + self.made.open.len() as u32).min(MACROS) }
    /// May the expression from `start` to here be deeper than `MAX_DEPTH`, since macros in macros made it?
    #[cold]
    pub(super) fn goes_deeper(&mut self, start: u32, depth: u8) -> bool {
        if !self.lx.marked { return false }
        if depth < u8::MAX { return true }
        // The deepest one in it says how deep it is.
        let mut most = depth as u16;
        while let Some(&(at, deep)) = self.made.high.last() {
            if at < start { break }
            most = most.max(deep + 1);
            self.made.high.pop();
        }
        self.made.high.push((start, most));
        most as u32 <= MAX_DEPTH as u32 + MORE * MACROS
    }
    /// Where the expression begins that what follows is a part of too.
    #[inline(always)]
    pub(super) fn start_of(&self, e: u32) -> u32 { if self.made.group.0 == e { self.made.group.1 } else { self.nodes[e as usize].start } }
    fn kind(&self) -> Group { marks::group(text(&self.lx)) }

    /// Where rustc says that this expression is, when it panics. It ends before `end`.
    #[inline]
    pub(crate) fn place(&self, start: u32, end: u32) -> u32 { if self.lx.marked { self.joined_place(start, end) } else { start } }
    #[cold]
    fn joined_place(&self, start: u32, end: u32) -> u32 {
        if let Some(p) = self.made.places.get(&(start, end)) { return *p }
        if marks::in_file(self.lx.src, start) && !marks::ends_in_file(self.lx.src, end) { end - 1 } else { marks::variable(self.lx.src, start).unwrap_or(start) }
    }
    /// The same for something that begins with a name.
    #[inline]
    pub(crate) fn name_place(&self, start: u32, end: u32) -> u32 {
        if self.lx.marked && marks::name_in_file(self.lx.src, start) && !marks::ends_in_file(self.lx.src, end) { end - 1 } else { start }
    }
    /// The place of an expression before macros are expanded: on the left side of something, and on the right one.
    #[inline]
    pub(super) fn left(&self, e: u32) -> u32 { if !self.lx.marked { 0 } else if self.made.group.0 == e { self.made.group.1 } else { self.own_place(e) } }
    #[inline]
    pub(super) fn right(&self, e: u32) -> u32 { if !self.lx.marked { 0 } else if self.made.group.0 == e && self.made.right != NONE { self.made.right } else { self.own_place(e) } }
    fn own_place(&self, e: u32) -> u32 { let n = &self.nodes[e as usize]; self.place(n.start, n.end) }
    /// The expression from `start` to `end` has these parts, by their places.
    #[inline]
    pub(super) fn joins(&mut self, start: u32, end: u32, parts: &[u32]) { if self.lx.marked { self.join_places(start, end, parts) } }
    #[cold]
    fn join_places(&mut self, start: u32, end: u32, parts: &[u32]) {
        let made = parts.iter().copied().find(|p| !marks::in_file(self.lx.src, *p));
        let place = made.or(parts.iter().copied().min_by_key(|p| marks::order(self.lx.src, *p))).unwrap_or(start);
        // What `joined_place` finds without it.
        if place != start || marks::in_file(self.lx.src, start) { self.made.places.insert((start, end), place); }
    }
    /// What goes on from the left side `left` up to `end`.
    #[inline]
    pub(super) fn joins_end(&mut self, start: u32, end: u32, left: u32) {
        if !self.lx.marked { return }
        if marks::ends_in_file(self.lx.src, end) { self.join_places(start, end, &[left]) } else { self.join_places(start, end, &[left, end - 1]) }
    }
    /// `(..)` from `start` to here around `e`. Only if both were written in the same place do they belong to it.
    #[cold]
    pub(super) fn in_parentheses(&mut self, start: u32, e: u32) {
        let inside = marks::in_file(self.lx.src, self.own_place(e));
        let grouped = self.made.group.0 == e;
        let (outer, through) = (grouped && self.made.outer, grouped && self.made.through);
        let around = marks::in_file(self.lx.src, start) || outer;
        let end = self.lx.prev_end;
        let n = &mut self.nodes[e as usize];
        let belongs = if inside { around } else { !around && !through };
        if belongs && !matches!(n.kind, K::Panic | K::Assert | K::AssertCmp) { (n.start, n.end) = (start, end) }
        self.made.group = (e, start);
        (self.made.right, self.made.outer, self.made.through, self.made.ends) = (start, outer && !belongs, !belongs, false);
    }

    /// The end of a group, or an error.
    fn closed(&mut self) -> bool {
        if self.lx.tok == T::Close { self.lx.next(); return true }
        let d = unexpected(&self.lx, "the end of what the macro puts here");
        self.stop(d);
        false
    }

    /// An expression from its `Open`.
    #[cold]
    pub(super) fn group(&mut self) -> u32 {
        let (start, kind) = (self.lx.start, self.kind());
        let token = text(&self.lx);
        match kind {
            Group::Path => {
                self.lx.next();
                let e = self.name_in(true);
                if matches!(self.nodes[e as usize].kind, K::Path | K::Long) {
                    self.made.group = (e, start);
                    (self.made.right, self.made.outer, self.made.through, self.made.ends) = (start, false, true, false);
                }
                return e;
            }
            Group::Type => return self.stop_unsupported("a type from a macro cannot begin an expression; write it as in `<$t>::name`"),
            Group::Pattern | Group::Statement => return self.unexpected("an expression"),
            _ => {}
        }
        self.lx.next();
        let nested = self.lx.tok == T::Open;
        let outer = marks::is_outer(token);
        // Brackets around it could not change less.
        let (cond, lets) = (std::mem::replace(&mut self.in_cond, false), std::mem::replace(&mut self.lets, 0));
        // Only so many expansions can be in each other, so this does not count as one more level.
        self.made.within += 1;
        let e = self.prefix();
        let e = self.climb(e, 0);
        self.made.within -= 1;
        self.only_conditions(e, false);
        (self.in_cond, self.lets) = (cond, lets);
        if self.fatal || !self.closed() { return self.err(start, start) }
        let n = self.nodes[e as usize];
        let ends = if nested && self.made.group.0 == e { self.made.ends } else {
            matches!(n.kind, K::Block | K::If | K::Match | K::While | K::For | K::Loop) && n.flags & PAREN == 0 && !self.lx.src[n.start as usize..].starts_with(b"matches")
        };
        let call = matches!(kind, Group::Call | Group::Calls | Group::Braces);
        if kind == Group::Braces { self.made.braces = self.lx.prev_end }
        *self.made.wholes.entry(e).or_default() |= call;
        self.made.ends = ends && !call;
        if self.made.group.0 != e { (self.made.right, self.made.outer) = (NONE, false) }
        if call || kind == Group::Block { self.made.right = start }
        self.made.outer |= outer;
        self.made.through = true;
        self.made.group = (e, start);
        e
    }
    /// Is what came before this token the end of a fragment or call, and does it hide a `}` that it ends with?
    pub(super) fn ends_whole(&self) -> bool { self.lx.marked && self.lx.src[self.lx.prev_end as usize - 1] == marks::CLOSE && self.made.braces != self.lx.prev_end }
    /// Is this a `$x:literal`?
    pub(super) fn begins_literal(&self) -> bool { self.lx.tok == T::Open && matches!(self.kind(), Group::Literal | Group::Expr) }
    /// Is this expression all of a fragment, or (true) of what a call became?
    pub(super) fn whole(&self, e: u32) -> Option<bool> { self.made.wholes.get(&e).copied() }
    /// Does the statement that began with a group end where that ends?
    pub(super) fn has_ended(&self, e: u32) -> bool { self.made.group.0 != e || self.made.ends }

    /// The definition of a macro, or the end of a group with statements.
    #[cold]
    pub(super) fn between_statements(&mut self) {
        if self.lx.tok == T::Defined {
            let at = self.lx.start;
            self.made.defined.extend(marks::pairs(text(&self.lx)).into_iter().map(|p| (at, p.0, p.1)));
        } else if self.made.open.pop().is_none() { self.unexpected("a statement"); return }
        self.lx.next();
    }
    /// Go into a group with statements. False if it is an expression.
    #[cold]
    pub(super) fn opens_statements(&mut self) -> bool {
        let kind = self.kind();
        if !matches!(kind, Group::Calls | Group::Braces | Group::Statement) { return false }
        self.made.open.push(kind);
        self.lx.next();
        true
    }
    /// A block may end with its last statement, which ends a group too. Is this the value of the block?
    #[cold]
    pub(super) fn is_last(&mut self, e: u32) -> bool {
        let mut fragment = false;
        while self.lx.tok == T::Close && let Some(g) = self.made.open.pop() { fragment = g == Group::Statement; self.lx.next() }
        match self.lx.tok {
            T::RBrace | T::Close | T::Eof => return true,
            // After `$s` it is a statement of its own, so the value of that is not dropped.
            T::Semi => { self.lx.next(); if !fragment { self.nodes[e as usize].flags |= SEMI } }
            // `$s` needs no `;` after a macro or what ends in braces.
            _ if fragment => {
                let n = self.nodes[e as usize];
                let own = matches!(n.kind, K::Block | K::If | K::Match | K::While | K::For | K::Loop | K::Print | K::Panic | K::Assert | K::AssertCmp) && n.flags & PAREN == 0;
                if !own { self.unexpected("`;`"); }
            }
            _ => {}
        }
        false
    }

    /// Is this the end of a `$s:stmt`, which has no `;` in it?
    #[cold]
    pub(super) fn fragment_ends(&self) -> bool {
        self.lx.tok == T::Close && self.made.open.last() == Some(&Group::Statement) || self.made.matching && self.nest == 0
    }
    /// Pass over one statement without its `;`.
    pub(super) fn one_statement(&mut self) {
        self.made.matching = true;
        match self.lx.tok {
            T::Let => { self.let_stmt(); }
            T::Semi => self.lx.next(),
            T::LBrace | T::If | T::While | T::For | T::Loop | T::Match | T::Lifetime | T::Open => {
                let braces = self.lx.tok == T::Open && self.kind() == Group::Braces;
                let mut e = self.primary();
                if !matches!(self.lx.tok, T::Dot | T::Question) && (braces || self.has_ended(e)) { return }
                e = self.postfix(e);
                self.climb(e, 0);
            }
            _ => { let e = self.expr(0); self.whole_value(e); }
        }
    }

    /// A block that is a fragment, or an error.
    #[cold]
    pub(super) fn no_brace(&mut self, body: bool) -> u32 {
        if self.lx.tok != T::Open || self.kind() != Group::Block { return self.unexpected("`{`") }
        self.lx.next();
        let b = self.block(body);
        if !self.fatal { self.closed(); }
        b
    }
    /// A pattern from its `Open`.
    #[cold]
    pub(super) fn group_pattern(&mut self, any: bool) -> u32 {
        let (start, kind) = (self.lx.start, self.kind());
        let wrong = |p: &mut Self, m: &str| { p.stop_unsupported(m); p.pat_node(P::Err, start, [0; 2], 0) };
        match kind {
            Group::Path => {
                self.lx.next();
                return self.named_pattern(true);
            }
            Group::Expr | Group::Literal => { let v = self.limit(); return self.ranged(start, v) }
            Group::Pattern | Group::Call | Group::Calls | Group::Braces => {}
            _ => return wrong(self, "this kind of fragment cannot be a pattern"),
        }
        self.lx.next();
        let p = self.pattern(true);
        if !self.fatal { self.closed(); }
        if !any && self.pats[p as usize].kind == P::Or && !self.fatal { return wrong(self, "a choice needs parentheses here, as in `($p)`") }
        p
    }
    /// A literal in a pattern from its `Open`.
    #[cold]
    pub(super) fn group_limit(&mut self) -> u32 {
        if !matches!(self.kind(), Group::Expr | Group::Literal | Group::Path | Group::Call | Group::Calls | Group::Braces) { return self.unexpected("a constant") }
        let path = self.kind() == Group::Path;
        self.lx.next();
        if !path && !matches!(self.lx.tok, T::Int | T::Float | T::Str | T::Char | T::True | T::False | T::Minus | T::Open) {
            return self.stop_unsupported("only a literal can be a pattern when it comes from an expression");
        }
        let e = self.limit();
        if !self.fatal { self.closed(); }
        e
    }

    /// Remember the context of the text at `start`, for the names in it.
    #[inline]
    pub(super) fn in_text(&mut self, start: u32, end: u32) {
        if !self.lx.marked { return }
        let c = marks::context_of(self.lx.src, start);
        if c != 0 { self.made.texts.push((start, end, c)) }
    }
    #[inline]
    fn context(&self, at: u32) -> u32 {
        let c = marks::context_of(self.lx.src, at);
        if c != 0 || self.made.texts.is_empty() { return c }
        self.made.texts.iter().find(|t| t.0 < at && at < t.1).map_or(0, |t| t.2)
    }
    /// Can the name or label that is used at `at` mean the one that is bound at `binding`? They are spelled alike.
    /// Rust gives every name in a macro a mark for each expansion. It goes back over what is bound, looks for
    /// the same marks, and leaves out the last one when it comes to the definition of that macro.
    #[inline]
    pub(crate) fn sees(&self, at: u32, binding: u32) -> bool { !self.lx.marked || self.sees_here(at, binding) }
    #[cold]
    fn sees_here(&self, at: u32, binding: u32) -> bool {
        let (a, b) = (self.context(at), self.context(binding));
        a == b && (a == 0 || self.made.defined.is_empty()) || (a | b) != 0 && self.sees_through(a, b, binding)
    }
    fn sees_through(&self, mut a: u32, b: u32, binding: u32) -> bool {
        let mut before = u32::MAX;
        loop {
            if a == b && binding < before { return true }
            let Some(d) = self.made.defined.iter().find(|d| d.1 == a) else { return false };
            (before, a) = (before.min(d.0), d.2);
        }
    }
}
