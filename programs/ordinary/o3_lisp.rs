//! A Lisp with lexical scope, closures, `define`, `lambda`, `let`, `cond`, lists and tail calls in `if`.
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

#[derive(Clone)]
enum Value {
    Nil,
    Bool(bool),
    Number(f64),
    Symbol(Rc<str>),
    Text(Rc<str>),
    List(Rc<Vec<Value>>),
    Native(&'static str, fn(&[Value]) -> Result<Value, LispError>),
    Lambda(Rc<Lambda>),
}

struct Lambda {
    params: Vec<Rc<str>>,
    body: Vec<Value>,
    env: Env,
}

#[derive(Debug)]
enum LispError {
    Parse(String),
    Unbound(String),
    NotCallable(String),
    Arity { name: String, expected: usize, got: usize },
    Type { expected: &'static str, got: String },
    User(String),
}

impl fmt::Display for LispError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LispError::Parse(m) => write!(f, "parse error: {m}"),
            LispError::Unbound(s) => write!(f, "unbound symbol {s}"),
            LispError::NotCallable(v) => write!(f, "{v} is not a function"),
            LispError::Arity { name, expected, got } => write!(f, "{name} takes {expected} arguments, got {got}"),
            LispError::Type { expected, got } => write!(f, "expected {expected}, got {got}"),
            LispError::User(m) => write!(f, "error: {m}"),
        }
    }
}

type Res = Result<Value, LispError>;

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Nil => write!(f, "nil"),
            Value::Bool(true) => write!(f, "#t"),
            Value::Bool(false) => write!(f, "#f"),
            Value::Number(n) => write!(f, "{n}"),
            Value::Symbol(s) => write!(f, "{s}"),
            Value::Text(s) => write!(f, "{s:?}"),
            Value::List(items) => {
                write!(f, "(")?;
                for (i, item) in items.iter().enumerate() {
                    if i != 0 {
                        write!(f, " ")?;
                    }
                    item.fmt(f)?;
                }
                write!(f, ")")
            }
            Value::Native(name, _) => write!(f, "<native {name}>"),
            Value::Lambda(l) => write!(f, "<lambda/{}>", l.params.len()),
        }
    }
}

impl Value {
    fn number(&self) -> Result<f64, LispError> {
        match self {
            Value::Number(n) => Ok(*n),
            other => Err(LispError::Type { expected: "a number", got: other.to_string() }),
        }
    }

    fn list(&self) -> Result<&[Value], LispError> {
        match self {
            Value::List(items) => Ok(items),
            Value::Nil => Ok(&[]),
            other => Err(LispError::Type { expected: "a list", got: other.to_string() }),
        }
    }

    fn truthy(&self) -> bool {
        !matches!(self, Value::Nil | Value::Bool(false))
    }

    fn list_of(items: Vec<Value>) -> Value {
        if items.is_empty() { Value::Nil } else { Value::List(Rc::new(items)) }
    }
}

#[derive(Clone)]
struct Env(Rc<Scope>);

struct Scope {
    vars: RefCell<HashMap<Rc<str>, Value>>,
    parent: Option<Env>,
}

impl Env {
    fn new(parent: Option<Env>) -> Env {
        Env(Rc::new(Scope { vars: RefCell::new(HashMap::new()), parent }))
    }

    fn get(&self, name: &str) -> Option<Value> {
        let mut scope = &self.0;
        loop {
            if let Some(v) = scope.vars.borrow().get(name) {
                return Some(v.clone());
            }
            scope = &scope.parent.as_ref()?.0;
        }
    }

    fn set(&self, name: Rc<str>, value: Value) {
        self.0.vars.borrow_mut().insert(name, value);
    }
}

fn tokenize(src: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '(' | ')' | '\'' => tokens.push(c.to_string()),
            ';' => {
                while chars.next_if(|&c| c != '\n').is_some() {}
            }
            '"' => {
                let mut s = String::from('"');
                for c in chars.by_ref() {
                    if c == '"' {
                        break;
                    }
                    s.push(c);
                }
                tokens.push(s);
            }
            c if c.is_whitespace() => {}
            c => {
                let mut s = String::from(c);
                while let Some(c) = chars.next_if(|c| !c.is_whitespace() && !"()'\"".contains(*c)) {
                    s.push(c);
                }
                tokens.push(s);
            }
        }
    }
    tokens
}

fn parse(tokens: &[String], pos: &mut usize) -> Res {
    let token = tokens.get(*pos).ok_or_else(|| LispError::Parse("unexpected end".into()))?;
    *pos += 1;
    match token.as_str() {
        "(" => {
            let mut items = vec![];
            while tokens.get(*pos).map(String::as_str) != Some(")") {
                items.push(parse(tokens, pos)?);
            }
            *pos += 1;
            Ok(Value::list_of(items))
        }
        ")" => Err(LispError::Parse("unexpected )".into())),
        "'" => Ok(Value::list_of(vec![Value::Symbol("quote".into()), parse(tokens, pos)?])),
        "#t" => Ok(Value::Bool(true)),
        "#f" => Ok(Value::Bool(false)),
        "nil" => Ok(Value::Nil),
        t if t.starts_with('"') => Ok(Value::Text(t[1..].into())),
        t => Ok(t.parse().map(Value::Number).unwrap_or_else(|_| Value::Symbol(t.into()))),
    }
}

