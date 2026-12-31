//! `reject`: fixed programs. Invalid ones must be refused; tricky valid ones must run
//! exactly as with rustc. rustc confirms both tables on every run.
use crate::fuzz::{self, Mode, differ, tovi_run};
use crate::util::*;
use std::sync::Mutex;

pub struct Case {
    pub name: String,
    pub text: String,
    /// Tovi may refuse with `unsupported`.
    pub optional: bool,
    /// What every error of rustc must contain, such as `E0499`, so that a case fails for the reason
    /// it is about. For a valid one `fails`, see accept.txt.
    pub why: String,
    /// The file it stands in.
    pub table: &'static str,
}

macro_rules! tables {
    ($($name:literal),*) => {
        [$(($name, include_str!(concat!("../tables/", $name, ".txt")))),*].into_iter().flat_map(|(name, text)| parse(name, text)).collect()
    };
}
pub fn invalid() -> Vec<Case> {
    tables!["reject", "borrow_reject", "choice_reject"]
}
pub fn valid() -> Vec<Case> {
    tables!["accept", "borrow_accept", "choice_accept"]
}

/// Items many cases share, and what each one declares first.
const SHARED: &str = include_str!("../tables/shared.txt");

/// Whether `text` contains `name` as a whole word.
fn mentions(text: &str, name: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name).any(|(i, _)| !text[..i].ends_with(word) && !text[i + name.len()..].starts_with(word))
}

/// The shared items a case needs: lines whose name it mentions and does not declare.
fn shared(text: &str) -> String {
    let mut out = String::new();
    // Later lines may need earlier ones.
    for line in SHARED.lines().rev() {
        let (name, item) = line.split_once(' ').unwrap();
        let own = ["struct", "enum", "fn", "const"].iter().any(|k| text.contains(&format!("{k} {name}")));
        if !own && (mentions(text, name) || mentions(&out, name)) {
            out = format!("{item}\n{out}");
        }
    }
    out
}

fn parse(table: &'static str, text: &str) -> Vec<Case> {
    let mut out: Vec<(Case, bool)> = vec![];
    for line in text.split_inclusive('\n') {
        let mark = ["## ", "#! ", "?# ", "?! "].iter().find_map(|m| Some((*m, line.strip_prefix(m)?)));
        if let Some((m, name)) = mark {
            let (name, why) = name.trim().split_once(' ').unwrap_or((name.trim(), ""));
            out.push((Case { name: name.into(), text: String::new(), optional: m.starts_with('?'), why: why.into(), table }, m.contains('!')));
        } else if let Some(c) = out.last_mut() {
            c.0.text.push_str(line);
        }
    }
    let finish = |(mut c, items): (Case, bool)| {
        let shared = shared(&c.text);
        if items {
            if !c.text.contains("fn main") {
                c.text.push_str("fn main() { }\n");
            }
        } else {
            let (items, rest) = hoist(&c.text);
            let allow = if c.why == "fails" { crate::ast::ALLOW } else { "" };
            c.text = format!("{items}{allow}fn main() {{\n{rest}}}\n");
        }
        c.text.insert_str(0, &shared);
        if c.name.contains("crlf") {
            c.text = c.text.replace('\n', "\r\n");
        }
        c
    };
    out.into_iter().map(finish).collect()
}

/// Move items written between statements out of `main`; Tovi has no nested ones.
fn hoist(text: &str) -> (String, String) {
    let b = text.as_bytes();
    let (mut items, mut rest, mut i, mut from) = (String::new(), String::new(), 0, 0);
    let is_item = |i: usize| {
        let named = |k: &str, after: &str| {
            text[i..].strip_prefix(k).is_some_and(|name| {
                let n = name.bytes().take_while(|c| c.is_ascii_alphanumeric() || *c == b'_').count();
                n > 0 && name[n..].trim_start().starts_with(|c| after.contains(c))
            })
        };
        let new = text.is_char_boundary(i) && (i == 0 || b" \n".contains(&b[i - 1]));
        new && (named("fn ", "(<") || named("struct ", "{;(") || named("enum ", "{") || named("impl ", "{") || named("const ", ":") || text[i..].starts_with("#[derive"))
    };
    while i < b.len() {
        if is_item(i) {
            // Only these may end in a semicolon.
            let short = ["struct", "const", "#[derive"].iter().any(|k| text[i..].starts_with(k));
            let (start, mut depth, mut inner) = (i, 0, 0);
            while i < b.len() {
                match b[i] {
                    b'"' => i = string_end(b, i),
                    b'(' | b'[' => inner += 1,
                    b')' | b']' => inner -= 1,
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 && inner == 0 && !text[start..].starts_with("const") {
                            break;
                        }
                    }
                    b';' if short && depth == 0 && inner == 0 => break,
                    _ => {}
                }
                i += 1;
            }
            let end = (i + 1).min(b.len());
            rest.push_str(&text[from..start]);
            items.push_str(&text[start..end]);
            items.push('\n');
            from = end;
            i = end;
        } else {
            i = if b[i] == b'"' { string_end(b, i) } else { i } + 1;
        }
    }
    rest.push_str(&text[from.min(b.len())..]);
    (items, rest)
}

