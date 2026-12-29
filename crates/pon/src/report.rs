//! Diagnostics as text for people and as JSON lines for programs.
use pon_front::files::Parts;
use pon_ir::Diag;
use std::cell::OnceCell;
use std::fmt::Write;

const MAX_SHOWN: usize = 20;
const MAX_LINE: usize = 200;

pub fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => { let _ = write!(o, "\\u{:04x}", c as u32); }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// Maps byte offsets to lines and columns.
pub struct Lines<'a> { src: &'a str, starts: Vec<usize> }
impl<'a> Lines<'a> {
    pub fn new(src: &'a str) -> Self {
        let mut starts = vec![0];
        starts.extend(src.bytes().enumerate().filter(|&(_, b)| b == b'\n').map(|(i, _)| i + 1));
        Lines { src, starts }
    }
    /// A valid character boundary inside the file, whatever `at` is.
    fn clamp(&self, at: u32) -> usize { self.src.floor_char_boundary((at as usize).min(self.src.len())) }
    /// 1-based line and column; columns count characters.
    pub fn pos(&self, at: u32) -> (usize, usize) {
        let at = self.clamp(at);
        let line = self.starts.partition_point(|&s| s <= at);
        (line, self.src[self.starts[line - 1]..at].chars().count() + 1)
    }
    fn text(&self, line: usize) -> &'a str {
        let end = self.starts.get(line).map_or(self.src.len(), |e| e - 1);
        self.src[self.starts[line - 1]..end].trim_end_matches('\r')
    }
    fn slice(&self, start: u32, end: u32) -> &'a str {
        let (s, e) = (self.clamp(start), self.clamp(end));
        &self.src[s..e.max(s)]
    }
}

/// What the positions of errors count in, and the names of the files in it.
pub struct Text<'a> { pub names: &'a [String], pub text: &'a str, pub parts: &'a Parts }
impl<'a> Text<'a> {
    pub fn one(name: &'a String, text: &'a str) -> Self {
        static ONE: Parts = Parts { list: vec![], mods: vec![], wrong: vec![] };
        Text { names: std::slice::from_ref(name), text, parts: &ONE }
    }
}
/// The files of a text, each with its lines once they are needed.
struct Files<'a> { of: &'a Text<'a>, lines: Vec<OnceCell<Lines<'a>>> }
impl<'a> Files<'a> {
    fn new(of: &'a Text<'a>) -> Self { Files { of, lines: of.names.iter().map(|_| OnceCell::new()).collect() } }
    /// The name of the file, and where a range is in it.
    fn find(&self, start: u32, end: u32) -> (&'a str, &Lines<'a>, u32, u32) {
        let n = self.of.parts.file(start).min(self.lines.len() - 1);
        let from = self.of.parts.start(n);
        (&self.of.names[n], self.lines[n].get_or_init(|| Lines::new(&self.of.text[self.of.parts.range(n, self.of.text)])), start - from, end.saturating_sub(from))
    }
}

/// One error that has no place in the source, such as a missing file.
pub fn plain(json: bool, code: &str, message: &str, file: Option<&str>) -> String {
    if json {
        let file = file.map_or("null".into(), json_str);
        format!("{{\"type\":\"error\",\"code\":{},\"message\":{},\"file\":{file},\"start\":null,\"end\":null,\"line\":null,\"column\":null,\"fix\":null}}\n",
            json_str(code), json_str(message))
    } else {
        format!("error[{code}]: {message}\n")
    }
}

pub fn json(diags: &[Diag], text: &Text) -> String {
    let files = Files::new(text);
    let mut o = String::new();
    for d in diags {
        let (file, lines, start, end) = files.find(d.start, d.end);
        let (line, col) = lines.pos(start);
        let _ = write!(o, "{{\"type\":\"error\",\"code\":{},\"message\":{},\"file\":{},\"start\":{start},\"end\":{end},\"line\":{line},\"column\":{col},\"fix\":",
            json_str(d.code), json_str(&d.message), json_str(file));
        match &d.fix {
            None => o.push_str("null"),
            Some(f) => {
                let (other, _, start, end) = files.find(f.start, f.end);
                let _ = write!(o, "{{\"description\":{},", json_str(&f.description));
                if other != file { let _ = write!(o, "\"file\":{},", json_str(other)); }
                let _ = write!(o, "\"start\":{start},\"end\":{end},\"replacement\":{}}}", json_str(&f.replacement));
            }
        }
        o.push_str("}\n");
    }
    o
}

