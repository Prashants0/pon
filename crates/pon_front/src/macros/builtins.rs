//! The macros of the library that say something about the source, and how source is shown.
use super::*;
pub(super) const NAMES: &[&str] = &["macro_rules", "thread_local", "line", "column", "file", "stringify", "concat", "dbg", "format_args", "module_path", "include_str", "include_bytes", "compile_error", "env", "option_env"];

/// Would this text in quotes, as a format string, use a variable by its name: `{x}`, `{:w$}`?
pub(super) fn takes_names(text: &str) -> bool { takes_others(text, &[]) }
/// The same, but for these names.
fn takes_others(text: &str, given: &[&str]) -> bool {
    if !text.contains('{') { return false }
    // As it is read: the braces of `\u{feff}` are none of the text.
    let read = if text.contains('\\') { crate::parse::unquoted(text.as_bytes(), (0, text.len() as u32)).ok() } else { None };
    let text = read.as_deref().unwrap_or(text);
    let name = |s: &str| s.find(|c: char| c != '_' && !c.is_alphanumeric()).unwrap_or(s.len());
    text.replace("{{", "").split('{').skip(1).any(|p| {
        let p = p.split('}').next().unwrap_or(p);
        let (who, spec) = p.split_once(':').unwrap_or((p, ""));
        let who = who.trim();
        if who.starts_with(|c: char| c == '_' || c.is_alphabetic()) && !given.contains(&who) { return true }
        // What it is filled up with and on which side, the sign, `#`, and `0` if that is not the number of the width.
        let sides = ['<', '^', '>'];
        let mut rest = spec.strip_prefix(|_: char| true).and_then(|r| r.strip_prefix(sides)).or_else(|| spec.strip_prefix(sides)).unwrap_or(spec);
        rest = rest.strip_prefix(['+', '-']).unwrap_or(rest);
        rest = rest.strip_prefix('#').unwrap_or(rest);
        if !rest.starts_with("0$") { rest = rest.strip_prefix('0').unwrap_or(rest) }
        // The width, and after a point how exact it is: `w$`, or `1$`, which is no name.
        for _ in 0..2 {
            let (count, after) = rest.split_at(name(rest));
            if let Some(after) = after.strip_prefix('$') {
                if !given.contains(&count) && !(!count.is_empty() && count.bytes().all(|c| c.is_ascii_digit())) { return true }
                rest = after;
            } else if after.starts_with('.') { rest = after }
            let Some(r) = rest.strip_prefix('.') else { break };
            rest = r;
        }
        rest.contains('$')
    })
}
/// Can the argument after these be the format string? Not after one that has places to fill. Of `assert_eq!(a, b, HERE)`
/// only the third can, whatever the others are.
pub(super) fn may_be_format(before: &[Tree], compares: bool) -> bool {
    if before.last().is_some_and(|t| t.kind != T::Comma) { return false }
    if compares { return commas(before) == 2 }
    !before.split(|t| t.kind == T::Comma).any(|a| matches!(a, [t] if t.kind == T::Str && t.text.contains('{')))
}
/// How many commas are between arguments, and not in the `<..>` of a type.
fn commas(ts: &[Tree]) -> usize {
    let (mut count, mut deep) = (0, 0usize);
    for (i, t) in ts.iter().enumerate() {
        match &*t.text {
            _ if matches!(t.kind, T::Open | T::Str | T::Char) => {}
            "," if deep == 0 => count += 1,
            "<" if deep > 0 || opens_types(&ts[..i]) => deep += 1,
            "<<" if deep > 0 || opens_types(&ts[..i]) => deep += 2,
            ">" => deep = deep.saturating_sub(1),
            ">>" => deep = deep.saturating_sub(2),
            _ => {}
        }
    }
    count
}
/// Does a `<` after these begin types? So it does after `::`, where a value begins, and after the type of an `as`.
fn opens_types(before: &[Tree]) -> bool {
    let Some(last) = before.last() else { return true };
    if last.kind != T::Ident { return !matches!(last.kind, T::Int | T::Float | T::Str | T::Char | T::Open | T::LParen | T::LBracket | T::LBrace | T::Question | T::SelfValue | T::True | T::False | T::Gt | T::Shr) }
    let mut i = before.len() - 1;
    while i >= 2 && &*before[i - 1].text == "::" && before[i - 2].kind == T::Ident { i -= 2 }
    while i > 0 && matches!(&*before[i - 1].text, "*" | "const" | "mut" | "&" | "::") { i -= 1 }
    i > 0 && &*before[i - 1].text == "as"
}

