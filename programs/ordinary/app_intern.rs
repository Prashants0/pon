//! A string interner with small copyable symbols, and a symbol table with scopes.
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::num::NonZeroU32;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Symbol(NonZeroU32);

#[derive(Default)]
struct Inner { map: HashMap<Rc<str>, Symbol>, names: Vec<Rc<str>> }

#[derive(Default, Clone)]
pub struct Interner(Rc<RefCell<Inner>>);

impl Interner {
    pub fn intern(&self, text: &str) -> Symbol {
        if let Some(&s) = self.0.borrow().map.get(text) { return s; }
        let mut inner = self.0.borrow_mut();
        let name: Rc<str> = text.into();
        inner.names.push(Rc::clone(&name));
        let symbol = Symbol(NonZeroU32::new(inner.names.len() as u32).unwrap());
        inner.map.insert(name, symbol);
        symbol
    }
    pub fn resolve(&self, s: Symbol) -> Rc<str> { self.0.borrow().names[s.0.get() as usize - 1].clone() }
    pub fn len(&self) -> usize { self.0.borrow().names.len() }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
}
impl fmt::Debug for Symbol { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "#{}", self.0) } }

#[derive(Debug, Clone, PartialEq)]
enum Type { Int, Text, Function { params: Vec<Type>, result: Box<Type> } }

struct Scopes<T> { stack: Vec<HashMap<Symbol, T>>, names: Interner }
impl<T: Clone + fmt::Debug> Scopes<T> {
    fn new(names: &Interner) -> Self { Scopes { stack: vec![HashMap::new()], names: names.clone() } }
    fn define(&mut self, name: &str, value: T) -> Result<Symbol, String> {
        let s = self.names.intern(name);
        let top = self.stack.last_mut().expect("there is always a scope");
        match top.insert(s, value) { None => Ok(s), Some(old) => Err(format!("{name} was already {old:?}")) }
    }
    fn lookup(&self, name: &str) -> Option<(usize, &T)> {
        let s = self.names.intern(name);
        self.stack.iter().enumerate().rev().find_map(|(depth, m)| m.get(&s).map(|v| (depth, v)))
    }
    fn within<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        self.stack.push(HashMap::new());
        let r = f(self);
        self.stack.pop();
        r
    }
}

fn main() {
    let names = Interner::default();
    println!("{}", names.is_empty());
    let text = "to be or not to be that is the question whether tis nobler in the mind to suffer";
    let symbols: Vec<Symbol> = text.split(' ').map(|w| names.intern(w)).collect();
    println!("{symbols:?}");
    println!("{} words, {} different", symbols.len(), names.len());
    let mut freq: HashMap<Symbol, u32> = HashMap::new();
    symbols.iter().for_each(|s| *freq.entry(*s).or_insert(0) += 1);
    let mut top: Vec<(Symbol, u32)> = freq.into_iter().filter(|&(_, n)| n > 1).collect();
    top.sort_by_key(|&(s, n)| (std::cmp::Reverse(n), s));
    for (s, n) in top { println!("{:>6} {n}", names.resolve(s)); }
    println!("{} {}", names.intern("be") == symbols[1], std::mem::size_of::<Option<Symbol>>());

    let mut scopes = Scopes::new(&names);
    scopes.define("x", Type::Int).unwrap();
    scopes.define("print", Type::Function { params: vec![Type::Text], result: Box::new(Type::Int) }).unwrap();
    println!("{:?}", scopes.define("x", Type::Text));
    let inner = scopes.within(|s| {
        s.define("x", Type::Int).unwrap();
        s.define("local", Type::Text).unwrap();
        println!("{:?} {:?}", s.lookup("x"), s.lookup("print").map(|(d, _)| d));
        s.within(|s| s.lookup("local").map(|(d, t)| (d, t.clone())))
    });
    println!("{inner:?} {:?} {:?}", scopes.lookup("local"), scopes.lookup("x"));
    println!("{} names, {} owners", names.len(), Rc::strong_count(&names.0));
}
