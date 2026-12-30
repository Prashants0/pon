//! A small language: expressions become a tree, and rules become a machine for a stack.
#[derive(Debug, Clone)]
enum Expr {
    Number(f64),
    Variable(&'static str),
    Binary(Box<Expr>, char, Box<Expr>),
    Call(&'static str, Vec<Expr>),
}

macro_rules! expr {
    (($($inner:tt)+)) => { expr!($($inner)+) };
    ($name:ident ( $($arg:tt),* )) => { Expr::Call(stringify!($name), vec![$(expr!($arg)),*]) };
    ($n:literal) => { Expr::Number($n as f64) };
    ($v:ident) => { Expr::Variable(stringify!($v)) };
    ($a:tt + $($b:tt)+) => { binary(expr!($a), '+', expr!($($b)+)) };
    ($a:tt - $($b:tt)+) => { binary(expr!($a), '-', expr!($($b)+)) };
    ($a:tt * $($b:tt)+) => { binary(expr!($a), '*', expr!($($b)+)) };
    ($a:tt / $($b:tt)+) => { binary(expr!($a), '/', expr!($($b)+)) };
}

fn binary(a: Expr, op: char, b: Expr) -> Expr {
    Expr::Binary(Box::new(a), op, Box::new(b))
}

fn eval(e: &Expr, vars: &dyn Fn(&str) -> Option<f64>) -> Result<f64, String> {
    Ok(match e {
        Expr::Number(n) => *n,
        Expr::Variable(v) => vars(v).ok_or(format!("unknown variable {v}"))?,
        Expr::Binary(a, op, b) => {
            let (a, b) = (eval(a, vars)?, eval(b, vars)?);
            match op {
                '+' => a + b,
                '-' => a - b,
                '*' => a * b,
                '/' if b == 0.0 => return Err("division by zero".into()),
                '/' => a / b,
                _ => unreachable!(),
            }
        }
        Expr::Call(name, args) => {
            let args = args.iter().map(|a| eval(a, vars)).collect::<Result<Vec<_>, _>>()?;
            match (*name, args.as_slice()) {
                ("max", [a, b]) => a.max(*b),
                ("sqrt", [a]) => a.sqrt(),
                _ => return Err(format!("no function {name} of {} arguments", args.len())),
            }
        }
    })
}

macro_rules! program {
    ($($word:ident $($n:literal)?;)*) => {
        vec![$(program!(@one $word $($n)?)),*]
    };
    (@one push $n:literal) => { Op::Push($n) };
    (@one add) => { Op::Add };
    (@one mul) => { Op::Mul };
    (@one dup) => { Op::Dup };
    (@one jump_if_less $n:literal) => { Op::JumpIfLess($n, 1) };
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Op {
    Push(i64),
    Add,
    Mul,
    Dup,
    JumpIfLess(i64, usize),
}

fn run(program: &[Op]) -> Option<Vec<i64>> {
    let (mut stack, mut at, mut steps) = (vec![], 0, 0);
    while at < program.len() {
        steps += 1;
        if steps > 1000 {
            return None;
        }
        let op = program[at];
        at += 1;
        match op {
            Op::Push(n) => stack.push(n),
            Op::Add => {
                let b = stack.pop()?;
                *stack.last_mut()? += b;
            }
            Op::Mul => {
                let b = stack.pop()?;
                *stack.last_mut()? *= b;
            }
            Op::Dup => stack.push(*stack.last()?),
            Op::JumpIfLess(n, to) => {
                if *stack.last()? < n {
                    at = to;
                }
            }
        }
    }
    Some(stack)
}

fn main() {
    let vars = |name: &str| match name {
        "x" => Some(3.0),
        "y" => Some(4.0),
        _ => None,
    };
    let length = expr!(sqrt((x * x + (y * y))));
    println!("{:?}", eval(&length, &vars));
    println!("{:?}", eval(&expr!((1 + 2) * (x - 1)), &vars));
    println!("{:?}", eval(&expr!((max(x, (y / 2))) + 0.5), &vars));
    println!("{:?}", eval(&expr!(x / (y - 4)), &vars));
    println!("{:?} {:?}", eval(&expr!(z), &vars), eval(&expr!(sin(x)), &vars));
    println!("{:?}", expr!(x + 1));

    let square_until_large = program! {
        push 2;
        dup;
        mul;
        jump_if_less 1000;
        push 1;
        add;
    };
    println!("{} {:?}", square_until_large.len(), run(&square_until_large));
    println!("{:?} {:?}", run(&program! { add; }), run(&program! { push 1; dup; jump_if_less 2; }));
}
