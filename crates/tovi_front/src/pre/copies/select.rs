//! Refresh the measured subset from the checked-in examples. This is an
//! explicit maintenance tool. Normal compiler builds only read its output.
use super::*;
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::path::Path;

fn examples(root: &Path) -> BTreeSet<String> {
    let mut sources = BTreeSet::new();
    for group in ["large", "ordinary", "trial", "usage"] {
        for entry in std::fs::read_dir(root.join("../../programs").join(group)).unwrap() {
            let path = entry.unwrap().path();
            if matches!(path.extension().and_then(|s| s.to_str()), Some("rs" | "tovi")) {
                sources.insert(std::fs::read_to_string(path).unwrap());
            }
        }
    }
    for entry in std::fs::read_dir(root.join("tests/features")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "txt") { continue }
        let text = std::fs::read_to_string(path).unwrap();
        for src in text.lines().filter_map(|l| l.strip_prefix("ok | ")) {
            if src.contains("fn main(") { sources.insert(src.to_owned()); }
        }
    }
    sources
}

fn instances(src: &str) -> Option<Vec<(SymId, Vec<Type>)>> {
    let mut found = vec![];
    walk(src, |of, args, _, _| found.push((of, args.to_vec())))?;
    Some(found)
}

fn walk(src: &str, mut visit: impl FnMut(SymId, &[Type], &Sigs, u128)) -> Option<()> {
    let expanded = crate::macros::expand(src).ok()?;
    let mut sigs = Sigs::new();
    sigs.marked = expanded.is_some();
    let src = expanded.as_ref().map_or(src, |e| &e.0);
    let items = if sigs.marked { crate::scan_made(src) } else { crate::scan(src) }.ok()?;
    for (i, item) in items.iter().enumerate() {
        let sym = sigs.intern(&item.name);
        sigs.set(sym, Some(item.sig.clone()));
        sigs.set_order(sym, i as u32);
        sigs.set_marks(sym, item);
    }
    let mut queue = VecDeque::new();
    let mut seen = HashSet::new();
    for item in &items {
        let text = &src[item.start as usize..item.end as usize];
        queue.extend(crate::lower_fn(text, item, &sigs).ok()?.callees);
    }
    while let Some(id) = queue.pop_front() {
        if !crate::is_provided(id, &sigs) || !seen.insert(id) { continue }
        let start = std::time::Instant::now();
        let low = crate::provide(id, &sigs)?;
        let elapsed = start.elapsed().as_nanos();
        if let Some(m) = sigs.made_from(id) && let Made::Copy { of, args } = &*m
            && is_std(*of) && !is_net(*of) && !args.is_empty() && args.iter().all(closed) {
            visit(*of, args, &sigs, elapsed);
        }
        queue.extend(low.callees);
    }
    Some(())
}

#[test]
#[ignore = "updates the list of prepared library copies"]
fn refresh_copy_keys() {
    // Deeply nested examples also need to fit in an unoptimized test build.
    std::thread::Builder::new().stack_size(32 << 20).spawn(select).unwrap().join().unwrap();
}

fn select() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let sigs = Sigs::new();
    let mut counts = BTreeMap::new();
    for src in examples(root) {
        for (of, args) in instances(&src).unwrap_or_default() {
            let mut line = sigs.name(of).to_string();
            for arg in &args { line.push('\t'); arg.write(&mut line); }
            if line.contains("HashMap") || line.contains("HashSet") || line.contains("hash_") { continue }
            let entry = counts.entry(line).or_insert((of, args.clone(), 0usize));
            if entry.1 == args { entry.2 += 1 }
        }
    }
    let mut ranked = vec![];
    for (line, (of, args, count)) in counts {
        if count < 2 || arguments(&line, &sigs).as_ref() != Some(&args) { continue }
        let Some(Sig::Fn(f)) = sigs.signature(of) else { continue };
        if !eligible(f, &args) { continue }
        let Some((deps, ir)) = make(of, &args) else { continue };
        let mut enc = Enc::new();
        // The shared string table starts well above the one-byte IDs.
        enc.str_count = 128;
        args.enc(&mut enc);
        deps.enc(&mut enc);
        ir.enc(&mut enc);
        let bytes = enc.buf.len() + 16 + enc.str_bytes.len() + enc.str_ends.len();
        let work = 80 + 4 * ir.insts.len() + 12 * args.iter().map(Type::nodes).sum::<usize>();
        ranked.push((std::cmp::Reverse(count * work * 1000 / bytes), line, bytes));
    }
    ranked.sort();
    let mut output = String::from("# Regenerate with cargo test -p tovi_front --release refresh_copy_keys -- --ignored\n# Definitions and tab-separated arguments seen in at least two checked-in examples.\n# Rank by frequency times estimated work (80 + 4 per instruction + 12 per argument node)\n# per encoded byte, ties by name and arguments. Skip maps and stop at 250000 bytes.\n");
    let mut remaining = 250000;
    for (_, line, bytes) in ranked {
        if bytes > remaining { continue }
        remaining -= bytes;
        output.push_str(&line);
        output.push('\n');
    }
    std::fs::write(root.join("src/pre/copies.txt"), output).unwrap();
}

