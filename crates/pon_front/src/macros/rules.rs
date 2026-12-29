//! The rules of a macro: reading and checking them, finding the one that fits
//! a call, and what that gives. The steps are those of rustc's `macro_parser`:
//! follow all ways through a pattern at once, and ask the parser for a fragment
//! only when no other way is left. So whatever rustc calls ambiguous is that here.
use super::*;
use std::rc::Rc;

/// What may follow a `:` in a pattern.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind { Expr, /** Without `_` and `const { .. }`. */ OldExpr, Type, Ident, Tree, Literal, /** With `|` on its top level. */ Pattern, OnePattern, Block, Statement, Path, Lifetime, Visibility, Meta, Item }
impl Kind {
    fn of(name: &str) -> Option<Kind> {
        Some(match name {
            "expr" => Kind::Expr, "expr_2021" => Kind::OldExpr, "ty" => Kind::Type, "ident" => Kind::Ident, "tt" => Kind::Tree, "literal" => Kind::Literal, "pat" => Kind::Pattern,
            "pat_param" => Kind::OnePattern, "block" => Kind::Block, "stmt" => Kind::Statement, "path" => Kind::Path, "lifetime" => Kind::Lifetime, "vis" => Kind::Visibility,
            "meta" => Kind::Meta, "item" => Kind::Item, _ => return None,
        })
    }
    pub(super) fn name(self) -> &'static str {
        match self {
            Kind::Expr => "expr", Kind::OldExpr => "expr_2021", Kind::Type => "ty", Kind::Ident => "ident", Kind::Tree => "tt", Kind::Literal => "literal", Kind::Pattern => "pat", Kind::OnePattern => "pat_param",
            Kind::Block => "block", Kind::Statement => "stmt", Kind::Path => "path", Kind::Lifetime => "lifetime", Kind::Visibility => "vis", Kind::Meta => "meta", Kind::Item => "item",
        }
    }
    /// The group that the parser gets.
    pub(super) fn group(self) -> Option<Group> {
        Some(match self {
            Kind::Expr | Kind::OldExpr => Group::Expr, Kind::Type => Group::Type, Kind::Literal => Group::Literal, Kind::Pattern | Kind::OnePattern => Group::Pattern, Kind::Block => Group::Block,
            Kind::Statement => Group::Statement, Kind::Path => Group::Path, _ => return None,
        })
    }
}

/// A part of a pattern or of what a rule gives.
pub(super) enum Part {
    /// With what is in it, if it is a bracket.
    Token(Tree, Vec<Part>),
    Var(Rc<str>, Kind),
    Repeat(Vec<Part>, Option<Tree>, char),
}
/// A way through a pattern as steps, as rustc numbers them.
enum Step {
    Token(Tree),
    /// The bracket that ends one.
    Close(&'static str),
    Var(Kind, usize, usize),
    /// Begins a repetition: how often, its variables, how deep it is, and the step after it.
    Repeat { how: char, vars: std::ops::Range<usize>, depth: usize, after: usize },
    /// The end of one without a separator, and where it begins.
    Again(char, usize),
    Separator(Tree),
    AfterSeparator(usize),
    End,
}
pub(super) struct Rule {
    steps: Vec<Step>,
    names: HashMap<Rc<str>, usize>,
    body: Vec<Part>,
}

/// Is it a word, a keyword too? `_` is none.
pub(super) fn word(t: &Tree) -> bool { t.frag.is_none() && t.text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && !matches!(t.kind, T::Str | T::Char | T::Underscore) }

struct Reader {
    /// The variables of the pattern, how deep they are in repetitions, and their kinds.
    names: Vec<(Rc<str>, usize, Kind)>,
}
impl Reader {
    fn parts(&mut self, ts: &[Tree], pattern: bool, depth: usize) -> Res<Vec<Part>> {
        let (mut out, mut i) = (vec![], 0);
        while i < ts.len() {
            let t = &ts[i];
            i += 1;
            if &*t.text != "$" || t.kind != T::OtherPunct {
                if pattern && matches!(t.kind, T::Open) { return Err("unsupported: a fragment in the pattern of a macro".into()) }
                out.push(Part::Token(t.clone(), self.parts(&t.kids, pattern, depth)?));
                continue;
            }
            match ts.get(i) {
                Some(v) if v.kind == T::LParen => {
                    let body = self.parts(&v.kids, pattern, depth + 1)?;
                    i += 1;
                    let op = |i: usize| ts.get(i).and_then(|t| match &*t.text { "*" => Some('*'), "+" => Some('+'), "?" => Some('?'), _ => None });
                    let (mut separator, mut how) = (None, op(i));
                    if how.is_none() {
                        (separator, how) = (ts.get(i).cloned(), op(i + 1));
                        i += 1;
                    }
                    let Some(how) = how else { return Err("expected one of `*`, `+` or `?` after a repetition".into()) };
                    if how == '?' && separator.is_some() { return Err("a repetition with `?` has no separator".into()) }
                    if separator.as_ref().is_some_and(|s| !close(&s.text).is_empty() || s.frag.is_some()) { return Err("a repetition needs one token as its separator".into()) }
                    if pattern && separator.is_none() && nullable(&body) { return Err("this repetition fits nothing at all".into()) }
                    out.push(Part::Repeat(body, separator, how));
                    i += 1;
                }
                Some(v) if !pattern && &*v.text == "crate" && v.kind == T::Up => { out.push(Part::Token(Tree { from: From::Dollar, ..v.clone() }, vec![])); i += 1 }
                Some(v) if v.kind == T::LBrace => return Err("unsupported: `${ .. }` in a macro".into()),
                Some(v) if &*v.text == "$" => return Err("unsupported: `$$` in a macro".into()),
                Some(v) if word(v) || v.kind == T::Underscore && pattern => {
                    i += 1;
                    let known = self.names.iter().find(|n| n.0 == v.text);
                    if !pattern {
                        // One that is not known here may be for a macro that this one defines, so it stays as it is.
                        match known { Some(n) => out.push(Part::Var(v.text.clone(), n.2)), None => out.extend([Part::Token(t.clone(), vec![]), Part::Token(v.clone(), vec![])]) }
                        continue;
                    }
                    let kind = ts.get(i).filter(|c| &*c.text == ":").and_then(|_| ts.get(i + 1));
                    let Some(kind) = kind.filter(|k| word(k)) else { return Err(format!("`${}` needs a kind of fragment, as in `${0}:expr`", v.text)) };
                    let Some(kind) = Kind::of(&kind.text) else { return Err(format!("there is no kind of fragment `{}`", kind.text)) };
                    i += 2;
                    if known.is_some() { return Err(format!("`${}` is there twice", v.text)) }
                    self.names.push((v.text.clone(), depth, kind));
                    out.push(Part::Var(v.text.clone(), kind));
                }
                _ => return Err("expected a name after `$`".into()),
            }
        }
        Ok(out)
    }
}
/// The names of the variables in it.
fn variables(ps: &[Part]) -> Box<dyn Iterator<Item = &Rc<str>> + '_> {
    Box::new(ps.iter().flat_map(|p| match p {
        Part::Var(n, _) => Box::new(std::iter::once(n)) as Box<dyn Iterator<Item = _>>,
        Part::Token(_, b) | Part::Repeat(b, ..) => variables(b),
    }))
}
fn nullable(ps: &[Part]) -> bool {
    ps.iter().all(|p| match p { Part::Repeat(b, _, how) => *how != '+' || nullable(b), Part::Var(_, k) => *k == Kind::Visibility, Part::Token(..) => false })
}

