//! A program of several files, of which only those are read again that changed.
//!
//! As in a file with modules (see `modules`), each file is read once to learn its names, and once more to say with the names of
//! all files what its declarations mean. Both are kept, with positions and numbers of modules that count from the beginning of
//! the file. The first depends on nothing but the text and what stands around the file. The second depends on the table of
//! names too: when that is another one, a file is read again if any word in it means something else now.
//!
//! The files come one after another, not at the place of their `mod name;`.
use super::*;
use crate::Map;

/// Among the numbers in a file: the module around all. Those before it are the ones between that and the module of the file, by how
/// deep they are, which is not much; see `Scanner::module`.
pub(super) const ROOT: u16 = modules::NOWHERE - 1;
const LAST: u16 = ROOT - 200;

/// What two readings of a file tell each other: see `Scanner`. No block here is for an alias, so there are none of these.
type Clashes = (Cell<bool>, Aliases);

/// What a file is to its scanner.
#[derive(Clone)]
pub(super) struct Around<'a> {
    /// The path of its module.
    path: &'a str,
    /// For each `mod name;`, by the place of the name: why there is no file. Or that there is one.
    wrong: &'a [(u32, Diag)],
    pub asked: &'a [u32],
    /// How many modules and blocks the files before it have, when that is known.
    pub base: u16,
    pub before: u16,
}
impl Around<'_> {
    /// How many modules are around its own.
    pub fn depth(&self) -> u16 { if self.is_first() { 0 } else { 1 + self.path.matches(SEP).count() as u16 } }
    pub fn is_first(&self) -> bool { self.path.is_empty() }
    pub fn lacks(&self, at: u32) -> Option<&Diag> { self.wrong.binary_search_by_key(&at, |w| w.0).ok().map(|i| &self.wrong[i].1) }
}
/// `mod name;`, with the number of the module that it stands in, and from where it is seen.
#[derive(Clone, PartialEq)]
pub(super) struct Child { pub at: u32, pub path: String, pub up: u16, pub seen: u16, pub name: String, pub testing: bool, pub allows: u16 }

#[derive(Default)]
struct First {
    draft: Draft,
    items: Vec<Item>,
    children: Vec<Child>,
    only: Vec<((u32, u32), Only)>,
    tested: Vec<(u32, u32)>,
    diags: Vec<Diag>,
    /// Where a `static` begins, and whether addresses are compared.
    place: Option<u32>,
    compares: bool,
    /// Does each item in a block have a name of its own, see `modules::BLOCK`? The other files do not care.
    apart: bool,
}
#[derive(Default)]
/// `aliased`: it was read again because of an `impl` block for an alias; see `Aliases`.
struct Second { items: Vec<Item>, named_at: Vec<(u32, u32)>, seen: Vec<u16>, impls: Vec<((u32, u32), [usize; 2], String, bool)>, hiding: Vec<(Box<str>, (u32, u32))>, more: More, aliased: bool }

struct File {
    text: Box<str>,
    path: String,
    /// What the attributes at its `mod name;` and those around that say: only for tests, and what is allowed.
    testing: bool,
    allows: u16,
    /// Can there be marks of macros in it?
    made: bool,
    wrong: Vec<(u32, Diag)>,
    first: First,
    /// Present if it was read with the table that is kept.
    second: Option<Second>,
    /// Which names stand in it where not only tests are, and whether that was asked for those of modules.
    stand: Map<(Box<str>, bool), bool>,
}
/// What is known of the files of a program since it was read last.
#[derive(Default)]
pub struct Kept {
    /// By the paths of their modules.
    files: Map<String, File>,
    table: Option<Table>,
}
struct Table {
    /// As the names in the files alone make it.
    names: Arc<Modules>,
    /// Which files it is made of, and the modules that are known only in themselves; see `Only`.
    order: Vec<String>,
    alone: Vec<u16>,
    /// Is something else in the files now than it says?
    stale: bool,
    /// The same with all that the second reading adds.
    whole: Option<Arc<Modules>>,
}