/// All of a format string as text, if that is known: each argument has its name and its own text, and must be used.
fn only_text(format: &str, args: &[(Option<Rc<str>>, Option<String>)]) -> Option<String> {
    let (mut out, mut rest, mut next, mut used) = (String::new(), format, 0, vec![false; args.len()]);
    while let Some(i) = rest.find(['{', '}']) {
        out += &rest[..i];
        let twice = rest[i..].starts_with("{{") || rest[i..].starts_with("}}");
        if twice { out.push_str(&rest[i..i + 1]); rest = &rest[i + 2..]; continue }
        let end = i + rest[i..].strip_prefix('{')?.find('}')? + 1;
        let name = rest[i + 1..end].trim_end();
        // rustc allows white space only after a name, and no sign before a number.
        let bare = name.trim_start();
        if bare.starts_with('+') || bare.len() < name.len() && bare != ":" { return None }
        let name = bare.strip_suffix(':').unwrap_or(bare).trim_end();
        let k = if name.is_empty() { next += 1; next - 1 } else if let Ok(k) = name.parse() { k } else { args.iter().position(|a| a.0.as_deref() == Some(name))? };
        out += args.get(k)?.1.as_ref()?;
        used[k] = true;
        rest = &rest[end + 1..];
    }
    out += rest;
    used.iter().all(|u| *u).then_some(out)
}

