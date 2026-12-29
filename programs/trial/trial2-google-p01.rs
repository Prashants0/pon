use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Dir { North, South, East, West }

impl fmt::Display for Dir {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Dir::North => "north", Dir::South => "south",
            Dir::East => "east",   Dir::West => "west",
        })
    }
}

struct Room {
    name: &'static str,
    desc: &'static str,
    exits: BTreeMap<Dir, usize>,
    items: Vec<&'static str>,
}

enum Action { Look, Go(Dir), Take(&'static str), Drop(&'static str) }

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Action::Look => write!(f, "look"),
            Action::Go(d) => write!(f, "go {d}"),
            Action::Take(it) => write!(f, "take {it}"),
            Action::Drop(it) => write!(f, "drop {it}"),
        }
    }
}

struct World {
    rooms: Vec<Room>,
    loc: usize,
    inventory: Vec<&'static str>,
}

impl World {
    fn new() -> Self {
        let rooms = vec![
            Room {
                name: "Courtyard", desc: "Wet flagstones under an iron arch.",
                exits: BTreeMap::from([(Dir::North, 1), (Dir::East, 4)]),
                items: vec!["rusty lantern"],
            },
            Room {
                name: "Entry Hall", desc: "Tall portraits watch over a dusty runner.",
                exits: BTreeMap::from([(Dir::South, 0), (Dir::East, 2), (Dir::North, 3)]),
                items: vec!["brass key"],
            },
            Room {
                name: "Library", desc: "Shelves of cracked leather rise into shadow.",
                exits: BTreeMap::from([(Dir::West, 1)]),
                items: vec!["star map", "wax seal"],
            },
            Room {
                name: "Vault", desc: "Cold stone chamber with an open iron chest.",
                exits: BTreeMap::from([(Dir::South, 1)]),
                items: vec!["silver compass"],
            },
            Room {
                name: "Herb Garden", desc: "Overgrown rosemary borders a dry fountain.",
                exits: BTreeMap::from([(Dir::West, 0)]),
                items: vec!["dried sage"],
            },
        ];
        Self { rooms, loc: 0, inventory: Vec::new() }
    }

    fn step(&mut self, action: Action) -> String {
        match action {
            Action::Look => self.rooms[self.loc].desc.to_string(),
            Action::Go(dir) => match self.rooms[self.loc].exits.get(&dir) {
                Some(&next) => {
                    self.loc = next;
                    format!("Moved {dir} to {}.", self.rooms[self.loc].name)
                }
                None => format!("Blocked: no exit {dir} from {}.", self.rooms[self.loc].name),
            },
            Action::Take(item) => {
                let items = &mut self.rooms[self.loc].items;
                match items.iter().position(|&x| x == item) {
                    Some(i) => { items.remove(i); self.inventory.push(item); format!("Picked up {item}.") }
                    None => format!("No '{item}' here."),
                }
            }
            Action::Drop(item) => match self.inventory.iter().position(|&x| x == item) {
                Some(i) => {
                    self.inventory.remove(i);
                    self.rooms[self.loc].items.push(item);
                    format!("Dropped {item}.")
                }
                None => format!("Not carrying '{item}'."),
            },
        }
    }

    fn status(&self) -> String {
        let room = &self.rooms[self.loc];
        let exits: Vec<String> = room.exits.keys().map(ToString::to_string).collect();
        let seen = if room.items.is_empty() { "nothing".into() } else { room.items.join(", ") };
        let held = if self.inventory.is_empty() { "empty".into() } else { self.inventory.join(", ") };
        format!("  @ {} | exits: [{}] | sees: [{}] | holds: [{}]", room.name, exits.join(", "), seen, held)
    }
}

fn main() {
    let mut world = World::new();
    let script = [
        Action::Look, Action::Take("rusty lantern"), Action::Go(Dir::West),
        Action::Go(Dir::North), Action::Take("brass key"), Action::Go(Dir::East),
        Action::Take("star map"), Action::Drop("rusty lantern"), Action::Go(Dir::West),
        Action::Go(Dir::North), Action::Take("silver compass"),
    ];
    println!("=== Text Adventure Walkthrough ===");
    for (i, action) in script.into_iter().enumerate() {
        let label = action.to_string();
        let outcome = world.step(action);
        println!("{:>2}. {:<19} -> {outcome}\n{}", i + 1, label, world.status());
    }
}