impl First {
    fn read(text: &str, around: &Around, (testing, made): (bool, bool)) -> First {
        let clashes = Clashes::default();
        let first = First::read_as(text, around, (testing, made), &clashes, false);
        if clashes.0.get() { First::read_as(text, around, (testing, made), &clashes, true) } else { first }
    }
    fn read_as(text: &str, around: &Around, (testing, made): (bool, bool), clashes: &Clashes, apart: bool) -> First {
        let mut s = Scanner::new(text, (false, made), None, true, (&clashes.0, &clashes.1), apart);
        s.draft.modules.push((around.path.into(), 0, PUBLIC, String::new()));
        (s.file, s.testing) = (Some(around.clone()), testing);
        if testing { s.tested.push((0, text.len() as u32)) }
        s.items(None, false);
        // What these say is only right if nothing is brought in from elsewhere.
        for i in s.early.drain(..).rev() { s.diags.remove(i); }
        s.tested.sort_unstable();
        let place = s.items.iter().find(|i| matches!(&i.sig, Sig::Const(c) if c.place)).map(|i| i.start);
        First { draft: s.draft, items: s.items, children: s.children, only: s.only, tested: s.tested, diags: s.diags, place, compares: text.contains("ptr::eq"), apart }
    }
    /// Does it say the same to the table of names?
    fn is_like(&self, other: &First) -> bool {
        let (a, b) = (&self.draft, &other.draft);
        // Whose value or type matters: that of a struct, for its variants, and that of an alias.
        let same = |a: &Item, b: &Item| a.name == b.name && a.testing == b.testing && match (&a.sig, &b.sig) { (Sig::Fn(_), Sig::Fn(_)) | (Sig::Const(_), Sig::Const(_)) => true, (a, b) => a == b };
        a.modules == b.modules && a.blocks == b.blocks && a.items == b.items && self.items.len() == other.items.len() && self.items.iter().zip(&other.items).all(|(a, b)| same(a, b))
            && a.imports.len() == b.imports.len() && a.imports.iter().zip(&b.imports).all(|(a, b)| (a.home, a.seen, a.testing, &a.is.name, &a.is.path, a.is.itself) == (b.home, b.seen, b.testing, &b.is.name, &b.is.path, b.is.itself) && a.is.at.1 - a.is.at.0 == b.is.at.1 - b.is.at.0)
            && self.children.len() == other.children.len() && self.children.iter().zip(&other.children).all(|(a, b)| (&a.path, a.up, a.seen) == (&b.path, b.up, b.seen))
    }
}
impl Second {
    fn read(text: &str, around: Around, (testing, allows, apart, made): (bool, u16, bool, bool), mods: &Modules, aliases: &Aliases) -> Result<Second, Vec<Diag>> {
        modules::ASKED.with_borrow_mut(Vec::clear);
        let (base, blocks) = (around.base, mods.blocks + around.before);
        let clashes = Clashes::default();
        let mut s = Scanner::new(text, (false, made), Some(mods), true, (&clashes.0, aliases), apart);
        s.draft.modules.push((around.path.into(), 0, PUBLIC, String::new()));
        (s.file, s.testing, s.allows) = (Some(around), testing, allows);
        s.items(None, false);
        if !s.diags.is_empty() { return Err(s.diags) }
        let mut asked = modules::ASKED.take();
        for a in &mut asked { a.0 = if a.0 >= mods.blocks { a.0 - blocks + BLOCKS } else { a.0 - base } }
        let more = More { homes: s.homes, hidden: s.hidden, inside: s.stands, blocks: s.blocks, asked };
        Ok(Second { items: s.items, named_at: s.named_at, seen: s.seen, impls: s.impls, hiding: s.hiding, more, aliased: !aliases.borrow().is_empty() })
    }
}

/// How the numbers in a file become those in the program, in which the blocks count from `BLOCKS` too.
/// `around`: the modules around that of the file, from the root on.
struct Numbers { base: u16, before: u16, around: Vec<u16> }
impl Numbers {
    fn of(&self, n: u16) -> u16 {
        match n { PUBLIC | modules::NOWHERE => n, LAST..=ROOT => self.around.get((ROOT - n) as usize).copied().unwrap_or(0), BLOCKS.. => n + self.before, _ => n + self.base }
    }
}

/// The same `by` bytes further on, or back if that wraps around.
fn moved(d: &Diag, by: u32) -> Diag {
    let to = |at: u32| at.wrapping_add(by);
    Diag { start: to(d.start), end: to(d.end), fix: d.fix.as_ref().map(|f| Fix { start: to(f.start), end: to(f.end), ..f.clone() }), ..d.clone() }
}