impl Expander<'_> {
    pub(super) fn builtin(&mut self, name: &str, args: &[Tree], site: &Tree) -> Res<Vec<Tree>> {
        if name == "thread_local" {
            let number = self.expansion(u32::MAX);
            let context = self.mark(number);
            return local_keys(args, site, self.file, (number, context))
        }
        if name == "dbg" { return self.debug_values(args, site) }
        if name == "format_args" { return self.format_args(args, site) }
        if name == "option_env" { return self.option_env(args, site) }
        if !matches!(name, "env" | "stringify" | "concat" | "include_str" | "include_bytes" | "compile_error") && !args.is_empty() { return Err("expected no arguments".into()) }
        let (line, column) = self.place(site);
        let (kind, text) = match name {
            "line" => (T::Int, format!("{line}u32")),
            "column" => (T::Int, format!("{column}u32")),
            "file" => (T::Str, format!("{:?}", self.file)),
            "stringify" => (T::Str, format!("{:?}", stringify(args)?)),
            "module_path" => (T::Str, format!("{:?}", self.module_path())),
            "include_str" => match String::from_utf8(self.contents(args)?) {
                Ok(text) => (T::Str, format!("{text:?}")),
                Err(_) => return Err("this file is not valid UTF-8".into()),
            },
            "include_bytes" => (T::Str, format!("b\"{}\"", self.contents(args)?.escape_ascii())),
            "env" => (T::Str, format!("{:?}", self.env(args)?)),
            "compile_error" => return Err(self.only_text(args)?),
            _ => (T::Str, format!("{:?}", self.concat(args, false)?)),
        };
        Ok(vec![Tree { kids: Rc::from([]), ..Tree { kind, text: text.into(), frag: None, ..site.clone() } }])
    }
    /// The name of the program, which it has from its file, and the modules.
    fn module_path(&self) -> String {
        let name = std::path::Path::new(self.root).file_stem().map_or("main".into(), |n| n.to_string_lossy().replace('-', "_"));
        std::iter::once(&*name).chain(self.module.iter().map(|m| m.split(crate::modules::BLOCK).next().unwrap_or(m))).collect::<Vec<_>>().join("::")
    }
    /// The one text that a macro gets.
    fn only_text(&mut self, args: &[Tree]) -> Res<String> {
        let args = match args { [rest @ .., t] if t.kind == T::Comma => rest, all => all };
        if args.iter().any(|t| t.kind == T::Comma) || args.len() == 1 && args[0].kind != T::Str && args[0].kind != T::Open || args.is_empty() { return Err("expected one text in quotes".into()) }
        self.concat(args, true)
    }
    /// What is in the file that is named from the folder of this one.
    fn contents(&mut self, args: &[Tree]) -> Res<Vec<u8>> {
        let name = self.only_text(args)?;
        self.told.outside = true;
        let Some(folder) = self.folder else { return Err("unsupported: nobody knows in which folder this file is".into()) };
        std::fs::read(folder.join(&name)).map_err(|e| format!("cannot read `{name}`: {e}"))
    }

    /// The variable of the environment with this name, if there is one.
    fn variable(&mut self, name: &[Tree]) -> Res<(String, Option<String>)> {
        let name = self.only_text(name)?;
        self.told.outside = true;
        let value = self.outside.variable(&name).map_err(|_| format!("the environment variable `{name}` is not valid Unicode"))?;
        Ok((name, value))
    }
    fn env(&mut self, args: &[Tree]) -> Res<String> {
        let args = match args { [rest @ .., t] if t.kind == T::Comma => rest, all => all };
        let (name, message) = match args.iter().position(|t| t.kind == T::Comma) { Some(i) => (&args[..i], Some(&args[i + 1..])), None => (args, None) };
        if message.is_some_and(|m| m.iter().any(|t| t.kind == T::Comma)) { return Err("expected one or two texts in quotes".into()) }
        let (name, value) = self.variable(name)?;
        let message = match message { Some(m) => self.only_text(m)?, None => format!("the environment variable `{name}` is not defined where this is built") };
        value.ok_or(message)
    }
    fn option_env(&mut self, args: &[Tree], site: &Tree) -> Res<Vec<Tree>> {
        // In braces, since it is no pattern.
        let code = match self.variable(args)?.1 { Some(v) => format!("{{ std::option::Option::Some({v:?}) }}"), None => "{ std::option::Option::None::<&'static str> }".into() };
        self.filled(&code, vec![], site)
    }

    /// Line and column of a call, both from 1.
    fn place(&self, site: &Tree) -> (usize, usize) {
        let before = &self.src[..site.at as usize];
        (before.matches('\n').count() + 1, before.rsplit('\n').next().unwrap_or("").chars().count() + 1)
    }

    /// The literals between commas as one text. Calls among them are expanded first. `texts`: only those in quotes are right.
    fn concat(&mut self, ts: &[Tree], texts: bool) -> Res<String> {
        // One of them may lead back to here.
        if self.level + self.deep > LIMIT { return Err(TOO_DEEP.into()) }
        self.deep += 1;
        let text = self.literals(ts, texts);
        self.deep -= 1;
        text
    }
    fn literals(&mut self, ts: &[Tree], texts: bool) -> Res<String> {
        let mut out = String::new();
        let mut args: Vec<&[Tree]> = ts.split(|t| t.kind == T::Comma).collect();
        if args.last().is_some_and(|a| a.is_empty()) { args.pop(); }
        for a in args {
            match a {
                [t] if t.kind == T::Open => out += &self.concat(&t.kids, texts)?,
                [t] if texts && t.kind != T::Str => return Err("expected a text in quotes".into()),
                [t] => out += &literal(t)?,
                [minus, t] if !texts && minus.kind == T::Minus && matches!(t.kind, T::Int | T::Float) => { out.push('-'); out += &literal(t)? }
                _ if let Some((n, _)) = call_at(a, 0) && n == a.len() && self.is_ours(a, 0, n) => {
                    let site = self.site(a, 0, n);
                    let known = self.within;
                    let before = self.expansions.len() as u32;
                    let body = self.expand(a, 0, n, &site)?;
                    if self.expansions.len() as u32 > before { self.within = before }
                    let text = self.concat(&body, texts);
                    self.within = known;
                    if body.is_empty() || body.iter().any(|t| t.kind == T::Comma) { return Err("expected a literal".into()) }
                    out += &text?;
                }
                _ => return Err("expected a literal".into()),
            }
        }
        Ok(out)
    }

    /// `dbg!`: each value is computed once, shown by reference, and given back. No name of it can hide one in the value.
    fn debug_values(&mut self, ts: &[Tree], site: &Tree) -> Res<Vec<Tree>> {
        let (line, column) = self.place(site);
        let place = format!("[{}:{line}:{column}]", self.file);
        let args = Arguments::new(ts);
        let (mut code, mut values, mut i) = (String::new(), vec![], 0);
        while i < args.len() {
            let end = args.fragment(Kind::Expr, i)?;
            let value = Tree { frag: Some(Kind::Expr), kids: args.between(i, end)?, ..site.clone() };
            let shown = stringify(std::slice::from_ref(&value))?;
            values.push(value);
            if !code.is_empty() { code.push(',') }
            code += &format!(r#"match (__operand) {{ __value => {{ eprintln!("{{}} {{}} = {{:#?}}", {place:?}, {shown:?}, __value); __value }} }}"#);
            i = end;
            if i < args.len() { if !args.is_comma(i) { return Err("expected a comma".into()) } i += 1 }
        }
        let code = if values.is_empty() { format!(r#"eprintln!("{{}}", {place:?})"#) } else { format!("({code})") };
        self.filled(&code, values, site)
    }
    /// This code, with the values in turn where `__operand` stands.
    fn filled(&mut self, code: &str, values: Vec<Tree>, site: &Tree) -> Res<Vec<Tree>> {
        let made = trees(&mut written(code), 0, "", 0, Read::All).map_err(|d| d.message)?;
        let number = self.expansion(u32::MAX);
        let context = self.mark(number);
        fn fill(ts: &[Tree], values: &mut dyn Iterator<Item = Tree>, site: &Tree, context: u32) -> Rc<[Tree]> {
            ts.iter().map(|t| {
                if &*t.text == "__operand" { return values.next().unwrap_or_else(|| t.clone()) }
                Tree { kids: fill(&t.kids, values, site, context), at: site.at, end: site.end, call: site.call, context, ..t.clone() }
            }).collect()
        }
        Ok(fill(&made, &mut values.into_iter(), site, context).to_vec())
    }

    /// `format_args!`: the values are borrowed at once, and a closure writes them when that is asked for. What is
    /// only text is one, as for rustc, which takes texts and integers that stand there as part of it.
    fn format_args(&mut self, ts: &[Tree], site: &Tree) -> Res<Vec<Tree>> {
        let args = Arguments::new(ts);
        if args.len() == 0 { return Err("requires at least a format string argument".into()) }
        // The name before each, if it has one, and the value.
        let (mut list, mut i): (Vec<(Option<Tree>, Rc<[Tree]>)>, usize) = (vec![], 0);
        while i < args.len() {
            let named = if list.is_empty() { None } else { args.between(i, args.len())?.get(..2).filter(|t| t[0].kind == T::Ident && t[1].kind == T::Eq).map(|t| t[0].clone()) };
            if named.is_some() { i += 2 }
            let end = args.fragment(Kind::Expr, i)?;
            list.push((named, args.between(i, end)?));
            i = end;
            if i < args.len() { if !args.is_comma(i) { return Err("expected a comma".into()) } i += 1 }
        }
        fn alone(ts: &[Tree]) -> Option<&Tree> { match ts { [t] if t.kind == T::Open => alone(&t.kids), [t] => Some(t), _ => None } }
        fn plain(ts: &[Tree]) -> Option<&Tree> { match ts { [t] if matches!(t.kind, T::Open | T::LParen) => plain(&t.kids), [t] => Some(t), [t, rest @ ..] if matches!(t.kind, T::And | T::AndAnd) => plain(rest), _ => None } }
        let format = list.remove(0).1;
        let format = match alone(&format) {
            Some(t) if t.kind == T::Str && !t.text.starts_with('b') => format[0].clone(),
            _ if matches!(call_at(&format, 0), Some((n, _)) if n == format.len()) => {
                let text = format!("{:?}", self.concat(&format, true)?);
                // Names that are given here are no variables.
                if takes_others(&text, &list.iter().filter_map(|l| l.0.as_ref().map(|n| &*n.text)).collect::<Vec<_>>()) { return Err("unsupported: a name in braces in text made by a macro; write the text out".into()) }
                Tree { kids: Rc::from([]), ..Tree { kind: T::Str, text: text.into(), frag: None, ..site.clone() } }
            }
            _ => return Err("the first argument must be a string literal".into()),
        };
        let shown: Vec<_> = list.iter().map(|(name, v)| (name.as_ref().map(|n| n.text.clone()), plain(v).filter(|t| matches!(t.kind, T::Str | T::Int) && fits(t)).and_then(|t| literal(t).ok()))).collect();
        if let Some(text) = alone(std::slice::from_ref(&format)).and_then(|t| literal(t).ok()).and_then(|t| only_text(&t, &shown)) {
            return self.filled(&format!("__formed_text({text:?})"), vec![], site);
        }
        let (mut values, mut borrows, mut uses, mut count) = (vec![], String::new(), String::new(), 0);
        let mut inside = vec![];
        for ((name, value), (_, text)) in list.into_iter().zip(shown) {
            let value = Tree { frag: Some(Kind::Expr), kids: value, ..Tree { kind: T::Open, text: "".into(), ..site.clone() } };
            uses.push(',');
            if let Some(n) = name { inside.push(n); uses += "__operand = "; }
            if text.is_some() { uses += "__operand"; inside.push(value); continue }
            borrows += "&(__operand), ";
            uses += &format!("*__values.{count}");
            values.push(value);
            count += 1;
        }
        values.push(format);
        values.extend(inside);
        self.filled(&format!("__formed(&({borrows}), &|__values, __to| write!(__to, __operand{uses}))"), values, site)
    }
}

/// How many macros rustc goes through for one of its own, besides that one, and how many what it gets is in: the limit
/// counts them too. Asked of rustc for each.
pub(super) fn levels(name: &str, args: &[Tree]) -> (u32, u32) {
    let count = args.split(|t| t.kind == T::Comma).filter(|a| !a.is_empty()).count();
    let message = |before: usize| if count <= before { (0, 1) } else { (if count == before + 1 { 2 } else { 1 }, 2) };
    match name.strip_prefix("debug_").unwrap_or(name) {
        "println" | "eprintln" | "writeln" if count < 1 + (name == "writeln") as usize => (2, 2),
        "print" | "println" | "eprint" | "eprintln" | "format" | "write" | "writeln" => (1, 2),
        "assert" => { let (own, inside) = message(1); let d = (name != "assert") as u32; (own + d, inside + d) }
        "assert_eq" | "assert_ne" => { let (own, inside) = if count <= 2 { (0, 1) } else { (1, 2) }; let d = name.starts_with("debug_") as u32; (own + d, inside + d) }
        "panic" => if count == 1 { (2, 2) } else { (1, 2) },
        "todo" | "unimplemented" => if count == 0 { (0, 0) } else { (4, 5) },
        "unreachable" => if count == 0 { (1, 1) } else { (5, 6) },
        "dbg" => if count > 1 { (4, 2) } else { (3, 1) },
        "vec" | "matches" | "format_args" => (0, 1),
        _ => (0, 0),
    }
}

/// Tokens as rustc shows them: as they were written where that is known, else by a few rules for pairs.
/// A fragment is one thing beside others, and inside as it was written.
pub(super) fn stringify(ts: &[Tree]) -> Res<String> {
    let mut out = String::new();
    append(ts, &mut out)?;
    // It would be broken into lines, by rules of its own.
    if out.len() > 74 { return Err("unsupported: too long to be shown as text".into()) }
    Ok(out)
}
fn tight(a: &Tree, b: &Tree) -> bool {
    if a.joint && a.kind != T::Open { return true }
    let punct = |t: &Tree| t.kind != T::Open && close(&t.text).is_empty() && !word(t) && !matches!(t.kind, T::Lifetime | T::Int | T::Float | T::Str | T::Char | T::Underscore);
    // rustc does not see a word in what a `$x:ident` was.
    let name = matches!(a.kind, T::Ident | T::Fn | T::SelfType | T::Pub) && a.from != From::Name;
    match &*b.text {
        "," | ";" | "." if !punct(a) => true,
        "(" => name || &*a.text == ".",
        "[" if a.kind == T::Hash => true,
        "!" if b.kind == T::Not => name && a.kind == T::Ident,
        _ => &*a.text == "." && !punct(b) || &*a.text == "$" && word(b),
    }
}
fn append(ts: &[Tree], out: &mut String) -> Res<()> {
    for (i, t) in ts.iter().enumerate() {
        if i > 0 && !tight(&ts[i - 1], t) { out.push(' ') }
        if t.from == From::Doc { return Err("unsupported: a doc comment shown as text".into()) }
        if t.text.contains('\n') { return Err("unsupported: more than one line shown as text".into()) }
        if t.from == From::Dollar { out.push('$') }
        out.push_str(&t.text);
        let padded = t.kind == T::LBrace && t.wide;
        if padded { out.push(' ') }
        append(&t.kids, out)?;
        if padded { out.push(' ') }
        out.push_str(close(&t.text));
    }
    Ok(())
}

// How tightly an expression holds together, as rustc prints it.
const LOOSE: u8 = 0;
const UNARY: u8 = 13;
const POSTFIX: u8 = 14;
fn operator(t: &Tree) -> Option<u8> {
    Some(match t.kind {
        T::As => 12, T::Star | T::Slash | T::Percent => 11, T::Plus | T::Minus => 10, T::Shl | T::Shr => 9, T::And => 8, T::Caret => 7, T::Or => 6,
        T::EqEq | T::Ne | T::Lt | T::Le | T::Gt | T::Ge => 5, T::AndAnd => 4, T::OrOr => 3, _ => return None,
    })
}
/// How tightly the whole of it does, or None if that is not known here.
fn strength(ts: &[Tree]) -> Option<u8> {
    if let [t] = ts && t.kind == T::Open { return strength(&t.kids) }
    let first = ts.first()?;
    if matches!(first.kind, T::Or | T::OrOr | T::If | T::Match | T::While | T::For | T::Loop | T::LBrace | T::Return | T::Break | T::Continue | T::OtherKw | T::Lifetime | T::Lt) { return None }
    let (mut least, mut value) = (POSTFIX, false);
    for (i, t) in ts.iter().enumerate() {
        if matches!(t.kind, T::DotDot | T::Eq | T::Lt | T::Shl) || (T::PlusEq..=T::ShrEq).contains(&t.kind) || matches!(&*t.text, "..=" | "...") { return None }
        if value && let Some(p) = operator(t) { least = least.min(p); value = false; continue }
        if !value && matches!(t.kind, T::Minus | T::Not | T::Star | T::And | T::AndAnd | T::Mut) { least = least.min(UNARY); continue }
        // After `as` stands a type, where `<` and `&` are none of these.
        if i > 0 && ts[i - 1].kind == T::As && t.kind != T::Ident { return None }
        value = true;
    }
    Some(least)
}

/// The condition of an `assert!`, whose message shows it as it was before any call in it was expanded.
/// A fragment gets parentheses where it needs them.
pub(super) fn condition(ts: &[Tree]) -> Res<String> {
    // Each call is one name until then, and no name that is there already.
    fn has(ts: &[Tree], name: &str) -> bool { ts.iter().any(|t| t.text.contains(name) || has(&t.kids, name)) }
    let mut mark = "__call".to_string();
    while has(ts, &mark) { mark.push('_') }
    let mut calls = vec![];
    let mut out = String::new();
    source(ts, &mut out, &mark, &mut calls)?;
    let mut shown = crate::parse::stringify(out.as_bytes());
    for (i, c) in calls.iter().enumerate().rev() { shown = shown.replace(&format!("{mark}{i}_"), c) }
    if shown.len() > 74 { return Err("unsupported: the condition is too long to be shown; give `assert!` a message of its own".into()) }
    Ok(shown)
}
fn source(ts: &[Tree], out: &mut String, mark: &str, calls: &mut Vec<String>) -> Res<()> {
    let mut i = 0;
    while i < ts.len() {
        let t = &ts[i];
        if t.from == From::Dollar { return Err("unsupported: `$crate` in the condition of `assert!`; give it a message of its own".into()) }
        if let Some((n, _)) = call_at(ts, i) {
            let g = &ts[i + n - 1];
            let path: String = ts[i..i + n - 1].iter().map(|t| &*t.text).collect();
            let inside = stringify(&g.kids)?;
            calls.push(if g.kind == T::LBrace { format!("{path} {{ {inside} }}") } else { format!("{path}{}{inside}{}", g.text, close(&g.text)) });
            marks::token(out, &format!("{mark}{}_", calls.len() - 1));
            i += n;
            continue;
        }
        if t.kind == T::Open {
            let unknown = || "unsupported: this fragment in the condition of `assert!`; give it a message of its own".to_string();
            let before = i.checked_sub(1).map(|i| &ts[i]);
            let unary = before.is_some_and(|b| matches!(b.kind, T::Minus | T::Not | T::Star | T::And | T::AndAnd | T::Mut)) && (i == 1 || operator(&ts[i - 2]).is_some() || matches!(ts[i - 2].kind, T::Not | T::Comma | T::Eq));
            let left = if unary { UNARY } else { before.map_or(LOOSE, |b| operator(b).map_or(LOOSE, |p| p + 1)) };
            let right = ts.get(i + 1).map_or(LOOSE, |n| match n.kind {
                T::Dot | T::Question | T::LParen | T::LBracket => POSTFIX,
                T::EqEq | T::Ne | T::Lt | T::Le | T::Gt | T::Ge => 6,
                _ => operator(n).unwrap_or(LOOSE),
            });
            let needs = left.max(right);
            let expr = matches!(t.frag, Some(Kind::Expr | Kind::OldExpr | Kind::Literal));
            let paren = expr && needs > LOOSE && strength(&t.kids).ok_or_else(unknown)? < needs;
            if paren { marks::token(out, "(") }
            source(&t.kids, out, mark, calls)?;
            if paren { marks::token(out, ")") }
            i += 1;
            continue;
        }
        if t.text.contains('\n') { return Err("unsupported: more than one line in the condition of `assert!`; give it a message of its own".into()) }
        marks::token(out, &t.text);
        source(&t.kids, out, mark, calls)?;
        if !close(&t.text).is_empty() { marks::token(out, close(&t.text)) }
        i += 1;
    }
    Ok(())
}

/// A text that goes over lines, written in one.
pub(super) fn one_line(kind: T, text: &str) -> Res<String> {
    let t = Tree::new(kind, text, 0);
    let value = literal(&t).map_err(|m| m.trim_start_matches("unsupported: ").to_string())?;
    Ok(if kind == T::Char { format!("{:?}", value.chars().next().unwrap_or(' ')) } else { format!("{value:?}") })
}

/// Is this a text, or a whole number that its type has room for? rustc makes only such a one a part of the text.
fn fits(t: &Tree) -> bool {
    let Ok((value, suffix)) = crate::lex::parse_int(t.text.as_bytes()) else { return t.kind == T::Str };
    let bits = match suffix { b"" | b"i32" => 31, b"u8" => 8, b"i8" => 7, b"u16" => 16, b"i16" => 15, b"u32" => 32, b"i64" | b"isize" => 63, b"u64" | b"usize" => 64, b"i128" => 127, b"u128" => 128, _ => 0 };
    bits > 0 && value.leading_zeros() >= 128 - bits
}
pub(super) fn literal(t: &Tree) -> Res<String> {
    let s = &*t.text;
    match t.kind {
        T::True | T::False => Ok(t.text.to_string()),
        T::Int => {
            let (value, suffix) = crate::lex::parse_int(s.as_bytes()).map_err(|(_, m)| m)?;
            if !matches!(suffix, b"" | b"u8" | b"u16" | b"u32" | b"u64" | b"u128" | b"usize" | b"i8" | b"i16" | b"i32" | b"i64" | b"i128" | b"isize" | b"f32" | b"f64") {
                return Err("invalid numeric suffix".into());
            }
            Ok(value.to_string())
        }
        T::Float => {
            crate::lex::parse_float(s.as_bytes())
                .map_err(|(_, m)| m)?;
            Ok(s.strip_suffix("f64")
                .or_else(|| s.strip_suffix("f32"))
                .unwrap_or(s)
                .replace('_', ""))
        }
        T::Str | T::Char if s.starts_with('b') => {
            Err("unsupported: byte literals in `concat!`, or with more than one line".into())
        }
        T::Str if s.starts_with('r') => {
            let n = s.find('"').ok_or("expected raw string")? + 1;
            Ok(s[n..s.len() + 1 - n].replace("\r\n", "\n"))
        }
        T::Str | T::Char => {
            let mut rest = &s[1..s.len() - 1];
            let mut value = String::new();
            while let Some(ch) = rest.chars().next() {
                if ch == '\\' {
                    let (ch, n) =
                        crate::parse::unescape(rest.as_bytes()).map_err(|_| "invalid escape")?;
                    value.extend(ch);
                    rest = &rest[n..];
                } else {
                    if !rest.starts_with("\r\n") {
                        value.push(ch)
                    }
                    rest = &rest[ch.len_utf8()..];
                }
            }
            if t.kind == T::Char && value.chars().count() != 1 {
                return Err("invalid character literal".into());
            }
            Ok(value)
        }
        _ => Err("expected a literal".into()),
    }
}

/// Each key is a static, which holds a function that makes the first value. `number`: that of this
/// expansion, since one call of a macro may make several keys of one name. `context`: that of a name that no one can write.
/// What was written goes into it as it is, and not as text: what a macro was given would be no group any more.
fn local_keys(args: &[Tree], site: &Tree, file: &str, (number, context): (u32, u32)) -> Res<Vec<Tree>> {
    let mut out = vec![];
    let args = if args.last().is_some_and(|t| t.kind == T::Semi) { &args[..args.len()-1] } else { args };
    if args.is_empty() { return Err("expected a thread-local static".into()) }
    for part in args.split(|t| &*t.text == ";") {
        let (attrs, i) = attributes(part, 0);
        let (mut cfg, mut conditions) = (String::new(), vec![]);
        let mut skip = false;
        for a in attrs {
            if a.is_idle() { continue }
            if a.name != "cfg" { return Err("unsupported: thread-local attribute".into()) }
            if a.ts.len() == 2 && a.ts[1].kids.len() == 2 && a.ts[1].kids[1].kind == T::LParen && a.ts[1].kids[1].kids.is_empty() {
                if &*a.ts[1].kids[0].text == "any" { skip = true; continue }
                if &*a.ts[1].kids[0].text == "all" { continue }
            }
            cfg += "#[__operand] ";
            conditions.push(a.ts);
        }
        if skip { continue }
        let p = &part[i..];
        let public = match p {
            [v, ..] if v.frag == Some(Kind::Visibility) => 1,
            [v, inside, ..] if v.kind == T::Pub && inside.kind == T::LParen => 2,
            [v, ..] if v.kind == T::Pub => 1,
            _ => 0,
        };
        let (public, p) = p.split_at(public);
        // The first one that is not in `<..>`, as in `Box<dyn Iterator<Item = i32>>`.
        let mut deep = 0;
        let eq = p.iter().position(|t| {
            deep += match &*t.text { "<" => 1, ">" => -1, ">>" => -2, _ => 0 };
            deep == 0 && &*t.text == "="
        });
        let Some(eq) = eq else { return Err("expected a thread-local initializer".into()) };
        if eq < 4 || &*p[0].text != "static" || &*p[2].text != ":" || p[1].kind != T::Ident {
            return Err("unsupported: expected static NAME: Type = value;".into())
        }
        let (name, ty) = (&p[1], &p[3..eq]);
        let whole;
        let (init, eager) = match &p[eq + 1..] {
            [c, g] if &*c.text == "const" && (&*g.text == "{" || g.frag == Some(Kind::Block)) => (std::slice::from_ref(g), true),
            expr => { whole = Tree { kind: T::Open, text: "".into(), frag: Some(Kind::Expr), kids: expr.into(), ..site.clone() }; (std::slice::from_ref(&whole), false) }
        };
        let id = format!("{file}/{}/{number}/{}", site.at, name.text).bytes().fold(14695981039346656037u64, |h, b| (h ^ b as u64).wrapping_mul(1099511628211));
        let constant = if eager { "const " } else { "" };
        // In brackets, as the text of a value begins at its first name, and not at the mark before that.
        let code = format!("
            {cfg} __operand static __operand: std::thread::LocalKey<__operand> = (__formed_key({id}usize, __pon_tls_init{id}, {eager}));
            {cfg} {constant}fn __pon_tls_init{id}() -> __operand {{ return __operand }}");
        let made = trees(&mut written(&code), 0, "", 0, Read::All).map_err(|d| d.message)?;
        let given = conditions.iter().copied().chain([public, std::slice::from_ref(name), ty]).chain(conditions.iter().copied()).chain([ty, init]);
        fn fill<'t>(tokens: &[Tree], given: &mut dyn Iterator<Item = &'t [Tree]>, site: &Tree, context: u32) -> Vec<Tree> {
            tokens.iter().flat_map(|t| {
                if &*t.text == "__operand" { return given.next().unwrap_or(&[]).to_vec() }
                vec![Tree {
                    kids: fill(&t.kids, given, site, context).into(), at: site.at, end: site.end, call: site.call,
                    context: if &*t.text == "__formed_key" { context } else { site.context }, ..t.clone()
                }]
            }).collect()
        }
        out.extend(fill(&made, &mut { given }, site, context));
    }
    Ok(out)
}