// Time the same walk with and without the candidate bodies. Calls declined
// by a guard still take the live path, so do not credit them as hits.
#[test]
#[ignore = "ranks candidates for additional prepared library copies"]
fn measure_copy_keys() {
    std::thread::Builder::new().stack_size(32 << 20).spawn(extra).unwrap().join().unwrap();
}

thread_local! {
    pub(super) static TRIAL: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

fn library(keys: &str) -> &'static PreLib {
    TEST_OVERRIDE.set(None);
    if !keys.is_empty() {
        let all = format!("{}\n{keys}", include_str!("../copies.txt"));
        TRIAL.set(Some(all.leak()));
    }
    let blob = generate_checked().unwrap();
    TRIAL.set(None);
    Box::leak(Box::new(PreLib::load(blob.leak(), source_hash()).unwrap()))
}

fn extra() {
    use std::time::Instant;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut sources = vec![];
    for (group, step) in [("large", 1), ("ordinary", 2)] {
        let mut paths: Vec<_> = std::fs::read_dir(root.join("../../programs").join(group)).unwrap()
            .map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "rs")).collect();
        paths.sort();
        // Select the split before filtering. Loading networking disables
        // closed copies for the rest of this process, including other files.
        for path in paths.iter().step_by(step) {
            let src = std::fs::read_to_string(path).unwrap();
            if !src.contains("std::net") && !src.contains("ToSocketAddrs") { sources.push(src) }
        }
    }

    let baseline = library("");
    TEST_OVERRIDE.set(Some(Some(baseline)));
    let sigs = Sigs::new();
    let mut candidates = BTreeMap::new();
    let known: HashSet<_> = include_str!("../copies.txt").lines().collect();
    for src in &sources {
        let _ = walk(src, |of, args, _, _| {
            if baseline.copy_reader(of, args).is_some() { return }
            let mut line = sigs.name(of).to_string();
            for arg in args { line.push('\t'); arg.write(&mut line); }
            if known.contains(line.as_str()) || line.contains("HashMap") || line.contains("HashSet") || line.contains("hash_") { return }
            if arguments(&line, &sigs).as_deref() == Some(args) { candidates.insert(line, (of, args.to_vec())); }
        });
    }
    assert!(sigs.can_use_closed_copies(), "a source loaded an incompatible library");
    eprintln!("{} programs, {} candidates", sources.len(), candidates.len());
    let all = library(&candidates.keys().cloned().collect::<Vec<_>>().join("\n"));
    let mut keys = std::collections::HashMap::new();
    for (line, (of, args)) in candidates {
        let Some(mut d) = all.copy_reader(of, &args) else { continue };
        let deps = Dependencies::dec(&mut d).unwrap();
        let bytes = d.b.len() + 16; // encoded entry and index, excluding shared strings
        keys.entry(of).or_insert_with(Vec::new).push((args, line, bytes, deps.queries));
    }
    eprintln!("{} extra entries", all.generic.len() - baseline.generic.len());
    let mut scores = BTreeMap::new();
    for src in &sources {
        let mut samples = BTreeMap::<_, Vec<i128>>::new();
        let mut totals = vec![];
        for i in 0..10 {
            let mut pair = BTreeMap::new();
            for plain in [i % 2 == 0, i % 2 != 0] {
                TEST_OVERRIDE.set(Some(Some(if plain { baseline } else { all })));
                let start = Instant::now();
                let _ = walk(src, |of, args, sigs, ns| {
                    let Some(list) = keys.get(&of) else { return };
                    let Some((_, line, bytes, queries)) = list.iter().find(|(a, ..)| a == args) else { return };
                    if !sigs.can_use_closed_copies() || !sigs.permits_closed_copy(&queries.impls, &queries.methods) { return }
                    let cost = pair.entry((line, *bytes)).or_insert(0i128);
                    *cost += if plain { ns as i128 } else { -(ns as i128) };
                });
                if plain { totals.push(start.elapsed().as_nanos()) }
            }
            if i != 0 { for (key, delta) in pair { samples.entry(key).or_default().push(delta) } }
        }
        // Normalize by each program’s baseline so large files do not dominate.
        totals.sort_unstable();
        for (key, mut deltas) in samples {
            deltas.sort_unstable();
            let (gain, programs) = scores.entry(key).or_insert((0i128, 0usize));
            *gain += deltas[deltas.len() / 2] * 1_000_000_000 / totals[5] as i128;
            *programs += 1;
        }
    }
    TEST_OVERRIDE.set(None);
    let mut ranked: Vec<_> = scores.into_iter().filter(|(_, (gain, _))| *gain > 0)
        .map(|((line, bytes), (gain, programs))| (std::cmp::Reverse(gain / bytes as i128), line, bytes, programs)).collect();
    assert!(!ranked.is_empty(), "no useful additional library copies");
    ranked.sort();
    // cargo test -p tovi_front --release --lib measure_copy_keys -- --ignored --nocapture
    // The report never changes copies.txt. Filter by number of distinct programs
    // before taking entries in rank order up to the desired size.
    println!("saved_ppb_per_byte\tprograms\tbytes\tname and arguments");
    for (std::cmp::Reverse(score), line, bytes, programs) in ranked {
        println!("{score}\t{programs}\t{bytes}\t{line}");
    }
}