/// What can come first or next: a token, a bracket that closes, or a fragment.
#[derive(Clone)]
enum Next { Token(Rc<str>, T), Var(Kind), Close }
/// All ways of passing over what may be left out count: checking just the first token misses `$e:expr $(,)? +`.
fn first(ps: &[Part], out: &mut Vec<Next>) {
    for p in ps {
        match p {
            Part::Token(t, _) => out.push(Next::Token(t.text.clone(), t.kind)),
            Part::Var(_, k) => out.push(Next::Var(*k)),
            Part::Repeat(b, separator, _) => {
                first(b, out);
                // Where all of it can be nothing, the separator may come first.
                if nullable(b) && let Some(s) = separator { out.push(Next::Token(s.text.clone(), s.kind)) }
            }
        }
        if !nullable(std::slice::from_ref(p)) { return }
    }
}
/// Can this come after such a fragment? Rust promises to read no more into one later.
fn may_follow(k: Kind, n: &Next) -> bool {
    let is = |all: &[&str]| matches!(n, Next::Token(t, _) if all.contains(&&**t));
    match k {
        _ if matches!(n, Next::Close) => true,
        Kind::Item | Kind::Block | Kind::Literal | Kind::Meta | Kind::Ident | Kind::Lifetime | Kind::Tree => true,
        Kind::Statement | Kind::Expr | Kind::OldExpr => is(&["=>", ",", ";"]),
        Kind::Pattern => is(&["=>", ",", "=", "if", "in"]),
        Kind::OnePattern => is(&["=>", ",", "=", "|", "if", "in"]),
        Kind::Path | Kind::Type => is(&["{", "[", "=>", ",", ">", ">>", "=", ":", ";", "|", "as", "where"]) || matches!(n, Next::Var(Kind::Block)),
        Kind::Visibility => match n {
            Next::Var(k) => matches!(k, Kind::Ident | Kind::Type | Kind::Path),
            Next::Token(t, _) if &**t == "," => true,
            Next::Token(t, _) if &**t == "priv" => false,
            Next::Token(t, kind) => t.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && !matches!(kind, T::Str | T::Char) || begins_type(&Tree::new(*kind, t, 0)),
            Next::Close => true,
        },
    }
}
fn check_follows(ps: &[Part], after: &[Next]) -> Res<()> {
    let mut following = after.to_vec();
    for p in ps.iter().rev() {
        match p {
            Part::Token(_, body) => check_follows(body, &[Next::Close])?,
            Part::Repeat(body, separator, how) => {
                let mut after = following.clone();
                // Without a separator rustc does not ask whether the next round may follow.
                if *how != '?' { if let Some(s) = separator { after.push(Next::Token(s.text.clone(), s.kind)) } }
                check_follows(body, &after)?;
            }
            Part::Var(name, k) => if let Some(n) = following.iter().find(|n| !may_follow(*k, n)) {
                let what = match n { Next::Token(t, _) => format!("`{t}`"), Next::Var(k) => format!("a `{}` fragment", k.name()), Next::Close => "the end".into() };
                return Err(format!("`${name}:{}` cannot be followed by {what}", k.name()));
            },
        }
        if !nullable(std::slice::from_ref(p)) { following.clear() }
        first(std::slice::from_ref(p), &mut following);
    }
    Ok(())
}

