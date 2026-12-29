//! A door lock as a state machine driven by a script of commands.

use std::fmt;
use std::str::FromStr;

const MAX_ATTEMPTS: u8 = 3;
const ALARM_TICKS: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Open,
    Closed,
    Locked { failed: u8 },
    Alarm { ticks_left: u8 },
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            State::Open => f.pad("open"),
            State::Closed => f.pad("closed"),
            State::Locked { failed: 0 } => f.pad("locked"),
            State::Locked { failed } => f.pad(&format!("locked ({failed} failed)")),
            State::Alarm { ticks_left } => f.pad(&format!("alarm ({ticks_left} left)")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Command {
    Open,
    Close,
    Lock,
    Enter(String),
    ChangeCode { old: String, new: String },
    Wait,
}

impl FromStr for Command {
    type Err = String;

    fn from_str(line: &str) -> Result<Self, Self::Err> {
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["open"] => Ok(Command::Open),
            ["close"] => Ok(Command::Close),
            ["lock"] => Ok(Command::Lock),
            ["wait"] => Ok(Command::Wait),
            ["enter", code] => Ok(Command::Enter(code.to_string())),
            ["enter", ..] => Err("'enter' needs exactly one code".into()),
            ["change", old, new] => {
                Ok(Command::ChangeCode { old: old.to_string(), new: new.to_string() })
            }
            [] => Err("empty command".into()),
            [other, ..] => Err(format!("unknown command '{other}'")),
        }
    }
}

struct DoorLock {
    state: State,
    code: String,
}

impl DoorLock {
    fn new(code: &str) -> Self {
        Self { state: State::Open, code: code.to_string() }
    }

    /// Carries out a command and explains what happened.
    fn apply(&mut self, command: Command) -> String {
        let (next, message) = match (self.state, command) {
            (State::Alarm { ticks_left: 0 | 1 }, Command::Wait) => {
                (State::Locked { failed: 0 }, "the alarm stops".to_string())
            }
            (State::Alarm { ticks_left }, Command::Wait) => {
                (State::Alarm { ticks_left: ticks_left - 1 }, "the alarm goes on".to_string())
            }
            (state @ State::Alarm { .. }, _) => (state, "ignored during the alarm".to_string()),
            (state, Command::Wait) => (state, "nothing happens".to_string()),

            (State::Closed, Command::Open) => (State::Open, "the door swings open".to_string()),
            (State::Open, Command::Close) => (State::Closed, "the door falls shut".to_string()),
            (State::Closed, Command::Lock) => {
                (State::Locked { failed: 0 }, "the bolt slides in".to_string())
            }
            (state @ State::Locked { .. }, Command::Open) => {
                (state, "the door does not move, it is locked".to_string())
            }
            (State::Open, Command::Lock) => (State::Open, "close the door first".to_string()),

            (State::Locked { .. }, Command::Enter(code)) if code == self.code => {
                (State::Closed, "correct code, the bolt slides out".to_string())
            }
            (State::Locked { failed }, Command::Enter(_)) if failed + 1 >= MAX_ATTEMPTS => {
                (State::Alarm { ticks_left: ALARM_TICKS }, "wrong code, ALARM".to_string())
            }
            (State::Locked { failed }, Command::Enter(_)) => {
                let left = MAX_ATTEMPTS - failed - 1;
                (State::Locked { failed: failed + 1 }, format!("wrong code, {left} tries left"))
            }

            (State::Open, Command::ChangeCode { old, new }) if old == self.code => {
                self.code = new;
                (State::Open, "the code is changed".to_string())
            }
            (State::Open, Command::ChangeCode { .. }) => {
                (State::Open, "the old code is wrong, nothing changed".to_string())
            }
            (state, Command::ChangeCode { .. }) => {
                (state, "the code can only be changed at an open door".to_string())
            }
            (state, Command::Open | Command::Close) => (state, "it already is".to_string()),
            (state, Command::Lock) => (state, "it is locked already".to_string()),
            (state, Command::Enter(_)) => (state, "no code is needed now".to_string()),
        };
        self.state = next;
        message
    }
}

fn main() {
    let script = "lock\nclose\nlock\nopen\nenter 1111\nenter 4711\nopen\nchange 4711 2580\n\
                  close\nlock\nenter 4711\nkick\nenter\nenter 0000\nenter 9999\nenter 2580\n\
                  wait\nwait\nenter 2580\nopen";

    let mut door = DoorLock::new("4711");
    let mut rejected = 0;
    println!("{:>2}  {:<17} {:<17} {}", "#", "command", "state after", "what happened");
    for (number, line) in (1..).zip(script.lines()) {
        let message = match line.parse() {
            Ok(command) => door.apply(command),
            Err(error) => {
                rejected += 1;
                format!("not understood: {error}")
            }
        };
        println!("{number:>2}  {line:<17} {:<17} {message}", door.state);
    }
    println!("Final state: {}, {rejected} lines not understood", door.state);
}
