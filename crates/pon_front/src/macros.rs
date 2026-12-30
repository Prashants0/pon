//! Declarative macros. Tokens in a delimited group form one tree.
use crate::{
    diag,
    lex::{Lexer, T},
    parse::Parser,
};
use pon_ir::Diag;
use std::collections::{HashMap, HashSet};
mod builtins;
pub(crate) mod hygiene;

#[derive(Clone)]
struct Tree {
    s: String,
    kind: T,
    start: u32,
    end: u32,
    children: Vec<Tree>,
    opaque: Option<String>,
    context: usize,
}

fn close(s: &str) -> &'static str {
    match s {
        "(" => ")",
        "[" => "]",
        "{" => "}",
        _ => "",
    }
}

/// Say which bracket is wrong, in the words the parser uses.
#[cold]
fn unbalanced(l: &Lexer, open: u32, until: &str) -> Diag {
    let found = std::str::from_utf8(&l.src[l.start as usize..l.end as usize]).unwrap_or("");
    match (l.tok, until) {
        (T::Eof, "}") => crate::scan::why_unclosed(l.src, open),
        (T::Eof, _) => {
            let c = l.src[open as usize] as char;
            diag("syntax", open, open + 1, format!("this `{c}` is never closed"))
        }
        (T::RBrace, "") => diag(
            "unexpected-close-brace",
            l.start,
            l.end,
            "this `}` closes nothing".into(),
        ),
        (_, "") => diag("syntax", l.start, l.end, format!("this `{found}` closes nothing")),
        _ => diag("syntax", l.start, l.end, format!("expected `{until}`, found `{found}`")),
    }
}

/// The tokens up to `until`, which closes the bracket at `open`.
fn trees(l: &mut Lexer, open: u32, until: &str, depth: u32) -> Result<Vec<Tree>, Diag> {
    let mut out = vec![];
    loop {
        l.next();
        let (start, end, kind) = (l.start, l.end, l.tok);
        let s = std::str::from_utf8(&l.src[start as usize..end as usize]).unwrap_or("");
        if kind == T::Bad {
            return Err(diag(l.bad.code, start, end, l.bad.msg.into()));
        }
        if s == until {
            break;
        }
        if matches!(kind, T::Eof | T::RParen | T::RBrace | T::RBracket) {
            return Err(unbalanced(l, open, until));
        }
        if depth > 128 {
            return Err(diag(
                "too-deep",
                start,
                end,
                "this code is nested too deeply".into(),
            ));
        }
        if matches!(kind, T::OuterDoc | T::InnerDoc) && depth > 0 {
            let text = if s.starts_with("//") {
                &s[3..]
            } else {
                &s[3..s.len() - 2]
            };
            let doc = format!(
                "#{}[doc = {:?}]",
                if kind == T::InnerDoc { "!" } else { "" },
                text
            );
            let mut tokens = trees(&mut Lexer::new(&doc, false), 0, "", depth + 1)?;
            for t in &mut tokens {
                t.start = start;
                t.end = end
            }
            out.extend(tokens);
            continue;
        }
        let children = if depth == 0
            && s == "{"
            && out
                .iter()
                .rev()
                .take_while(|t: &&Tree| !matches!(&*t.s, ";" | "{"))
                .any(|t| t.s == "fn")
            && let (Some(end), _) = crate::scan::skip_body(l.src, l.pos, &mut vec![])
            && !l.src[l.pos..end].contains(&b'!')
        {
            // Original source is copied directly between edits. Only a body
            // containing a bang can introduce or invoke a macro.
            l.pos = end;
            l.end = end as u32;
            vec![]
        } else if close(s) != "" {
            trees(l, start, close(s), depth + 1)?
        } else {
            vec![]
        };
        out.push(Tree {
            s: s.into(),
            kind,
            start,
            end: l.end,
            children,
            opaque: None,
            context: 0,
        });
        // A file can have a short prelude of definitions and a long tail
        // of ordinary items. Until we see a call, all possible user macro
        // names are known. Avoid building trees for an unrelated tail.
        if depth == 0
            && out.len() == 4
            && token(&out, 0) == "macro_rules"
            && token(&out, 1) == "!"
            && s == "{"
        {
            let rest = std::str::from_utf8(&l.src[l.pos..]).unwrap();
            if !may_define(rest)
                && !rest
                    .match_indices('!')
                    .any(|(at, _)| rest[..at].trim_end().ends_with(token(&out, 2)))
            {
                break;
            }
        }
    }
    Ok(out)
}

fn token(ts: &[Tree], i: usize) -> &str {
    ts.get(i).map_or("", |t| &t.s)
}
// The path scanner recognizes qualified library names as a contiguous string.
fn separate(out: &mut String, t: &Tree) {
    if t.s != "::" && !out.ends_with("::") {
        out.push(' ')
    }
}
fn print(t: &Tree, out: &mut String) {
    out.push_str(&t.s);
    for c in &t.children {
        separate(out, c);
        print(c, out)
    }
    out.push_str(close(&t.s));
}

fn ident(t: &Tree) -> bool {
    !matches!(
        t.kind,
        T::Str | T::Char | T::Lifetime | T::Underscore | T::OuterDoc | T::InnerDoc
    ) && t.s.starts_with(|c: char| c.is_alphabetic() || c == '_')
}

type Res<A> = Result<A, String>;

enum Part {
    Token(Tree, Vec<Part>),
    Var(String, String),
    Repeat(Vec<Part>, Option<Tree>, String),
}