/// The rules between the brackets of a definition.
pub(super) fn definition(ts: &[Tree]) -> Res<Vec<Rule>> {
    let (mut rules, mut i) = (vec![], 0);
    let text = |i: usize| ts.get(i).map_or("", |t| &*t.text);
    while i < ts.len() {
        if matches!(text(i), "attr" | "derive" | "unsafe") { return Err("unsupported: rules for attributes".into()) }
        if close(text(i)).is_empty() || text(i + 1) != "=>" || close(text(i + 2)).is_empty() { return Err("a rule is written as `(pattern) => { what it gives }`".into()) }
        let mut r = Reader { names: vec![] };
        let pattern = r.parts(&ts[i].kids, true, 0)?;
        check_follows(&pattern, &[Next::Close])?;
        let body = r.parts(&ts[i + 2].kids, false, 0)?;
        check_depths(&body, &mut vec![], &r.names)?;
        let mut steps = vec![];
        let mut names = HashMap::new();
        flatten(&pattern, 0, &mut steps, &mut names);
        steps.push(Step::End);
        rules.push(Rule { steps, names, body });
        i += 3;
        if i < ts.len() && text(i) != ";" { return Err("expected `;` between two rules".into()) }
        i += 1;
    }
    if rules.is_empty() { return Err("a macro needs at least one rule".into()) }
    Ok(rules)
}
/// A variable must be repeated in the body as it is in the pattern, or not at all; rustc says so where it is defined.
fn check_depths(ps: &[Part], around: &mut Vec<char>, names: &[(Rc<str>, usize, Kind)]) -> Res<()> {
    for p in ps {
        match p {
            Part::Token(_, b) => check_depths(b, around, names)?,
            Part::Repeat(b, _, how) => { around.push(*how); check_depths(b, around, names)?; around.pop(); }
            Part::Var(n, _) => if let Some(v) = names.iter().find(|v| v.0 == *n) && v.1 > around.len() { return Err(format!("`${n}` repeats, so it must stand in as many repetitions here")) },
        }
    }
    Ok(())
}
fn flatten(ps: &[Part], depth: usize, out: &mut Vec<Step>, names: &mut HashMap<Rc<str>, usize>) {
    for p in ps {
        match p {
            Part::Token(t, body) => {
                out.push(Step::Token(t.clone()));
                if !close(&t.text).is_empty() { flatten(body, depth, out, names); out.push(Step::Close(close(&t.text))) }
            }
            Part::Var(n, k) => { let i = names.len(); names.insert(if &**n == "_" { format!("_{i}").into() } else { n.clone() }, i); out.push(Step::Var(*k, i, depth)) }
            Part::Repeat(body, separator, how) => {
                let (at, from) = (out.len(), names.len());
                out.push(Step::End);
                flatten(body, depth + 1, out, names);
                match separator {
                    Some(s) => { out.push(Step::Separator(s.clone())); out.push(Step::AfterSeparator(at + 1)) }
                    None => out.push(Step::Again(*how, at + 1)),
                }
                out[at] = Step::Repeat { how: *how, vars: from..names.len(), depth, after: out.len() };
            }
        }
    }
}

// ------------------------------------------------ Matching

/// What a variable stands for.
#[derive(Clone)]
enum Match { One(Rc<[Tree]>), Many(Vec<Match>) }
#[derive(Clone)]
struct Way { step: usize, found: Rc<Vec<Option<Match>>> }

