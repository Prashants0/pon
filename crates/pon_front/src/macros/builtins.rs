//! Source-sensitive built-ins use caller spans before printing the expansion.
use super::*;
pub(super) const NAMES: &[&str] = &[
    "macro_rules",
    "thread_local",
    "line",
    "column",
    "file",
    "stringify",
    "concat",
    "dbg",
];

/// Would this text, as a format string, use a variable by its name: `{x}`, `{:w$}`?
pub(super) fn takes_names(text: &str) -> bool {
    text.replace("{{", "").split('{').skip(1).any(|p| {
        let p = p.split('}').next().unwrap_or(p);
        p.contains('$') || p.trim_start().starts_with(|c: char| c == '_' || c.is_alphabetic())
    })
}

/// Can the argument after these be the format string? Not after one that
/// has places to fill, except as in `assert_eq!("{", b, HERE)`.
pub(super) fn may_be_format(before: &[Tree]) -> bool {
    if before.last().is_some_and(|t| t.s != ",") {
        return false;
    }
    let args: Vec<_> = before.split(|t| t.s == ",").collect();
    let at = args
        .iter()
        .position(|a| matches!(a, [t] if t.s.ends_with(['"', '#']) && t.s.contains('{')));
    at.is_none() || (at, args.len()) == (Some(0), 3)
}

impl Expander<'_> {
    pub(super) fn builtin(
        &mut self,
        name: &str,
        group: &Tree,
        depth: usize,
        nest: usize,
    ) -> Res<Vec<Tree>> {
        if name == "thread_local" { return local_keys(group, self.site, self.file) }
        if name == "dbg" {
            return self.debug_values(&group.children);
        }
        if !matches!(name, "stringify" | "concat") && !group.children.is_empty() {
            return Err("expected no arguments".into());
        }
        let before = &self.src[..self.site as usize];
        let text = match name {
            "line" => format!("{}u32", before.matches('\n').count() + 1),
            "column" => format!(
                "{}u32",
                before.rsplit('\n').next().unwrap().chars().count() + 1
            ),
            "concat" => {
                let args = self
                    .walk(&group.children, depth + 1, nest + 1)
                    .map_err(|d| d.message)?;
                format!("{:?}", concat(&args)?)
            }
            "stringify" => format!("{:?}", stringify(&group.children)?),
            "file" => format!("{:?}", self.file),
            _ => unreachable!(),
        };
        let mut result = trees(&mut Lexer::new(&text, false), 0, "", 0).map_err(|d| d.message)?;
        for t in &mut result {
            t.start = self.site;
            t.end = self.site
        }
        Ok(result)
    }
}

// Rust's token printer preserves adjacent source tokens. Where tokens
// were separated, suppress spaces for field access, calls and separators.
// Interpolated nonterminals have invisible delimiters: their contents
// retain source spacing, but the boundary uses the normal spacing rules.
fn stringify(ts: &[Tree]) -> Res<String> {
    fn word(t: &Tree) -> bool {
        t.opaque.is_some()
            || !close(&t.s).is_empty()
            || ident(t)
            || matches!(
                t.kind,
                T::Lifetime | T::Int | T::Float | T::Str | T::Char | T::Underscore
            )
    }
    fn tight(a: &Tree, b: &Tree) -> bool {
        if a.opaque.is_none() && b.opaque.is_none() && a.end == b.start {
            return true;
        }
        if word(a) && matches!(&*b.s, "," | ";" | ".") {
            return true;
        }
        if a.s == "." && word(b) || a.s == "#" && b.s == "[" || a.s == "$" && ident(b) {
            return true;
        }
        a.opaque.is_none()
            && matches!(a.kind, T::Ident | T::SelfType | T::Fn | T::Pub)
            && (b.s == "(" || b.s == "!" && a.kind == T::Ident)
    }
    fn append(ts: &[Tree], out: &mut String) -> Res<()> {
        for (i, t) in ts.iter().enumerate() {
            if i > 0 && !tight(&ts[i - 1], t) {
                out.push(' ')
            }
            if matches!(t.kind, T::OuterDoc | T::InnerDoc) || t.s.contains('\n') {
                return Err("unsupported: multiline stringify input".into());
            }
            if t.opaque.is_some()
                && (t.s.is_empty()
                    || t.s == "(" && matches!(t.opaque.as_deref(), Some("expr" | "literal")))
            {
                append(&t.children, out)?;
                continue;
            }
            if t.s.starts_with("__pon_macro_") {
                return Err("unsupported: stringify of a renamed local".into());
            }
            out.push_str(&t.s);
            let padded = t.s == "{" && t.children.first().is_some_and(|x| x.start != t.start + 1);
            if padded {
                out.push(' ')
            }
            append(&t.children, out)?;
            if padded {
                out.push(' ')
            }
            out.push_str(close(&t.s));
        }
        Ok(())
    }
    let mut out = String::new();
    append(ts, &mut out)?;
    if out.len() > 74 {
        return Err("unsupported: stringify input may need line wrapping".into());
    }
    Ok(out)
}