pub fn human(diags: &[Diag], text: &Text) -> String {
    let files = Files::new(text);
    let mut o = String::new();
    for d in diags.iter().take(MAX_SHOWN) {
        let (file, lines, start, end) = files.find(d.start, d.end);
        let (line, col) = lines.pos(start);
        let text = lines.text(line);
        // Show a window of very long lines.
        let skip = if text.chars().count() > MAX_LINE { (col - 1).saturating_sub(MAX_LINE / 4) } else { 0 };
        let shown: String = text.chars().skip(skip).take(MAX_LINE).collect();
        let pad: String = shown.chars().take(col - 1 - skip).map(|c| if c == '\t' { '\t' } else { ' ' }).collect();
        let room = shown.chars().count().saturating_sub(col - 1 - skip);
        let width = lines.slice(start, end).lines().next().unwrap_or("").chars().count();
        let marks = "^".repeat(width.min(room).max(1));
        let n = line.to_string();
        let gap = " ".repeat(n.len());
        let _ = write!(o, "error[{}]: {}\n{gap}--> {file}:{line}:{col}\n{gap} |\n{n} | {shown}\n{gap} | {pad}{marks}\n", d.code, d.message);
        if let Some(f) = &d.fix {
            let (other, lines, start, end) = files.find(f.start, f.end);
            let (l, c) = lines.pos(start);
            let old = lines.slice(start, end);
            let place = if other == file { String::new() } else { format!("{other}:") };
            let action = match (old, f.replacement.as_str()) {
                ("", new) => format!("insert `{new}`"),
                (old, "") => format!("delete `{old}`"),
                (old, new) => format!("replace `{old}` with `{new}`"),
            };
            let _ = write!(o, "{gap} = fix: {}\n{gap}        at {place}{l}:{c} {action}\n", f.description);
        }
        o.push('\n');
    }
    if diags.len() > MAX_SHOWN {
        let _ = writeln!(o, "... and {} more; --json lists every error", diags.len() - MAX_SHOWN);
    }
    let mut found: Vec<usize> = diags.iter().map(|d| text.parts.file(d.start)).collect();
    found.sort_unstable();
    found.dedup();
    let place = match found[..] { [one] => text.names[one].clone(), _ => format!("{} files", found.len()) };
    let _ = writeln!(o, "{} error{} in {place}", diags.len(), if diags.len() == 1 { "" } else { "s" });
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use pon_ir::Fix;

    #[test]
    fn json_escapes() {
        assert_eq!(json_str("a\"b\\c\n\r\t\u{1}\u{7f}é\u{1F600}"), "\"a\\\"b\\\\c\\n\\r\\t\\u0001\\u007fé\u{1F600}\"");
        assert_eq!(json_str(""), "\"\"");
    }

    fn json(d: &[Diag], file: &str, src: &str) -> String { super::json(d, &Text::one(&file.into(), src)) }
    fn human(d: &[Diag], file: &str, src: &str) -> String { super::human(d, &Text::one(&file.into(), src)) }

    #[test]
    fn several_files() {
        let parts = Parts { list: vec![(0, 5), (6, 12), (13, 13)], mods: vec![], wrong: vec![] };
        let names = ["a.rs", "b.rs", "c.rs"].map(String::from);
        let text = Text { names: &names, text: "a\nbcd\ne\nfgh\n\n", parts: &parts };
        let mut d = [diag(8, 10), diag(2, 3), diag(13, 13)];
        d[1].fix.as_mut().unwrap().start = 9;
        d[1].fix.as_mut().unwrap().end = 10;
        let s = super::json(&d, &text);
        let l: Vec<&str> = s.lines().collect();
        assert!(l[0].contains("\"file\":\"b.rs\",\"start\":2,\"end\":4,\"line\":2,\"column\":1,") && l[0].contains("\"start\":2,\"end\":4,\"replacement\""), "{s}");
        assert!(l[1].contains("\"file\":\"a.rs\",\"start\":2,\"end\":3,\"line\":2,\"column\":1,") && l[1].contains(",\"file\":\"b.rs\",\"start\":3,\"end\":4,\"replacement\""), "{s}");
        assert!(l[2].contains("\"file\":\"c.rs\",\"start\":0,\"end\":0,\"line\":1,\"column\":1,"), "{s}");
        let s = super::human(&d, &text);
        assert!(s.contains("--> b.rs:2:1\n  |\n2 | fgh\n  | ^^\n") && s.contains("at b.rs:2:2 replace `g`") && s.ends_with("3 errors in 3 files\n"), "{s}");
    }

    fn diag(start: u32, end: u32) -> Diag {
        let fix = Fix { description: "use \"y\"".into(), start, end, replacement: "y\n".into() };
        Diag { code: "bad-x", message: "bad `x`".into(), start, end, fix: Some(fix) }
    }

    #[test]
    fn json_line() {
        assert_eq!(json(&[diag(5, 6)], "a\"b.pon", "é\n\nx y"),
            "{\"type\":\"error\",\"code\":\"bad-x\",\"message\":\"bad `x`\",\"file\":\"a\\\"b.pon\",\"start\":5,\"end\":6,\"line\":3,\"column\":2,\
             \"fix\":{\"description\":\"use \\\"y\\\"\",\"start\":5,\"end\":6,\"replacement\":\"y\\n\"}}\n");
    }

    #[test]
    fn human_shows_line_and_fix() {
        let src = "fn a() {\n\té = x;\r\n}\n";
        let at = src.find('x').unwrap() as u32;
        let s = human(&[diag(at, at + 1)], "f.pon", src);
        assert!(s.contains("error[bad-x]: bad `x`\n --> f.pon:2:6\n  |\n2 | \té = x;\n  | \t    ^\n  = fix: use \"y\"\n         at 2:6 replace `x` with `y\n`\n"), "{s}");
        assert!(s.ends_with("1 error in f.pon\n"));
    }

    #[test]
    fn strange_ranges_do_not_panic() {
        for (s, e) in [(0, 0), (9, 3), (100, 200), (1, 2), (4, 4)] {
            human(&[diag(s, e)], "f", "é\nab");
            json(&[diag(s, e)], "f", "é\nab");
        }
        human(&[diag(0, 0)], "f", "");
        let long = "a".repeat(5000);
        let s = human(&[diag(4000, 4010)], "f", &long);
        assert!(s.len() < 1000 && s.contains("f:1:4001") && s.contains("^^^^^^^^^^\n"));
    }

    #[test]
    fn many_errors_are_cut_short_for_people_only() {
        let d = vec![diag(0, 1); 25];
        assert!(human(&d, "f", "x").contains("... and 5 more"));
        assert_eq!(json(&d, "f", "x").lines().count(), 25);
    }
}