/// The arguments of a call as a flat list, and as text for the parser.
pub(super) struct Arguments<'t> {
    all: Vec<Flat<'t>>,
    slices: Vec<&'t [Tree]>,
    /// Where each of them begins in the text, which is made when it is needed.
    text: std::cell::OnceCell<(String, Vec<u32>)>,
}
#[derive(Clone, Copy)]
struct Flat<'t> {
    /// None where a bracket closes.
    tree: Option<&'t Tree>,
    shut: &'static str,
    /// The list that it stands in, and where. And what follows after all that is in it.
    slice: usize,
    at: usize,
    after: usize,
}
impl<'t> Arguments<'t> {
    pub(super) fn new(ts: &'t [Tree]) -> Self {
        let mut a = Arguments { all: vec![], slices: vec![], text: Default::default() };
        a.add(ts);
        a
    }
    fn add(&mut self, ts: &'t [Tree]) {
        let slice = self.slices.len();
        self.slices.push(ts);
        for (at, t) in ts.iter().enumerate() {
            let i = self.all.len();
            self.all.push(Flat { tree: Some(t), shut: "", slice, at, after: i + 1 });
            let shut = close(&t.text);
            if t.kind != T::Open && shut.is_empty() { continue }
            self.add(&t.kids);
            self.all.push(Flat { tree: None, shut, slice, at, after: self.all.len() + 1 });
            self.all[i].after = self.all.len();
        }
    }
    /// Calls of macros are groups there, whose arguments do not matter to the parser. Nothing begins at the
    /// same place as what is in one.
    fn printed(&self) -> &(String, Vec<u32>) {
        self.text.get_or_init(|| {
            let (mut out, mut starts) = (String::new(), Vec::with_capacity(self.all.len() + 1));
            while starts.len() < self.all.len() {
                let i = starts.len();
                let f = self.all[i];
                let group = self.slices[f.slice][f.at].frag.and_then(Kind::group);
                match f.tree {
                    Some(_) if let Some((n, kind)) = call_at(self.slices[f.slice], f.at) => {
                        starts.push(out.len() as u32);
                        marks::open(&mut out, kind);
                        out.push('x');
                        let mut end = i;
                        for _ in 0..n { end = self.all[end].after }
                        starts.resize(end, out.len() as u32);
                        marks::close(&mut out);
                    }
                    Some(t) if t.kind == T::Open => { starts.push(out.len() as u32); if let Some(g) = group { marks::open(&mut out, g) } }
                    None if f.shut.is_empty() => { starts.push(out.len() as u32); if group.is_some() { marks::close(&mut out) } }
                    _ => { marks::token(&mut out, f.tree.map_or(f.shut, |t| &t.text)); starts.push((out.len() - f.tree.map_or(f.shut, |t| &t.text).len()) as u32) }
                }
            }
            starts.push(out.len() as u32);
            (out, starts)
        })
    }
    pub(super) fn len(&self) -> usize { self.all.len() }
    pub(super) fn is_comma(&self, i: usize) -> bool { self.tree(i).is_some_and(|t| t.kind == T::Comma) }
    fn tree(&self, i: usize) -> Option<&'t Tree> { self.all.get(i)?.tree }

    /// The trees from `i` to `end`, which stand beside each other.
    pub(super) fn between(&self, i: usize, end: usize) -> Res<Rc<[Tree]>> {
        let (mut k, mut n) = (i, 0);
        while k < end { k = self.all[k].after; n += 1 }
        if k != end { return Err("unsupported: a fragment ends in the middle of a token such as `>>`".into()) }
        if n == 0 { return Ok(Rc::from([])) }
        let f = self.all[i];
        Ok(self.slices[f.slice][f.at..f.at + n].into())
    }

