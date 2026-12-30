//! Trait objects as plugins: a text pipeline with a registry of factories.
use std::any::Any;
use std::collections::BTreeMap;
use std::fmt::{self, Debug};

pub trait Plugin: Debug {
    fn name(&self) -> &str;
    fn process(&mut self, line: &str) -> Option<String>;
    fn finish(&mut self) -> Vec<String> { Vec::new() }
    fn priority(&self) -> i32 { 0 }
    fn as_any(&self) -> &dyn Any;
}

#[derive(Debug, Default)]
struct Upper;
impl Plugin for Upper {
    fn name(&self) -> &str { "upper" }
    fn process(&mut self, line: &str) -> Option<String> { Some(line.to_uppercase()) }
    fn as_any(&self) -> &dyn Any { self }
}

#[derive(Debug)]
struct Grep { word: String, invert: bool, dropped: usize }
impl Plugin for Grep {
    fn name(&self) -> &str { if self.invert { "grep-v" } else { "grep" } }
    fn process(&mut self, line: &str) -> Option<String> {
        let keep = line.contains(&self.word) != self.invert;
        self.dropped += usize::from(!keep);
        keep.then(|| line.to_owned())
    }
    fn priority(&self) -> i32 { 10 }
    fn as_any(&self) -> &dyn Any { self }
}

#[derive(Debug, Default)]
struct Count { lines: usize, words: usize }
impl Plugin for Count {
    fn name(&self) -> &str { "count" }
    fn process(&mut self, line: &str) -> Option<String> {
        self.lines += 1;
        self.words += line.split_whitespace().count();
        Some(line.into())
    }
    fn finish(&mut self) -> Vec<String> { vec![format!("{} lines, {} words", self.lines, self.words)] }
    fn priority(&self) -> i32 { -10 }
    fn as_any(&self) -> &dyn Any { self }
}

struct FromClosure<F> { name: &'static str, f: F }
impl<F> Debug for FromClosure<F> { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.debug_tuple("FromClosure").field(&self.name).finish() } }
impl<F: FnMut(&str) -> String + 'static> Plugin for FromClosure<F> {
    fn name(&self) -> &str { self.name }
    fn process(&mut self, line: &str) -> Option<String> { Some((self.f)(line)) }
    fn as_any(&self) -> &dyn Any { self }
}

type Factory = fn(&[&str]) -> Result<Box<dyn Plugin>, String>;

struct Registry { factories: BTreeMap<&'static str, Factory> }
impl Registry {
    fn standard() -> Self {
        let mut r = Registry { factories: BTreeMap::new() };
        r.register("upper", |_| Ok(Box::new(Upper)));
        r.register("count", |_| Ok(Box::<Count>::default()));
        r.register("grep", |args| match args {
            [word] => Ok(Box::new(Grep { word: word.to_string(), invert: false, dropped: 0 })),
            ["-v", word] => Ok(Box::new(Grep { word: word.to_string(), invert: true, dropped: 0 })),
            other => Err(format!("grep wants a word, got {} arguments", other.len())),
        });
        r.register("number", |_| { let mut n = 0; Ok(Box::new(FromClosure { name: "number", f: move |l: &str| { n += 1; format!("{n:02} {l}") } })) });
        r
    }
    fn register(&mut self, name: &'static str, f: Factory) { self.factories.insert(name, f); }
    fn build(&self, spec: &str) -> Result<Pipeline, String> {
        let mut plugins = spec
            .split('|')
            .map(|part| {
                let words: Vec<&str> = part.split_whitespace().collect();
                let (name, args) = words.split_first().ok_or_else(|| "empty stage".to_string())?;
                let make = self.factories.get(name).ok_or_else(|| format!("no plugin `{name}`; known: {}", self.factories.keys().copied().collect::<Vec<_>>().join(", ")))?;
                make(args)
            })
            .collect::<Result<Vec<_>, String>>()?;
        plugins.sort_by_key(|p| std::cmp::Reverse(p.priority()));
        Ok(Pipeline { plugins })
    }
}

#[derive(Debug)]
struct Pipeline { plugins: Vec<Box<dyn Plugin>> }
impl Pipeline {
    fn run<'a, I>(&mut self, lines: I) -> Vec<String> where I: IntoIterator<Item = &'a str> {
        let mut out: Vec<String> = lines
            .into_iter()
            .filter_map(|line| self.plugins.iter_mut().try_fold(line.to_string(), |text, p| p.process(&text)))
            .collect();
        for p in self.plugins.iter_mut() { out.extend(p.finish()); }
        out
    }
    fn find<P: Plugin + 'static>(&self) -> Option<&P> { self.plugins.iter().find_map(|p| p.as_any().downcast_ref::<P>()) }
}

const TEXT: &str = "the cat sat\non the mat\na dog barked\nthe end";

fn main() {
    let registry = Registry::standard();
    for spec in ["count | number | upper | grep the", "grep -v the", "grep", "upper | fly", "number||count"] {
        match registry.build(spec) {
            Ok(mut p) => {
                println!("{spec}: {:?}", p.plugins.iter().map(|p| p.name()).collect::<Vec<_>>());
                for line in p.run(TEXT.lines()) { println!("  {line}"); }
                if let Some(g) = p.find::<Grep>() { println!("  dropped {}", g.dropped); }
                println!("  {p:?}");
            }
            Err(e) => println!("{spec}: error: {e}"),
        }
    }
}
