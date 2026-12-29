#[derive(Debug, Clone, Copy)]
enum Door {
    Locked(u8),
    Unlocked,
    Open,
    Alarm,
}

#[derive(Debug)]
enum Command {
    Enter(u16),
    Pull,
    Close,
    Lock,
    Reset,
}

impl Door {
    fn apply(&mut self, command: Command) -> &'static str {
        use Command::*;
        use Door::*;

        let (next, message) = match (*self, command) {
            (Alarm, Reset) => (Locked(0), "Staff reset the alarm"),
            (Alarm, _) => (Alarm, "Alarm active, waiting for staff"),
            (Locked(_), Enter(4217)) => (Unlocked, "Code accepted"),
            (Locked(2), Enter(_)) => (Alarm, "Three failures triggered the alarm"),
            (Locked(n), Enter(_)) => (Locked(n + 1), "Incorrect code"),
            (Locked(n), Pull) => (Locked(n), "Door held by the lock"),
            (Unlocked, Pull) => (Open, "Door swung open"),
            (Open, Close) => (Unlocked, "Door closed"),
            (Unlocked, Lock) => (Locked(0), "Bolt engaged"),
            (Open, Lock) => (Open, "Close the door first"),
            (state, _) => (state, "No change"),
        };
        *self = next;
        message
    }
}

fn main() {
    use Command::*;
    let script = [
        Pull,
        Enter(1111),
        Enter(2222),
        Enter(3333),
        Enter(4217),
        Reset,
        Enter(4217),
        Pull,
        Lock,
        Close,
        Lock,
        Pull,
    ];

    let mut door = Door::Locked(0);
    println!("Initial state {door:?}");
    for (index, command) in script.into_iter().enumerate() {
        print!("{:2}. {command:?} → ", index + 1);
        let message = door.apply(command);
        println!("{message} [{door:?}]");
    }
}