/// Index of the closing quote.
fn string_end(b: &[u8], mut i: usize) -> usize {
    i += 1;
    while i < b.len() && b[i] != b'"' {
        i += 1 + (b[i] == b'\\') as usize;
    }
    i.min(b.len() - 1)
}

/// Both streams, since the specification does not say which one carries messages.
pub fn messages(o: &Out) -> String {
    format!("{}{}", o.out_text(), o.err_text())
}

/// `part` is (k, n): every n-th case, from the k-th on.
pub fn main(t: &Tools, jobs: usize, only: Option<&str>, part: (usize, usize), verbose: bool) -> i32 {
    let no_tovi = t.tovi.as_os_str().is_empty();
    let keep = |all: Vec<Case>| -> Vec<Case> { all.into_iter().filter(|c| only.is_none_or(|o| c.name.contains(o) || c.table.contains(o))).skip(part.0 - 1).step_by(part.1).collect() };
    let (bad, good) = (keep(invalid()), keep(valid()));
    // (problem, case name, details)
    let found: Mutex<Vec<(&str, String, String)>> = Mutex::default();
    let refused = Mutex::new(vec![]);
    // Refused, but perhaps for another reason than the one the case is about.
    let vague = Mutex::new(vec![]);
    let report = |what: &'static str, c: &Case, note: String| {
        let path = t.failures.join(format!("table_{}.tovi", c.name));
        write(&path, &c.text);
        found.lock().unwrap().push((what, c.name.clone(), note));
    };
    parallel(bad.len(), jobs, |i| {
        let c = &bad[i];
        let file = t.fresh("tovi");
        write(&file, &c.text);
        let verdict = t.judge_check(&file).and_then(|()| t.judge_run(&file).map(drop));
        let Err(why) = verdict else {
            report("TABLE BUG: rustc accepts", c, String::new());
            return true;
        };
        // The last one only counts the others.
        if let Some(l) = why.lines().find(|l| l.starts_with("error") && !l.contains("aborting due to") && !l.contains(&c.why)) {
            report("TABLE BUG: refused for another reason", c, l.into());
        }
        if verbose {
            println!("{:<44} {}", c.name, why.lines().find(|l| l.starts_with("error")).unwrap_or("?"));
        }
        if no_tovi {
            return true;
        }
        let mut o = t.tovi(&["check", "--no-daemon"], &file, 10);
        if o.ok() && c.name.starts_with("main_") {
            // `check` may allow a file without `main`, say one holding only tests; `run` may not.
            o = t.tovi(&["run", "--no-daemon"], &file, 10);
            if o.code == Some(1) {
                return true;
            }
        }
        if o.ok() {
            report("ACCEPTED INVALID", c, String::new());
        } else if o.code != Some(1) {
            report("CRASH", c, format!("{} {}", o.status(), clip(&o.err_text(), 300)));
        } else if messages(&o).trim().is_empty() {
            report("NO MESSAGE", c, String::new());
        } else {
            if messages(&o).contains("unsupported") {
                vague.lock().unwrap().push(c.name.clone());
            }
            let j = t.tovi(&["check", "--no-daemon", "--json"], &file, 10);
            let text = if j.stdout.is_empty() { j.err_text() } else { j.out_text() };
            if j.code != Some(1) || !json(&text) {
                report("BAD JSON", c, format!("{} {}", j.status(), clip(&text, 300)));
            }
        }
        let _ = std::fs::remove_file(&file);
        true
    });
    parallel(good.len(), jobs, |i| {
        let c = &good[i];
        let file = t.fresh("tovi");
        write(&file, &c.text);
        let want = match t.judge_run(&file) {
            Ok(w) => w,
            Err(e) => {
                report("TABLE BUG: rustc refuses", c, first_error(&e));
                return true;
            }
        };
        if verbose {
            println!("{:<44} {} {:?}", c.name, want.status(), want.out_text());
        }
        for mode in if no_tovi { &[][..] } else { &[Mode::Run, Mode::Build] } {
            let mode = *mode;
            let got = tovi_run(t, mode, &file);
            if got.code == Some(1) && c.optional && messages(&got).contains("unsupported") {
                refused.lock().unwrap().push(c.name.clone());
                break;
            }
            if let Some(k) = differ(&want, &got).filter(|k| *k != fuzz::Kind::Leak || !c.text.contains("process::exit")) {
                let what = match k {
                    fuzz::Kind::Rejected if c.optional => "REFUSED, BUT NOT AS `unsupported`",
                    fuzz::Kind::Rejected => "REJECTED VALID",
                    fuzz::Kind::Crash | fuzz::Kind::Timeout => "CRASH",
                    fuzz::Kind::Wrong => "WRONG RESULT",
                    fuzz::Kind::Memory => "MISUSED MEMORY",
                    fuzz::Kind::Leak => "LEAK",
                    fuzz::Kind::Message => "OTHER MESSAGE",
                };
                report(what, c, format!("({mode:?}) {}", fuzz::describe(&want, &got)));
                break;
            }
        }
        let _ = std::fs::remove_file(&file);
        true
    });
    // `tovi test`: exit code only, since the output format is Tovi's own.
    let tests = [
        ("test_pass", "#[test] fn a() { assert_eq!(1 + 1, 2); }\nfn main() { }\n", 0),
        ("test_fail", "#[test] fn a() { }\n#[test] fn b() { assert_eq!(1 + 1, 3); }\n#[test] fn c() { }\nfn main() { }\n", 1),
        ("test_overflow", "fn f(a: u32) -> u32 { a - 1 }\n#[test] fn b() { f(0); }\nfn main() { }\n", 1),
        ("test_none", "fn main() { panic!(\"main must not run\"); }\n", 0),
        ("test_compile_error", "#[test] fn a() { let x: i32 = true; }\nfn main() { }\n", 1),
    ];
    for (name, text, code) in tests.iter().filter(|x| !no_tovi && only.is_none_or(|o| x.0.contains(o))) {
        let c = Case { name: name.to_string(), text: text.to_string(), optional: false, why: String::new(), table: "" };
        let file = t.fresh("tovi");
        write(&file, text);
        let o = t.tovi(&["test", "--no-daemon"], &file, 20);
        if o.code != Some(*code) {
            report("WRONG `tovi test` EXIT CODE", &c, format!("wanted {code}, got {}\n{}", o.status(), clip(&messages(&o), 300)));
        }
        let _ = std::fs::remove_file(&file);
    }
    let mut found = found.into_inner().unwrap();
    found.sort();
    for (what, name, note) in &found {
        println!("{what}: {name}");
        for l in note.lines().filter(|l| !l.is_empty()) {
            println!("    {l}");
        }
    }
    let mut refused = refused.into_inner().unwrap();
    refused.sort();
    println!("\n{} invalid and {} valid programs checked; {} problems", bad.len(), good.len(), found.len());
    println!("allowed to be unsupported and refused that way ({}): {}", refused.len(), refused.join(" "));
    let mut vague = vague.into_inner().unwrap();
    vague.sort();
    println!("invalid, and refused as `unsupported` ({}): {}", vague.len(), vague.join(" "));
    let mut last = "";
    for (what, ..) in &found {
        if *what != last {
            println!("  {what}: {}", found.iter().filter(|x| x.0 == *what).count());
            last = what;
        }
    }
    if !found.is_empty() {
        println!("programs saved in {}", t.failures.display());
    }
    match (found.is_empty(), found.iter().all(|x| x.0.starts_with("TABLE"))) {
        (true, _) => 0,
        (_, true) => 3,
        _ => 1,
    }
}

