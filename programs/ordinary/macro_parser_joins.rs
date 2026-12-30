//! A parser from small functions, joined by macros.
use std::rc::Rc;

type Parsed<'a, T> = Option<(T, &'a str)>;

macro_rules! alt {
    ($input:expr; $($p:expr),+ $(,)?) => { None$(.or_else(|| $p($input)))+ };
}
macro_rules! seq {
    ($input:expr => $rest:ident; $($name:tt = $p:expr),+ ; $result:expr) => {{
        let $rest: &str = $input;
        $(let ($name, $rest) = $p($rest)?;)+
        Some(($result, $rest))
    }};
}
macro_rules! literal_parsers {
    ($($name:ident = $text:literal),* $(,)?) => {
        $(fn $name(s: &str) -> Parsed<'_, ()> { s.trim_start().strip_prefix($text).map(|r| ((), r)) })*
    };
}
literal_parsers! {
    open = "(", close = ")", lambda = "\\", dot = ".", equals = "=", let_ = "let ", in_ = "in ",
}

#[derive(Debug, Clone, PartialEq)]
enum Expr {
    Var(Rc<str>),
    Lam(Rc<str>, Rc<Expr>),
    App(Rc<Expr>, Rc<Expr>),
}
use Expr::*;

macro_rules! rc { ($($e:tt)+) => { Rc::new($($e)+) }; }
macro_rules! lam {
    ($x:ident . $($body:tt)+) => { Lam(stringify!($x).into(), rc!(lam!($($body)+))) };
    (($($f:tt)+) ($($a:tt)+)) => { App(rc!(lam!($($f)+)), rc!(lam!($($a)+))) };
    (($($f:tt)+)) => { lam!($($f)+) };
    ($x:ident $y:ident) => { App(rc!(lam!($x)), rc!(lam!($y))) };
    ($x:ident ($($a:tt)+)) => { App(rc!(lam!($x)), rc!(lam!($($a)+))) };
    ($x:ident) => { Var(stringify!($x).into()) };
}

fn name(s: &str) -> Parsed<'_, Rc<str>> {
    let s = s.trim_start();
    let end = s.find(|c: char| !c.is_alphanumeric()).unwrap_or(s.len());
    match &s[..end] {
        "" | "let" | "in" => None,
        n => Some((n.into(), &s[end..])),
    }
}
fn atom(s: &str) -> Parsed<'_, Expr> {
    alt!(s;
        |s| name(s).map(|(n, r)| (Var(n), r)),
        |s| seq!(s => rest; _ = open, e = expr, _ = close; e),
    )
}
fn expr(s: &str) -> Parsed<'_, Expr> {
    alt! { s;
        |s| seq!(s => rest; _ = let_, n = name, _ = equals, v = expr, _ = in_, b = expr; App(rc!(Lam(n, rc!(b))), rc!(v))),
        |s| seq!(s => rest; _ = lambda, n = name, _ = dot, b = expr; Lam(n, rc!(b))),
        application
    }
}
fn application(s: &str) -> Parsed<'_, Expr> {
    let (mut f, mut rest) = atom(s)?;
    while let Some((a, r)) = atom(rest) { (f, rest) = (App(rc!(f), rc!(a)), r); }
    Some((f, rest))
}

fn show(e: &Expr) -> String {
    match e {
        Var(x) => x.to_string(),
        Lam(x, b) => format!("\\{x}.{}", show(b)),
        App(f, a) => {
            let f = if matches!(**f, Lam(..)) { format!("({})", show(f)) } else { show(f) };
            let a = if matches!(a.as_ref(), Var(_)) { show(a) } else { format!("({})", show(a)) };
            format!("{f} {a}")
        }
    }
}
fn put(e: &Rc<Expr>, x: &str, v: &Rc<Expr>) -> Rc<Expr> {
    match &**e {
        Var(y) if **y == *x => Rc::clone(v),
        Lam(y, b) if **y != *x => rc!(Lam(y.clone(), put(b, x, v))),
        App(f, a) => rc!(App(put(f, x, v), put(a, x, v))),
        _ => e.clone(),
    }
}
fn step(e: &Rc<Expr>) -> Option<Rc<Expr>> {
    match &**e {
        App(f, a) => {
            if let Lam(x, b) = &**f { return Some(put(b, x, a)); }
            step(f).map(|f| rc!(App(f, a.clone()))).or_else(|| step(a).map(|a| rc!(App(f.clone(), a))))
        }
        Lam(x, b) => step(b).map(|b| rc!(Lam(x.clone(), b))),
        Var(_) => None,
    }
}

fn main() {
    for s in [r"\x. x y", r"(\x.\y.x) a b", r"let two = \f.\x.f (f x) in two two g z", "(a", r"let k = \a.\b.b in k (k k) c"] {
        let Some((e, rest)) = expr(s) else { println!("{s}: no"); continue };
        println!("{} | {rest:?}", show(&e));
        let mut e = rc!(e);
        let mut n = 0;
        while let Some(next) = step(&e) { e = next; n += 1; if n > 50 { break; } }
        println!("  = {} after {n}", show(&e));
    }
    let k = lam!(x . y . x);
    println!("{} {}", show(&k), show(&lam!((f . f (f a)) (x . x))));
    println!("{}", expr(r"\x.\y.x").unwrap().0 == k);
}