/// Read a program of several files. What was `kept` changes nothing but the time that it takes.
pub fn scan(src: &str, parts: &Parts, kept: &mut Kept) -> Result<Vec<Item>, Vec<Diag>> {
    let mut old = std::mem::take(&mut kept.files);
    let mut files: Vec<(u32, File)> = Vec::with_capacity(parts.list.len());
    let result = read(src, parts, &mut old, &mut files, &mut kept.table);
    // After an error, files may be missing only because nobody got to their names.
    kept.files = if result.is_ok() { Map::default() } else { old };
    kept.files.extend(files.into_iter().map(|(_, f)| (f.path.clone(), f)));
    result
}

fn read(src: &str, parts: &Parts, old: &mut Map<String, File>, files: &mut Vec<(u32, File)>, table: &mut Option<Table>) -> Result<Vec<Item>, Vec<Diag>> {
    // For each file the path of its module, and whether it is only for tests, and what is allowed in it. The first is given, and then each tells it of others.
    let mut known: Vec<Option<(String, bool, u16)>> = vec![None; parts.list.len()];
    known[0] = Some((String::new(), false, 0));
    let in_file = |all: std::ops::Range<usize>, at: u32| all.contains(&(at as usize));
    // The number of each file among `files`, and for each of those the file that asks for it and which of its `children` it is.
    let mut asked_by: Vec<(usize, usize)> = vec![(0, 0)];
    let mut from: Vec<(usize, usize)> = vec![(0, 0); parts.list.len()];
    let mut diags = vec![];
    for k in 0..parts.list.len() {
        let Some((path, testing, allows)) = known[k].take() else { continue };
        let (all, base) = (parts.range(k, src), parts.start(k));
        let text = &src[all.clone()];
        let near = |list: &[(u32, u32)]| { let i = list.partition_point(|m| m.0 < base); i..i + list[i..].iter().take_while(|m| in_file(all.clone(), m.0)).count() };
        let mods = &parts.mods[near(&parts.mods)];
        let wrong: Vec<(u32, Diag)> = parts.wrong.iter().filter(|w| in_file(all.clone(), w.0)).map(|w| (w.0 - base, moved(&w.1, 0u32.wrapping_sub(base)))).collect();
        let was = old.remove(&path);
        let made = parts.made.get(k).is_some_and(|m| *m);
        let file = match was {
            Some(f) if *f.text == *text && (f.testing, f.allows, f.made) == (testing, allows, made) && f.wrong == wrong => f,
            was => {
                let asked: Vec<u32> = mods.iter().map(|m| m.0 - base).collect();
                let first = First::read(text, &Around { path: &path, wrong: &wrong, asked: &asked, base: 0, before: 0 }, (testing, made));
                if let Some(t) = table { t.stale |= was.is_none_or(|w| !w.first.is_like(&first)) }
                File { text: text.into(), path, testing, allows, made, wrong, first, second: None, stand: Map::default() }
            }
        };
        if k > 0 { asked_by.push(from[k]) }
        for (i, c) in file.first.children.iter().enumerate() {
            let Ok(m) = mods.binary_search_by_key(&(c.at + base), |m| m.0) else { continue };
            let to = mods[m].1 as usize;
            (known[to], from[to]) = (Some((c.path.clone(), c.testing, c.allows)), (files.len(), i));
        }
        if diags.len() < crate::MAX_DIAGS { diags.extend(file.first.diags.iter().map(|d| moved(d, base))) }
        files.push((base, file));
    }
    if files.iter().any(|f| f.1.first.compares) && let Some((base, at)) = files.iter().find_map(|f| Some((f.0, f.1.first.place?))) { diags.push(no_address(base + at)) }

    let mut numbers: Vec<Numbers> = Vec::with_capacity(files.len());
    let (mut modules, mut blocks) = (0, 0);
    for (k, (_, f)) in files.iter().enumerate() {
        let (up, child) = asked_by[k];
        let mut around = vec![];
        if k > 0 {
            let (of, first) = (&numbers[up], &files[up].1.first);
            let mut at = first.children[child].up;
            while at != 0 { around.push(of.of(at)); at = first.draft.modules[at as usize].1 }
            around.push(of.base);
            around.extend(of.around.iter().rev());
            around.reverse();
        }
        numbers.push(Numbers { base: modules as u16, before: blocks as u16, around });
        (modules, blocks) = (modules + f.first.draft.modules.len(), blocks + f.first.draft.blocks.len());
        if modules > 20_000 || blocks > 30_000 {
            diags.push(diag("unsupported", 0, 0, format!("a program with more than {} is not supported", if modules > 20_000 { "20,000 modules" } else { "30,000 blocks with items or a `use` in them" })));
            break;
        }
    }
    if numbers.len() < files.len() { return Err(explain(diags)) }
    let mut alone = vec![];
    for k in 0..files.len() {
        for i in 0..files[k].1.first.only.len() {
            let ((s, e), only) = files[k].1.first.only[i];
            let (base, name) = (files[k].0, files[k].1.text[s as usize..e as usize].to_string());
            let is_module = !matches!(only, Only::Use);
            let mut others = || files.iter_mut().any(|(_, f)| match f.stand.get(&(name[..].into(), is_module)) {
                Some(&is) => is,
                None => { let is = stands_elsewhere(&f.text, &f.first.tested, &name, is_module); f.stand.insert((name[..].into(), is_module), is); is }
            });
            match only {
                Only::Module(m) => if others() { alone.push(numbers[k].of(m)) },
                Only::File(c) => if others() && let Some(of) = asked_by.iter().skip(1).position(|a| *a == (k, c)) { alone.push(numbers[of + 1].base) },
                Only::Use => diags.extend(brought_for_tests(&name, (s + base, e + base), others)),
            }
        }
    }
    if !diags.is_empty() { return Err(explain(diags)) }

    // The names.
    if table.as_ref().is_none_or(|t| t.stale || t.alone != alone || t.order.len() != files.len() || t.order.iter().zip(&*files).any(|(a, b)| *a != b.1.path)) {
        if let Some(t) = table { t.stale = true }
        let mut all = Draft::default();
        for (k, ((base, f), n)) in files.iter().zip(&numbers).enumerate() {
            let d = &f.first.draft;
            let (up, child) = asked_by[k];
            all.modules.push(if k == 0 { d.modules[0].clone() } else { let c = &files[up].1.first.children[child]; (c.path.clone(), n.around.last().copied().unwrap_or(0), numbers[up].of(c.seen), c.name.clone()) });
            all.modules.extend(d.modules[1..].iter().map(|m| (m.0.clone(), n.of(m.1), n.of(m.2), m.3.clone())));
            all.blocks.extend(d.blocks.iter().map(|&b| n.of(b)));
            all.items.extend(d.items.iter().map(|i| { let mut i = i.clone(); i.home = n.of(i.home); for s in i.seen.iter_mut().flatten() { *s = n.of(*s) } i }));
            all.imports.extend(d.imports.iter().map(|i| { let mut i = i.clone(); (i.home, i.seen, i.is.at) = (n.of(i.home), n.of(i.seen), (i.is.at.0 + base, i.is.at.1 + base)); i }));
        }
        for &m in &alone { all.modules[m as usize].2 = m }
        let names = all.build(&mut files.iter().flat_map(|(base, f)| f.first.items.iter().map(|i| (i, *base))), src, &mut diags);
        if !diags.is_empty() { return Err(explain(diags)) }
        match table {
            Some(t) => {
                let new = t.names.renamed(&names);
                let words = crate::Names::new(new.names.iter().map(|n| &**n).chain(new.moved.iter().map(|m| crate::written::last(modules::short(m)))));
                let places = if words.is_empty() { vec![] } else { words.places(src) };
                for (at, f) in files.iter_mut() { if places.get(places.partition_point(|p| p.0 < *at)).is_some_and(|p| p.0 as usize <= *at as usize + f.text.len()) { f.second = None } }
            }
            None => for (_, f) in files.iter_mut() { f.second = None },
        }
        *table = Some(Table { names: Arc::new(names), order: files.iter().map(|f| f.1.path.clone()).collect(), alone, stale: false, whole: None });
    }
    let table = table.as_mut().unwrap();
    let mods = table.names.clone();

    // What an alias stands for may have changed in another file.
    let aliases = Aliases::default();
    for (_, f) in files.iter_mut() { if f.second.as_ref().is_some_and(|s| s.aliased) { f.second = None } }
    let clashes = std::cell::Cell::new(false);
    let (s, more) = loop {
        for ((at, f), n) in files.iter_mut().zip(&numbers) {
            if f.second.is_some() || diags.len() >= crate::MAX_DIAGS { continue }
            let asked: Vec<u32> = f.first.children.iter().map(|c| c.at).collect();
            match Second::read(&f.text, Around { path: &f.path, wrong: &[], asked: &asked, base: n.base, before: n.before }, (f.testing, f.allows, f.first.apart, f.made), &mods, &aliases) {
                Ok(s) => f.second = Some(s),
                Err(ds) => diags.extend(ds.iter().map(|d| moved(d, *at))),
            }
        }
        if !diags.is_empty() { return Err(explain(diags)) }

        // All together, as if one scanner had read them.
        let mut s = Scanner::new("", (false, false), Some(&mods), true, (&clashes, &aliases), false);
        let count = files.iter().map(|f| f.1.second.as_ref().map_or(0, |s| s.items.len())).sum();
        (s.names, s.items) = (Names::new(count), Vec::with_capacity(count + 1));
        let mut more = More::default();
        for ((base, f), n) in files.iter().zip(&numbers) {
            let (Some(of), base) = (&f.second, *base) else { continue };
            let own = s.items.len();
            // An `impl S<u8>` may have what an `impl S<i32>` in a file before it has; see `Scanner::numbered`.
            let mut others: Vec<(&str, String)> = vec![];
            for (i, at) in of.items.iter().zip(&of.named_at) {
                let mut i = std::borrow::Cow::Borrowed(i);
                if own > 0 && i.within.is_none() && i.name.contains("::") && matches!(i.sig, Sig::Fn(_)) && crate::block_of(&i.sig).is_none_or(|a| a.of.is_none()) && let name = modules::first_twin(&i.name) && s.names.find(&s.items, name.as_bytes(), lex::hash(name.as_bytes())).is_ok() {
                    let name = s.numbered(name.into(), &i.sig).0;
                    if *name != *i.name { if let Some(was) = of.items.iter().find(|o| o.name == i.name) { others.push((&was.name, name.clone())) } i.to_mut().name = name.into() }
                }
                if let Some(old) = s.names.insert(&s.items, i.name.as_bytes(), lex::hash(i.name.as_bytes())).filter(|&o| o < own) {
                    s.diags.push(clash(&s.items[old], i.within.as_ref().map(|w| (w[0].0 + base, w[0].1 + base)), &i.name, &i.sig, (at.0 + base, at.1 + base)));
                }
                let mut i = i.into_owned();
                (i.start, i.end) = (i.start + base, i.end + base);
                for w in i.within.iter_mut().flat_map(|w| w.iter_mut()) { *w = (w.0 + base, w.1 + base) }
                s.items.push(i);
            }
            s.seen.extend(of.seen.iter().map(|&a| n.of(a)));
            s.impls.extend(of.impls.iter().map(|i| ((i.0.0 + base, i.0.1 + base), i.1, i.2.clone(), i.3)));
            s.hiding.extend(of.hiding.iter().map(|h| (h.0.clone(), (h.1.0 + base, h.1.1 + base))));
            let m = &of.more;
            let now = |name: &Box<str>| others.iter().find(|o| *o.0 == **name).map_or_else(|| name.clone(), |o| o.1.as_str().into());
            more.homes.extend(m.homes.iter().map(|h| (now(&h.0), n.of(h.1))));
            more.hidden.extend(m.hidden.iter().map(|h| (now(&h.0), n.of(h.1))));
            more.inside.extend(m.inside.iter().map(|h| (h.0.clone(), n.of(h.1))));
            more.blocks.extend(m.blocks.iter().cloned());
            let global = |a: u16| { let a = n.of(a); if a >= BLOCKS { a - BLOCKS + mods.blocks } else { a } };
            more.asked.extend(m.asked.iter().map(|a| (global(a.0), a.1.clone(), (a.2.0 + base, a.2.1 + base))));
        }
        if !s.look_at_all() { break (s, more) }
        // There are `impl` blocks for aliases.
        for (_, f) in files.iter_mut() { if f.second.as_ref().is_some_and(|s| s.impls.iter().any(|i| aliases.borrow().iter().any(|a| a.0 == i.2))) { f.second = None } }
    };
    if !s.diags.is_empty() { return Err(explain(s.diags)) }
    let mut items = s.items;
    let whole = more.add_to((*mods).clone(), &mut items)?;
    // Whoever compares the tables sees at once that it is the same.
    let whole = match table.whole.take() { Some(old) if *old == whole => old, _ => Arc::new(whole) };
    table.whole = Some(whole.clone());
    items.push(table_item(whole));
    crate::defaults::fill_items(&mut items, src)?;
    Ok(items)
}
