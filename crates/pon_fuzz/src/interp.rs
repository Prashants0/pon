//! A direct interpreter for the tree. It predicts output, panics and running time,
//! so the generator can pick calls that finish and can place panics on purpose.
//! rustc stays the judge: any disagreement with it is reported as a tool bug.
//!
//! A shared reference is modelled as a copy: nothing can change the place while it is in use. One made
//! by `&mut` says which place it refers to.
use crate::ast::*;
use crate::library::{self, CHANGES, text};
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    I(Ty, i128),
    F(f64),
    F32(f32),
    B(bool),
    U,
    /// Fields in the order of the declaration.
    S(u32, Vec<Val>),
    /// Element type and elements; also what a slice refers to.
    A(Ty, Vec<Val>),
    C(char),
    /// Text that is borrowed or part of the program.
    T(String),
    Str(String),
    V(Ty, Vec<Val>),
    /// What `&mut` makes.
    R(View),
    /// Type, variant and parts of an enum, `Option` or `Result`.
    E(Ty, u32, Vec<Val>),
    Tu(Vec<Val>),
    /// Why `parse` failed, as `{:?}` and `{}` print it.
    Fail(u8, String, String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Flow {
    Break(Val),
    Continue,
    Return(Val),
    /// The program panics; the text is the reason.
    Panic(&'static str),
    Exit(i128),
    /// Ran too long.
    Fuel,
    /// Not a valid program (only seen while shrinking or editing).
    Bad(String),
}

pub struct Interp<'a> {
    p: &'a Prog,
    fns: HashMap<u32, &'a Func>,
    /// Position of each field in its struct.
    fields: Rc<HashMap<u32, (u32, usize)>>,
    pub out: Vec<u8>,
    pub fuel: u64,
    depth: u32,
    /// Result of the function that is running.
    ret: Ty,
    /// Addresses of the expressions that ran, when coverage is wanted.
    pub seen: Option<std::collections::HashSet<*const Expr>>,
}

/// The variables of all functions that are running.
#[derive(Default)]
struct Env {
    vars: Vec<(Var, Option<Val>)>,
    /// Where those of the innermost one start.
    base: usize,
}
impl Env {
    fn find(&self, v: Var) -> Option<usize> {
        self.vars[self.base..].iter().rposition(|x| x.0 == v).map(|i| self.base + i)
    }
    /// The place of a value that has no name.
    fn temporary(&mut self, v: Val) -> Place {
        self.vars.push((TEMP, Some(v)));
        (self.vars.len() - 1, vec![])
    }
}
pub type R = Result<Val, Flow>;
/// Index into the environment, then positions of fields and elements.
type Place = (usize, Vec<usize>);
/// What a borrow refers to: a place, or some elements or bytes of it.
pub type View = (Place, Option<(usize, usize)>);
/// Name of a value that has none: what `&mut f()` refers to.
const TEMP: Var = SELF - 1;

pub fn bad<T>(s: impl Into<String>) -> Result<T, Flow> {
    Err(Flow::Bad(s.into()))
}

/// How a whole program ended: output, exit code and the reason if it did not run to its end, or
/// why there is no answer.
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    Done(Vec<u8>, i32, &'static str),
    TooLong,
    Invalid(String),
}

pub const FUEL: u64 = 300_000;

pub fn run_main(p: &Prog, which: usize) -> End {
    run_block(p, &p.mains[which], FUEL)
}

pub fn run_block(p: &Prog, body: &Block, fuel: u64) -> End {
    Interp::new(p, fuel).finish(body)
}

/// The value of a constant expression, or `None` if it panics.
pub fn constant(p: &Prog, e: &Expr) -> Option<Val> {
    Interp::new(p, FUEL).eval(e, &mut Env::default()).ok()
}

/// How many of the expressions in `p.fns` run when `main` runs, and how many there are.
pub fn coverage(p: &mut Prog) -> (usize, usize) {
    let mut total = 0;
    for f in &mut p.fns {
        f.body.walk(&mut |_| total += 1);
    }
    let mut seen = std::collections::HashSet::new();
    for m in &p.mains {
        let mut it = Interp::new(p, FUEL);
        it.seen = Some(std::mem::take(&mut seen));
        it.finish(m);
        seen = it.seen.unwrap();
    }
    let mut outside = 0;
    let mut count = |e: &mut Expr| outside += seen.contains(&(e as *const Expr)) as usize;
    p.mains.iter_mut().for_each(|m| m.walk(&mut count));
    p.consts.iter_mut().for_each(|c| c.value.walk(&mut count));
    (seen.len() - outside, total)
}

impl<'a> Interp<'a> {
    fn new(p: &'a Prog, fuel: u64) -> Interp<'a> {
        let parts = p.structs.iter().flat_map(|s| s.variants.iter().map(|v| (v.id, &v.fields)).chain([(s.id, &s.fields)]));
        let fields = parts.flat_map(|(id, f)| f.iter().enumerate().map(move |(i, f)| (f.id, (id, i)))).collect::<HashMap<_, _>>().into();
        Interp { p, fns: p.fns.iter().map(|f| (f.id, f)).collect(), fields, out: vec![], fuel, depth: 0, ret: Ty::Unit, seen: None }
    }
    fn finish(&mut self, body: &'a Block) -> End {
        let end = self.block(body, &mut Env::default());
        let out = std::mem::take(&mut self.out);
        match end {
            Ok(Val::U) | Err(Flow::Return(Val::U)) => End::Done(out, 0, ""),
            Err(Flow::Panic(why)) => End::Done(out, 101, why),
            Err(Flow::Exit(n)) => End::Done(out, (n & 255) as i32, "exit"),
            Err(Flow::Fuel) => End::TooLong,
            other => End::Invalid(format!("{other:?}")),
        }
    }
    fn block(&mut self, b: &'a Block, env: &mut Env) -> R {
        let n = env.vars.len();
        let r = self.block_in(b, env);
        env.vars.truncate(n);
        r
    }
    fn block_in(&mut self, b: &'a Block, env: &mut Env) -> R {
        for s in &b.stmts {
            match s {
                Stmt::Let { v, init, ty, .. } => {
                    let val = match init {
                        Some(e) => {
                            let x = self.eval(e, env)?;
                            Some(self.fit(x, *ty, env)?)
                        }
                        None => None,
                    };
                    env.vars.push((*v, val));
                }
                Stmt::Split(p, e, other) => {
                    let to = self.whole(e, env)?;
                    let n = env.vars.len();
                    if !self.fits(p, &to, env)? {
                        // Some names may have been found before it came to light.
                        env.vars.truncate(n);
                        match other {
                            Some(o) => self.eval(o, env)?,
                            None => return bad("let does not fit"),
                        };
                        return bad("else comes to its end");
                    }
                }
                Stmt::Expr(e, _) => {
                    let n = env.vars.len();
                    self.eval(e, env)?;
                    env.vars.truncate(n);
                }
                _ => {}
            }
        }
        match &b.tail {
            Some(t) => self.eval(t, env),
            None => Ok(Val::U),
        }
    }
    /// Find a place, running the index expressions and bounds checks in it from left to right.
    fn place(&mut self, e: &'a Expr, env: &mut Env) -> Result<Place, Flow> {
        match e {
            Expr::Var(v) => match env.find(*v) {
                Some(i) => Ok((i, vec![])),
                None => bad(format!("name {}", var_name(*v))),
            },
            Expr::Deref(a) => Ok(self.view(a, env)?.0),
            Expr::Field(a, f) => {
                let mut p = self.view(a, env)?.0;
                p.1.push(self.field(f, at(env, &p)?)?);
                Ok(p)
            }
            Expr::Index(a, i) => {
                let (mut p, part) = self.view(a, env)?;
                let i = self.eval(i, env)?;
                p.1.push(element(at(env, &p)?, part, &i)?);
                Ok(p)
            }
            _ => bad("not a place"),
        }
    }
    fn field(&self, f: &u32, of: &Val) -> Result<usize, Flow> {
        if let (Some(i), Val::Tu(x)) = (nth(*f), of) {
            return if i < x.len() { Ok(i) } else { bad("part of a tuple") };
        }
        match (self.fields.get(f), of) {
            (Some((s, i)), Val::S(t, _)) if s == t => Ok(*i),
            _ => bad("field"),
        }
    }
    /// Find what an expression refers to, or where its value is. A value without a place gets one.
    fn view(&mut self, e: &'a Expr, env: &mut Env) -> Result<View, Flow> {
        let v = match e {
            Expr::Ref(_, a) => return self.view(a, env),
            Expr::Sub(a, x, y, closed) => {
                let (p, old) = self.view(a, env)?;
                let len = old.map_or_else(|| length(at(env, &p)?).ok_or(Flow::Bad("length".into())), |o| Ok(o.1 - o.0))?;
                let (lo, hi) = self.ends(x, y, *closed, env)?;
                let (lo, hi) = library::range(len, lo, hi)?;
                let from = old.map_or(0, |o| o.0);
                return Ok((p, Some((from + lo, from + hi))));
            }
            Expr::Deref(a) => return self.view(a, env),
            Expr::Var(_) | Expr::Field(..) | Expr::Index(..) => {
                let p = self.place(e, env)?;
                match at(env, &p)? {
                    Val::R(v) => v.clone(),
                    _ => (p, None),
                }
            }
            e => match self.eval(e, env)? {
                Val::R(v) => v,
                v => (env.temporary(v), None),
            },
        };
        Ok(v)
    }
    /// The place of something that is taken apart.
    fn whole(&mut self, e: &'a Expr, env: &mut Env) -> Result<Place, Flow> {
        match self.view(e, env)? {
            (p, None) => Ok(p),
            v => {
                let v = self.behind(Val::R(v), env)?;
                Ok(env.temporary(v))
            }
        }
    }
    /// Whether the value at a place has this form. If so its names are in `env`.
    fn fits(&mut self, pat: &'a Pat, to: &Place, env: &mut Env) -> Result<bool, Flow> {
        self.fuel = self.fuel.saturating_sub(1);
        if let Pat::Bind { v, mode, sub, .. } = pat {
            if let Some(p) = sub && !self.fits(p, to, env)? {
                return Ok(false);
            }
            let x = at(env, to)?;
            let x = if mode.writes() && !matches!(x, Val::R(_)) { Val::R((to.clone(), None)) } else { x.clone() };
            self.pay(&x);
            env.vars.push((*v, Some(x)));
            return Ok(true);
        }
        if let Val::R((p, None)) = at(env, to)? {
            let p = p.clone();
            return self.fits(pat, &p, env);
        }
        let same = |x: &Val, y: &Val| library::compare(x, y).map(|o| o.is_eq()).map_or(bad("pattern of another type"), Ok);
        match (pat, at(env, to)?) {
            (Pat::Wild, _) => Ok(true),
            (Pat::Ref(p), _) => self.fits(p, to, env),
            (Pat::Or(v), _) => {
                for p in v {
                    let n = env.vars.len();
                    if self.fits(p, to, env)? {
                        return Ok(true);
                    }
                    env.vars.truncate(n);
                }
                Ok(false)
            }
            (Pat::Tuple(v), Val::Tu(x)) if v.len() == x.len() => self.all_fit(&mut v.iter().enumerate(), to, env),
            (Pat::Parts(id, _), Val::E(t, k, _)) if id != k => {
                if self.p.choices(*t).iter().any(|c| c.0 == *id) { Ok(false) } else { bad("variant of another type") }
            }
            (Pat::Parts(id, parts), Val::E(_, k, _) | Val::S(k, _)) if id == k => {
                let fields = self.fields.clone();
                let find = |f: u32| if f == INNER { Some(0) } else { fields.get(&f).filter(|x| x.0 == *id).map(|x| x.1) };
                let Some(at) = parts.iter().map(|x| find(x.0)).collect::<Option<Vec<usize>>>() else { return bad("part of a pattern") };
                self.all_fit(&mut at.into_iter().zip(parts.iter().map(|x| &x.1)), to, env)
            }
            (Pat::Lit(e), v) => {
                let v = v.clone();
                same(&self.eval(e, env)?, &v)
            }
            (Pat::Const(c), v) => {
                let v = v.clone();
                let Some(c) = self.p.consts.iter().find(|x| x.id == *c) else { return bad("unknown constant") };
                same(&constant(self.p, &c.value).ok_or(Flow::Bad("constant".into()))?, &v)
            }
            (Pat::Range(x, y, closed), v) => {
                let v = v.clone();
                let mut side = |e: &'a Option<Box<Expr>>| e.as_ref().map(|e| self.eval(e, env)).transpose();
                let (x, y) = (side(x)?, side(y)?);
                let order = |x: &Val| library::compare(&v, x).map_or(bad("range of another type"), Ok);
                Ok(x.map_or(Ok(true), |x| Ok(order(&x)?.is_ge()))? && y.map_or(Ok(true), |y| Ok(if *closed { order(&y)?.is_le() } else { order(&y)?.is_lt() }))?)
            }
            _ => bad("pattern of another form"),
        }
    }
    fn all_fit(&mut self, parts: &mut dyn Iterator<Item = (usize, &'a Pat)>, to: &Place, env: &mut Env) -> Result<bool, Flow> {
        for (i, p) in parts {
            if !self.fits(p, &(to.0, [&to.1[..], &[i]].concat()), env)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
    /// The value behind a reference.
    fn behind(&self, v: Val, env: &Env) -> R {
        let Val::R((p, part)) = v else { return Ok(v) };
        let v = at(env, &p)?;
        if let Some((lo, hi)) = part { library::part(v, Some(lo), Some(hi)) } else { Ok(v.clone()) }
    }
    /// Turn a value into the type that is wanted, as Rust does with references.
    fn fit(&self, v: Val, ty: Ty, env: &Env) -> R {
        let Ty::R((t, mode)) = ty else { return if type_of(&v) == bare(ty) { Ok(v) } else { bad(format!("type {}", ty.name())) } };
        if mode.writes() {
            let Val::R((p, _)) = &v else { return bad("wanted &mut") };
            let of = at(env, p)?;
            let same = if *mode == Mode::Mut { type_of(of) == *t } else { library::list(of).is_some_and(|x| x.0 == *t) };
            return if same { Ok(v) } else { bad("type of reference") };
        }
        match (mode, self.behind(v, env)?) {
            (Mode::Slice, Val::A(e, x) | Val::V(e, x)) if e == *t => Ok(Val::A(e, x)),
            (Mode::Str, Val::T(s) | Val::Str(s)) => Ok(Val::T(s)),
            (Mode::Ref, v) if type_of(&v) == *t => Ok(v),
            _ => bad("type of reference"),
        }
    }
    /// The ends of a range between brackets.
    fn ends(&mut self, x: &'a Option<Box<Expr>>, y: &'a Option<Box<Expr>>, closed: bool, env: &mut Env) -> Result<(Option<usize>, Option<usize>), Flow> {
        let mut end = |e: &'a Option<Box<Expr>>| match e.as_ref().map(|e| self.eval(e, env)).transpose()? {
            None => Ok(None),
            Some(Val::I(Ty::Usize, n)) => Ok(Some(n as usize)),
            _ => bad("range"),
        };
        let (x, y) = (end(x)?, end(y)?);
        if closed && y == Some(usize::MAX) {
            return Err(Flow::Panic("range"));
        }
        Ok((x, y.map(|y| y + closed as usize)))
    }
    /// The value itself, whether borrowed or not.
    fn look(&mut self, e: &'a Expr, env: &mut Env) -> R {
        match e {
            Expr::Ref(_, a) | Expr::Deref(a) => self.look(a, env),
            Expr::Sub(a, x, y, closed) => {
                let v = self.look(a, env)?;
                let (lo, hi) = self.ends(x, y, *closed, env)?;
                library::part(&v, lo, hi)
            }
            e => {
                let v = self.eval(e, env)?;
                self.behind(v, env)
            }
        }
    }
    fn method(&mut self, name: &'static str, args: &'a [Expr], env: &mut Env) -> R {
        if let "first_mut" | "last_mut" | "get_mut" | "as_mut" = name {
            let (to, part) = self.view(&args[0], env)?;
            let i = args.get(1).map(|a| self.eval(a, env)).transpose()?;
            let v = at(env, &to)?;
            let (ty, n) = match v {
                Val::E(Ty::O(t), k, _) if name == "as_mut" => (**t, (*k == SOME).then_some(0)),
                Val::A(t, x) | Val::V(t, x) => {
                    let (lo, hi) = part.unwrap_or((0, x.len()));
                    let i = match (name, i) {
                        ("first_mut", None) => 0,
                        ("last_mut", None) => (hi - lo).wrapping_sub(1),
                        ("get_mut", Some(Val::I(Ty::Usize, i))) => i as usize,
                        _ => return bad(name),
                    };
                    (*t, (i < hi - lo).then(|| lo + i))
                }
                _ => return bad(name),
            };
            let view = |n| Val::R(((to.0, [&to.1[..], &[n]].concat()), None));
            return Ok(Val::E(option(ty), if n.is_some() { SOME } else { NONE }, n.into_iter().map(view).collect()));
        }
        // `s.replace(a, b)` makes a new text.
        if !CHANGES.contains(&name) && !(name == "replace" && args.len() == 2) {
            let v = self.look(&args[0], env)?;
            let rest = args[1..].iter().map(|a| self.look(a, env)).collect::<Result<Vec<_>, _>>()?;
            let r = library::ask(name, &v, &rest)?;
            self.pay(&r);
            return Ok(r);
        }
        let (to, part) = self.view(&args[0], env)?;
        let mut rest = vec![];
        for a in &args[1..] {
            if name == "append" {
                let (from, _) = self.view(a, env)?;
                let Val::V(t, _) = at(env, &from)? else { return bad("append") };
                let empty = Val::V(*t, vec![]);
                rest.push(std::mem::replace(at_mut(env, &from)?, empty));
            } else {
                rest.push(self.look(a, env)?);
            }
        }
        rest.iter().for_each(|v| self.pay(v));
        library::change(name, at_mut(env, &to)?, part, rest)
    }
    /// The text of `println!` and the like. Everything runs before anything is put together, and
    /// `{name}` is read last.
    fn message(&mut self, parts: &'a [Part], env: &mut Env) -> Result<String, Flow> {
        let mut args = vec![];
        for p in parts {
            if let Part::Arg(a, _) = p {
                args.push(self.look(a, env)?);
            }
        }
        let mut args = args.into_iter();
        let mut out = String::new();
        for p in parts {
            let (v, f) = match p {
                Part::Text(t) => {
                    out.push_str(t);
                    continue;
                }
                Part::Name(v, f) => {
                    let v = env.find(*v).and_then(|i| env.vars[i].1.clone());
                    (v.map(|v| self.behind(v, env)).transpose()?, f)
                }
                Part::Arg(_, f) => (args.next(), f),
            };
            if !v.is_some_and(|v| library::show(self.p, &v, *f, &mut out)) {
                return bad("print");
            }
        }
        self.fuel = self.fuel.saturating_sub(20 + out.len() as u64 / 8);
        Ok(out)
    }
    /// Read without copying more than what is asked for.
    fn read(&mut self, e: &'a Expr, env: &mut Env) -> R {
        let p = self.place(e, env)?;
        let v = at(env, &p)?.clone();
        self.pay(&v);
        Ok(v)
    }
    /// Copying large values takes time.
    fn pay(&mut self, v: &Val) {
        match v {
            Val::S(_, x) | Val::A(_, x) | Val::V(_, x) | Val::E(.., x) | Val::Tu(x) => {
                self.fuel = self.fuel.saturating_sub(x.len() as u64);
                x.iter().for_each(|v| self.pay(v));
            }
            Val::T(s) | Val::Str(s) => self.fuel = self.fuel.saturating_sub(s.len() as u64 / 8),
            _ => {}
        }
    }
    fn cond(&mut self, e: &'a Expr, env: &mut Env) -> Result<bool, Flow> {
        match self.eval(e, env)? {
            Val::B(b) => Ok(b),
            _ => bad("condition"),
        }
    }
    /// Run the body of a loop once; a value means `break`.
    fn round(&mut self, b: &'a Block, env: &mut Env) -> Result<Option<Val>, Flow> {
        if self.fuel == 0 {
            return Err(Flow::Fuel);
        }
        self.fuel -= 1;
        match self.block(b, env) {
            Ok(_) | Err(Flow::Continue) => Ok(None),
            Err(Flow::Break(v)) => Ok(Some(v)),
            Err(o) => Err(o),
        }
    }
    fn call(&mut self, id: u32, args: &'a [Expr], env: &mut Env) -> R {
        let Some(&f) = self.fns.get(&id) else { return bad("unknown function") };
        if args.len() != f.params.len() {
            return bad("argument count");
        }
        let mut frame = Vec::with_capacity(8);
        for (a, p) in args.iter().zip(&f.params) {
            if p.mode == Mode::Val && matches!(a, Expr::Ref(..)) {
                return bad("reference");
            }
            let v = self.eval(a, env)?;
            let v = self.fit(v, refer(p.ty, p.mode), env)?;
            self.pay(&v);
            frame.push((p.v, Some(v)));
        }
        if self.depth > 2000 {
            return Err(Flow::Fuel);
        }
        self.depth += 1;
        let (start, base) = (env.vars.len(), env.base);
        env.vars.extend(frame);
        env.base = start;
        let ret = std::mem::replace(&mut self.ret, f.ret);
        let r = self.block(&f.body, env);
        self.ret = ret;
        self.depth -= 1;
        env.base = base;
        let v = match r {
            Err(Flow::Return(v)) => v,
            Err(Flow::Break(_) | Flow::Continue) => return bad("break outside loop"),
            r => r?,
        };
        let v = self.fit(v, f.ret, env)?;
        env.vars.truncate(start);
        Ok(v)
    }
    fn eval(&mut self, e: &'a Expr, env: &mut Env) -> R {
        if self.fuel == 0 {
            return Err(Flow::Fuel);
        }
        self.fuel -= 1;
        if let Some(s) = &mut self.seen {
            s.insert(e);
        }
        Ok(match e {
            Expr::Lit { v, ty: Ty::F64, .. } => Val::F(f64::from_bits(*v as u64)),
            Expr::Lit { v, ty: Ty::F32, .. } => Val::F32(f32::from_bits(*v as u32)),
            Expr::Lit { v, ty, .. } => Val::I(*ty, *v as i128),
            Expr::Bool(b) => Val::B(*b),
            Expr::Unit => Val::U,
            Expr::Char(c, _) => Val::C(*c),
            Expr::Text(t, _) => Val::T(t.clone()),
            Expr::Const(c) => {
                let p = self.p;
                let Some(c) = p.consts.iter().find(|x| x.id == *c) else { return bad("unknown constant") };
                let v = self.eval(&c.value, &mut Env::default())?;
                if type_of(&v) != c.ty {
                    return bad("constant type");
                }
                v
            }
            Expr::Known(t, k) => known(*t, *k)?,
            Expr::Var(_) | Expr::Deref(_) | Expr::Field(..) | Expr::Index(..) => self.read(e, env)?,
            Expr::Ref(true, a) => Val::R(self.view(a, env)?),
            Expr::Ref(false, a) => self.look(a, env)?,
            Expr::Sub(..) => return bad("slice without &"),
            Expr::Len(a) => {
                let (p, part) = self.view(a, env)?;
                let Some(n) = part.map(|x| x.1 - x.0).or(length(at(env, &p)?)) else { return bad("length") };
                Val::I(Ty::Usize, n as i128)
            }
            Expr::Clone(a) => {
                let v = self.look(a, env)?;
                if !self.p.clone_(type_of(&v)) {
                    return bad("clone");
                }
                v
            }
            Expr::VecOf { ty, items, .. } => {
                let mut v = vec![];
                for a in items {
                    v.push(self.eval(a, env)?);
                }
                if v.iter().any(|x| type_of(x) != *ty) {
                    return bad("element type");
                }
                Val::V(*ty, v)
            }
            Expr::VecRep(t, a, n) => {
                let x = self.eval(a, env)?;
                let Val::I(Ty::Usize, n) = self.eval(n, env)? else { return bad("vec![_; n]") };
                if type_of(&x) != *t || !self.p.clone_(*t) {
                    return bad("element type");
                }
                if n > 10_000 {
                    return Err(Flow::Fuel);
                }
                let v = Val::V(*t, vec![x; n as usize]);
                self.pay(&v);
                v
            }
            Expr::Make(name, args) => {
                let v = args.iter().map(|a| self.look(a, env)).collect::<Result<Vec<_>, _>>()?;
                match (*name, v.first()) {
                    ("new", None) | ("with_capacity", Some(Val::I(Ty::Usize, _))) => Val::Str(String::new()),
                    ("from", Some(v)) if text(v).is_some() => Val::Str(text(v).unwrap().into()),
                    _ => return bad("String::"),
                }
            }
            Expr::Format(parts) => Val::Str(self.message(parts, env)?),
            Expr::Meth(name, args) => self.method(name, args, env)?,
            Expr::New(s, fields) => {
                let p = self.p;
                let Some(s) = p.get(*s) else { return bad("unknown struct") };
                let mut v: Vec<Option<Val>> = vec![None; s.fields.len()];
                for (f, a) in fields {
                    let x = self.eval(a, env)?;
                    match s.fields.iter().position(|y| y.id == *f) {
                        Some(i) if v[i].is_none() && s.fields[i].ty == type_of(&x) => v[i] = Some(x),
                        _ => return bad("field"),
                    }
                }
                match v.into_iter().collect() {
                    Some(v) => Val::S(s.id, v),
                    None => return bad("missing field"),
                }
            }
            Expr::Arr(t, items) => {
                let mut v = vec![];
                for a in items {
                    let x = self.eval(a, env)?;
                    if type_of(&x) != *t {
                        return bad("element type");
                    }
                    v.push(x);
                }
                Val::A(*t, v)
            }
            Expr::Repeat(t, a, n) => {
                let x = self.eval(a, env)?;
                if type_of(&x) != *t || !self.p.copy(*t) {
                    return bad("element type");
                }
                Val::A(*t, vec![x; *n])
            }
            Expr::Neg(a) => {
                // `-2147483648` is one constant, not an overflow.
                if let Expr::Lit { v, ty, .. } = &**a
                    && !ty.is_float()
                {
                    return Ok(Val::I(*ty, 0u128.wrapping_sub(*v) as i128));
                }
                match self.eval(a, env)? {
                    Val::I(t, x) if x == t.min() => return Err(Flow::Panic("negate")),
                    Val::I(t, x) => Val::I(t, -x),
                    Val::F(x) => Val::F(-x),
                    Val::F32(x) => Val::F32(-x),
                    _ => return bad("neg"),
                }
            }
            Expr::Not(a) => match self.eval(a, env)? {
                Val::I(t, x) => Val::I(t, t.wrap(!x)),
                Val::B(b) => Val::B(!b),
                _ => return bad("not"),
            },
            Expr::Bin(op @ (Op::AndAnd | Op::OrOr), a, b) => {
                let l = self.cond(a, env)?;
                if l == (*op == Op::OrOr) { Val::B(l) } else { Val::B(self.cond(b, env)?) }
            }
            Expr::Bin(op, a, b) => {
                let l = self.look(a, env)?;
                let r = self.look(b, env)?;
                if let (Op::Add, Val::Str(l)) = (op, &l) {
                    let Some(r) = text(&r) else { return bad("add to a String") };
                    let v = Val::Str(format!("{l}{r}"));
                    self.pay(&v);
                    return Ok(v);
                }
                if type_of(&l).big() && !self.p.eq(type_of(&l)) {
                    return bad("no PartialEq");
                }
                binary(*op, l, r)?
            }
            Expr::Wrap(op, a, b) => {
                let l = self.eval(a, env)?;
                let r = self.eval(b, env)?;
                match (l, r) {
                    (Val::I(t, x), Val::I(u, y)) if t == u => Val::I(
                        t,
                        t.wrap(match op {
                            Op::Add => x.wrapping_add(y),
                            Op::Sub => x.wrapping_sub(y),
                            // Low bits only: the full product of two u64 needs all 128 bits.
                            _ => x.wrapping_mul(y),
                        }),
                    ),
                    _ => return bad("wrapping"),
                }
            }
            Expr::Math(m, a, b) => {
                let x = self.eval(a, env)?;
                let y = match b {
                    Some(b) => self.eval(b, env)?,
                    None => Val::U,
                };
                math(*m, x, y)?
            }
            Expr::Cast(a, t) => match self.eval(a, env)? {
                Val::I(_, x) if t.is_int() => Val::I(*t, t.wrap(x)),
                Val::I(from, x) if *t == Ty::F64 => Val::F(if from == Ty::U128 { (x as u128) as f64 } else { x as f64 }),
                Val::I(from, x) if *t == Ty::F32 => Val::F32(if from == Ty::U128 { (x as u128) as f32 } else { x as f32 }),
                // Rounds toward zero, NaN becomes 0, and i128 is wide enough to saturate later.
                Val::F(x) if *t == Ty::U128 => Val::I(Ty::U128, (x as u128) as i128),
                Val::F(x) if t.is_int() => Val::I(*t, (x as i128).clamp(t.min(), t.max())),
                Val::F(x) if *t == Ty::F32 => Val::F32(x as f32),
                Val::F32(x) if *t == Ty::U128 => Val::I(Ty::U128, (x as u128) as i128),
                Val::F32(x) if t.is_int() => Val::I(*t, (x as i128).clamp(t.min(), t.max())),
                Val::F32(x) if *t == Ty::F64 => Val::F(x as f64),
                Val::B(b) if t.is_int() => Val::I(*t, b as i128),
                Val::C(c) if t.is_int() => Val::I(*t, t.wrap(c as i128)),
                Val::I(Ty::U8, x) if *t == Ty::Char => Val::C(x as u8 as char),
                Val::E(Ty::S(s), id, _) if t.is_int() => {
                    let Some((s, i)) = self.p.get(s).filter(|s| s.variants.iter().all(|v| v.fields.is_empty())).and_then(|s| Some((s, s.variants.iter().position(|v| v.id == id)?))) else { return bad("enum as number") };
                    Val::I(*t, t.wrap(s.number(i) as i128))
                }
                v if type_of(&v) == *t && !t.big() => v,
                _ => return bad("cast"),
            },
            Expr::Call(id, args) => self.call(*id, args, env)?,
            Expr::Block(b) => self.block(b, env)?,
            Expr::If(c, t, e) => {
                let n = env.vars.len();
                let yes = self.cond(c, env)?;
                if yes {
                    let v = self.block(t, env)?;
                    env.vars.truncate(n);
                    return Ok(v);
                }
                env.vars.truncate(n);
                if let Some(e) = e {
                    self.eval(e, env)?
                } else {
                    Val::U
                }
            }
            Expr::Variant { ty, id, parts, .. } => {
                let p = self.p;
                let all = p.choices(*ty);
                let Some((_, want)) = all.iter().find(|c| c.0 == *id) else { return bad("unknown variant") };
                let mut v: Vec<Option<Val>> = vec![None; want.len()];
                for (f, a) in parts {
                    let x = self.eval(a, env)?;
                    match want.iter().position(|w| w.0 == *f) {
                        Some(i) if v[i].is_none() => v[i] = Some(self.fit(x, want[i].1, env)?),
                        _ => return bad("part of a variant"),
                    }
                }
                match v.into_iter().collect() {
                    Some(v) => Val::E(bare(*ty), *id, v),
                    None => return bad("missing part"),
                }
            }
            Expr::Tuple(all) => Val::Tu(all.iter().map(|a| self.eval(a, env)).collect::<Result<_, _>>()?),
            Expr::Match(a, arms) => {
                let n = env.vars.len();
                let to = self.whole(a, env)?;
                let start = env.vars.len();
                for x in arms {
                    if self.fits(&x.pat, &to, env)? && x.guard.as_ref().map_or(Ok(true), |g| self.cond(g, env))? {
                        let v = self.eval(&x.body, env)?;
                        env.vars.truncate(n);
                        return Ok(v);
                    }
                    env.vars.truncate(start);
                }
                return bad("no arm fits");
            }
            Expr::Let(p, a) => {
                let to = self.whole(a, env)?;
                Val::B(self.fits(p, &to, env)?)
            }
            Expr::Matches(a, p, g) => {
                let n = env.vars.len();
                let to = self.whole(a, env)?;
                let yes = self.fits(p, &to, env)? && g.as_ref().map_or(Ok(true), |g| self.cond(g, env))?;
                env.vars.truncate(n);
                Val::B(yes)
            }
            Expr::Try(a) => match (self.eval(a, env)?, self.ret) {
                (Val::E(_, SOME | OK, mut x), Ty::O(_) | Ty::Re(_)) => x.remove(0),
                (Val::E(Ty::O(_), ..), Ty::O(_)) => return Err(Flow::Return(Val::E(self.ret, NONE, vec![]))),
                (Val::E(Ty::Re(_), _, x), Ty::Re(_)) => return Err(Flow::Return(Val::E(self.ret, ERR, x))),
                _ => return bad("?"),
            },
            Expr::Loop(b) => loop {
                if let Some(v) = self.round(b, env)? {
                    break v;
                }
            },
            Expr::While(c, b) => {
                let n = env.vars.len();
                while self.cond(c, env)? {
                    let end = self.round(b, env)?.is_some();
                    env.vars.truncate(n);
                    if end {
                        break;
                    }
                }
                env.vars.truncate(n);
                Val::U
            }
            Expr::For(v, i, b) => {
                let start = env.vars.len();
                self.each(*v, i, b, env)?;
                env.vars.truncate(start);
                Val::U
            }
            Expr::Break(v) => {
                let v = match v {
                    Some(e) => self.eval(e, env)?,
                    None => Val::U,
                };
                return Err(Flow::Break(v));
            }
            Expr::Continue => return Err(Flow::Continue),
            Expr::Return(v) => {
                let v = match v {
                    Some(e) => self.eval(e, env)?,
                    None => Val::U,
                };
                return Err(Flow::Return(v));
            }
            Expr::Assign(p, a) => {
                // The value comes first, then the place.
                let x = self.eval(a, env)?;
                let p = self.place(p, env)?;
                {
                    set(&p, x, env)?;
                    Val::U
                }
            }
            Expr::OpAssign(op, p, a) => {
                // For built-in types the right side runs before the left is read.
                let r = self.eval(a, env)?;
                let p = self.place(p, env)?;
                let x = binary(*op, at(env, &p)?.clone(), r)?;
                {
                    set(&p, x, env)?;
                    Val::U
                }
            }
            Expr::Print(to, parts) => {
                let text = self.message(parts, env)?;
                if !to.err {
                    self.out.extend_from_slice(text.as_bytes());
                    self.out.extend(to.line.then_some(b'\n'));
                }
                Val::U
            }
            Expr::Assert(c, m) => {
                if !self.cond(c, env)? {
                    self.message(m, env)?;
                    return Err(Flow::Panic("assert"));
                }
                Val::U
            }
            Expr::AssertCmp(eq, a, b, m) => {
                let l = self.look(a, env)?;
                let r = self.look(b, env)?;
                let t = type_of(&l);
                if !self.p.eq(t) || !self.p.debug(t) || !self.p.debug(type_of(&r)) {
                    return bad("assert types");
                }
                if binary(Op::Eq, l, r)? != Val::B(*eq) {
                    self.message(m, env)?;
                    return Err(Flow::Panic("assert"));
                }
                Val::U
            }
            Expr::Panic(m) => {
                self.message(m, env)?;
                return Err(Flow::Panic("panic!"));
            }
            Expr::Exit(a) => match self.eval(a, env)? {
                Val::I(Ty::I32, n) => return Err(Flow::Exit(n)),
                _ => return bad("exit code"),
            },
        })
    }
    /// A `for` loop. What it leaves in `env` is for the caller to remove.
    fn each(&mut self, v: Var, i: &'a Iter, b: &'a Block, env: &mut Env) -> Result<(), Flow> {
        // The value for the first name of a pair, and for the second.
        let items: Box<dyn Iterator<Item = (Option<Val>, Val)>> = match i {
            Iter::Range(r) => {
                let (Val::I(t, x), Val::I(u, y)) = (self.eval(&r.from, env)?, self.eval(&r.to, env)?) else { return bad("range") };
                let step = match r.step.as_ref().map(|s| self.eval(s, env)).transpose()? {
                    None => 1,
                    Some(Val::I(Ty::Usize, 0)) => return Err(Flow::Panic("step")),
                    Some(Val::I(Ty::Usize, n)) => n as usize,
                    _ => return bad("step"),
                };
                if t != u {
                    return bad("range");
                }
                let item = move |x: i128| (None, Val::I(t, x));
                if t == Ty::U128 {
                    let (a, b) = (x as u128, y as u128);
                    let item_u = move |v: u128| (None, Val::I(t, v as i128));
                    if r.closed {
                        if r.rev { Box::new((a..=b).rev().step_by(step).map(item_u)) } else { Box::new((a..=b).step_by(step).map(item_u)) }
                    } else if r.rev {
                        Box::new((a..b).rev().step_by(step).map(item_u))
                    } else {
                        Box::new((a..b).step_by(step).map(item_u))
                    }
                } else if r.closed {
                    if r.rev { Box::new((x..=y).rev().step_by(step).map(item)) } else { Box::new((x..=y).step_by(step).map(item)) }
                } else if r.rev {
                    Box::new((x..y).rev().step_by(step).map(item))
                } else {
                    Box::new((x..y).step_by(step).map(item))
                }
            }
            Iter::Each(x) => match self.eval(x, env)? {
                Val::A(t, v) if self.p.copy(t) => Box::new(v.into_iter().map(|v| (None, v))),
                Val::V(_, v) => Box::new(v.into_iter().map(|v| (None, v))),
                _ => return bad("loop over"),
            },
            Iter::Refs(how, x, n) => {
                let n = *n;
                let count = move |i: usize| n.map(|_| Val::I(Ty::Usize, i as i128));
                if how % 2 == 0 {
                    let v = self.look(x, env)?;
                    let (Val::A(_, v) | Val::V(_, v)) = v else { return bad("loop over") };
                    Box::new(v.into_iter().enumerate().map(move |(i, v)| (count(i), v)))
                } else {
                    let ((root, way), part) = self.view(x, env)?;
                    let Some((_, all)) = library::list(at(env, &(root, way.clone()))?) else { return bad("loop over") };
                    let (lo, hi) = part.unwrap_or((0, all.len()));
                    for i in lo..hi {
                        let x = Val::R(((root, [&way[..], &[i]].concat()), None));
                        if self.turn(v, n, (count(i - lo), x), b, env)? {
                            break;
                        }
                    }
                    return Ok(());
                }
            }
            Iter::Text(name, args, n) => {
                let s = self.look(&args[0], env)?;
                let by = args.get(1).map(|a| self.look(a, env)).transpose()?;
                let Some(s) = text(&s) else { return bad("loop over text") };
                let cut = |s: &str| (None, Val::T(s.into()));
                let all: Vec<_> = match (*name, &by) {
                    ("chars", None) => s.chars().map(|c| (None, Val::C(c))).collect(),
                    ("bytes", None) => s.bytes().map(|c| (None, Val::I(Ty::U8, c as i128))).collect(),
                    ("char_indices", None) if n.is_some() => s.char_indices().map(|(i, c)| (Some(Val::I(Ty::Usize, i as i128)), Val::C(c))).collect(),
                    ("split_whitespace", None) => s.split_whitespace().map(cut).collect(),
                    ("lines", None) => s.lines().map(cut).collect(),
                    ("split", Some(Val::C(c))) => s.split(*c).map(cut).collect(),
                    ("split", Some(by)) if text(by).is_some() => s.split(text(by).unwrap()).map(cut).collect(),
                    _ => return bad("loop over text"),
                };
                Box::new(all.into_iter())
            }
        };
        let first = match i {
            Iter::Refs(_, _, n) | Iter::Text(_, _, n) => *n,
            _ => None,
        };
        for x in items {
            self.pay(&x.1);
            if self.turn(v, first, x, b, env)? {
                break;
            }
        }
        Ok(())
    }
    /// Run the body for one element; true means `break`.
    fn turn(&mut self, v: Var, first: Option<Var>, x: (Option<Val>, Val), b: &'a Block, env: &mut Env) -> Result<bool, Flow> {
        let n = env.vars.len();
        env.vars.extend(first.map(|name| (name, x.0)));
        env.vars.push((v, Some(x.1)));
        let r = self.round(b, env);
        env.vars.truncate(n);
        Ok(r?.is_some())
    }
}

fn at_mut<'e>(env: &'e mut Env, p: &Place) -> Result<&'e mut Val, Flow> {
    let Some(mut v) = env.vars.get_mut(p.0).and_then(|v| v.1.as_mut()) else { return bad("no value") };
    for &i in &p.1 {
        let part = match v {
            Val::S(_, x) | Val::A(_, x) | Val::V(_, x) | Val::E(.., x) | Val::Tu(x) => x.get_mut(i),
            _ => None,
        };
        v = part.map_or(bad("part"), Ok)?;
    }
    Ok(v)
}

fn set(p: &Place, x: Val, env: &mut Env) -> Result<(), Flow> {
    if p.1.is_empty() {
        // It may have had none.
        env.vars[p.0].1 = Some(x);
    } else {
        *at_mut(env, p)? = x;
    }
    Ok(())
}
/// The value at a place.
fn at<'e>(env: &'e Env, p: &Place) -> Result<&'e Val, Flow> {
    let Some(mut v) = env.vars.get(p.0).and_then(|v| v.1.as_ref()) else { return bad("no value") };
    for &i in &p.1 {
        // An edit may have made a program that changes a list while something refers into it.
        let part = match v {
            Val::S(_, x) | Val::A(_, x) | Val::V(_, x) | Val::E(.., x) | Val::Tu(x) => x.get(i),
            _ => None,
        };
        v = part.map_or(bad("part"), Ok)?;
    }
    Ok(v)
}

