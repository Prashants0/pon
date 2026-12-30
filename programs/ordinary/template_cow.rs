use std::borrow::{Borrow, Cow, ToOwned};
use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

fn normalize_text(input: &str) -> Cow<'_, str> {
    if !input.contains('\t') && !input.contains("\r\n") {
        return Cow::Borrowed(input.trim());
    }
    let mut out = String::with_capacity(input.len());
    for line in input.lines() {
        if !out.is_empty() {
            out.push('\n');
        }
        for ch in line.trim().chars() {
            if ch == '\t' {
                out.push(' ');
            } else {
                out.push(ch);
            }
        }
    }
    Cow::Owned(out)
}

fn expand_vars<'a>(text: &'a str, vars: &HashMap<Cow<'_, str>, Cow<'_, str>>) -> Cow<'a, str> {
    if !text.contains("${") {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find('}') {
            let key = &after[..end];
            if let Some(val) = vars.get(key) {
                out.push_str(val);
            } else {
                out.push_str("${");
                out.push_str(key);
                out.push('}');
            }
            rest = &after[end + 1..];
        } else {
            out.push_str("${");
            rest = after;
            break;
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

fn sanitize_scores(scores: &[i32], max_score: i32) -> Cow<'_, [i32]> {
    if scores.iter().all(|&s| s >= 0 && s <= max_score) {
        return Cow::Borrowed(scores);
    }
    let mut owned = Cow::Borrowed(scores);
    for slot in owned.to_mut().iter_mut() {
        if *slot < 0 {
            *slot = 0;
        } else if *slot > max_score {
            *slot = max_score;
        }
    }
    owned
}

fn resolve_path<'a>(base: &Path, raw: &'a Path) -> Cow<'a, Path> {
    if raw.is_absolute() {
        return Cow::Borrowed(raw);
    }
    let mut full = base.to_path_buf();
    full.push(raw);
    Cow::Owned(full)
}

fn owned_copy<T: ToOwned + ?Sized>(value: &T) -> T::Owned {
    value.to_owned()
}

fn label_len<S: Borrow<str>>(s: &S) -> usize {
    s.borrow().len()
}

fn render_report(raw_lines: &[&str], vars: &HashMap<Cow<'_, str>, Cow<'_, str>>) -> (Vec<String>, usize, usize) {
    let mut borrowed_count = 0usize;
    let mut owned_count = 0usize;
    let mut rendered = Vec::new();
    for &line in raw_lines {
        let cleaned = normalize_text(line);
        let expanded = match cleaned {
            Cow::Borrowed(s) => expand_vars(s, vars),
            Cow::Owned(s) => Cow::Owned(expand_vars(&s, vars).into_owned()),
        };
        if matches!(expanded, Cow::Borrowed(_)) {
            borrowed_count += 1;
        } else {
            owned_count += 1;
        }
        let mut tagged = Cow::Borrowed("");
        tagged += expanded;
        if tagged.starts_with("WARN:") {
            tagged.to_mut().push_str(" [check]");
        }
        rendered.push(tagged.into_owned());
    }
    (rendered, borrowed_count, owned_count)
}

fn main() {
    let mut vars: HashMap<Cow<'_, str>, Cow<'_, str>> = HashMap::new();
    vars.insert(Cow::Borrowed("host"), Cow::Borrowed("prod-1"));
    vars.insert(Cow::Owned(String::from("env")), Cow::from("staging"));
    vars.insert(Cow::from("port"), Cow::from(String::from("8080")));

    let lines = [
        "status=ok",
        "url=https://${host}:${port}/health",
        "\tWARN:\tmode=${env}\r\n",
        "plain line without markers",
    ];
    let (rendered, borrowed, owned) = render_report(&lines, &vars);
    println!("borrowed={borrowed} owned={owned}");
    for (i, line) in rendered.iter().enumerate() {
        println!("{i}: {line}");
    }

    let ok_scores = sanitize_scores(&[10, 50, 100], 100);
    let clamped = sanitize_scores(&[-5, 42, 130], 100);
    println!("ok_borrowed={} clamped_owned={} clamped={:?}", matches!(ok_scores, Cow::Borrowed(_)), matches!(clamped, Cow::Owned(_)), &*clamped);

    let base = Path::new("/var/app");
    let abs = resolve_path(base, Path::new("/etc/app.conf"));
    let rel = resolve_path(base, Path::new("data/items.txt"));
    println!("abs={} ({}) rel={} ({})", abs.display(), matches!(abs, Cow::Borrowed(_)), rel.display(), matches!(rel, Cow::Owned(_)));

    let mut labels: BTreeMap<Cow<'_, str>, usize> = BTreeMap::new();
    for item in &rendered {
        let key: Cow<'_, str> = Cow::from(item);
        labels.insert(key.clone(), label_len(&key));
    }
    println!("labels={}", labels.len());

    let s: String = owned_copy("sample");
    let v: Vec<i32> = owned_copy(&[1, 2, 3][..]);
    let p: PathBuf = owned_copy(Path::new("x/y"));
    let o = owned_copy(OsStr::new("flag"));
    println!("{s} {:?} {} {}", v, p.display(), o.to_string_lossy());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_alloc_fast_paths() {
        let vars = HashMap::new();
        let c = normalize_text("  clean  ");
        assert!(matches!(c, Cow::Borrowed(_)));
        assert_eq!(c, "clean");
        let e = expand_vars("no vars here", &vars);
        assert!(matches!(e, Cow::Borrowed(_)));
        assert_eq!(e, "no vars here");
        let sc = sanitize_scores(&[0, 50, 100], 100);
        assert!(matches!(sc, Cow::Borrowed(_)));
        assert!(sc == &[0, 50, 100][..]);
    }

    #[test]
    fn owned_paths_and_mutations() {
        let mut vars = HashMap::new();
        vars.insert(Cow::Borrowed("k"), Cow::Borrowed("v"));
        let e = expand_vars("a=${k}&b=${missing}", &vars);
        assert!(matches!(e, Cow::Owned(_)));
        assert_eq!(e, "a=v&b=${missing}");
        let sc = sanitize_scores(&[-2, 5, 200], 10);
        assert!(matches!(sc, Cow::Owned(_)));
        assert!(sc == vec![0, 5, 10]);
        let mut p = resolve_path(Path::new("/srv"), Path::new("log/out.txt"));
        assert!(matches!(p, Cow::Owned(_)));
        p.to_mut().set_extension("gz");
        assert_eq!(p, Path::new("/srv/log/out.gz"));
    }

    #[test]
    fn clone_into_and_concat() {
        let mut buf = String::from("previous");
        "fresh".clone_into(&mut buf);
        assert_eq!(buf, "fresh");
        let mut nums = vec![9, 9, 9];
        [1, 2].as_slice().clone_into(&mut nums);
        assert_eq!(nums, vec![1, 2]);
        let combined = Cow::Borrowed("") + "ab" + Cow::Owned(String::from("cd"));
        assert_eq!(combined, "abcd");
    }
}