    /// The end of the fragment that begins at `i`. None is not possible after `begins` said yes, except for an error.
    pub(super) fn fragment(&self, k: Kind, i: usize) -> Res<usize> {
        let unknown = || format!("unsupported: this is no `{}` fragment that is known here", k.name());
        let whole = |t: &Tree| t.kind == T::Open;
        if k == Kind::Visibility {
            let Some(t) = self.tree(i) else { return Ok(i) };
            if whole(t) { return if t.frag == Some(Kind::Visibility) { Ok(self.all[i].after) } else { Ok(i) } }
            if &*t.text != "pub" { return Ok(i) }
            let Some(p) = self.tree(i + 1).filter(|p| p.kind == T::LParen) else { return Ok(i + 1) };
            let inside = |n: usize| p.kids.get(n).map_or("", |t| &*t.text);
            if inside(0) == "in" { return Err(unknown()) }
            return Ok(if matches!(inside(0), "crate" | "self" | "super") && p.kids.len() == 1 { self.all[i + 1].after } else { i + 1 });
        }
        let Some(t) = self.tree(i) else { return Err(unknown()) };
        let after = self.all[i].after;
        if k == Kind::Block && t.kind == T::Lifetime { return Err("expected a block, found a `lifetime` fragment".into()) }
        if whole(t) && let Some(f) = t.frag && !is_whole(k, f) { return Err(format!("expected `{}`, found a `{}` fragment", k.name(), f.name())) }
        match k {
            Kind::Tree | Kind::Ident | Kind::Lifetime => return Ok(after),
            Kind::Literal => {
                if whole(t) { return Ok(after) }
                if &*t.text != "-" { return Ok(after) }
                return match self.tree(i + 1) { Some(n) if matches!(n.kind, T::Int | T::Float) => Ok(i + 2), _ => Err("expected a number after `-`".into()) };
            }
            Kind::Meta => {
                if whole(t) { return if t.frag == Some(Kind::Meta) { Ok(after) } else { Err(unknown()) } }
                let mut j = i + (&*t.text == "::") as usize;
                loop {
                    if !self.tree(j).is_some_and(|t| matches!(t.kind, T::Ident | T::Up | T::SelfValue | T::SelfType)) { return Err(unknown()) }
                    j += 1;
                    if self.tree(j).is_none_or(|t| &*t.text != "::") { break }
                    j += 1;
                }
                return match self.tree(j) {
                    Some(t) if &*t.text == "=" => self.fragment(Kind::Expr, j + 1),
                    Some(t) if !close(&t.text).is_empty() => Ok(self.all[j].after),
                    _ => Ok(j),
                };
            }
            Kind::Item if whole(t) => return if t.frag == Some(Kind::Item) { Ok(after) } else { Err(unknown()) },
            // The same kind again is taken as it is.
            Kind::Type | Kind::Path | Kind::Block | Kind::Statement if whole(t) && t.frag == Some(k) => return Ok(after),
            Kind::Pattern | Kind::OnePattern if whole(t) && matches!(t.frag, Some(Kind::Pattern | Kind::OnePattern)) && self.tree(after).is_none_or(|t| &*t.text != "|") => return Ok(after),
            // A literal or name and nothing that could go on with it.
            Kind::Expr | Kind::OldExpr if matches!(t.kind, T::Ident | T::Int | T::Str | T::Float | T::Char | T::True | T::False) && self.tree(after).is_none_or(|n| matches!(&*n.text, "," | ";" | "=>")) => return Ok(after),
            _ => {}
        }
        if matches!(k, Kind::Item | Kind::Statement) && let Some(n) = self.item(i, k == Kind::Item)? { return Ok(n) }
        if k == Kind::Item { return Err("expected an item".into()) }
        // `_`, and blocks with a word before them that are not known here, stand alone.
        let ends = |i: usize| self.tree(i).is_none_or(|n| matches!(&*n.text, "," | ";" | "=>"));
        if matches!(k, Kind::Expr | Kind::OldExpr) && t.kind == T::Underscore && ends(after) { return Ok(after) }
        if matches!(k, Kind::Expr | Kind::OldExpr | Kind::Statement) && matches!(&*t.text, "const" | "unsafe") && self.tree(after).is_some_and(|b| b.kind == T::LBrace) && ends(self.all[after].after) { return Ok(self.all[after].after) }
        if k == Kind::Path { return self.path(i).ok_or_else(unknown) }
        let (text, starts) = self.printed();
        let group = k.group().ok_or_else(unknown)?;
        let end = match crate::parse::fragment(text, starts[i], group, k != Kind::OnePattern) {
            Ok(end) => end,
            // A type that is known only later, as `Self::A`.
            Err(_) if k == Kind::Type && let Some(end) = self.path(i) && self.tree(end).is_none_or(|t| &*t.text != "+") => return Ok(end),
            Err(m) => return Err(m.map_or_else(unknown, |m| format!("unsupported: this is no `{}` fragment that is known here: {m}", k.name()))),
        };
        // What has no mark of its own may begin and end at the same place.
        let j = starts.partition_point(|s| *s < end);
        if starts[j] != end { return Err("unsupported: a fragment ends in the middle of a token such as `>>`".into()) }
        let mut n = i;
        while n < j { n = self.all[n].after }
        Ok(n)
    }
    /// The end of the path that begins at `i`, as it stands in a type; None if it is none that is known here.
    fn path(&self, i: usize) -> Option<usize> {
        let text = |i: usize| self.tree(i).map_or("", |t| &*t.text);
        let mut j = i + (text(i) == "::") as usize;
        loop {
            if !matches!(self.tree(j)?.kind, T::Ident | T::Up | T::SelfValue | T::SelfType) { return None }
            j += 1;
            if text(j) == "::" && matches!(text(j + 1), "<" | "<<") { j += 1 }
            let mut depth = 0;
            while depth > 0 || matches!(text(j), "<" | "<<") {
                let t = self.tree(j)?;
                match &*t.text {
                    "<" => depth += 1,
                    "<<" => depth += 2,
                    ">" => depth -= 1,
                    ">>" if depth > 1 => depth -= 2,
                    "::" | "," | "&" | "&&" | "*" | "=" | "+" | "-" | "->" | "!" | "?" | ":" | "(" | "[" | "{" => {}
                    _ if word(t) || plain_literal(t) || matches!(t.kind, T::Open | T::Lifetime | T::Underscore) => {}
                    _ => return None,
                }
                j = self.all[j].after;
                if depth == 0 { break }
            }
            match text(j) { "(" => return None, "::" => j += 1, _ => return Some(j) }
        }
    }
    /// The end of the item that begins at `i`, or None if none does.
    fn item(&self, mut i: usize, attributes: bool) -> Res<Option<usize>> {
        let text = |i: usize| self.tree(i).map_or("", |t| &*t.text);
        let from = i;
        while text(i) == "#" && text(i + 1) == "[" { i = self.all[i + 1].after }
        if i > from && !attributes { return Err("unsupported: an attribute before a statement in a macro".into()) }
        let f = self.all[i.min(self.all.len() - 1)];
        if self.tree(i).is_some() && let Some((n, _)) = call_at(self.slices[f.slice], f.at) {
            if !attributes { return Ok(None) }
            for _ in 0..n { i = self.all[i].after }
            let braces = self.slices[f.slice][f.at + n - 1].kind == T::LBrace;
            return if braces { Ok(Some(i)) } else if text(i) == ";" { Ok(Some(i + 1)) } else { Err("a macro that gives items is called with braces, or with a `;` after it".into()) };
        }
        i = self.fragment(Kind::Visibility, i)?;
        let block = text(i + 1) == "{";
        let word = text(i);
        match word {
            "fn" | "struct" | "enum" | "impl" | "trait" | "mod" => {}
            "const" if block && !attributes => return Ok(None),
            "use" | "type" | "static" | "const" if !block => {}
            "unsafe" if block && !attributes => return Ok(None),
            "extern" | "async" | "unsafe" | "union" | "auto" | "macro" | "safe" => return Err("unsupported: this item in a macro".into()),
            _ if !attributes && i == from => return Ok(None),
            _ => return Err("expected an item".into()),
        }
        let only = matches!(word, "use" | "type" | "static") || word == "const" && text(i + 1) != "fn";
        while let Some(t) = self.tree(i) {
            let next = self.all[i].after;
            if t.kind == T::Semi { return Ok(Some(next)) }
            if t.kind == T::LBrace && !only {
                if matches!(text(next), ">" | "," | ">>") { return Err("unsupported: a value in braces as an argument of a type, in a macro".into()) }
                return Ok(Some(next));
            }
            if t.frag == Some(Kind::Block) && !only { return Ok(Some(next)) }
            i = next;
        }
        Err("expected `;` or a body at the end of this item".into())
    }
}

