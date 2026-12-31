// Cheapest ways over a map of land, for travellers who pay differently for the same ground.
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::fmt::Debug;
use std::hash::Hash;
use std::ops::Add;

trait Graph {
    type Node: Copy + Eq + Hash + Debug;
    type Cost: Copy + Ord + Add<Output = Self::Cost> + Default + Debug;
    fn edges(&self, from: Self::Node) -> impl Iterator<Item = (Self::Node, Self::Cost)> + '_;
    /// Never more than the real cost to the goal; zero where nothing better is known.
    fn at_least(&self, _from: Self::Node, _goal: Self::Node) -> Self::Cost {
        Self::Cost::default()
    }
}

#[derive(Debug, PartialEq)]
struct Found<N, C> {
    cost: C,
    path: Vec<N>,
    looked_at: usize,
}

fn cheapest<G: Graph>(graph: &G, start: G::Node, goal: G::Node) -> Option<Found<G::Node, G::Cost>> {
    let mut best: HashMap<G::Node, (G::Cost, Option<G::Node>)> = HashMap::from([(start, (G::Cost::default(), None))]);
    // The counter keeps the order of equal costs the same on every run.
    let mut queue = BinaryHeap::from([Reverse((graph.at_least(start, goal), 0usize, G::Cost::default(), 0usize))]);
    let mut nodes = vec![start];
    let mut looked_at = 0;
    while let Some(Reverse((_, _, cost, index))) = queue.pop() {
        let node = nodes[index];
        if best[&node].0 < cost {
            continue;
        }
        looked_at += 1;
        if node == goal {
            let mut path = vec![goal];
            while let Some(&(_, Some(before))) = best.get(path.last()?) {
                path.push(before);
            }
            path.reverse();
            return Some(Found { cost, path, looked_at });
        }
        for (next, step) in graph.edges(node) {
            let new = cost + step;
            if best.get(&next).is_none_or(|&(old, _)| new < old) {
                best.insert(next, (new, Some(node)));
                nodes.push(next);
                queue.push(Reverse((new + graph.at_least(next, goal), nodes.len(), new, nodes.len() - 1)));
            }
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ground {
    Road,
    Grass,
    Forest,
    Water,
    Rock,
}

trait Traveller {
    fn cost(&self, ground: Ground) -> Option<u32>;
    fn diagonal(&self) -> bool {
        false
    }
}

struct Walker;
struct Boat;
struct Goat;
struct Cart<'a> {
    closed: &'a [(usize, usize)],
}

impl Traveller for Walker {
    fn cost(&self, ground: Ground) -> Option<u32> {
        match ground {
            Ground::Road => Some(1),
            Ground::Grass => Some(2),
            Ground::Forest => Some(5),
            Ground::Water | Ground::Rock => None,
        }
    }
}
impl Traveller for Boat {
    fn cost(&self, ground: Ground) -> Option<u32> {
        (ground == Ground::Water).then_some(1)
    }
    fn diagonal(&self) -> bool {
        true
    }
}
impl Traveller for Goat {
    fn cost(&self, ground: Ground) -> Option<u32> {
        Some(match ground {
            Ground::Water => return None,
            Ground::Rock => 2,
            Ground::Forest => 3,
            _ => 4,
        })
    }
    fn diagonal(&self) -> bool {
        true
    }
}
impl Traveller for Cart<'_> {
    fn cost(&self, ground: Ground) -> Option<u32> {
        (ground == Ground::Road).then_some(1)
    }
}

struct Land {
    cells: Vec<Vec<Ground>>,
}

impl Land {
    fn parse(text: &str) -> Result<Land, String> {
        let cells = text.lines().enumerate().map(|(y, line)| line.chars().enumerate().map(|(x, c)| match c {
            '=' => Ok(Ground::Road),
            '.' => Ok(Ground::Grass),
            'T' => Ok(Ground::Forest),
            '~' => Ok(Ground::Water),
            '^' => Ok(Ground::Rock),
            other => Err(format!("{other:?} at {x},{y} is no ground")),
        }).collect()).collect::<Result<Vec<Vec<Ground>>, String>>()?;
        match cells.iter().map(Vec::len).collect::<Vec<_>>().as_slice() {
            [] => Err("no land".to_string()),
            [first, rest @ ..] if rest.iter().any(|w| w != first) => Err("lines of different length".to_string()),
            _ => Ok(Land { cells }),
        }
    }
    fn at(&self, (x, y): (usize, usize)) -> Option<Ground> {
        self.cells.get(y)?.get(x).copied()
    }
}

struct Trip<'a, T: ?Sized> {
    land: &'a Land,
    who: &'a T,
    closed: &'a [(usize, usize)],
    guess: bool,
}

