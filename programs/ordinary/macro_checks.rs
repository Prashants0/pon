//! Checks with messages of their own, `ensure!` and `bail!`, and a table of cases that become functions.
use std::fmt::Debug;

macro_rules! bail {
    ($($arg:tt)*) => { return Err(format!($($arg)*)) };
}
macro_rules! ensure {
    ($cond:expr $(,)?) => {
        if !$cond {
            bail!("condition failed: {}", stringify!($cond));
        }
    };
    ($cond:expr, $($arg:tt)+) => {
        if !$cond {
            bail!($($arg)+);
        }
    };
}

fn same<T: PartialEq + Debug>(left: T, right: T, what: &str) -> bool {
    let fine = left == right;
    println!("{} {what}: {left:?} {} {right:?}", if fine { "ok  " } else { "FAIL" }, if fine { "==" } else { "!=" });
    fine
}

macro_rules! my_assert {
    ($left:expr, $right:expr) => { same($left, $right, concat!(stringify!($left), " is ", stringify!($right))) };
    ($left:expr, $right:expr, $($arg:tt)+) => { same($left, $right, &format!($($arg)+)) };
}

fn parse_age(text: &str) -> Result<u8, String> {
    let text = text.trim();
    ensure!(!text.is_empty(), "nothing given");
    let Ok(age) = text.parse::<i32>() else { bail!("{text:?} is not a number") };
    ensure!(age >= 0);
    ensure!(age < 150, "{age} is too old, by {}", age - 149);
    Ok(age as u8)
}

macro_rules! cases {
    ($run:ident: $($name:ident: $input:expr => $expected:expr;)+) => {
        $(
            fn $name() -> bool {
                let input = $input;
                my_assert!($run(input), $expected, "{} of {input:?}", stringify!($name))
            }
        )+
        fn run_all() -> (usize, usize) {
            let mut passed = 0;
            let all: &[fn() -> bool] = &[$($name),+];
            for case in all {
                if case() {
                    passed += 1;
                }
            }
            (passed, all.len())
        }
    };
}

cases! { parse_age:
    plain: "42" => Ok(42);
    blanks: "  7 " => Ok(7);
    nothing: "" => Err("nothing given".to_string());
    word: "old" => Err(String::from("\"old\" is not a number"));
    below: "-1" => Err("condition failed: age >= 0".into());
    above: "151" => Err("151 is too old, by 2".into());
    wrong: "8" => Ok(9);
}

fn main() {
    let (passed, all) = run_all();
    println!("{passed} of {all}");
    let x = 5;
    my_assert!(x * 2, 10);
    my_assert!(vec![1, 2].len(), x as usize);
    my_assert!("a".repeat(3), String::from("aaa"), "repeat {}", x);
    assert!(passed + 1 == all, "{} failed", all - passed);
}