fn parts(
    ts: &[Tree],
    pattern: bool,
    names: &mut HashMap<String, usize>,
    depth: usize,
) -> Res<Vec<Part>> {
    let mut out = vec![];
    let mut i = 0;
    while i < ts.len() {
        let t = &ts[i];
        i += 1;
        if t.s != "$" {
            out.push(Part::Token(
                t.clone(),
                parts(&t.children, pattern, names, depth)?,
            ));
        } else if !pattern && token(ts, i) == "crate" {
            // In a single-file crate both paths have the same root.
            out.push(Part::Token(ts[i].clone(), vec![]));
            i += 1;
        } else if token(ts, i) == "(" {
            let body = parts(&ts[i].children, pattern, names, depth + 1)?;
            i += 1;
            let sep = if matches!(token(ts, i), "*" | "+" | "?") {
                None
            } else {
                i += 1;
                ts.get(i - 1).cloned()
            };
            let op = token(ts, i);
            if !matches!(op, "*" | "+" | "?")
                || op == "?" && sep.is_some()
                || pattern && nullable(&body)
            {
                return Err("invalid or empty repetition".into());
            }
            out.push(Part::Repeat(body, sep, op.into()));
            i += 1;
        } else {
            let Some(var) = ts.get(i).filter(|v| ident(v) || v.s == "_") else {
                return Err("expected a variable after `$`".into());
            };
            let name = var.s.clone();
            i += 1;
            // Of a macro that this one defines: it stays as it is.
            if !pattern && !names.contains_key(&name) {
                out.extend([Part::Token(t.clone(), vec![]), Part::Token(var.clone(), vec![])]);
                continue;
            }
            let mut kind = "";
            if pattern {
                if name != "_" && names.insert(name.clone(), depth).is_some() {
                    return Err(format!("duplicate binding `{name}`"));
                }
                kind = token(ts, i + 1);
                if token(ts, i) != ":"
                    || !matches!(
                        kind,
                        "expr"
                            | "ident"
                            | "ty"
                            | "tt"
                            | "literal"
                            | "pat"
                            | "block"
                            | "stmt"
                            | "path"
                            | "lifetime"
                            | "vis"
                            | "meta"
                            | "item"
                    )
                {
                    return Err(format!("unknown fragment for `{name}`"));
                }
                i += 2;
            }
            out.push(Part::Var(name, kind.into()));
        }
    }
    Ok(out)
}

fn nullable(ps: &[Part]) -> bool {
    ps.iter().all(|p| match p {
        Part::Repeat(_, _, op) => op != "+",
        Part::Var(_, k) => k == "vis",
        _ => false,
    })
}

// FIRST and FOLLOW include all ways of passing over an optional
// repetition. Checking just the first token misses e.g. `$e:expr $(,)? +`.
fn first<'a>(ps: &'a [Part], out: &mut Vec<&'a str>) {
    for p in ps {
        match p {
            Part::Token(t, _) => out.push(&t.s),
            Part::Var(_, k) => out.push(match &**k {
                "block" => "$block",
                "ident" => "$ident",
                "ty" => "$ty",
                "path" => "$path",
                _ => "$",
            }),
            Part::Repeat(body, ..) => first(body, out),
        }
        if !nullable(std::slice::from_ref(p)) {
            break;
        }
    }
}

fn follows<'a>(ps: &'a [Part], next: &[&'a str]) -> Res<()> {
    let mut following = next.to_vec();
    for p in ps.iter().rev() {
        match p {
            Part::Token(_, body) => follows(body, &[])?,
            Part::Repeat(body, sep, op) => {
                let mut after = following.clone();
                if op != "?" {
                    if let Some(t) = sep {
                        after.push(&t.s)
                    } else {
                        first(body, &mut after)
                    }
                }
                follows(body, &after)?;
            }
            Part::Var(_, k) => {
                for &after in &following {
                    let ok = match &**k {
                        "expr" | "stmt" => matches!(after, "=>" | "," | ";"),
                        "pat" => matches!(after, "=>" | "," | "=" | "if" | "in"),
                        "ty" | "path" => matches!(
                            after,
                            "=>" | ","
                                | ";"
                                | "="
                                | "|"
                                | ":"
                                | ">"
                                | ">>"
                                | "["
                                | "{"
                                | "as"
                                | "where"
                                | "$block"
                        ),
                        "vis" => {
                            matches!(
                                after,
                                "," | "$ident"
                                    | "$ty"
                                    | "$path"
                                    | "("
                                    | "["
                                    | "!"
                                    | "*"
                                    | "&"
                                    | "&&"
                                    | "::"
                                    | "<"
                                    | "_"
                            ) || after != "priv"
                                && after.starts_with(|c: char| c.is_alphabetic() || c == '_')
                        }
                        _ => true,
                    };
                    if !ok {
                        return Err(format!("`{after}` cannot follow a `{k}` fragment"));
                    }
                }
            }
        }
        if !nullable(std::slice::from_ref(p)) {
            following.clear()
        }
        first(std::slice::from_ref(p), &mut following);
    }
    Ok(())
}

impl Tree {
    fn literal(&self) -> bool {
        if self.opaque.is_some() && matches!(self.s.as_str(), "(" | "") {
            return match self.children.as_slice() {
                [v] => v.literal(),
                [sign, v] if sign.s == "-" => v.literal(),
                _ => false,
            };
        }
        matches!(
            self.kind,
            T::True | T::False | T::Int | T::Float | T::Char | T::Str
        )
    }
}

// No fallback arm after beginning a nonterminal the parser could not finish.
fn commits(k: &str, t: &Tree) -> bool {
    if t.opaque.is_some() {
        return false;
    }
    let s = t.s.as_str();
    match k {
        "literal" => s == "-",
        "ident" | "tt" | "lifetime" | "block" => false,
        "expr" if s == "let" => false,
        "expr" => {
            ident(t)
                || t.literal()
                || matches!(
                    s,
                    "_" | "("
                        | "{"
                        | "["
                        | "-"
                        | "!"
                        | "*"
                        | "&"
                        | "&&"
                        | ".."
                        | "::"
                        | "|"
                        | "||"
                        | "<"
                        | "#"
                )
                || t.kind == T::Lifetime
        }
        "path" | "meta" => ident(t) || matches!(s, "::" | "_"),
        "pat" => {
            ident(t)
                || t.literal()
                || matches!(
                    s,
                    "-" | "_" | "(" | "[" | ".." | "::" | "&" | "&&" | "|" | "<"
                )
        }
        "ty" => {
            t.kind == T::Lifetime
                || ident(t)
                || matches!(s, "_" | "(" | "[" | "!" | "*" | "&" | "&&" | "::" | "<")
        }
        "item" | "stmt" => true,
        _ => false,
    }
}

