//! Nothing that was found out about one function may reach the next one on the same thread, which uses the
//! memory of its lists again. So all programs of `features/*.txt`, right and wrong ones, are compiled one after
//! another on one thread, forwards and backwards, and each function must become what it becomes on a new thread.
use tovi_front::{Lowered, Sigs, lower_fn, provide, scan};
use tovi_ir::Diag;

type Result = std::result::Result<Lowered, Vec<Diag>>;
fn is_same(a: &[Result], b: &[Result]) -> bool {
    let same = |p: (&Result, &Result)| match p { (Ok(a), Ok(b)) => (&a.ir, &a.callees, &a.uses) == (&b.ir, &b.callees, &b.uses), (Err(a), Err(b)) => a == b, _ => false };
    a.len() == b.len() && a.iter().zip(b).all(same)
}
/// Everything the program consists of. `each` does the work for one function.
fn compile(src: &str, each: impl Fn(&(dyn Fn() -> Option<Result> + Sync)) -> Option<Result>) -> Vec<Result> {
    let Ok(items) = scan(src) else { return vec![] };
    let mut sigs = Sigs::new();
    for i in &items { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())); }
    let mut all: Vec<Result> = items.iter().filter_map(|i| each(&|| Some(lower_fn(&src[i.start as usize..i.end as usize], i, &sigs)))).collect();
    if all.iter().any(Result::is_err) { return all }
    let (mut met, mut i) = (vec![], 0);
    while i < all.len() && all.len() < 60 {
        for c in all[i].as_ref().map_or(vec![], |l| l.callees.clone()) {
            if met.contains(&c) { continue }
            met.push(c);
            all.extend(each(&|| provide(c, &sigs).map(Ok)));
        }
        i += 1;
    }
    all
}

#[test]
fn a_function_knows_nothing_of_the_last() {
    let mut programs = vec![];
    for f in std::fs::read_dir("tests/features").unwrap() {
        let text = std::fs::read_to_string(f.unwrap().path()).unwrap();
        programs.extend(text.lines().filter(|l| !l.starts_with("//")).filter_map(|l| Some(l.split_once(" | ")?.1.replace("\\N", "\n"))));
    }
    programs.sort();
    // Neighbours in a file are alike; these are from all of them.
    let programs: Vec<&String> = (0..1500).map(|i| &programs[i * 7919 % programs.len()]).collect();
    let fresh: Vec<Vec<Result>> = programs.iter().map(|p| compile(p, |f| std::thread::scope(|s| s.spawn(f).join().unwrap()))).collect();
    let (right, wrong) = (fresh.iter().filter(|f| f.iter().all(Result::is_ok)).count(), fresh.iter().filter(|f| f.iter().any(Result::is_err)).count());
    assert!(right > 300 && wrong > 300, "{right} right, {wrong} wrong");
    for i in (0..programs.len()).chain((0..programs.len()).rev()) {
        assert!(is_same(&compile(programs[i], |f| f()), &fresh[i]), "another result after other functions:\n{}", programs[i]);
    }
}
