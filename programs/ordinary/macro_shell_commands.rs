//! Commands of a small shell, with their help, in one table.
use std::collections::VecDeque;
use std::fmt::Write;

#[derive(Default, Debug)]
struct Shell {
    vars: Vec<(String, String)>,
    history: VecDeque<String>,
    out: String,
    quit: bool,
}

type Outcome = Result<(), String>;
struct Command {
    name: &'static str,
    usage: &'static str,
    help: &'static str,
    run: fn(&mut Shell, &[&str]) -> Outcome,
}

macro_rules! say { ($shell:expr, $($t:tt)*) => { writeln!($shell.out, $($t)*).unwrap() }; }

macro_rules! commands {
    ($(
        $(#[doc = $doc:literal])+
        $name:ident($shell:ident $(, $arg:ident)* $(; $rest:ident)?) $body:block
    )*) => {
        $(
            fn $name($shell: &mut Shell, args: &[&str]) -> Outcome {
                #[allow(unused_mut, unused_variables)]
                let mut args = args.iter().copied();
                $(let $arg = args.next().ok_or_else(|| format!("{}: {} is missing", stringify!($name), stringify!($arg)))?;)*
                $(let $rest: Vec<&str> = args.by_ref().collect();)?
                if let Some(more) = args.next() { return Err(format!("{}: what is {more:?}?", stringify!($name))); }
                $body
                Ok(())
            }
        )*
        fn commands() -> Vec<Command> { vec![$(Command {
            name: stringify!($name),
            usage: concat!(stringify!($name) $(, " <", stringify!($arg), ">")* $(, " [", stringify!($rest), "..]")?),
            help: concat!($($doc),+),
            run: $name,
        }),*] }
    };
}

commands! {
    /// Say something.
    echo(sh; words) {
        let line = words.iter().map(|w| match w.strip_prefix('$') {
            Some(v) => sh.get(v).unwrap_or_default(),
            None => w.to_string(),
        }).collect::<Vec<_>>().join(" ");
        say!(sh, "{line}");
    }
    /// Give a variable a value.
    /// An old one is lost.
    set(sh, name, value) {
        if !name.chars().all(|c| c.is_ascii_alphabetic()) { return Err(format!("{name} is no name")); }
        sh.vars.retain(|(n, _)| n != name);
        sh.vars.push((name.to_string(), value.to_string()));
    }
    /// Add numbers.
    sum(sh, first; more) {
        let mut total: i64 = first.parse().map_err(|_| "no number")?;
        for m in &more { total += m.parse::<i64>().map_err(|e| e.to_string())?; }
        say!(sh, "{total}");
    }
    /// What was typed before.
    history(sh) {
        let lines: Vec<String> = sh.history.iter().enumerate().map(|(i, h)| format!("{:>2} {h}", i + 1)).collect();
        for l in lines { say!(sh, "{l}"); }
    }
    /// This text.
    help(sh) { for c in commands() { say!(sh, "{:<22}{}", c.usage, c.help.trim()); } }
    /// Leave.
    quit(sh) { sh.quit = true; }
}

impl Shell {
    fn get(&self, name: &str) -> Option<String> { self.vars.iter().find(|v| v.0 == name).map(|v| v.1.clone()) }
    fn line(&mut self, line: &str) {
        self.history.push_back(line.to_owned());
        if self.history.len() > 4 { self.history.pop_front(); }
        let words: Vec<_> = line.split(' ').filter(|w| !w.is_empty()).collect();
        let [name, args @ ..] = words.as_slice() else { return };
        let result = match commands().iter().find(|c| c.name == *name) {
            Some(c) => (c.run)(self, args).map_err(|e| if e.contains("missing") { format!("{e}\nusage: {}", c.usage) } else { e }),
            None => Err(format!("{name}: not known")),
        };
        if let Err(e) = result { say!(self, "! {e}"); }
    }
}

fn main() {
    let mut sh = Shell::default();
    for line in ["help", "set who world", "echo hello $who $nobody !", "set who", "set a b c", "set 1 2", "sum 1 2 39", "sum 1 x", "dance", "", "history", "quit", "echo late"] {
        if sh.quit { break; }
        println!("$ {line}");
        sh.line(line);
        print!("{}", std::mem::take(&mut sh.out));
    }
    println!("{}", sh.quit);
}

#[cfg(test)]
mod tests {
    use super::*;
    macro_rules! session {
        ($($name:ident { $($in:literal => $out:literal),+ $(,)? })*) => { $(
            #[test] fn $name() {
                let mut sh = Shell::default();
                $( sh.line($in); assert_eq!(std::mem::take(&mut sh.out), $out, "after {}", $in); )+
            }
        )* };
    }
    session! {
        echoes { "echo a  b" => "a b\n", "echo" => "\n" }
        variables { "set x 1" => "", "echo $x" => "1\n", "set x 2" => "", "echo $x$x" => "\n", }
    }
}