impl<T: Traveller + ?Sized> Graph for Trip<'_, T> {
    type Node = (usize, usize);
    type Cost = u32;
    fn edges(&self, (x, y): (usize, usize)) -> impl Iterator<Item = ((usize, usize), u32)> + '_ {
        const STEPS: [(isize, isize); 8] = [(0, -1), (1, 0), (0, 1), (-1, 0), (1, -1), (1, 1), (-1, 1), (-1, -1)];
        STEPS[..if self.who.diagonal() { 8 } else { 4 }].iter().filter_map(move |&(dx, dy)| {
            let next = (x.checked_add_signed(dx)?, y.checked_add_signed(dy)?);
            if self.closed.contains(&next) {
                return None;
            }
            Some((next, self.who.cost(self.land.at(next)?)?))
        })
    }
    fn at_least(&self, from: (usize, usize), goal: (usize, usize)) -> u32 {
        if !self.guess {
            return 0;
        }
        let (dx, dy) = (from.0.abs_diff(goal.0) as u32, from.1.abs_diff(goal.1) as u32);
        if self.who.diagonal() { dx.max(dy) } else { dx + dy }
    }
}

/// A graph given by name, to show that the search is not only for maps.
struct Flights(Vec<(&'static str, &'static str, u64)>);

impl Graph for Flights {
    type Node = &'static str;
    type Cost = u64;
    fn edges(&self, from: &'static str) -> impl Iterator<Item = (&'static str, u64)> + '_ {
        self.0.iter().filter(move |(a, _, _)| *a == from).map(|&(_, to, price)| (to, price))
    }
}

fn draw(land: &Land, path: &[(usize, usize)]) -> String {
    land.cells.iter().enumerate().map(|(y, row)| row.iter().enumerate().map(|(x, g)| match (path.iter().position(|p| *p == (x, y)), g) {
        (Some(0), _) => 'A',
        (Some(i), _) if i + 1 == path.len() => 'B',
        (Some(_), _) => 'o',
        (None, Ground::Road) => '=',
        (None, Ground::Grass) => '.',
        (None, Ground::Forest) => 'T',
        (None, Ground::Water) => '~',
        (None, Ground::Rock) => '^',
    }).collect::<String>()).collect::<Vec<_>>().join("\n")
}

fn main() {
    let land = Land::parse("\
.....TTTT....~~~....\n\
.====TTTT....~~~..^.\n\
.=...TT......~~~.^^.\n\
.=...TT..=======.^^.\n\
.=.......=...~~~....\n\
.=========...~~~....\n\
.....^^......~~~....\n\
.....^^^.....~~~~~~~").unwrap();
    let closed = [(9, 4)];
    let cart = Cart { closed: &closed };
    let travellers: [(&str, &dyn Traveller, &[(usize, usize)]); 5] = [("walker", &Walker, &[]), ("goat", &Goat, &[]), ("cart", &cart, &[]), ("cart, road closed", &cart, cart.closed), ("boat", &Boat, &[])];
    for (name, who, closed) in travellers {
        for (from, to) in [((0, 0), (19, 0)), ((1, 1), (15, 3)), ((13, 0), (19, 7))] {
            let plain = cheapest(&Trip { land: &land, who, closed, guess: false }, from, to);
            let guided = cheapest(&Trip { land: &land, who, closed, guess: true }, from, to);
            match (&plain, &guided) {
                (Some(p), Some(g)) => {
                    assert_eq!(p.cost, g.cost);
                    println!("{name}: {from:?} to {to:?} costs {} in {} steps; looked at {} places, {} with a guess", p.cost, p.path.len() - 1, p.looked_at, g.looked_at);
                    if from == (0, 0) {
                        println!("{}", draw(&land, &g.path));
                    }
                }
                (None, None) => println!("{name}: no way from {from:?} to {to:?}"),
                other => println!("{name}: the two searches differ: {other:?}"),
            }
        }
    }
    let flights = Flights(vec![("OSL", "CPH", 90), ("CPH", "BER", 70), ("OSL", "BER", 180), ("BER", "ROM", 110), ("CPH", "ROM", 200), ("ROM", "ATH", 95), ("BER", "ATH", 230), ("ATH", "OSL", 400), ("LIS", "ROM", 150)]);
    for (from, to) in [("OSL", "ATH"), ("OSL", "ROM"), ("ATH", "BER"), ("ROM", "ROM"), ("OSL", "LIS")] {
        match cheapest(&flights, from, to) {
            Some(Found { cost, path, looked_at }) => println!("{from} to {to}: {cost} by {} ({looked_at} looked at)", path.join(" > ")),
            None => println!("{from} to {to}: no flights"),
        }
    }
    println!("{:?} {:?} {:?}", Land::parse("..\n.x").err(), Land::parse("").err(), Land::parse("...\n..").err());
}