/// How many trees the call that begins there has, and which group it becomes. None if there is no call.
pub(super) fn call_at(ts: &[Tree], from: usize) -> Option<(usize, Group)> {
    let path = |i: usize| ts.get(i).is_some_and(|t| matches!(t.kind, T::Ident | T::Up | T::SelfValue));
    let text = |i: usize| ts.get(i).map_or("", |t| &*t.text);
    let mut i = from;
    if !path(i) || i > 0 && matches!(text(i - 1), "::" | ".") { return None }
    while text(i + 1) == "::" && path(i + 2) { i += 2 }
    if ts.get(i + 1).is_none_or(|t| t.kind != T::Not) { return None }
    i += 2;
    if text(i - 2) == "macro_rules" && ts.get(i).is_some_and(word) { i += 1 }
    let t = ts.get(i).filter(|t| t.kind != T::Open && !close(&t.text).is_empty())?;
    let next = text(i + 1);
    let kind = if t.kind == T::LBrace && !matches!(next, "." | "?") { Group::Braces } else if next == ";" { Group::Calls } else { Group::Call };
    Some((i + 1 - from, kind))
}

/// Can a fragment of the kind `k` begin with the whole one `t`, which a macro passes on? If not, the rule does not fit.
/// As `Parser::nonterminal_may_begin_with` in rustc.
fn begins_whole(k: Kind, f: Kind, t: &Tree) -> bool {
    use Kind::*;
    match k {
        Tree | Item | Statement | Visibility => true,
        Ident | Lifetime => false,
        Expr | OldExpr => matches!(f, Block | Expr | OldExpr | Literal | Path),
        Type => matches!(f, Type | Path),
        Literal => f == Literal || matches!(f, Expr | OldExpr) && is_literal(t),
        Block => matches!(f, Block | Statement | Expr | OldExpr | Literal),
        Path | Meta => matches!(f, Statement | Pattern | OnePattern | Expr | OldExpr | Type | Literal | Meta | Path),
        Pattern | OnePattern => matches!(f, Expr | OldExpr | Literal | Meta | Pattern | OnePattern | Path | Type),
    }
}
/// And is it one then? If not, that is an error, and no other rule is tried.
fn is_whole(k: Kind, f: Kind) -> bool {
    use Kind::*;
    match k {
        Item => matches!(f, Item | Visibility),
        Statement => matches!(f, Statement | Item | Visibility | Block | Expr | OldExpr | Literal | Path),
        Block => f == Block,
        // The type may be a path.
        Path => matches!(f, Path | Type),
        Meta => matches!(f, Meta | Path | Type),
        // Any expression is one here; only its use says that it must be a literal.
        Pattern | OnePattern => !matches!(f, Meta | Type),
        _ => true,
    }
}
/// Can a fragment begin with this? If not, the rule does not fit; if so and it is none, it is an error.
fn begins(k: Kind, t: Option<&Flat>) -> bool {
    // Even a `vis`, which can be nothing, does not fit where nothing follows.
    let Some(t) = t.and_then(|t| t.tree) else { return false };
    if t.kind == T::Open {
        return t.frag.is_none_or(|f| begins_whole(k, f, t));
    }
    let s = &*t.text;
    match k {
        Kind::Tree | Kind::Item | Kind::Statement => true,
        Kind::Expr => begins_expr(t) && s != "let" || s == "_",
        Kind::OldExpr => begins_expr(t) && s != "let" && s != "const",
        Kind::Type => begins_type(t),
        Kind::Ident => word(t),
        Kind::Lifetime => t.kind == T::Lifetime,
        Kind::Literal => s == "-" || plain_literal(t),
        Kind::Visibility => s == "," || word(t) || t.kind == T::Underscore || begins_type(t),
        // One from a `$x:lifetime` too, which is an error then.
        Kind::Block => t.kind == T::LBrace || t.kind == T::Lifetime && t.from == From::Name,
        Kind::Path | Kind::Meta => s == "::" || word(t) || t.kind == T::Underscore,
        Kind::Pattern | Kind::OnePattern => word(t) || plain_literal(t) || matches!(s, "_" | "(" | "[" | "&" | "-" | "&&" | ".." | "..." | "::" | "<" | "<<") || s == "|" && k == Kind::Pattern,
    }
}
fn plain_literal(t: &Tree) -> bool { matches!(t.kind, T::True | T::False | T::Int | T::Float | T::Char | T::Str) }
/// Is this group a literal, perhaps with a `-`?
pub(super) fn is_literal(t: &Tree) -> bool {
    if t.kind != T::Open { return plain_literal(t) }
    match &*t.kids { [v] => is_literal(v), [minus, v] => &*minus.text == "-" && matches!(v.kind, T::Int | T::Float), _ => false }
}
fn begins_expr(t: &Tree) -> bool {
    match t.kind {
        T::Ident | T::SelfValue | T::SelfType | T::Up | T::Break | T::Continue | T::Const | T::False | T::True | T::For | T::If | T::Let | T::Loop | T::Match | T::Return | T::While => true,
        T::OtherKw => matches!(&*t.text, "async" | "do" | "box" | "gen" | "move" | "try" | "unsafe" | "yield"),
        T::ItemKw => &*t.text == "static",
        T::Lifetime | T::LParen | T::LBrace | T::LBracket => true,
        _ => plain_literal(t) || matches!(&*t.text, "!" | "-" | "*" | "|" | "||" | "&" | "&&" | ".." | "..." | "..=" | "<" | "<<" | "::" | "#"),
    }
}
fn begins_type(t: &Tree) -> bool {
    match t.kind {
        T::Ident | T::SelfValue | T::SelfType | T::Up | T::Underscore | T::For | T::Impl | T::Fn | T::LParen | T::LBracket | T::Lifetime => true,
        T::OtherKw => matches!(&*t.text, "unsafe" | "typeof" | "dyn"),
        T::ItemKw => &*t.text == "extern",
        _ => matches!(&*t.text, "!" | "*" | "&" | "&&" | "?" | "<" | "<<" | "::"),
    }
}