/// Check an index. `part` is what a slice covers.
fn element(of: &Val, part: Option<(usize, usize)>, i: &Val) -> Result<usize, Flow> {
    let (Val::A(_, x) | Val::V(_, x), Val::I(Ty::Usize, i)) = (of, i) else { return bad("index") };
    let (lo, hi) = part.unwrap_or((0, x.len()));
    if *i as usize >= hi - lo { Err(Flow::Panic("index")) } else { Ok(lo + *i as usize) }
}

fn length(v: &Val) -> Option<usize> {
    match v {
        Val::A(_, x) | Val::V(_, x) => Some(x.len()),
        Val::T(s) | Val::Str(s) => Some(s.len()),
        _ => None,
    }
}

/// The type without the references in it: a shared one is modelled as a copy.
fn bare(t: Ty) -> Ty {
    t.map(&|t| match t {
        Ty::R((t, _)) => *t,
        t => t,
    })
}
pub fn type_of(v: &Val) -> Ty {
    match v {
        Val::I(t, _) => *t,
        Val::F(_) => Ty::F64,
        Val::F32(_) => Ty::F32,
        Val::B(_) => Ty::Bool,
        Val::U => Ty::Unit,
        Val::S(s, _) => Ty::S(*s),
        Val::A(t, v) => arr(*t, v.len()),
        Val::C(_) => Ty::Char,
        Val::T(_) => Ty::Text,
        Val::Str(_) => Ty::Str,
        Val::V(t, _) => vec_of(*t),
        Val::E(t, ..) => *t,
        Val::Tu(x) => tuple(x.iter().map(type_of).collect()),
        Val::Fail(k, ..) => Ty::Fail(*k),
        // Whoever cares asks `Interp::fit`.
        Val::R(_) => refer(Ty::Unit, Mode::Mut),
    }
}

