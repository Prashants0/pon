//! Random pipelines, valid or with a single deliberate error.
mod common;
#[path = "common/kept.rs"]
#[allow(dead_code)]
mod kept;
#[path = "common/mixed.rs"]
mod mixed;
use common::*;

#[test]
fn pipelines() {
    if !have_rustc() { return }
    let var = |name| std::env::var(name).ok().and_then(|s| s.parse().ok());
    let mut r = kept::Rng(var("PON_FUZZ_SEED").unwrap_or(1));
    let dir = temp_dir("mixed");
    let mut hunt = Hunt::default();
    let mut bad_seeds = 0;
    for _ in 0..var("PON_FUZZ_ROUNDS").unwrap_or(1) {
        let mut srcs = vec![];
        let mut expected = vec![];
        for &(code, mistake) in mixed::MISTAKES {
            let body = mixed::body(&mut r);
            for (want, tail) in [("", ""), (code, mistake)] {
                srcs.push(format!("{}fn main() {{ {body}{tail} }}", mixed::ITEMS));
                expected.push(want);
            }
        }
        let mut runs = vec![];
        for ((src, want), e) in srcs.iter().zip(expected).zip(rustc_rejects(&srcs, &dir)) {
            if e.as_ref().map_or(!want.is_empty(), |e| want.is_empty() || !e.starts_with(&format!("[{want}]"))) {
                bad_seeds += 1;
                if bad_seeds < 4 { eprintln!("expected {want}, got {e:?}\n{src}") }
            }
            let Some(ours) = hunt.check(src, e.as_deref()) else { continue };
            match (ours, e) {
                (Ok(p), None) => match attempt(|| run(&p, "main", 300_000)) {
                    Ok(a) if a.1 != End::GaveUp => runs.push((src.clone(), a)),
                    _ => hunt.note("broken", src),
                },
                (Ok(_), Some(e)) => hunt.accepted(&e, src),
                (Err(d), None) => hunt.note(&format!("refused {}", d[0].code), src),
                _ => {}
            }
        }
        let list = runs.iter().map(|p| p.0.clone()).collect::<Vec<_>>();
        for ((src, a), b) in runs.iter().zip(hunt.runs(&list, &dir)) {
            if b.1 != End::GaveUp && (a.0 != b.0 || !same_end(&a.1, &b.1)) { hunt.note("differs", src) }
        }
    }
    hunt.finish(&dir);
    assert_eq!(bad_seeds, 0);
}
