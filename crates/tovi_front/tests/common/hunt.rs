use super::*;
use std::collections::BTreeMap;
use std::panic::{self, UnwindSafe};

// Tovi also checks test items. Ask rustc about those only after its
// ordinary build succeeds, and batch just the programs that need it.
fn has_tests(src: &str) -> bool { src.contains('#') && src.contains("test") }

pub fn hunt_accepts(src: &str, dir: &PathBuf, id: usize) -> Result<(), String> {
    rustc_accepts(src, dir, id)?;
    if has_tests(src) { rustc_check(src, dir, id, true)? }
    Ok(())
}

pub fn hunt_errors(srcs: &[String], dir: &PathBuf) -> Vec<Option<String>> {
    let mut errors = rustc_rejects(srcs, dir);
    let indices: Vec<_> = (0..srcs.len()).filter(|&i| errors[i].is_none() && has_tests(&srcs[i])).collect();
    if !indices.is_empty() {
        let tests: Vec<_> = indices.iter().map(|&i| srcs[i].clone()).collect();
        for (i, error) in indices.into_iter().zip(batch_errors(&tests, dir, true, false)) { errors[i] = error }
    }
    errors
}

// Keep the original panic site, even when a caller adds context by panicking
// again. Other tests and threads still use the ordinary panic hook.
pub fn attempt<T>(f: impl FnOnce() -> T + UnwindSafe) -> Result<T, String> {
    thread_local! { static SITE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) }; }
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        let old = panic::take_hook();
        panic::set_hook(Box::new(move |info| SITE.with(|site| {
            let mut site = site.borrow_mut();
            match site.as_mut() {
                Some(s) if s.is_empty() => *s = info.location().map_or_else(|| "unknown".into(), |loc| loc.to_string()),
                Some(_) => {}
                None => old(info),
            }
        })));
    });
    SITE.set(Some(String::new()));
    let result = panic::catch_unwind(f);
    let at = SITE.take().unwrap();
    result.map_err(|_| at)
}

/// The tokens of a program: words with their `'` or `!`, literals, and single signs. Without what is between them.
pub fn tokens(src: &str) -> Vec<(usize, usize)> {
    let (s, mut at, mut out) = (src.as_bytes(), 0, vec![]);
    let word = |c: u8| c == b'_' || c.is_ascii_alphanumeric();
    while at < s.len() {
        let from = at;
        at += 1;
        match s[from] {
            c if c.is_ascii_whitespace() => continue,
            b'/' if s.get(at) == Some(&b'/') => { while at < s.len() && s[at] != b'\n' { at += 1 } continue }
            b'"' => { while at < s.len() && s[at] != b'"' { at += 1 + (s[at] == b'\\') as usize } at += 1 }
            b'\'' if s.get(at) == Some(&b'\\') || s.get(at + 1) == Some(&b'\'') => { at += 1; while at < s.len() && s[at] != b'\'' { at += 1 } at += 1 }
            c if word(c) || c == b'\'' => while at < s.len() && word(s[at]) { at += 1 },
            _ => while !src.is_char_boundary(at) { at += 1 },
        }
        out.push((from, at.min(s.len())));
    }
    out
}

/// Try complete items and statements before individual tokens. Restart at the
/// previous boundary after a deletion, since the next item has shifted left.
pub fn reduce(src: &str, mut still: impl FnMut(&str) -> bool) -> String {
    // Most generated programs share a long prelude. Drop it in one
    // attempt when the failing body is self-contained.
    let mut s = match src.rfind("fn main") {
        Some(i) if i > 0 && still(&src[i..]) => src[i..].to_owned(),
        _ => src.to_owned(),
    };
    for whole in [true, false] {
        let mut i = 0;
        let mut ts = tokens(&s);
        while i < ts.len() {
            let token = |j: usize| &s[ts[j].0..ts[j].1];
            let mut j = i;
            if whole {
                if i > 0 && !matches!(token(i - 1), ";" | "{" | "}") { i += 1; continue }
                let mut depth = 0;
                while j < ts.len() {
                    match token(j) {
                        "(" | "{" | "[" => depth += 1,
                        ")" | "}" | "]" => depth -= 1,
                        _ => {}
                    }
                    if depth < 0 { j = ts.len(); break }
                    if depth == 0 && matches!(token(j), ";" | "}") { break }
                    j += 1;
                }
                if j == ts.len() { i += 1; continue }
            }
            let mut next = s.clone();
            next.replace_range(ts[i].0..ts[j].1, "");
            if still(&next) {
                s = next;
                ts = tokens(&s);
                i = i.saturating_sub(1);
            } else { i += 1 }
        }
    }
    s
}

#[derive(Default)]
pub struct Hunt {
    tried: usize,
    codes: BTreeMap<String, BTreeMap<String, usize>>,
    finds: BTreeMap<String, (usize, String)>,
}

fn number(e: &str) -> &str {
    e.strip_prefix('[').and_then(|s| s.split_once(']')).map_or("unnumbered", |p| p.0)
}

impl Hunt {
    pub fn record(&mut self, e: &str, result: &str) {
        *self.codes.entry(number(e).into()).or_default().entry(result.into()).or_default() += 1;
    }