fn fragment(k: &str, ts: &[Tree]) -> Option<usize> {
    if k == "vis" && ts.is_empty() {
        return None;
    }
    if k == "vis" {
        return Some(if token(ts, 0) != "pub" {
            0
        } else if token(ts, 1) == "("
            && matches!(token(&ts[1].children, 0), "self" | "super" | "crate" | "in")
        {
            2
        } else {
            1
        });
    }
    let first = ts.first()?;
    // A substituted operand may be only the left part of the next
    // expression. Let the parser consume any following operators as well.
    if let Some(old) = &first.opaque
        && !(k == "expr" && ts.len() > 1 && matches!(&**old, "expr" | "literal" | "block" | "path"))
    {
        return (old == k
            || k == "literal" && old == "expr" && first.literal()
            || k == "tt"
            || k == "expr" && matches!(&**old, "literal" | "block" | "path"))
        .then_some(1);
    }
    match k {
        "expr" if first.s == "let" => None,
        "meta" | "path"
            if !matches!(
                first.kind,
                T::SelfValue | T::SelfType | T::Ident | T::PathSep
            ) && !matches!(&*first.s, "crate" | "super") =>
        {
            None
        }
        "expr" if first.s == "_" => Some(1),
        "expr" if matches!(first.s.as_str(), "const" | "unsafe") && token(ts, 1) == "{" => Some(2),
        "meta" => {
            let mut i = usize::from(first.s == "::");
            if !ident(ts.get(i)?) {
                return None;
            }
            i += 1;
            while token(ts, i) == "::" && ts.get(i + 1).is_some_and(ident) {
                i += 2
            }
            match token(ts, i) {
                "=" => fragment("expr", &ts[i + 1..]).map(|n| n + i + 1),
                "(" => Some(i + 1),
                "::" | "[" | "{" => None,
                _ => Some(i),
            }
        }
        "tt" => Some(1),
        "ident" => ident(first).then_some(1),
        "lifetime" => (first.kind == T::Lifetime).then_some(1),
        "literal" => {
            let n = (first.s == "-") as usize;
            matches!(
                ts.get(n)?.kind,
                T::Int | T::Float | T::Str | T::Char | T::True | T::False
            )
            .then_some(n + 1)
        }
        "block" => (first.s == "{").then_some(1),
        "item" => {
            let mut i = 0;
            while token(ts, i) == "#" && token(ts, i + 1) == "[" {
                i += 2
            }
            i += fragment("vis", &ts[i..])?;
            if token(ts, i) == "const" && token(ts, i + 1) == "{" {
                return None;
            }
            if !matches!(
                token(ts, i),
                "fn" | "struct"
                    | "enum"
                    | "impl"
                    | "use"
                    | "trait"
                    | "type"
                    | "const"
                    | "mod"
                    | "static"
            ) {
                return None;
            }
            ts.iter()
                .position(|t| matches!(&*t.s, ";" | "{"))
                .map(|i| i + 1)
        }
        "stmt" if first.s == "let" => {
            let n = ts
                .iter()
                .position(|t| matches!(&*t.s, ";" | "=>" | ","))
                .unwrap_or(ts.len());
            let mut text = String::new();
            for t in &ts[..n] {
                separate(&mut text, t);
                print(t, &mut text);
            }
            text.push(';');
            Parser::new(&text, None).fragment("stmt").map(|_| n)
        }
        "stmt" if first.s == ";" => Some(1),
        "stmt" => fragment("expr", ts),
        _ => {
            if k == "path" && !ident(first) && first.s != "::" {
                return None;
            }
            let mut text = String::new();
            let mut angles = 0u32;
            let mut params = false;
            let mut starts = vec![];
            let mut i = 0;
            while i < ts.len() {
                if !text.is_empty() {
                    separate(&mut text, &ts[i])
                }
                starts.push(text.len() as u32);
                // An invocation in a fragment is a syntactic operand. Its
                // arguments belong to the inner matcher, not this parser.
                if k != "path"
                    && ident(&ts[i])
                    && token(ts, i + 1) == "!"
                    && !close(token(ts, i + 2)).is_empty()
                {
                    text.push_str("macro_operand");
                    starts.extend([u32::MAX; 2]);
                    i += 3;
                } else {
                    let t = &ts[i];
                    // Fragment parsing has no enclosing impl or crate. These
                    // stand for paths only during recognition.
                    if i == 0 && t.s == "::" {
                        text.push_str("root")
                    }
                    if k == "expr"
                        && matches!(
                            t.opaque.as_deref(),
                            Some("expr" | "literal" | "block" | "path")
                        )
                    {
                        text.push_str("macro_operand")
                    } else if t.s == "Self" {
                        text.push_str("MacroSelf")
                    } else {
                        print(t, &mut text)
                    }
                    match &*t.s {
                        "<" if matches!(k, "ty" | "path") || i == 0 || token(ts, i - 1) == "::" => {
                            angles += 1
                        }
                        ">" => angles = angles.saturating_sub(1),
                        ">>" => angles = angles.saturating_sub(2),
                        "|" if k == "expr" && (params || i == 0 || token(ts, i - 1) == "move") => {
                            params = !params
                        }
                        _ => {}
                    }
                    i += 1;
                    if matches!(&*t.s, ";" | "=>") || t.s == "," && angles == 0 && !params {
                        break;
                    }
                }
            }
            starts.push(text.len() as u32);
            let end = Parser::new(&text, None).fragment(k)?;
            let n = starts.iter().position(|p| *p == end).filter(|n| *n > 0)?;
            // The type parser does not consume parenthesized path arguments
            // or trailing trait bounds. Never let those select a later arm.
            if matches!(k, "path" | "ty")
                && (token(ts, n) == "(" || k == "ty" && token(ts, n) == "+")
            {
                return None;
            }
            Some(n)
        }
    }
}

#[derive(Default)]
struct Captures {
    values: Vec<(String, Vec<usize>, Vec<Tree>)>,
    counts: Vec<(String, Vec<usize>, usize)>,
}
fn variables(ps: &[Part], f: &mut impl FnMut(&str)) {
    for p in ps {
        match p {
            Part::Var(name, _) => f(name),
            Part::Token(_, body) | Part::Repeat(body, ..) => variables(body, f),
        }
    }
}