/// Whether `s` is one or more JSON values separated by white space.
pub fn json(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    let mut n = 0;
    loop {
        blank(b, &mut i);
        if i == b.len() {
            return n > 0;
        }
        if value(b, &mut i, 0).is_none() {
            return false;
        }
        n += 1;
    }
}
fn blank(b: &[u8], i: &mut usize) {
    while b.get(*i).is_some_and(|c| b" \t\r\n".contains(c)) {
        *i += 1;
    }
}
fn value(b: &[u8], i: &mut usize, depth: usize) -> Option<()> {
    blank(b, i);
    let c = *b.get(*i)?;
    match c {
        _ if depth > 200 => None,
        b'{' | b'[' => {
            let close = c + 2;
            *i += 1;
            blank(b, i);
            if b.get(*i) == Some(&close) {
                *i += 1;
                return Some(());
            }
            loop {
                if c == b'{' {
                    blank(b, i);
                    string(b, i)?;
                    blank(b, i);
                    if b.get(*i) != Some(&b':') {
                        return None;
                    }
                    *i += 1;
                }
                value(b, i, depth + 1)?;
                blank(b, i);
                *i += 1;
                match b.get(*i - 1)? {
                    b',' => {}
                    x if *x == close => return Some(()),
                    _ => return None,
                }
            }
        }
        b'"' => string(b, i),
        _ => {
            let n = b[*i..].iter().take_while(|c| c.is_ascii_alphanumeric() || b"+-.".contains(c)).count();
            let w = std::str::from_utf8(&b[*i..*i + n]).ok()?;
            *i += n;
            let number = w.starts_with(|c: char| c == '-' || c.is_ascii_digit()) && w.parse::<f64>().is_ok();
            (number || matches!(w, "true" | "false" | "null")).then_some(())
        }
    }
}
fn string(b: &[u8], i: &mut usize) -> Option<()> {
    if b.get(*i) != Some(&b'"') {
        return None;
    }
    *i += 1;
    loop {
        let c = *b.get(*i)?;
        *i += 1;
        match c {
            b'"' => return Some(()),
            b'\\' => {
                let e = *b.get(*i)?;
                *i += 1;
                if e == b'u' {
                    if !b.get(*i..*i + 4)?.iter().all(u8::is_ascii_hexdigit) {
                        return None;
                    }
                    *i += 4;
                } else if !b"\"\\/bfnrt".contains(&e) {
                    return None;
                }
            }
            0..0x20 => return None,
            _ => {}
        }
    }
}