fn known(t: Ty, k: u8) -> R {
    use std::f64::consts::{E, PI};
    if t == Ty::U128 {
        return Ok(Val::I(t, if k == 0 { u128::MAX as i128 } else { 0 }));
    }
    if t.is_int() {
        return Ok(Val::I(t, if k == 0 { t.max() } else { t.min() }));
    }
    if t == Ty::F32 {
        use std::f32::consts::{E as E32, PI as PI32};
        return match [f32::MAX, f32::MIN, f32::INFINITY, f32::NEG_INFINITY, f32::NAN, f32::EPSILON, PI32, E32].get(k as usize) {
            Some(v) => Ok(Val::F32(*v)),
            _ => bad("constant"),
        };
    }
    match [f64::MAX, f64::MIN, f64::INFINITY, f64::NEG_INFINITY, f64::NAN, f64::EPSILON, PI, E].get(k as usize) {
        Some(v) if t == Ty::F64 => Ok(Val::F(*v)),
        _ => bad("constant"),
    }
}

fn math(m: u8, x: Val, y: Val) -> R {
    if let (Val::F32(x), Val::U, false) = (&x, &y, m >= 13) {
        return Ok(Val::F32(match MATH[m as usize] {
            "sqrt" => x.sqrt(),
            "abs" => x.abs(),
            "floor" => x.floor(),
            "ceil" => x.ceil(),
            "trunc" => x.trunc(),
            "round" => x.round(),
            "sin" => x.sin(),
            "cos" => x.cos(),
            "tan" => x.tan(),
            "exp" => x.exp(),
            "ln" => x.ln(),
            "log2" => x.log2(),
            _ => x.log10(),
        }));
    }
    if let (Val::F32(x), Val::F32(y), true) = (&x, &y, m >= 13) {
        return Ok(Val::F32(if MATH[m as usize] == "powf" { x.powf(*y) } else { x.atan2(*y) }));
    }
    let (x, y) = match (x, y, m >= 13) {
        (Val::F(x), Val::U, false) => (x, 0.0),
        (Val::F(x), Val::F(y), true) => (x, y),
        _ => return bad("f64 method"),
    };
    Ok(Val::F(match MATH[m as usize] {
        "sqrt" => x.sqrt(),
        "abs" => x.abs(),
        "floor" => x.floor(),
        "ceil" => x.ceil(),
        "trunc" => x.trunc(),
        "round" => x.round(),
        "sin" => x.sin(),
        "cos" => x.cos(),
        "tan" => x.tan(),
        "exp" => x.exp(),
        "ln" => x.ln(),
        "log2" => x.log2(),
        "log10" => x.log10(),
        "powf" => x.powf(y),
        _ => x.atan2(y),
    }))
}