fn starts(ps: &[Part], ts: &[Tree]) -> bool {
    if ts.is_empty() {
        return false;
    }
    for p in ps {
        match p {
            Part::Var(_, kind) => match fragment(kind, ts) {
                Some(0) => {}
                n => return n.is_some(),
            },
            Part::Token(t, _) => return ts[0].opaque.is_none() && ts[0].s == t.s,
            Part::Repeat(body, _, op) => {
                if starts(body, ts) {
                    return true;
                } else if op == "+" {
                    return false;
                }
            }
        }
    }
    false
}

fn consume(
    ps: &[Part],
    ts: &[Tree],
    path: &mut Vec<usize>,
    caps: &mut Captures,
) -> Res<Option<usize>> {
    let mut i = 0;
    for (j, p) in ps.iter().enumerate() {
        match p {
            Part::Token(t, body) => {
                if ts.get(i).is_none_or(|x| x.s != t.s || x.opaque.is_some()) {
                    return Ok(None);
                }
                let children = &ts[i].children;
                if consume(body, children, path, caps)? != Some(children.len()) {
                    return Ok(None);
                }
                i += 1;
            }
            Part::Var(name, k) => {
                let Some(n) = fragment(k, &ts[i..]) else {
                    if ts.get(i).is_some_and(|t| commits(k, t)) {
                        return Err(format!(
                            "unsupported: cannot parse `{k}` fragment starting at `{}`",
                            ts[i].s
                        ));
                    }
                    return Ok(None);
                };
                caps.values
                    .push((name.clone(), path.clone(), ts[i..i + n].to_vec()));
                i += n;
            }
            Part::Repeat(body, sep, op) => {
                let mut count = 0;
                loop {
                    let mut at = i;
                    if count > 0
                        && let Some(s) = sep
                    {
                        if token(ts, i) != s.s {
                            break;
                        }
                        at += 1;
                    }
                    if at == i && starts(&ps[j + 1..], &ts[i..]) && starts(body, &ts[i..]) {
                        return Err("local ambiguity in repetition".into());
                    }
                    let saved = (caps.values.len(), caps.counts.len());
                    path.push(count);
                    let n = consume(body, &ts[at..], path, caps)?;
                    path.pop();
                    let Some(n) = n else {
                        caps.values.truncate(saved.0);
                        caps.counts.truncate(saved.1);
                        break;
                    };
                    if n == 0 {
                        return Err("empty repetition".into());
                    }
                    i = at + n;
                    count += 1;
                    if op == "?" {
                        break;
                    }
                }
                if count == 0 && op == "+" {
                    return Ok(None);
                }
                variables(body, &mut |name| {
                    caps.counts.push((name.into(), path.clone(), count))
                });
            }
        }
    }
    Ok(Some(i))
}

struct Arm {
    pattern: Vec<Part>,
    body: Vec<Part>,
    kinds: HashMap<String, String>,
}
fn definition(ts: &[Tree]) -> Res<Vec<Arm>> {
    let mut arms = vec![];
    let mut i = 0;
    while i < ts.len() {
        if close(token(ts, i)) == "" || token(ts, i + 1) != "=>" || close(token(ts, i + 2)) == "" {
            return Err("expected a delimited pattern => expansion".into());
        }
        let mut names = HashMap::new();
        let pattern = parts(&ts[i].children, true, &mut names, 0)?;
        follows(&pattern, &[])?;
        let body = parts(&ts[i + 2].children, false, &mut names, 0)?;
        let mut kinds = HashMap::new();
        fn collect(ps: &[Part], kinds: &mut HashMap<String, String>) {
            for p in ps {
                match p {
                    Part::Var(n, k) => {
                        kinds.insert(n.clone(), k.clone());
                    }
                    Part::Repeat(b, ..) | Part::Token(_, b) => collect(b, kinds),
                }
            }
        }
        collect(&pattern, &mut kinds);
        arms.push(Arm {
            pattern,
            body,
            kinds,
        });
        i += 3;
        if i < ts.len() && token(ts, i) != ";" {
            return Err("expected `;` between arms".into());
        }
        i += 1;
    }
    if arms.is_empty() {
        return Err("expected a macro arm".into());
    }
    Ok(arms)
}

struct Emit<'a> {
    arm: &'a Arm,
    index: HashMap<String, HashMap<Vec<usize>, Vec<Tree>>>,
    counts: Vec<(String, Vec<usize>, usize)>,
    left: &'a mut usize,
    context: usize,
}

impl Emit<'_> {
    fn emit(&mut self, ps: &[Part], path: &mut Vec<usize>, out: &mut Vec<Tree>) -> Res<()> {
        for p in ps {
            *self.left = self
                .left
                .checked_sub(1)
                .ok_or("unsupported: expansion too large")?;
            match p {
                Part::Token(t, body) => {
                    let mut t = t.clone();
                    t.context = self.context;
                    t.children.clear();
                    if !body.is_empty() {
                        self.emit(body, path, &mut t.children)?
                    }
                    out.push(t);
                }
                Part::Var(name, _) => {
                    let Some(tokens) = self
                        .index
                        .get(name)
                        .and_then(|all| (0..=path.len()).rev().find_map(|d| all.get(&path[..d])))
                    else {
                        return Err(format!("`{name}` is still repeating"));
                    };
                    // Charge the full captured tree before cloning it. A
                    // recursive rule can double its input on every invocation.
                    fn size(t: &Tree) -> usize {
                        1 + t.s.len() / 16 + t.children.iter().map(size).sum::<usize>()
                    }
                    *self.left = self
                        .left
                        .checked_sub(tokens.iter().map(size).sum())
                        .ok_or("unsupported: expansion too large")?;
                    let k = &self.arm.kinds[name];
                    if matches!(&**k, "tt" | "ident" | "lifetime") || tokens.is_empty() {
                        out.extend_from_slice(tokens)
                    } else {
                        let mut t = tokens[0].clone();
                        t.opaque = Some(k.clone());
                        if k == "literal" && t.s == "-"
                            || k == "expr" && !(tokens.len() == 1 && t.kind == T::Str)
                        {
                            t.s = "(".into();
                            t.children = tokens.clone();
                        } else if tokens.len() > 1 {
                            // Invisible delimiters keep forwarded fragments opaque.
                            t.s.clear();
                            t.children = tokens.clone();
                        }
                        out.push(t);
                    }
                }
                Part::Repeat(body, sep, op) => {
                    let mut counts = vec![];
                    variables(body, &mut |name| {
                        if let Some((_, _, n)) =
                            self.counts.iter().find(|(v, p, _)| v == name && p == path)
                        {
                            counts.push(*n)
                        }
                    });
                    let Some(&n) = counts.first() else {
                        return Err("no repeating variable in this repetition".into());
                    };
                    if counts.iter().any(|m| *m != n) || op == "+" && n == 0 || op == "?" && n > 1 {
                        return Err("incompatible repetition lengths".into());
                    }
                    for j in 0..n {
                        if j > 0
                            && let Some(t) = sep
                        {
                            out.push(t.clone())
                        }
                        path.push(j);
                        self.emit(body, path, out)?;
                        path.pop();
                    }
                }
            }
        }
        Ok(())
    }
}