fn eval(mut expr: Value, mut env: Env) -> Res {
    loop {
        let items = match &expr {
            Value::Symbol(name) => return env.get(name).ok_or_else(|| LispError::Unbound(name.to_string())),
            Value::List(items) => Rc::clone(items),
            _ => return Ok(expr),
        };
        let (head, args) = items.split_first().unwrap();
        if let Value::Symbol(form) = head {
            match (&**form, args) {
                ("quote", [quoted]) => return Ok(quoted.clone()),
                ("if", [test, then, rest @ ..]) => {
                    expr = if eval(test.clone(), env.clone())?.truthy() {
                        then.clone()
                    } else {
                        rest.first().cloned().unwrap_or(Value::Nil)
                    };
                    continue;
                }
                ("cond", clauses) => {
                    let mut chosen = Value::Nil;
                    for clause in clauses {
                        let [test, body] = clause.list()? else {
                            return Err(LispError::Parse("cond clause needs two parts".into()));
                        };
                        let is_else = matches!(test, Value::Symbol(s) if &**s == "else");
                        if is_else || eval(test.clone(), env.clone())?.truthy() {
                            chosen = body.clone();
                            break;
                        }
                    }
                    expr = chosen;
                    continue;
                }
                ("define", [Value::Symbol(name), value]) => {
                    let value = eval(value.clone(), env.clone())?;
                    env.set(name.clone(), value);
                    return Ok(Value::Symbol(name.clone()));
                }
                ("define", [Value::List(signature), body @ ..]) => {
                    let [Value::Symbol(name), params @ ..] = &signature[..] else {
                        return Err(LispError::Parse("bad define".into()));
                    };
                    let lambda = make_lambda(params, body, &env)?;
                    env.set(name.clone(), lambda);
                    return Ok(Value::Symbol(name.clone()));
                }
                ("lambda", [params, body @ ..]) => return make_lambda(params.list()?, body, &env),
                ("let", [bindings, body @ ..]) => {
                    let inner = Env::new(Some(env.clone()));
                    for binding in bindings.list()? {
                        if let [Value::Symbol(name), value] = binding.list()? {
                            inner.set(name.clone(), eval(value.clone(), env.clone())?);
                        }
                    }
                    let Some((last, first)) = body.split_last() else { return Ok(Value::Nil) };
                    for e in first {
                        eval(e.clone(), inner.clone())?;
                    }
                    expr = last.clone();
                    env = inner;
                    continue;
                }
                ("and", parts) => {
                    let mut result = Value::Bool(true);
                    for part in parts {
                        result = eval(part.clone(), env.clone())?;
                        if !result.truthy() {
                            break;
                        }
                    }
                    return Ok(result);
                }
                _ => {}
            }
        }
        let function = eval(head.clone(), env.clone())?;
        let values = args.iter().map(|a| eval(a.clone(), env.clone())).collect::<Result<Vec<_>, _>>()?;
        match function {
            Value::Native(_, f) => return f(&values),
            Value::Lambda(lambda) => {
                if lambda.params.len() != values.len() {
                    return Err(LispError::Arity { name: head.to_string(), expected: lambda.params.len(), got: values.len() });
                }
                let scope = Env::new(Some(lambda.env.clone()));
                for (param, value) in lambda.params.iter().zip(values) {
                    scope.set(param.clone(), value);
                }
                let (last, first) = lambda.body.split_last().expect("a lambda has a body");
                for e in first {
                    eval(e.clone(), scope.clone())?;
                }
                expr = last.clone();
                env = scope;
            }
            other => return Err(LispError::NotCallable(other.to_string())),
        }
    }
}

fn make_lambda(params: &[Value], body: &[Value], env: &Env) -> Res {
    let params = params
        .iter()
        .map(|p| match p {
            Value::Symbol(s) => Ok(s.clone()),
            other => Err(LispError::Type { expected: "a parameter name", got: other.to_string() }),
        })
        .collect::<Result<_, _>>()?;
    if body.is_empty() {
        return Err(LispError::Parse("lambda without body".into()));
    }
    Ok(Value::Lambda(Rc::new(Lambda { params, body: body.to_vec(), env: env.clone() })))
}

fn fold_numbers(args: &[Value], init: f64, f: impl Fn(f64, f64) -> f64) -> Res {
    args.iter().try_fold(init, |acc, v| v.number().map(|n| f(acc, n))).map(Value::Number)
}

fn compare(args: &[Value], f: impl Fn(f64, f64) -> bool) -> Res {
    let numbers = args.iter().map(Value::number).collect::<Result<Vec<_>, _>>()?;
    Ok(Value::Bool(numbers.windows(2).all(|w| f(w[0], w[1]))))
}

