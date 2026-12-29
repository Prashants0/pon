use std::collections::BTreeSet;

struct Room {
    name: &'static str,
    exits: &'static [(&'static str, usize)],
    items: BTreeSet<&'static str>,
}

impl Room {
    fn new(
        name: &'static str,
        exits: &'static [(&'static str, usize)],
        items: &[&'static str],
    ) -> Self {
        Self {
            name,
            exits,
            items: items.iter().copied().collect(),
        }
    }
}

struct Game {
    rooms: Vec<Room>,
    here: usize,
    pack: BTreeSet<&'static str>,
}

impl Game {
    fn act(&mut self, command: &str) -> &'static str {
        let room = &mut self.rooms[self.here];
        match command.split_once(' ') {
            Some(("take", item)) => match room.items.take(item) {
                Some(found) => {
                    self.pack.insert(found);
                    "Taken."
                }
                None => "Can't see that.",
            },
            Some(("drop", item)) => match self.pack.take(item) {
                Some(found) => {
                    room.items.insert(found);
                    "Dropped."
                }
                None => "You don't have it.",
            },
            _ => {
                let Some(&(_, next)) = room.exits.iter().find(|&&(dir, _)| dir == command) else {
                    return "No passage.";
                };
                if self.rooms[next].name == "Vault" && !self.pack.contains("key") {
                    return "Locked.";
                }
                self.here = next;
                "Moved."
            }
        }
    }

    fn describe(&self) {
        let room = &self.rooms[self.here];
        let exits: Vec<_> = room.exits.iter().map(|&(dir, _)| dir).collect();
        println!(
            "{} | exits {} | see {:?} | hold {:?}",
            room.name,
            exits.join(", "),
            room.items,
            self.pack
        );
    }
}

fn main() {
    let mut game = Game {
        rooms: vec![
            Room::new("Dock", &[("east", 1)], &["rope"]),
            Room::new("Hall", &[("west", 0), ("up", 2), ("north", 3)], &[]),
            Room::new("Loft", &[("down", 1)], &["key", "map"]),
            Room::new("Vault", &[("south", 1)], &["opal"]),
        ],
        here: 0,
        pack: BTreeSet::new(),
    };
    game.describe();
    for command in [
        "take rope",
        "east",
        "north",
        "up",
        "take key",
        "down",
        "drop rope",
        "north",
        "take opal",
        "south",
        "west",
    ] {
        println!("> {command}  {}", game.act(command));
        game.describe();
    }
    assert!(game.pack.contains("opal"));
}