struct Edit {
    origins: Vec<hygiene::Origin>,
    // Offsets of argument tokens retain their own panic locations.
    arguments: Vec<(u32, u32)>,
    start: u32,
    end: u32,
    name: String,
    text: String,
    at: u32,
}
/// The first name that this part of a `use` brings and that a macro has.
fn imported<'t>(ts: &'t [Tree], named: &HashSet<String>) -> Option<&'t Tree> {
    ts.iter().enumerate().find_map(|(i, t)| {
        if !t.children.is_empty() { return imported(&t.children, named) }
        (matches!(token(ts, i + 1), "" | "," | "as") && named.contains(&t.s)).then_some(t)
    })
}

struct Expander<'a> {
    own: bool,
    src: &'a str,
    file: &'a str,
    site: u32,
    /// Name, rules, place, and the expansion that it comes from, or 0.
    defs: Vec<(String, Vec<Arm>, u32, u32)>,
    /// The expansion that is read now, and for each by its number the one around it.
    within: u32,
    around: Vec<u32>,
    exported: HashMap<String, (Vec<Arm>, u32)>,
    edits: Vec<Edit>,
    left: usize,
    fresh: usize,
    definitions: Vec<u32>,
    /// Every macro of the file so far, wherever it is known.
    named: HashSet<String>,
}

/// The macros that every Rust program knows.
const STANDARD: [&str; 35] = [
    "assert", "assert_eq", "assert_ne", "cfg", "column", "compile_error", "concat", "dbg", "debug_assert", "debug_assert_eq",
    "debug_assert_ne", "env", "eprint", "eprintln", "file", "format", "format_args", "include", "include_bytes", "include_str",
    "line", "matches", "module_path", "option_env", "panic", "print", "println", "stringify",
    "thread_local", "todo", "unimplemented", "unreachable", "vec", "write", "writeln",
];