    pub fn check(&mut self, src: &str, theirs: Option<&str>) -> Option<Result<Program, Vec<Diag>>> {
        self.tried += 1;
        // `rustc --test` is asked about these too.
        let ours = attempt(|| compile(src).and_then(|p| if has_tests(src) { compile_for_tests(src).map(|_| p) } else { Ok(p) }));
        if let Some(e) = theirs {
            let result = match &ours { Ok(Ok(_)) => "accepted", Ok(Err(d)) => d[0].code, Err(_) => "crash" };
            self.record(e, result);
        }
        match ours {
            Ok(p) => Some(p),
            Err(at) => { self.note(&format!("crash {at}"), src); None }
        }
    }

    pub fn interpret(&mut self, p: &Program, fuel: u64) -> Option<(String, End)> {
        match attempt(|| run(p, "main", fuel)) {
            Ok(end) => Some(end),
            Err(site) => { self.note(&format!("broken {site}"), &p.src); None }
        }
    }

    pub fn probe(&mut self, src: &str, f: fn(&str)) {
        self.tried += 1;
        if let Err(site) = attempt(|| f(src)) {
            let key = format!("crash {site}");
            if self.finds.contains_key(&key) { self.note(&key, src); return }
            let small = reduce(src, |s| attempt(|| f(s)).is_err_and(|at| at == site));
            self.note(&key, &small);
        }
    }
    pub fn note(&mut self, key: &str, src: &str) {
        let (n, sample) = self.finds.entry(key.to_owned()).or_default();
        *n += 1;
        if *n == 1 || !key.starts_with("crash ") && src.len() < sample.len() { *sample = src.to_owned() }
    }
    /// Tovi refuses with `code` what `rustc` took. True if that is wrong: what always fails only shows when it builds the program.
    pub fn refused(&mut self, code: &str, src: &str, dir: &std::path::Path) -> bool {
        if code == "always-fails" && !rustc_builds(src, dir) { return false }
        self.note(&format!("refused {code}"), src);
        true
    }
    pub fn accepted(&mut self, e: &str, src: &str) {
        let why = e.split(": ").nth(1).unwrap_or(e);
        let reason = why.split('`').next().unwrap().trim();
        self.note(&format!("accepted {} {reason}", number(e)), src);
    }

    // One program can break the combined build or terminate the process.
    // Bisect only on failure. Preserve indices so the remaining results align.
    pub fn runs(&mut self, srcs: &[String], dir: &PathBuf) -> Vec<(String, End)> {
        if let Ok(runs) = attempt(|| rustc_run_all(srcs, dir)) { return runs }
        if srcs.len() == 1 {
            // Metadata alone can miss layout errors for enormous arrays.
            let key = if !rustc_builds(&srcs[0], dir) && hunt_accepts(&srcs[0], dir, 0).is_ok() {
                "rustc codegen failed"
            } else { "rustc batch failed" };
            self.note(key, &srcs[0]);
            return vec![(String::new(), End::GaveUp)]
        }
        let (a, b) = srcs.split_at(srcs.len() / 2);
        let mut runs = self.runs(a, dir);
        runs.extend(self.runs(b, dir));
        runs
    }

    pub fn finish(self, dir: &PathBuf) {
        for (code, counts) in self.codes { eprintln!("rustc {code} -> {counts:?}") }
        for (key, (n, src)) in &self.finds {
            let start = std::time::Instant::now();
            let small = reduce(src, |s| {
                if key == "rustc batch failed" || start.elapsed().as_secs() >= 12 { return false }
                if let Some(at) = key.strip_prefix("crash ") { return attempt(|| compile(s)).is_err_and(|site| site == at) }
                if !s.contains("fn main") { return false }
                let Ok(ours) = attempt(|| compile(s)) else { return false };
                if let Some(code) = key.strip_prefix("refused ") {
                    return ours.is_err_and(|d| d[0].code == code) && hunt_accepts(s, dir, 0).is_ok() && (code != "always-fails" || rustc_builds(s, dir))
                }
                let Ok(p) = ours else { return false };
                if let Some(e) = key.strip_prefix("accepted ") {
                    let (code, why) = e.split_once(' ').unwrap();
                    return hunt_accepts(s, dir, 0).is_err_and(|m| m.contains(why) && (code == "unnumbered" || m.contains(&format!("error[{code}]"))))
                }
                if p.sigs.lookup("main").is_none() { return false }
                if key == "rustc codegen failed" { return !rustc_builds(s, dir) && hunt_accepts(s, dir, 0).is_ok() }
                let a = attempt(|| run(&p, "main", 300_000));
                if let Some(at) = key.strip_prefix("broken ") { return a.is_err_and(|site| site == at) }
                let Ok(a) = a else { return false };
                if a.1 == End::GaveUp { return false }
                let Ok(b) = attempt(|| rustc_run_all(&[s.to_owned()], dir)) else { return false };
                a.0 != b[0].0 || !same_end(&a.1, &b[0].1)
            });
            eprintln!("== {key} ({n} occurrences)\n{small}");
        }
        eprintln!("hunt summary: {} programs, {} faults in {} groups", self.tried, self.finds.values().map(|p| p.0).sum::<usize>(), self.finds.len());
        assert!(self.finds.is_empty());
    }
}