fn concat(tokens: &[Tree]) -> Res<String> {
    let mut text = String::new();
    let mut i = 0;
    while i < tokens.len() {
        let neg = token(tokens, i) == "-";
        i += neg as usize;
        let t = tokens.get(i).ok_or("expected a literal")?;
        if neg {
            if !matches!(t.kind, T::Float | T::Int) {
                return Err("expected a number after minus".into());
            }
            text.push('-');
        }
        if t.s.is_empty() || t.s == "(" && matches!(t.opaque.as_deref(), Some("expr" | "literal")) {
            if !matches!(t.opaque.as_deref(), Some("expr" | "literal"))
                || t.children.len() > 2
                || t.children.len() == 2 && token(&t.children, 0) != "-"
            {
                return Err("expected a literal".into());
            }
            text.push_str(&concat(&t.children)?);
        } else {
            text.push_str(&literal(t)?);
        }
        i += 1;
        if i < tokens.len() && token(tokens, i) != "," {
            return Err("expected a comma between literals".into());
        }
        i += 1;
    }
    Ok(text)
}

pub(super) fn literal(t: &Tree) -> Res<String> {
    let s = t.s.as_str();
    match t.kind {
        T::True | T::False => Ok(t.s.clone()),
        T::Int => {
            let (value, suffix) = crate::lex::parse_int(s.as_bytes()).map_err(|(_, m)| m)?;
            if !matches!(
                suffix,
                b"" | b"u8"
                    | b"u16"
                    | b"u32"
                    | b"u64"
                    | b"u128"
                    | b"usize"
                    | b"i8"
                    | b"i16"
                    | b"i32"
                    | b"i64"
                    | b"i128"
                    | b"isize"
                    | b"f32"
                    | b"f64"
            ) {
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
            Err("unsupported: byte literals in concatenation or multiline expansion".into())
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

impl Expander<'_> {
    /// Match each operand once, print by reference, then return the original
    /// value. The temporary must not shadow a local inside the operand.
    fn debug_values(&mut self, mut args: &[Tree]) -> Res<Vec<Tree>> {
        let before = &self.src[..self.site as usize];
        let line = before.matches('\n').count() + 1;
        let col = before.rsplit('\n').next().unwrap().chars().count() + 1;
        let place = format!("[{}:{line}:{col}]", self.file);
        let mut code = String::new();
        let mut operands = vec![];
        while !args.is_empty() {
            let n = fragment("expr", args).ok_or("expected an expression")?;
            let value = &args[..n];
            let shown = stringify(value)?;
            operands.push(value);
            if !code.is_empty() {
                code.push(',')
            }
            code += &format!(
                r#"match (__operand) {{ __value => {{ eprintln!("{{}} {{}} = {{:#?}}", {place:?}, {shown:?}, __value); __value }} }}"#
            );
            args = &args[n..];
            if !args.is_empty() {
                if args[0].s != "," {
                    return Err("expected a comma".into());
                }
                args = &args[1..];
            }
        }
        if operands.is_empty() {
            code = format!(r#"eprintln!("{{}}", {place:?})"#)
        } else {
            code = format!("({code})")
        }
        let mut result = trees(&mut Lexer::new(&code, false), 0, "", 0).map_err(|d| d.message)?;
        self.fresh += 1;
        self.definitions.push(self.site);
        fn fill(
            ts: &mut [Tree],
            args: &mut impl Iterator<Item = Vec<Tree>>,
            site: u32,
            context: usize,
        ) {
            for t in ts {
                t.start = site;
                t.end = site;
                t.context = context;
                if t.s == "(" && token(&t.children, 0) == "__operand" {
                    t.children = args.next().unwrap_or_default()
                } else {
                    fill(&mut t.children, args, site, context)
                }
            }
        }
        fill(
            &mut result,
            &mut operands.into_iter().map(|s| s.to_vec()),
            self.site,
            self.fresh,
        );
        Ok(result)
    }
}

/// Until a static can hold a function pointer, generate a zero-sized key
/// whose methods construct the real LocalKey with the initializer at use.
fn local_keys(group: &Tree, site: u32, file: &str) -> Res<Vec<Tree>> {
    use std::fmt::Write;
    let mut text = String::new();
    for part in group.children.split(|t| t.s == ";") {
        if part.is_empty() { continue }
        let (vis, p) = if token(part, 0) == "pub" { ("pub ", &part[1..]) } else { ("", part) };
        let Some(eq) = p.iter().position(|t| t.s == "=") else { return Err("expected a thread-local initializer".into()) };
        if token(p, 0) != "static" || token(p, 2) != ":" || eq < 4 || p[1].kind != T::Ident {
            return Err("unsupported: expected static NAME: Type = value;".into())
        }
        let name = &p[1].s;
        let ty = stringify(&p[3..eq])?;
        let init = match &p[eq + 1..] {
            [c, g] if c.s == "const" && g.s == "{" => stringify(&g.children)?,
            expr => stringify(expr)?,
        };
        let id = format!("{file}/{site}/{name}").bytes().fold(14695981039346656037u64, |h, b| (h ^ b as u64).wrapping_mul(1099511628211));
        let proxy = format!("PonThreadKey{id}");
        writeln!(text, "
            {vis}struct {proxy};
            {vis}static {name}: {proxy} = {proxy};
            fn __pon_init{id}() -> {ty} {{ return {init} }}
            impl {proxy} {{
                fn key(&self) -> std::thread::LocalKey<{ty}> {{ std::thread::LocalKey::__pon_local_key({id}usize, __pon_init{id}) }}
                pub fn with<F: FnOnce(&{ty}) -> R, R>(&self, f: F) -> R {{ self.key().with(f) }}
                pub fn try_with<F: FnOnce(&{ty}) -> R, R>(&self, f: F) -> Result<R, std::thread::AccessError> {{ self.key().try_with(f) }}").unwrap();
        if let Some((base, rest)) = ty.split_once('<') && let Some(value) = rest.trim().strip_suffix('>') {
            let cell = base.trim().rsplit("::").next().unwrap().trim();
            if matches!(cell, "Cell" | "RefCell") {
                let prefix = if cell == "RefCell" { "__ref_" } else { "" };
                writeln!(text, "
                    pub fn set(&self, v: {value}) {{ self.key().{prefix}set(v) }}
                    pub fn replace(&self, v: {value}) -> {value} {{ self.key().{prefix}replace(v) }}
                    pub fn take(&self) -> {value} {{ self.key().{prefix}take() }}").unwrap();
                if cell == "Cell" {
                    writeln!(text, "pub fn get(&self) -> {value} {{ self.key().get() }}").unwrap();
                } else {
                    writeln!(text, "
                        pub fn with_borrow<F: FnOnce(&{value}) -> R, R>(&self, f: F) -> R {{ self.key().with_borrow(f) }}
                        pub fn with_borrow_mut<F: FnOnce(&mut {value}) -> R, R>(&self, f: F) -> R {{ self.key().with_borrow_mut(f) }}").unwrap();
                }
            }
        }
        text.push_str("}\n");
    }
    // Generated tokens must retain function bodies even when they have no macros.
    let mut result = trees(&mut Lexer::new(&text, false), 0, "", 1).map_err(|d| d.message)?;
    fn mark(t: &mut Tree, at: u32) {
        t.start = at;
        t.end = at;
        for child in &mut t.children { mark(child, at) }
    }
    for t in &mut result { mark(t, site) }
    Ok(result)
}