impl Expander<'_> {
    /// Does the last definition of this name come from an expansion which is not around this place, nor around
    /// another definition of the name? Rust expands in no order that says which of them it is then.
    fn is_ambiguous(&self, name: &str) -> bool {
        let mut all = self.defs.iter().rev().filter(|d| d.0 == name).map(|d| d.3);
        let Some(last) = all.next().filter(|&d| d != 0) else { return false };
        let inside = |mut e: u32| loop {
            if e == last { return true }
            if e == 0 { return false }
            e = self.around[e as usize];
        };
        !inside(self.within) && (STANDARD.contains(&name) || all.any(|d| !inside(d)))
    }
    fn walk(&mut self, ts: &[Tree], depth: usize, nest: usize) -> Result<Vec<Tree>, Diag> {
        self.scope(ts, depth, nest, false, nest == 0, false)
    }

    fn scope(
        &mut self,
        ts: &[Tree],
        depth: usize,
        nest: usize,
        keep: bool,
        items: bool,
        statements: bool,
    ) -> Result<Vec<Tree>, Diag> {
        let saved = self.defs.len();

        let mut out = vec![];
        let mut i = 0;
        while i < ts.len() {
            let qualified = token(ts, i) == "std" && token(ts, i + 1) == "::" && token(ts, i + 2) == "thread_local" && token(ts, i + 3) == "!"
                || token(ts, i) == "crate"
                && token(ts, i + 1) == "::"
                && token(ts, i + 3) == "!"
                && self.exported.contains_key(token(ts, i + 2));
            let t = &ts[i];
            if qualified {
                i += 2
            }
            let name = &ts[i].s;
            let error = |end, msg: String| {
                diag(
                    if msg.starts_with("unsupported:") {
                        "unsupported"
                    } else {
                        "macro"
                    },
                    t.start,
                    end,
                    format!("in `{name}!`: {msg}"),
                )
            };
            if nest > 256 || depth > 128 {
                return Err(error(t.end, "recursion limit reached".into()));
            }
            if depth == 0
                && name == "#"
                && token(ts, i + 1) == "["
                && (token(&ts[i + 1].children, 0) == "macro_export"
                    && token(ts, i + 2) == "macro_rules"
                    || token(&ts[i + 1].children, 0) == "macro_use"
                        && matches!(token(ts, i + 2), "mod" | "pub"))
            {
                self.edits.push(Edit {
                    origins: vec![],
                    arguments: vec![],
                    start: t.start,
                    end: ts[i + 1].end,
                    name: name.clone(),
                    text: String::new(),
                    at: 0,
                });
                i += 2;
                continue;
            }
            if name == "use" && !self.named.is_empty() {
                let end = (i..ts.len()).find(|&j| token(ts, j) == ";").unwrap_or(ts.len());
                if let Some(t) = imported(&ts[i + 1..end], &self.named) {
                    let m = format!("macro `{}!` cannot be imported here; use it by its name after it is defined", t.s);
                    return Err(diag("unsupported", t.start, t.end, m));
                }
            }
            if name == "macro_rules" && token(ts, i + 1) == "!" {
                if !self.own {
                    let m = "macros of your own (`macro_rules!`) are not supported yet; write a function, or write the code out";
                    return Err(diag("unsupported", t.start, ts[i + 1].end, m.into()));
                }
                if !ts.get(i + 2).is_some_and(ident) || close(token(ts, i + 3)) == "" {
                    return Err(error(t.end, "expected a name and delimited rules".into()));
                }
                let group = &ts[i + 3];
                let n = token(ts, i + 2);
                let arms = definition(&group.children)
                    .map_err(|m| error(group.end, format!("definition of `{n}`: {m}")))?;
                if i >= 2
                    && token(ts, i - 2) == "#"
                    && token(&ts[i - 1].children, 0) == "macro_export"
                {
                    if self.exported.contains_key(n) {
                        return Err(error(group.end, "duplicate exported macro".into()));
                    }
                    self.exported.insert(
                        n.into(),
                        (
                            definition(&group.children).map_err(|m| error(group.end, m))?,
                            t.start,
                        ),
                    );
                }
                self.defs.push((n.into(), arms, t.start.max(self.site), self.within));
                self.named.insert(n.into());
                i += 4;
                if group.s != "{" {
                    if token(ts, i) != ";" {
                        return Err(error(group.end, "missing semicolon".into()));
                    }
                    i += 1;
                }
                // Generated definitions affect the enclosing scope. Only the
                // outer call has a byte interval to replace in the source.
                if depth != 0 {
                    continue;
                }
                self.edits.push(Edit {
                    origins: vec![],
                    arguments: vec![],
                    start: t.start,
                    end: ts[i - 1].end,
                    name: n.into(),
                    text: String::new(),
                    at: 0,
                });
                continue;
            }
            if token(ts, i + 1) == "!"
                && close(token(ts, i + 2)) != ""
                && (qualified
                    || self.defs.iter().any(|(n, ..)| n == name)
                    || builtins::NAMES[1..].contains(&name.as_str()))
            {
                let group = &ts[i + 2];
                if depth >= 128 {
                    return Err(error(group.end, "recursion limit reached".into()));
                }
                if !qualified && i > 0 && token(ts, i - 1) == "::" {
                    return Err(error(
                        group.end,
                        "unsupported: qualified macro invocation".into(),
                    ));
                }
                if !qualified && self.is_ambiguous(name) {
                    return Err(error(group.end, "ambiguous, since more than one macro of this name may be meant: a macro made this definition".into()));
                }
                let previous = self.site;
                self.site = self.site.max(t.start);
                let mut result = None;
                let rules = if qualified {
                    self.exported.get(name).map(|(a, d)| (a, d))
                } else {
                    self.defs
                        .iter()
                        .rev()
                        .find(|(n, ..)| n == name)
                        .map(|(_, a, d, _)| (a, d))
                };
                if let Some((arms, def)) = rules {
                    for arm in arms {
                        let mut caps = Captures::default();
                        if consume(&arm.pattern, &group.children, &mut vec![], &mut caps)
                            .map_err(|m| error(group.end, m))?
                            != Some(group.children.len())
                        {
                            continue;
                        }
                        let mut body = vec![];
                        self.fresh += 1;
                        let context = self.fresh;
                        self.definitions.push(*def);
                        let mut emit = Emit {
                            arm,
                            index: {
                                let mut index: HashMap<String, HashMap<Vec<usize>, Vec<Tree>>> =
                                    HashMap::new();
                                for (n, p, v) in caps.values {
                                    index.entry(n).or_default().insert(p, v);
                                }
                                index
                            },
                            counts: caps.counts,
                            left: &mut self.left,
                            context,
                        };
                        emit.emit(&arm.body, &mut vec![], &mut body)
                            .map_err(|m| error(group.end, m))?;
                        result = Some(body);
                        break;
                    }
                } else {
                    result = Some(
                        self.builtin(name, group, depth, nest)
                            .map_err(|m| error(group.end, m))?,
                    );
                    // As a format string: rustc lets it take only arguments, no names in scope.
                    if matches!(name.as_str(), "concat" | "stringify")
                        && builtins::may_be_format(&ts[..i])
                        && matches!(token(ts, i + 3), "" | ",")
                        && result.iter().flatten().any(|t| builtins::takes_names(&t.s))
                    {
                        return Err(error(
                            group.end,
                            "unsupported: a name in braces in text made by a macro; write the text out".into(),
                        ));
                    }
                }
                let body = result.ok_or_else(|| error(group.end, "no matching rule".into()))?;
                let start_stmt = statements && (i == 0 || matches!(token(ts, i - 1), ";" | "{"));
                let statement = start_stmt && (token(ts, i + 3) == ";" || group.s == "{");
                let item_call =
                    items && (i == 0 || qualified || matches!(token(ts, i - 1), ";" | "{" | "["));
                let outer = self.within;
                self.around.push(outer);
                self.within = self.around.len() as u32 - 1;
                let mut expanded = self
                    .scope(&body, depth + 1, nest + 1, true, item_call, statement)
                    .map_err(|d| {
                        diag(
                            d.code,
                            t.start,
                            group.end,
                            if depth < 3 {
                                format!("in `{name}!`: {}", d.message)
                            } else {
                                d.message
                            },
                        )
                    })?;
                (self.site, self.within) = (previous, outer);
                if !item_call && !statement && expanded.iter().any(|t| t.s == ";") {
                    return Err(error(
                        group.end,
                        "a statement cannot expand here as an expression".into(),
                    ));
                }
                if !item_call
                    && !statement
                    && expanded.iter().any(|t| t.s == ",")
                    && !expanded.iter().any(|t| matches!(&*t.s, "<" | "|"))
                {
                    return Err(error(
                        group.end,
                        "an expansion must be a single syntactic unit here".into(),
                    ));
                }
                if start_stmt
                    && group.s == "{"
                    && matches!(
                        token(ts, i + 3),
                        "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^" | "==" | "!="
                    )
                {
                    return Err(error(
                        group.end,
                        "a brace-delimited macro at the start of a statement ends it".into(),
                    ));
                }
                // A call in an operator expression is a single operand too.
                let operator = |s: &str| {
                    matches!(
                        s,
                        "+" | "-"
                            | "*"
                            | "/"
                            | "%"
                            | "&"
                            | "|"
                            | "^"
                            | "&&"
                            | "||"
                            | "=="
                            | "!="
                            | "<"
                            | ">"
                            | "<="
                            | ">="
                            | "<<"
                            | ">>"
                            | "!"
                            | "as"
                            | "."
                            | "?"
                    )
                };
                if expanded.len() > 1
                    && (operator(token(ts, i + 3))
                        || i > 0 && operator(token(ts, i - 1))
                        || matches!(token(ts, i + 3), "(" | "["))
                    && !expanded.iter().any(|t| t.s == ";")
                {
                    let mut parens = group.clone();
                    parens.s = "(".into();
                    parens.start = t.start;
                    parens.context = self.fresh;
                    parens.children = expanded;
                    expanded = vec![parens];
                }
                i += 3;
                if depth == 0 {
                    if item_call && group.s != "{" {
                        if token(ts, i) != ";" {
                            return Err(error(
                                group.end,
                                "item invocation requires a semicolon".into(),
                            ));
                        }
                        i += 1;
                    }
                    fn render(
                        x: &Tree,
                        text: &mut String,
                        args: &mut Vec<(u32, u32)>,
                        call: u32,
                        origins: &mut Vec<hygiene::Origin>,
                    ) {
                        separate(text, x);
                        if x.start > call {
                            args.push((text.len() as u32, x.start))
                        }
                        let fragment = if x.s == "(" && x.opaque.as_deref() == Some("expr") {
                            Some(x.literal())
                        } else {
                            None
                        };
                        if fragment.is_some()
                            || x.context != 0
                                && matches!(
                                    x.kind,
                                    T::Ident | T::SelfValue | T::Lifetime | T::Str | T::LParen
                                )
                        {
                            origins.push(hygiene::Origin {
                                start: text.len() as u32,
                                end: (text.len() + x.s.len()) as u32,
                                context: x.context,
                                definition: 0,
                                fragment,
                            });
                        }
                        text.push_str(&x.s);
                        for c in &x.children {
                            render(c, text, args, call, origins)
                        }
                        if fragment.is_some() {
                            origins.push(hygiene::Origin {
                                start: text.len() as u32,
                                end: text.len() as u32 + 1,
                                context: 0,
                                definition: 0,
                                fragment,
                            })
                        }
                        text.push_str(close(&x.s));
                    }
                    let mut text = String::new();
                    let mut arguments = vec![];
                    let mut origins = vec![];
                    // Keep one physical line for the expansion. Newlines in
                    // the literal become escapes before recording offsets.
                    fn escape(x: &mut Tree) -> Res<()> {
                        if x.kind == T::Str && x.s.contains('\n') {
                            x.s = format!("{:?}", builtins::literal(x)?);
                        }
                        for c in &mut x.children {
                            escape(c)?
                        }
                        Ok(())
                    }
                    // An operation introduced by the transcriber starts at the
                    // invocation, even if its first operand is a caller name.
                    if operator(token(&expanded, 1)) {
                        let x = &mut expanded[0];
                        if x.opaque.as_deref() == Some("expr") && x.children.len() == 1 {
                            x.children[0].start = t.start;
                        }
                        x.start = t.start;
                    }
                    for mut x in expanded {
                        escape(&mut x).map_err(|m| error(group.end, m))?;
                        render(&x, &mut text, &mut arguments, t.start, &mut origins)
                    }
                    self.edits.push(Edit {
                        origins,
                        arguments,
                        start: t.start,
                        end: ts[i - 1].end,
                        name: name.clone(),
                        text,
                        at: 0,
                    });
                } else {
                    out.extend(expanded)
                }
                continue;
            }
            if depth > 0
                && (t.opaque.as_deref() == Some("ty") && token(ts, i + 1) == "::"
                    || i > 0 && token(ts, i - 1) == "." && t.opaque.as_deref() == Some("literal"))
            {
                return Err(error(
                    t.end,
                    "this fragment cannot be used as a path prefix or field number".into(),
                ));
            }
            let mut children = vec![];
            if !t.children.is_empty() {
                let module = t.s == "{" && i >= 2 && token(ts, i - 2) == "mod";
                let imported = module
                    && ts[..i - 2]
                        .iter()
                        .rev()
                        .take_while(|x| matches!(&*x.s, "pub" | "(" | "[" | "#"))
                        .any(|a| a.s == "[" && token(&a.children, 0) == "macro_use");
                let members = module
                    || items
                        && t.s == "{"
                        && ts[..i]
                            .iter()
                            .rev()
                            .take_while(|t| !matches!(&*t.s, ";" | "{"))
                            .any(|t| matches!(&*t.s, "impl" | "trait"));
                children = self.scope(
                    &t.children,
                    depth,
                    nest + 1,
                    imported,
                    members,
                    t.s == "{" && !members,
                )?
            }
            if depth > 0 {
                out.push(Tree {
                    children,
                    s: t.s.clone(),
                    opaque: t.opaque.clone(),
                    ..*t
                })
            }
            i += 1;
        }
        if !keep {
            self.defs.truncate(saved)
        }

        Ok(out)
    }
}

