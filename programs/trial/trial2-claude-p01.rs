//! A tiny text adventure driven by a fixed script of moves.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Direction {
    North,
    East,
    South,
    West,
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Direction::North => "north",
            Direction::East => "east",
            Direction::South => "south",
            Direction::West => "west",
        };
        f.write_str(name)
    }
}

#[derive(Debug)]
enum Action {
    Go(Direction),
    Take(&'static str),
    Drop(&'static str),
}

#[derive(Debug)]
struct Exit {
    to: &'static str,
    key: Option<&'static str>,
}

#[derive(Debug, Default)]
struct Room {
    exits: BTreeMap<Direction, Exit>,
    items: BTreeSet<&'static str>,
}

#[derive(Debug)]
enum GameError {
    NoExit(Direction),
    Locked { needs: &'static str },
    NotHere(&'static str),
    NotHeld(&'static str),
    HandsFull,
}

impl fmt::Display for GameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GameError::NoExit(dir) => write!(f, "there is no way {dir}"),
            GameError::Locked { needs } => write!(f, "the door is locked, you need the {needs}"),
            GameError::NotHere(item) => write!(f, "there is no {item} here"),
            GameError::NotHeld(item) => write!(f, "you do not hold the {item}"),
            GameError::HandsFull => write!(f, "your hands are full"),
        }
    }
}

struct Game {
    rooms: BTreeMap<&'static str, Room>,
    here: &'static str,
    held: BTreeSet<&'static str>,
}

impl Game {
    const MAX_HELD: usize = 2;

    fn new() -> Self {
        use Direction::*;
        let mut rooms: BTreeMap<&'static str, Room> = BTreeMap::new();
        let doors = [
            ("hall", North, South, "library", None),
            ("hall", East, West, "kitchen", None),
            ("kitchen", South, North, "cellar", Some("lamp")),
            ("library", East, West, "vault", Some("key")),
        ];
        for (from, dir, back, to, key) in doors {
            rooms.entry(from).or_default().exits.insert(dir, Exit { to, key });
            rooms.entry(to).or_default().exits.insert(back, Exit { to: from, key: None });
        }
        for (room, item) in [("hall", "lamp"), ("kitchen", "bread"), ("cellar", "key"), ("vault", "crown")] {
            rooms.entry(room).or_default().items.insert(item);
        }
        Game { rooms, here: "hall", held: BTreeSet::new() }
    }

    fn room(&mut self) -> &mut Room {
        self.rooms.get_mut(self.here).expect("the player is always in a known room")
    }

    fn perform(&mut self, action: &Action) -> Result<String, GameError> {
        match *action {
            Action::Go(dir) => {
                let exit = self.rooms[self.here].exits.get(&dir).ok_or(GameError::NoExit(dir))?;
                if let Some(needs) = exit.key.filter(|key| !self.held.contains(key)) {
                    return Err(GameError::Locked { needs });
                }
                self.here = exit.to;
                Ok(format!("go {dir}"))
            }
            Action::Take(item) => {
                if !self.room().items.contains(item) {
                    return Err(GameError::NotHere(item));
                }
                if self.held.len() == Self::MAX_HELD {
                    return Err(GameError::HandsFull);
                }
                self.room().items.remove(item);
                self.held.insert(item);
                Ok(format!("take {item}"))
            }
            Action::Drop(item) => {
                if !self.held.remove(item) {
                    return Err(GameError::NotHeld(item));
                }
                self.room().items.insert(item);
                Ok(format!("drop {item}"))
            }
        }
    }
}

fn list(items: &BTreeSet<&str>) -> String {
    if items.is_empty() {
        return "nothing".to_string();
    }
    items.iter().copied().collect::<Vec<_>>().join(", ")
}

fn main() {
    use Action::*;
    use Direction::*;

    let script = [
        Go(South), Go(North), Go(East), Go(South), Take("lamp"), Go(East), Take("bread"), Go(South),
        Take("key"), Drop("bread"), Take("key"), Go(North), Go(West), Go(North), Drop("sword"),
        Go(East), Drop("lamp"), Take("crown"),
    ];
    let mut game = Game::new();
    let mut failures = 0;
    for (step, action) in script.iter().enumerate() {
        let outcome = game.perform(action).unwrap_or_else(|error| {
            failures += 1;
            format!("({error})")
        });
        let seen = list(&game.rooms[game.here].items);
        println!("{:>2}. {outcome:<46} {:<8} sees {seen:<13} holds {}", step + 1, game.here, list(&game.held));
    }
    let ending = if game.held.contains("crown") { "You won" } else { "The crown is still out there" };
    println!("{ending}: {} steps, {failures} of them failed.", script.len());
}