/// Put `m` into the last repetition of the variable `i`, which is `depth` deep.
fn put(way: &mut Way, i: usize, depth: usize, m: Match) {
    let slot = &mut Rc::make_mut(&mut way.found)[i];
    let mut list = match slot { None => { *slot = Some(m); return } Some(Match::Many(l)) => l, Some(Match::One(_)) => return };
    for _ in 1..depth { let Some(Match::Many(l)) = list.last_mut() else { return }; list = l }
    list.push(m);
}

impl Rule {
    /// What the variables stand for if the arguments fit, or None if they do not.
    pub(super) fn fits(&self, args: &Arguments) -> Res<Option<Found>> {
        let mut now = vec![Way { step: 0, found: Rc::new(vec![None; self.names.len()]) }];
        let mut at = 0;
        // How many ways came through each step for this token. Two at the same step go on alike, so that they fail or are
        // ambiguous, and more of them change nothing.
        let mut seen = vec![0u8; self.steps.len()];
        loop {
            seen.fill(0);
            let token = args.all.get(at);
            let is = |t: &Tree| token.and_then(|f| f.tree).is_some_and(|x| x.kind != T::Open && x.text == t.text && x.kind == t.kind && (x.from == From::Dollar) == (t.from == From::Dollar));
            let (mut next, mut wants, mut ends) = (vec![], vec![], vec![]);
            while let Some(mut w) = now.pop() {
                if seen[w.step] == 2 { continue }
                seen[w.step] += 1;
                match &self.steps[w.step] {
                    Step::Token(t) => if is(t) { w.step += 1; next.push(w) },
                    Step::Close(c) => if token.is_some_and(|f| f.tree.is_none() && f.shut == *c) { w.step += 1; next.push(w) },
                    Step::Repeat { how, vars, depth, after } => {
                        for i in vars.clone() { put(&mut w, i, *depth, Match::Many(vec![])) }
                        if *how != '+' { now.push(Way { step: *after, found: w.found.clone() }) }
                        w.step += 1;
                        now.push(w);
                    }
                    Step::Again(how, from) => {
                        now.push(Way { step: w.step + 1, found: w.found.clone() });
                        if *how != '?' { w.step = *from; now.push(w) }
                    }
                    Step::Separator(s) => {
                        now.push(Way { step: w.step + 2, found: w.found.clone() });
                        if is(s) { w.step += 1; next.push(w) }
                    }
                    Step::AfterSeparator(from) => { w.step = *from; now.push(w) }
                    Step::Var(k, ..) => if begins(*k, token) { wants.push(w) },
                    Step::End => if token.is_none() { ends.push(w) },
                }
            }
            if token.is_none() {
                match ends.len() {
                    0 => return Ok(None),
                    1 => return Ok(ends.pop().map(|w| Found { all: w.found })),
                    _ => return Err("ambiguous: the arguments fit in more than one way".into()),
                }
            }
            match (next.len(), wants.len()) {
                (0, 0) => return Ok(None),
                (_, 0) => { now = next; at += 1 }
                (0, 1) => {
                    let Some(mut w) = wants.pop() else { return Ok(None) };
                    let Step::Var(k, i, depth) = self.steps[w.step] else { return Ok(None) };
                    let end = args.fragment(k, at)?;
                    let mut found = args.between(at, end)?;
                    // It stays one thing, whatever comes beside it.
                    if !matches!(k, Kind::Tree | Kind::Ident | Kind::Lifetime) {
                        let same = matches!(&*found, [t] if t.kind == T::Open && t.frag == Some(k));
                        if !same { found = Rc::from([Tree { frag: Some(k), kids: found.clone(), ..Tree::new(T::Open, "", 0) }]) }
                    }
                    put(&mut w, i, depth, Match::One(found));
                    w.step += 1;
                    now.push(w);
                    at = end;
                }
                _ => return Err("ambiguous: more than one part of the rule could go on here".into()),
            }
        }
    }
}
pub(super) struct Found { all: Rc<Vec<Option<Match>>> }