/// Replacements in source order. All other bytes are copied unchanged.
pub struct Map {
    definitions: Vec<u32>,
    edits: Vec<Edit>,
    lines: Vec<usize>,
}
impl Map {
    fn locate(&self, p: u32) -> (u32, Option<&Edit>) {
        let n = self.edits.partition_point(|e| e.at <= p);
        if n == 0 {
            return (p, None);
        }
        let e = &self.edits[n - 1];
        let end = e.at + e.text.len() as u32;
        if p < end {
            (e.start, Some(e))
        } else {
            (e.end + (p - end), None)
        }
    }
    pub fn report(&self, ds: &mut [Diag]) {
        for d in ds {
            let (start, edit) = self.locate(d.start);
            d.start = start;
            if let Some(e) = edit {
                d.end = e.end;
                d.message = format!("in `{}!`: {}", e.name, d.message);
            } else {
                d.end = self.locate(d.end).0.max(start)
            }
            d.fix = None;
        }
    }

    pub fn positions(&self, src: &str, original: &str, item: &crate::Item, ir: &mut pon_ir::IrFn) {
        use pon_ir::{Inst, Pos, Term};
        // Positions count from the function keyword, after any attributes.
        // Edits preserve line counts. No position in an item can move
        // unless an edit touches one of its physical lines.
        let first = self
            .lines
            .get(item.line.saturating_sub(1) as usize)
            .copied()
            .unwrap_or(0);
        let next = self
            .edits
            .partition_point(|e| e.at as usize + e.text.len() <= first);
        if self.edits.get(next).is_none_or(|e| e.at >= item.end) {
            return;
        }
        let update = |pos: &mut Pos| {
            let n = item.line.saturating_sub(1) as usize + pos.line as usize;
            let Some(&line) = self.lines.get(n) else {
                return;
            };
            let mut column = 1;
            let at = line
                + src[line..]
                    .char_indices()
                    .find(|&(_, c)| {
                        if column >= pos.col { return true }
                        column += crate::columns::width(c);
                        false
                    })
                    .map_or(src.len() - line, |x| x.0);
            let (mut old, edit) = self.locate(at as u32);
            if let Some(e) = edit
                && let Ok(i) = e
                    .arguments
                    .binary_search_by_key(&(at as u32 - e.at), |a| a.0)
            {
                old = e.arguments[i].1;
                pos.line += original[e.start as usize..old as usize]
                    .matches('\n')
                    .count() as u32;
            }
            let before = &original[..old as usize];
            pos.col = crate::columns::count(before.rsplit('\n').next().unwrap().as_bytes()) + 1;
        };
        for inst in &mut ir.insts {
            match inst {
                Inst::Bin { pos, .. }
                | Inst::Neg { pos, .. }
                | Inst::Bounds { pos, .. }
                | Inst::PanicBytes { pos, .. } => update(pos),
                _ => {}
            }
        }
        for block in &mut ir.blocks {
            if let Term::Panic { pos, .. } = &mut block.term {
                update(pos)
            }
        }
    }
}

