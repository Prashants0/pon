//! Functions, constants and statics that a macro puts into a block. Each use of the
//! macro has its own, but the file keeps all of them side by side. So where a name is there
//! more than once, those of macros get a number, which messages do not show.
use super::*;

/// What stands between a name and its number.
const MARK: &str = "__at";

/// Take the numbers out of a message.
pub(super) fn shown(m: &mut String) {
    while let Some(at) = m.find(MARK) {
        let n = m[at + MARK.len()..].bytes().take_while(u8::is_ascii_digit).count();
        m.replace_range(at..at + MARK.len() + n, "");
    }
}

fn token(p: &Piece) -> &str { if matches!(p.what, What::Token(_)) { &p.text } else { "" } }

/// Give those of the edits numbers. `src` is the file.
pub(super) fn number(src: &str, edits: &mut [Edit]) {
    if src.contains(MARK) { return }
    // From the name to the brackets around it, the innermost ones first.
    let mut all: Vec<(usize, usize, std::ops::Range<usize>)> = vec![];
    for (k, e) in edits.iter().enumerate() {
        let mut open = vec![];
        for (i, p) in e.pieces.iter().enumerate() {
            let What::Token(kind) = p.what else { continue };
            match kind {
                T::LBrace => open.push((i, all.len())),
                T::RBrace => if let Some((from, first)) = open.pop() {
                    for a in &mut all[first..] { if a.2.end == 0 { a.2 = from..i } }
                },
                T::Ident if i > 0 && matches!(e.pieces[i - 1].what, What::Token(T::Fn | T::Const | T::ItemKw)) && matches!(&*e.pieces[i - 1].text, "fn" | "const" | "static") => all.push((k, i, 0..0)),
                _ => {}
            }
        }
    }
    if all.is_empty() { return }
    all.sort_by_key(|a| a.2.len());
    let words: Vec<&str> = src.split(|c: char| c != '_' && !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    // Counted for each name, so that few change when another comes before them.
    let mut count: HashMap<Rc<str>, u32> = HashMap::new();
    for a in 0..all.len() {
        let (k, at, block) = all[a].clone();
        if block.end == 0 { continue }
        let name = edits[k].pieces[at].text.clone();
        let written = || words.windows(2).filter(|w| *w[1] == *name && matches!(w[0], "fn" | "const" | "static" | "struct" | "enum" | "trait" | "type" | "mod" | "mut")).count();
        let twice = (0..all.len()).any(|b| b != a && edits[all[b].0].pieces[all[b].1].text == name) || edits[k].pieces[at].call == 0 && written() > 0 || written() > 1;
        // Where numbers were given before, the other one is not there any more.
        let before = format!("{name}{MARK}");
        let twice = twice || all[..a].iter().any(|b| edits[b.0].pieces[b.1].text.starts_with(&before));
        if !twice { continue }
        let Some((uses, fields)) = uses(&edits[k].pieces, at, block, &name) else { continue };
        let n = count.entry(name.clone()).or_default();
        *n += 1;
        let new: Rc<str> = format!("{name}{MARK}{n}").into();
        for i in uses { edits[k].pieces[i].text = new.clone() }
        for i in fields { edits[k].pieces[i].text = format!("{name}: {new}").into() }
    }
}

/// Where the block means what is declared at `at`, first alone and then as `NAME` for `NAME: NAME` in a struct. None if
/// that is not sure.
fn uses(ps: &[Piece], at: usize, block: std::ops::Range<usize>, name: &str) -> Option<(Vec<usize>, Vec<usize>)> {
    let text = |i: usize| ps.get(i).map_or("", token);
    // Only what stands directly in the block: not what is in a `mod`, `impl` or `trait` there.
    let mut from = block.start;
    while from > 0 && !matches!(text(from - 1), ";" | "{" | "}") { from -= 1 }
    if (from..block.start).any(|i| matches!(text(i), "impl" | "trait" | "mod")) { return None }
    let function = text(at - 1) == "fn";
    let (mut found, mut fields) = (vec![at], vec![]);
    // The brackets around a place, each with what comes before it.
    let mut around: Vec<usize> = vec![];
    for i in block {
        match text(i) { "(" | "[" | "{" => around.push(i), ")" | "]" | "}" => { around.pop(); } _ => {} }
        if i == at { continue }
        if matches!(ps[i].what, What::Token(T::Str)) && names(&ps[i].text, name) { return None }
        if !matches!(ps[i].what, What::Token(T::Ident)) || *ps[i].text != *name { continue }
        let (mut before, mut after) = (i.wrapping_sub(1), i + 1);
        while matches!(ps[before].what, What::Open(..) | What::Close(_)) && before > 0 { before -= 1 }
        while ps.get(after).is_some_and(|p| matches!(p.what, What::Open(..) | What::Close(_))) { after += 1 }
        let (before, after) = (text(before), text(after));
        // The last is a field with its value, pattern or type.
        if matches!(before, "." | "::") || after == ":" && matches!(before, "{" | ",") && around.last().is_some_and(|b| text(*b) == "{") { continue }
        if matches!(before, "fn" | "const" | "static" | "let" | "mut" | "ref" | "for" | "struct" | "enum" | "type" | "'") || matches!(after, ":" | "@" | "!" | "in") { return None }
        if function && after != "(" { return None }
        // A variant has that name, but its number may mean this.
        if let Some(b) = around.last() && matches!(before, "{" | "," | "]") && text(*b) == "{" {
            let from = (0..*b).rev().find(|j| matches!(text(*j), ";" | "{" | "}")).unwrap_or(0);
            if (from..*b).any(|j| text(j) == "enum") { continue }
        }
        // `S { NAME }` has a field of that name.
        if let Some(b) = around.last() && text(*b) == "{" && *b > 0 && matches!(before, "{" | ",") && matches!(after, "," | "}") {
            // It is a block after `if x`, though. What says so stands in the same brackets, or there are none.
            let word = text(*b - 1);
            let around = around.iter().rev().nth(1).copied().unwrap_or(0);
            let (mut depth, mut condition, mut is_let, mut has_value) = (0, false, false, false);
            for j in (around..*b).rev() {
                match text(j) {
                    ")" | "]" => depth += 1,
                    "(" | "[" => depth -= 1,
                    _ if depth > 0 => {}
                    ";" | "{" | "}" | "," | "=>" => break,
                    "if" | "while" | "match" | "in" | "->" => condition = true,
                    "let" => is_let = true,
                    "=" => has_value = true,
                    _ => {}
                }
                if depth < 0 { break }
            }
            let named = word == ">" || word.starts_with(|c: char| c == '_' || c.is_alphabetic()) && !matches!(word, "else" | "loop" | "unsafe" | "const" | "move" | "async" | "return" | "break");
            // `if let s { NAME } = ..` has a pattern.
            let mut depth = 0;
            let end = (*b..ps.len()).find(|j| { match text(*j) { "{" => depth += 1, "}" => depth -= 1, _ => {} } depth == 0 });
            let pattern = end.is_some_and(|e| text(e + 1) == "=");
            if named && condition && (pattern || word == ">" || word == "Self" || word.starts_with(|c: char| c.is_ascii_uppercase())) { return None }
            if named && !condition {
                // A pattern can mean the constant.
                if is_let && !has_value { return None }
                if matches!(ps[i + 1].what, What::Open(..) | What::Close(_)) || matches!(ps[i - 1].what, What::Open(..) | What::Close(_)) { return None }
                fields.push(i);
                continue;
            }
        }
        // This shows its condition.
        if around.iter().any(|b| text(*b) == "(" && *b > 1 && text(*b - 1) == "!" && matches!(text(*b - 2), "assert" | "debug_assert")) { return None }
        found.push(i);
    }
    Some((found, fields))
}
/// May this text have `{name}` in it?
fn names(s: &str, name: &str) -> bool {
    s.match_indices(name).any(|(at, _)| {
        let c = s[at + name.len()..].chars().next();
        s[..at].trim_end().ends_with(['{', '$', '.']) && !c.is_some_and(|c| c == '_' || c.is_ascii_alphanumeric()) || s[..at].contains('{') && matches!(c, Some('$'))
    })
}