fn global_env() -> Env {
    let env = Env::new(None);
    let natives: [(&'static str, fn(&[Value]) -> Res); 14] = [
        ("+", |a| fold_numbers(a, 0.0, |x, y| x + y)),
        ("*", |a| fold_numbers(a, 1.0, |x, y| x * y)),
        ("-", |a| match a {
            [only] => Ok(Value::Number(-only.number()?)),
            [first, rest @ ..] => fold_numbers(rest, first.number()?, |x, y| x - y),
            [] => Err(LispError::Arity { name: "-".into(), expected: 1, got: 0 }),
        }),
        ("/", |a| match a {
            [x, y] => Ok(Value::Number(x.number()? / y.number()?)),
            _ => Err(LispError::Arity { name: "/".into(), expected: 2, got: a.len() }),
        }),
        ("mod", |a| match a {
            [x, y] => Ok(Value::Number(x.number()?.rem_euclid(y.number()?))),
            _ => Err(LispError::Arity { name: "mod".into(), expected: 2, got: a.len() }),
        }),
        ("<", |a| compare(a, |x, y| x < y)),
        ("=", |a| compare(a, |x, y| x == y)),
        ("list", |a| Ok(Value::list_of(a.to_vec()))),
        ("car", |a| match a {
            [list] => list.list()?.first().cloned().ok_or(LispError::User("car of empty list".into())),
            _ => Err(LispError::Arity { name: "car".into(), expected: 1, got: a.len() }),
        }),
        ("cdr", |a| match a {
            [list] => Ok(Value::list_of(list.list()?.iter().skip(1).cloned().collect())),
            _ => Err(LispError::Arity { name: "cdr".into(), expected: 1, got: a.len() }),
        }),
        ("cons", |a| match a {
            [head, tail] => {
                let mut items = vec![head.clone()];
                items.extend_from_slice(tail.list()?);
                Ok(Value::list_of(items))
            }
            _ => Err(LispError::Arity { name: "cons".into(), expected: 2, got: a.len() }),
        }),
        ("null?", |a| Ok(Value::Bool(matches!(a, [Value::Nil])))),
        ("length", |a| Ok(Value::Number(a.first().map_or(Ok(0), |l| l.list().map(<[Value]>::len))? as f64))),
        ("error", |a| Err(LispError::User(a.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" ")))),
    ];
    for (name, f) in natives {
        env.set(name.into(), Value::Native(name, f));
    }
    env
}

const PROGRAM: &str = r#"
; arithmetic and definitions
(+ 1 2 (* 3 4) (- 10 4.5))
(define (square x) (* x x))
(define (fact n) (if (< n 2) 1 (* n (fact (- n 1)))))
(list (square 12) (fact 10) (fact 20))
(define (map f xs) (if (null? xs) nil (cons (f (car xs)) (map f (cdr xs)))))
(define (filter p xs) (cond ((null? xs) nil) ((p (car xs)) (cons (car xs) (filter p (cdr xs)))) (else (filter p (cdr xs)))))
(define (range a b) (if (< a b) (cons a (range (+ a 1) b)) nil))
(map square (range 1 9))
(filter (lambda (n) (= (mod n 3) 0)) (range 0 20))
(define (make-counter) (let ((n 0)) (lambda () (define n (+ n 1)) n)))
(define (adder n) (lambda (x) (+ x n)))
((adder 5) 37)
(define (loop i acc) (if (= i 0) acc (loop (- i 1) (+ acc i))))
(loop 100000 0)
(define (fold f acc xs) (if (null? xs) acc (fold f (f acc (car xs)) (cdr xs))))
(fold + 0 (range 1 101))
(let ((a 3) (b 4)) (define c (+ (square a) (square b))) (list a b c 'sum "text"))
(and 1 (< 1 2 3) 'last)
(and 1 (< 3 2) (error "not evaluated"))
(length '(a b (c d) e))
(/ 1 0)
(car '())
(undefined-thing 1)
((adder 1))
(+ 1 "two")
(1 2 3)
(error "custom" 42)
(define
"#;

fn main() {
    let tokens = tokenize(PROGRAM);
    println!("{} tokens", tokens.len());
    let env = global_env();
    let mut pos = 0;
    let mut failures = 0;
    while pos < tokens.len() {
        let start = pos;
        let outcome = parse(&tokens, &mut pos).and_then(|expr| {
            let shown = expr.to_string();
            eval(expr, env.clone()).map(|v| (shown, v))
        });
        match outcome {
            Ok((shown, value)) => println!("{shown}\n    => {value}"),
            Err(e) => {
                failures += 1;
                println!("{}\n    !! {e}", tokens[start..pos].join(" "));
                if matches!(e, LispError::Parse(_)) {
                    break;
                }
            }
        }
    }
    let mut names: Vec<String> = env.0.vars.borrow().iter().filter(|(_, v)| matches!(v, Value::Lambda(_))).map(|(k, _)| k.to_string()).collect();
    names.sort();
    println!("{failures} failures; defined: {}", names.join(", "));
    std::process::exit(if failures == 8 { 0 } else { 1 });
}
