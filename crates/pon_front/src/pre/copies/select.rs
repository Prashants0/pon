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
            if matches!(path.extension().and_then(|s| s.to_str()), Some("rs" | "pon")) {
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
    let mut found = vec![];
    while let Some(id) = queue.pop_front() {
        if !crate::is_provided(id, &sigs) || !seen.insert(id) { continue }
        let low = crate::provide(id, &sigs)?;
        if let Some(m) = sigs.made_from(id) && let Made::Copy { of, args } = &*m
            && is_std(*of) && !is_net(*of) && !args.is_empty() && args.iter().all(closed) {
            found.push((*of, args.clone()));
        }
        queue.extend(low.callees);
    }
    Some(found)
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
    let mut output = String::from("# Regenerate with cargo test -p pon_front --release refresh_copy_keys -- --ignored\n# Definitions and tab-separated arguments seen in at least two checked-in examples.\n# Rank by frequency times estimated work (80 + 4 per instruction + 12 per argument node)\n# per encoded byte, ties by name and arguments. Skip maps and stop at 250000 bytes.\n");
    let mut remaining = 250000;
    for (_, line, bytes) in ranked {
        if bytes > remaining { continue }
        remaining -= bytes;
        output.push_str(&line);
        output.push('\n');
    }
    std::fs::write(root.join("src/pre/copies.txt"), output).unwrap();
}
