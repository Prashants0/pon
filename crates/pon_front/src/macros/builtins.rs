//! Source-sensitive built-ins use caller spans before printing the expansion.
use super::*;
pub(super) const NAMES: &[&str] = &[
    "macro_rules",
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
            crate::lex::parse_float(s.strip_suffix("f32").unwrap_or(s).as_bytes())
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
