//! Groups without brackets, contexts and local definitions of macros in the
//! text that macros made, see `marks`. Nothing here runs for other text.
use super::*;
use crate::marks::{self, Group};

pub struct Made {
    /// The last expression that was a group of its own, and where that begins. What goes on from
    /// it begins there as well, for rustc at the `$x`.
    group: (u32, u32),
    /// Would that expression end a statement, as `match` does?
    ends: bool,
    /// The groups with statements that the innermost block is in.
    open: Vec<Group>,
    /// Texts with a context, which the names in their `{}` have: from, to, context.
    texts: Vec<(u32, u32, u32)>,
    /// From where on a context means another one.
    defined: Vec<(u32, u32, u32)>,
    /// Look for the end of a statement only.
    matching: bool,
}
impl Default for Made {
    fn default() -> Self { Made { group: (NONE, 0), ends: false, open: vec![], texts: vec![], defined: vec![], matching: false } }
}

impl Parser<'_> {
    /// Where the expression begins that what follows is a part of too.
    #[inline(always)]
    pub(super) fn start_of(&self, e: u32) -> u32 { if self.made.group.0 == e { self.made.group.1 } else { self.nodes[e as usize].start } }
    fn kind(&self) -> Group { marks::group(text(&self.lx)) }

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
        match kind {
            Group::Path => { self.lx.next(); return self.name_in(true) }
            Group::Type => return self.stop_unsupported("a type from a macro cannot begin an expression; write it as in `<$t>::name`"),
            Group::Pattern | Group::Statement => return self.unexpected("an expression"),
            _ => {}
        }
        self.lx.next();
        let nested = self.lx.tok == T::Open;
        // Brackets around it could not change less.
        let (cond, lets) = (std::mem::replace(&mut self.in_cond, false), std::mem::replace(&mut self.lets, 0));
        // Only so many expansions can be in each other, so this does not count as one more level.
        let e = self.prefix();
        let e = self.climb(e, 0);
        self.only_conditions(e, false);
        (self.in_cond, self.lets) = (cond, lets);
        if self.fatal || !self.closed() { return self.err(start, start) }
        let n = self.nodes[e as usize];
        let ends = if nested && self.made.group.0 == e { self.made.ends } else {
            matches!(n.kind, K::Block | K::If | K::Match | K::While | K::For | K::Loop) && n.flags & PAREN == 0 && !self.lx.src[n.start as usize..].starts_with(b"matches")
        };
        self.made.ends = ends && !matches!(kind, Group::Call | Group::Calls | Group::Braces);
        self.made.group = (e, start);
        e
    }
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
            T::Semi => { self.lx.next(); self.nodes[e as usize].flags |= SEMI }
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
            _ => { self.expr(0); }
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
