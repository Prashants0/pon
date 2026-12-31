//! How many examples are in the doc comments of a library? cargo runs each as a program of its own, Pon does not yet, and says so.

/// Those in one file that cargo would run or at least compile.
pub fn count(text: &str) -> usize {
    let b = text.as_bytes();
    // The lines of the doc comment that is being read. Other comments and attributes can stand between them.
    let (mut n, mut i, mut doc) = (0, 0, String::new());
    let line_end = |i: usize| text[i..].find('\n').map_or(b.len(), |e| i + e);
    while i < b.len() {
        match b[i] {
            b'/' if b[i..].starts_with(b"//") => {
                let end = line_end(i);
                let l = &text[i..end];
                if (l.starts_with("///") && !l.starts_with("////")) || l.starts_with("//!") { doc.push_str(&l[3..]); doc.push('\n') }
                i = end;
            }
            b'/' if b[i..].starts_with(b"/*") => {
                let (from, mut deep) = (i, 0);
                while i < b.len() {
                    if b[i..].starts_with(b"/*") { deep += 1; i += 2 } else if b[i..].starts_with(b"*/") { deep -= 1; i += 2; if deep == 0 { break } } else { i += 1 }
                }
                let l = &text[from..i];
                if (l.starts_with("/**") && !l.starts_with("/***") || l.starts_with("/*!")) && l.len() > 4 {
                    // Each line can begin with a `*`.
                    for l in l[3..].trim_end_matches("*/").lines() { let t = l.trim_start(); doc.push_str(t.strip_prefix('*').unwrap_or(l)); doc.push('\n') }
                }
            }
            b'#' if b[i..].starts_with(b"#[") || b[i..].starts_with(b"#![") => {
                let mut deep = 0;
                while i < b.len() {
                    match b[i] { b'"' => { i = text_end(b, i); continue } b'[' => deep += 1, b']' => deep -= 1, _ => {} }
                    i += 1;
                    if deep == 0 && b[i - 1] == b']' { break }
                }
            }
            c if c.is_ascii_whitespace() => i += 1,
            c => {
                if !doc.is_empty() { n += blocks(&std::mem::take(&mut doc)) }
                i = match c {
                    b'"' => text_end(b, i),
                    b'r' if b[i + 1..].iter().find(|c| **c != b'#') == Some(&b'"') => {
                        let marks = b[i + 1..].iter().take_while(|c| **c == b'#').count();
                        let end = format!("\"{}", "#".repeat(marks));
                        let from = i + marks + 2;
                        text[from..].find(&end).map_or(b.len(), |e| from + e + end.len())
                    }
                    // A character, not the name of a lifetime.
                    b'\'' if b.get(i + 1) == Some(&b'\\') => b[i + 3..].iter().position(|c| *c == b'\'').map_or(b.len(), |e| i + e + 4),
                    b'\'' => { let c = text[i + 1..].chars().next().map_or(0, char::len_utf8); if b.get(i + 1 + c) == Some(&b'\'') { i + c + 2 } else { i + 1 } }
                    c if c.is_ascii_alphanumeric() || c == b'_' => i + b[i..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_').count(),
                    _ => i + text[i..].chars().next().map_or(1, char::len_utf8),
                };
            }
        }
    }
    n + blocks(&doc)
}
fn text_end(b: &[u8], mut i: usize) -> usize {
    i += 1;
    while i < b.len() && b[i] != b'"' { i += if b[i] == b'\\' { 2 } else { 1 } }
    (i + 1).min(b.len())
}

/// The blocks of code in a text that are Rust, and not to be ignored.
fn blocks(doc: &str) -> usize {
    let space = |l: &str| l.len() - l.trim_start_matches(' ').len();
    let least = doc.lines().filter(|l| !l.trim().is_empty()).map(space).min().unwrap_or(0);
    // `list`: is this maybe part of a list, where space at the beginning is no sign of code?
    let (mut n, mut fence, mut list, mut empty, mut code) = (0, None::<(char, usize)>, false, true, false);
    for l in doc.lines() {
        let l = l.get(least..).unwrap_or("");
        let t = l.trim();
        if let Some((c, many)) = fence {
            if t.len() >= many && t.chars().all(|x| x == c) { fence = None }
            continue;
        }
        let c = t.chars().next().unwrap_or(' ');
        let many = t.chars().take_while(|x| *x == c).count();
        let deep = space(l) >= 4 && !list;
        if matches!(c, '`' | '~') && many >= 3 && !deep && !(c == '`' && t[many..].contains('`')) {
            fence = Some((c, many));
            n += is_run(&t[many..]) as usize;
            (empty, code) = (false, false);
            continue;
        }
        if t.is_empty() { empty = true; continue }
        // Four spaces after an empty line are code too, up to the next text.
        if deep && (empty || code) { n += !code as usize; code = true } else { code = false }
        if space(l) < 2 { list = matches!(c, '-' | '*' | '+') && t[1..].starts_with(' ') || t.trim_start_matches(|c: char| c.is_ascii_digit()).starts_with(['.', ')']) && c.is_ascii_digit() }
        empty = false;
    }
    n
}
/// By the words after the fence, as rustdoc reads them.
fn is_run(words: &str) -> bool {
    let (mut rust, mut other) = (false, false);
    for w in words.split([',', ' ', '\t']).filter(|w| !w.is_empty()) {
        match w {
            _ if w.starts_with("ignore") => return false,
            "rust" => rust = true,
            "should_panic" | "no_run" | "compile_fail" | "test_harness" | "standalone_crate" => rust |= !other,
            _ if w.starts_with("edition") => rust |= !other,
            _ => other = true,
        }
    }
    rust || !other
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts() {
        for (text, n) in [
            ("/// ```\n/// f();\n/// ```\nfn f() {}\n/// ```rust,no_run\n/// ```\nfn g() {}", 2), ("//! a\n//!\n//! ~~~\n//! ~~~\n", 1), ("/// ```text\n/// ```\n/// ```ignore\n/// ```\n/// ```sh\n/// ```\nfn f() {}", 0),
            ("// ```\n// ```\n//// ```\nfn f() {}", 0), ("/// a\n///\n///     f();\n///\n///     g();\n///\n/// b\nfn f() {}", 1), ("/// a\n///     b\nfn f() {}", 0), ("/// - a\n///\n///     b\nfn f() {}", 0),
            ("/**\n * ```\n * f();\n * ```\n */\nfn f() {}", 1), ("const A: &str = \"\n/// ```\n/// ```\n\"; const B: &str = r#\"\n/// ```\"\n\"#; const C: char = '\"';\n/// ```\n/// ```\nfn f<'a>() {}", 1),
            ("/// ```\n#[inline]\n/// f()\n/// ```\nfn f() {}", 1), ("/// ````\n/// ```\n/// ````\nfn f() {}", 1), ("/// ```compile_fail\n/// ```\n/// ```should_panic\n/// ```\n/// ```toml\n/// ```\nfn é() {}", 2), ("/***/ /**/ fn f() {}", 0), ("#[x = \"]\"]\n/// ```\nfn f() {}", 1),
        ] { assert_eq!(super::count(text), n, "{text}") }
    }
}
