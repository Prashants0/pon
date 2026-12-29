use std::collections::HashMap;
use std::rc::Rc;

#[derive(Debug, Clone)]
enum Expr {
    Int(i64),
    Bool(bool),
    Var(String),
    BinOp(&'static str, Box<Expr>, Box<Expr>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    Let(String, Box<Expr>, Box<Expr>),
    Fn(String, Box<Expr>),
    Call(Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone)]
enum Val {
    Int(i64),
    Bool(bool),
    Closure {
        param: String,
        body: Expr,
        env: Rc<Env>,
    },
}

#[derive(Debug, Default)]
struct Env {
    vars: HashMap<String, Val>,
    parent: Option<Rc<Env>>,
}

impl Env {
    fn get(&self, name: &str) -> Option<Val> {
        if let Some(v) = self.vars.get(name) {
            Some(v.clone())
        } else if let Some(ref p) = self.parent {
            p.get(name)
        } else {
            None
        }
    }

    fn extend(parent: &Rc<Env>, name: String, val: Val) -> Rc<Env> {
        let mut vars = HashMap::new();
        vars.insert(name, val);
        Rc::new(Env { vars, parent: Some(Rc::clone(parent)) })
    }
}

fn eval(expr: &Expr, env: &Rc<Env>) -> Result<Val, String> {
    match expr {
        Expr::Int(n) => Ok(Val::Int(*n)),
        Expr::Bool(b) => Ok(Val::Bool(*b)),
        Expr::Var(name) => env.get(name).ok_or_else(|| format!("unbound var {name}")),
        Expr::BinOp(op, l, r) => {
            let (Val::Int(a), Val::Int(b)) = (eval(l, env)?, eval(r, env)?) else {
                return Err(format!("type error in {op}"));
            };
            match *op {
                "+" => Ok(Val::Int(a + b)),
                "-" => Ok(Val::Int(a - b)),
                "*" => Ok(Val::Int(a * b)),
                "/" => Ok(Val::Int(a / b)),
                "<" => Ok(Val::Bool(a < b)),
                "==" => Ok(Val::Bool(a == b)),
                _ => Err(format!("unknown op {op}")),
            }
        }
        Expr::If(cond, t, e) => match eval(cond, env)? {
            Val::Bool(true) => eval(t, env),
            Val::Bool(false) => eval(e, env),
            _ => Err("condition must be bool".to_string()),
        },
        Expr::Let(name, val_expr, body) => {
            let v = eval(val_expr, env)?;
            let next_env = Env::extend(env, name.clone(), v);
            eval(body, &next_env)
        }
        Expr::Fn(param, body) => Ok(Val::Closure {
            param: param.clone(),
            body: (**body).clone(),
            env: Rc::clone(env),
        }),
        Expr::Call(callee, arg) => {
            let f = eval(callee, env)?;
            let a = eval(arg, env)?;
            match f {
                Val::Closure { param, body, env: cap } => {
                    let call_env = Env::extend(&cap, param, a);
                    eval(&body, &call_env)
                }
                _ => Err("cannot call non-function".to_string()),
            }
        }
    }
}

fn main() {
    let root = Rc::new(Env::default());
    // let make_adder = fn x => fn y => x + y in
    // let add10 = make_adder(10) in
    // let apply_twice = fn f => fn v => f(f(v)) in
    // apply_twice(add10)(7)
    let prog = Expr::Let(
        "make_adder".into(),
        Box::new(Expr::Fn(
            "x".into(),
            Box::new(Expr::Fn(
                "y".into(),
                Box::new(Expr::BinOp(
                    "+",
                    Box::new(Expr::Var("x".into())),
                    Box::new(Expr::Var("y".into())),
                )),
            )),
        )),
        Box::new(Expr::Let(
            "add10".into(),
            Box::new(Expr::Call(
                Box::new(Expr::Var("make_adder".into())),
                Box::new(Expr::Int(10)),
            )),
            Box::new(Expr::Let(
                "twice".into(),
                Box::new(Expr::Fn(
                    "f".into(),
                    Box::new(Expr::Fn(
                        "v".into(),
                        Box::new(Expr::Call(
                            Box::new(Expr::Var("f".into())),
                            Box::new(Expr::Call(
                                Box::new(Expr::Var("f".into())),
                                Box::new(Expr::Var("v".into())),
                            )),
                        )),
                    )),
                )),
                Box::new(Expr::Call(
                    Box::new(Expr::Call(
                        Box::new(Expr::Var("twice".into())),
                        Box::new(Expr::Var("add10".into())),
                    )),
                    Box::new(Expr::Int(7)),
                )),
            )),
        )),
    );

    println!("eval => {:?}", eval(&prog, &root));
}
