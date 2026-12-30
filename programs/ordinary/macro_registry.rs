//! Commands declared in one place: a module, a trait and a list for all of them.
macro_rules! commands {
    ($(
        $(#[doc = $help:literal])+
        fn $name:ident($state:ident: &mut State $(, $arg:ident: $ty:ty)*) $body:block
    )+) => {
        mod commands {
            use super::*;
            $(
                pub fn $name($state: &mut State $(, $arg: $ty)*) -> Result<String, String> $body
            )+
        }

        static COMMANDS: &[Command] = &[$(
            Command {
                name: stringify!($name),
                help: concat!($($help),+),
                args: &[$(concat!(stringify!($arg), ": ", stringify!($ty))),*],
            }
        ),+];

        fn dispatch(state: &mut State, line: &str) -> Result<String, String> {
            let mut words = line.split_whitespace();
            match words.next() {
                $(
                    Some(stringify!($name)) => {
                        $(let $arg: $ty = argument(words.next(), stringify!($arg))?;)*
                        if let Some(more) = words.next() {
                            return Err(format!("{more} is too much"));
                        }
                        commands::$name(state $(, $arg)*)
                    }
                )+
                Some(other) => Err(format!("no command {other}")),
                None => Ok(String::new()),
            }
        }
    };
}

struct Command {
    name: &'static str,
    help: &'static str,
    args: &'static [&'static str],
}

#[derive(Default)]
struct State {
    items: Vec<(String, i64)>,
}

fn argument<T: std::str::FromStr>(word: Option<&str>, name: &str) -> Result<T, String> {
    let word = word.ok_or_else(|| format!("{name} is missing"))?;
    word.parse().map_err(|_| format!("{word} does not fit {name}"))
}

commands! {
    /// Adds an item, or more of it.
    fn add(state: &mut State, name: String, count: i64) {
        if let Some(item) = state.items.iter_mut().find(|i| i.0 == name) {
            item.1 += count;
            return Ok(format!("{} is {} now", item.0, item.1));
        }
        state.items.push((name, count));
        Ok(format!("{} items", state.items.len()))
    }
    /// Removes an item
    /// and says how many there were.
    fn remove(state: &mut State, name: String) {
        let at = state.items.iter().position(|i| i.0 == name).ok_or(format!("no {name}"))?;
        Ok(state.items.remove(at).1.to_string())
    }
    /// The sum of all.
    fn total(state: &mut State) {
        Ok(state.items.iter().map(|i| i.1).sum::<i64>().to_string())
    }
}

macro_rules! log {
    ($to:ident <- $($arg:tt)*) => { $to.push(format!($($arg)*)) };
}

fn main() {
    for c in COMMANDS {
        println!("{}({}):{}", c.name, c.args.join(", "), c.help);
    }
    let (mut state, mut log) = (State::default(), Vec::new());
    for line in ["add nail 20", "add screw 5", "add nail 2", "total", "remove screw", "remove screw", "add x y", "add", "total 1", "", "sell"] {
        match dispatch(&mut state, line) {
            Ok(answer) => println!("> {line}\n{answer}"),
            Err(e) => log!(log <- "{line:?}: {e}"),
        }
    }
    println!("{}", log.join("\n"));
}