// ------------------------------------------------ What a rule gives

/// How the body becomes tokens: where they stand, and the context that each of them gets.
pub(super) struct Give<'e> {
    pub rule: &'e Rule,
    pub found: &'e Found,
    pub at: (u32, u32),
    pub call: u32,
    pub mark: &'e mut dyn FnMut(u32) -> u32,
    /// How many more tokens there may be.
    pub left: &'e mut usize,
}
const LARGE: &str = "unsupported: this makes too much code";
fn size(ts: &[Tree]) -> usize { ts.iter().map(|t| 1 + t.text.len() / 16 + size(&t.kids)).sum() }

impl Give<'_> {
    pub(super) fn all(&mut self) -> Res<Vec<Tree>> {
        let mut out = vec![];
        self.parts(&self.rule.body, &mut vec![], &mut out)?;
        Ok(out)
    }
    /// What the variable stands for in these repetitions: deeper ones do not matter to it.
    fn look(&self, name: &str, at: &[usize]) -> Option<&Match> {
        let mut m = self.found.all[*self.rule.names.get(name)?].as_ref()?;
        for i in at { match m { Match::Many(l) => m = l.get(*i)?, Match::One(_) => break } }
        Some(m)
    }
    fn parts(&mut self, ps: &[Part], at: &mut Vec<usize>, out: &mut Vec<Tree>) -> Res<()> {
        for p in ps {
            *self.left = self.left.checked_sub(1).ok_or(LARGE)?;
            match p {
                Part::Token(t, body) => {
                    let kids = if body.is_empty() { Rc::from([]) } else { let mut kids = vec![]; self.parts(body, at, &mut kids)?; kids.into() };
                    // A bracket keeps what stands beside it, any other token stands alone.
                    out.push(Tree { kids, joint: t.joint && !close(&t.text).is_empty(), at: self.at.0, end: self.at.1, call: self.call, context: (self.mark)(t.context), ..t.clone() });
                }
                Part::Var(name, kind) => {
                    let found = match self.look(name, at) { Some(Match::One(ts)) => ts.clone(), _ => return Err(format!("`${name}` still repeats here")) };
                    // A rule can double its arguments each time.
                    *self.left = self.left.checked_sub(size(&found)).ok_or(LARGE)?;
                    match &*found {
                        // The group stands where the variable does.
                        [t] if t.kind == T::Open => out.push(Tree { at: self.at.0, end: self.at.1, call: self.call, ..t.clone() }),
                        [t] if matches!(kind, Kind::Ident | Kind::Lifetime) => out.push(Tree { joint: false, from: if t.from == From::Token { From::Name } else { t.from }, ..t.clone() }),
                        ts => out.extend_from_slice(ts),
                    }
                }
                Part::Repeat(body, separator, how) => {
                    let mut count = None;
                    for name in variables(body) {
                        let Some(Match::Many(l)) = self.look(name, at) else { continue };
                        if *count.get_or_insert(l.len()) != l.len() { return Err("the variables in this repetition are repeated a different number of times".into()) }
                    }
                    let Some(n) = count else { return Err("this repetition has no variable that says how often".into()) };
                    if n == 0 && *how == '+' { return Err("this must repeat at least once".into()) }
                    for i in 0..n {
                        if i > 0 && let Some(s) = separator { out.push(Tree { at: self.at.0, end: self.at.1, call: self.call, joint: false, context: (self.mark)(s.context), ..s.clone() }) }
                        at.push(i);
                        self.parts(body, at, out)?;
                        at.pop();
                    }
                }
            }
        }
        Ok(())
    }
}