fn binary(op: Op, l: Val, r: Val) -> R {
    use Op::*;
    let cmp = |o: std::cmp::Ordering| match op {
        Eq => Some(o.is_eq()),
        Ne => Some(o.is_ne()),
        Lt => Some(o.is_lt()),
        Le => Some(o.is_le()),
        Gt => Some(o.is_gt()),
        Ge => Some(o.is_ge()),
        _ => None,
    };
    match (l, r) {
        (Val::I(t, x), Val::I(u, y)) => {
            if let Shl | Shr = op {
                let bad_sh = if u == Ty::U128 { (y as u128) >= t.bits() as u128 } else { y < 0 || y >= t.bits() as i128 };
                if bad_sh {
                    return Err(Flow::Panic("shift"));
                }
                let s = y as u32;
                let res = if t == Ty::U128 {
                    if op == Shl { ((x as u128) << s) as i128 } else { ((x as u128) >> s) as i128 }
                } else if op == Shl {
                    t.wrap(x.wrapping_shl(s))
                } else {
                    x >> s
                };
                return Ok(Val::I(t, res));
            }
            if t != u {
                return bad("operand types");
            }
            if t == Ty::U128 {
                let (a, b) = (x as u128, y as u128);
                if let Some(c) = cmp(a.cmp(&b)) {
                    return Ok(Val::B(c));
                }
                let v = match op {
                    Add => a.checked_add(b).ok_or(Flow::Panic("overflow"))?,
                    Sub => a.checked_sub(b).ok_or(Flow::Panic("overflow"))?,
                    Mul => a.checked_mul(b).ok_or(Flow::Panic("overflow"))?,
                    Div | Rem if b == 0 => return Err(Flow::Panic("divide by zero")),
                    Div => a / b,
                    Rem => a % b,
                    And => a & b,
                    Or => a | b,
                    Xor => a ^ b,
                    _ => return bad("operator"),
                };
                return Ok(Val::I(t, v as i128));
            }
            if let Some(b) = cmp(x.cmp(&y)) {
                return Ok(Val::B(b));
            }
            let v = match op {
                Add => x.checked_add(y).ok_or(Flow::Panic("overflow"))?,
                Sub => x.checked_sub(y).ok_or(Flow::Panic("overflow"))?,
                Mul => x.checked_mul(y).ok_or(Flow::Panic("overflow"))?,
                Div | Rem if y == 0 => return Err(Flow::Panic("divide by zero")),
                Div | Rem if x == t.min() && y == -1 && t.signed() => return Err(Flow::Panic("divide overflow")),
                Div => x / y,
                Rem => x % y,
                And => x & y,
                Or => x | y,
                Xor => x ^ y,
                _ => return bad("operator"),
            };
            if v < t.min() || v > t.max() {
                return Err(Flow::Panic("overflow"));
            }
            Ok(Val::I(t, v))
        }
        (Val::F(x), Val::F(y)) => Ok(match op {
            Add => Val::F(x + y),
            Sub => Val::F(x - y),
            Mul => Val::F(x * y),
            Div => Val::F(x / y),
            Rem => Val::F(x % y),
            Eq => Val::B(x == y),
            Ne => Val::B(x != y),
            Lt => Val::B(x < y),
            Le => Val::B(x <= y),
            Gt => Val::B(x > y),
            Ge => Val::B(x >= y),
            _ => return bad("operator"),
        }),
        (Val::F32(x), Val::F32(y)) => Ok(match op {
            Add => Val::F32(x + y),
            Sub => Val::F32(x - y),
            Mul => Val::F32(x * y),
            Div => Val::F32(x / y),
            Rem => Val::F32(x % y),
            Eq => Val::B(x == y),
            Ne => Val::B(x != y),
            Lt => Val::B(x < y),
            Le => Val::B(x <= y),
            Gt => Val::B(x > y),
            Ge => Val::B(x >= y),
            _ => return bad("operator"),
        }),
        (Val::B(x), Val::B(y)) => {
            if let Some(b) = cmp(x.cmp(&y)) {
                return Ok(Val::B(b));
            }
            Ok(Val::B(match op {
                And => x & y,
                Or => x | y,
                Xor => x ^ y,
                _ => return bad("operator"),
            }))
        }
        (l, r) if library::compare(&l, &r).is_some() => cmp(library::compare(&l, &r).unwrap()).map_or(bad("operator"), |b| Ok(Val::B(b))),
        (l, r) => {
            let same = match (library::list(&l), library::list(&r)) {
                (Some((t, x)), Some((u, y))) if t == u => x == y,
                _ if type_of(&l) == type_of(&r) => l == r,
                _ => return bad("operand types"),
            };
            match op {
                Eq => Ok(Val::B(same)),
                Ne => Ok(Val::B(!same)),
                _ => bad("operator"),
            }
        }
    }
}