// The system search skips long spans without a bang using vector loads.
// Only a bang immediately after macro_rules, whitespace or a comment can
// introduce a definition. Leave anything uncertain to the lexer.
fn may_define(src: &str) -> bool {
    unsafe extern "C" {
        fn memchr(ptr: *const u8, byte: i32, len: usize) -> *const u8;
    }
    let bytes = src.as_bytes();
    let mut start = 0;
    while start < bytes.len() {
        let rest = &bytes[start..];
        // SAFETY: memchr reads at most rest.len() bytes of this live slice.
        let hit = unsafe { memchr(rest.as_ptr(), b'!' as i32, rest.len()) };
        if hit.is_null() {
            return false;
        }
        let i = hit as usize - bytes.as_ptr() as usize;
        let before = src[..i].trim_end();
        // After a comment: `*/`, or one that ends with its line. The bang of
        // `//!` and those inside of a comment cannot be the one of a call.
        if before.ends_with("*/")
            || src[before.len()..i].contains('\n')
                && before
                    .rsplit_once('\n')
                    .is_some_and(|(_, s)| s.contains("//"))
            || builtins::NAMES.iter().any(|n| before.ends_with(n))
        {
            return true;
        }
        start = i + 1;
    }
    false
}

pub fn expand(src: &str) -> Result<Option<(String, Map)>, Vec<Diag>> {
    expand_file(src, "", true)
}

/// Is `macro_rules!` accepted? Expansion works on text, which is wrong in
/// cases that do not show (a macro made by another macro, constants, long
/// fragments), so for now only the tests and who works on it see it.
pub fn own_macros() -> bool {
    static ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var_os("PON_OWN_MACROS").is_some());
    *ON
}

/// `own`: with the macros that the file defines, see `own_macros`.
pub fn expand_file(src: &str, file: &str, own: bool) -> Result<Option<(String, Map)>, Vec<Diag>> {
    if !may_define(src) {
        return Ok(None);
    }
    let mut lexer = Lexer::new(src, false);
    if src.starts_with('\u{feff}') {
        lexer.pos = 3
    }
    let rest = &src[lexer.pos..];
    if rest.starts_with("#!") && !rest[2..].trim_start().starts_with('[') {
        lexer.pos += rest.find('\n').unwrap_or(rest.len())
    }
    // A leading comment can contain a complete example definition.
    // Recheck only when the lexer skipped a non-empty prefix.
    let pos = lexer.pos;
    lexer.next();
    if lexer.start as usize > pos && !may_define(&src[lexer.start as usize..]) {
        return Ok(None);
    }
    lexer.pos = pos;
    let ts = trees(&mut lexer, 0, "", 0).map_err(|d| vec![d])?;
    let mut e = Expander {
        src,
        file,
        own,
        site: 0,
        defs: vec![],
        within: 0,
        around: vec![0],
        exported: HashMap::new(),
        edits: vec![],
        left: 250_000,
        fresh: 0,
        definitions: vec![0],
        named: HashSet::new(),
    };
    e.walk(&ts, 0, 0).map_err(|d| vec![d])?;
    if e.edits.is_empty() {
        return Ok(None);
    }
    let mut text = String::new();
    let mut prev = 0;
    for edit in &mut e.edits {
        text.push_str(&src[prev..edit.start as usize]);
        edit.at = text.len() as u32;
        if edit.name == "thread_local" { eprintln!("EXPANDED {}", edit.text); }
        let old = &src[edit.start as usize..edit.end as usize];
        let lines = old.matches('\n').count();
        if edit.text.contains('\n') {
            return Err(vec![diag(
                "unsupported",
                edit.start,
                edit.end,
                "multiline comment in macro output".into(),
            )]);
        }
        // Keep line numbers stable. Include the original width so a change
        // in a call's length invalidates cached columns in the same function.
        edit.text.push_str(&format!(
            " /*{}",
            crate::columns::count(old.rsplit('\n').next().unwrap().as_bytes())
        ));
        for &(_, arg) in &edit.arguments {
            edit.text.push_str(&format!(",{}", arg - edit.start));
        }
        // Equal text from a different syntax context must invalidate the item.
        for origin in &edit.origins {
            edit.text
                .push_str(&format!(";{}:{}", origin.start, origin.context))
        }
        edit.text.push_str("*/ ");
        edit.text.extend(std::iter::repeat_n('\n', lines));
        text.push_str(&edit.text);
        prev = edit.end as usize;
    }
    text.push_str(&src[prev..]);
    let lines = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(p, _)| p + 1))
        .collect();
    Ok(Some((
        text,
        Map {
            edits: e.edits,
            definitions: e.definitions,
            lines,
        },
    )))
}
