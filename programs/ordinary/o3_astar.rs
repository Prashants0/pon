//! A* on a grid with terrain costs, compared with breadth-first search; the route is drawn on the map.
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::ops::{Add, Index, IndexMut, Sub};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
struct Point {
    x: i32,
    y: i32,
}

impl Add for Point {
    type Output = Point;
    fn add(self, other: Point) -> Point {
        Point { x: self.x + other.x, y: self.y + other.y }
    }
}

impl Sub for Point {
    type Output = Point;
    fn sub(self, other: Point) -> Point {
        Point { x: self.x - other.x, y: self.y - other.y }
    }
}

impl Point {
    const NEIGHBOURS: [Point; 4] = [Point { x: 1, y: 0 }, Point { x: 0, y: 1 }, Point { x: -1, y: 0 }, Point { x: 0, y: -1 }];

    fn manhattan(self, other: Point) -> u32 {
        let d = self - other;
        d.x.unsigned_abs() + d.y.unsigned_abs()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tile {
    Open,
    Wall,
    Mud,
    Water,
}

impl Tile {
    fn cost(self) -> Option<u32> {
        match self {
            Tile::Open => Some(1),
            Tile::Mud => Some(3),
            Tile::Water => Some(7),
            Tile::Wall => None,
        }
    }
}

impl TryFrom<char> for Tile {
    type Error = String;
    fn try_from(c: char) -> Result<Self, Self::Error> {
        Ok(match c {
            '.' | 'S' | 'G' => Tile::Open,
            '#' => Tile::Wall,
            '~' => Tile::Water,
            ':' => Tile::Mud,
            other => return Err(format!("unknown map symbol {other:?}")),
        })
    }
}

struct Grid {
    width: i32,
    height: i32,
    tiles: Vec<Tile>,
    start: Point,
    goal: Point,
}

impl Index<Point> for Grid {
    type Output = Tile;
    fn index(&self, p: Point) -> &Tile {
        &self.tiles[(p.y * self.width + p.x) as usize]
    }
}

impl IndexMut<Point> for Grid {
    fn index_mut(&mut self, p: Point) -> &mut Tile {
        &mut self.tiles[(p.y * self.width + p.x) as usize]
    }
}

#[derive(Debug)]
struct Route {
    cost: u32,
    path: Vec<Point>,
    expanded: usize,
}

impl Grid {
    fn parse(map: &str) -> Result<Grid, String> {
        let rows: Vec<&str> = map.lines().filter(|l| !l.is_empty()).collect();
        let width = rows.first().ok_or("empty map")?.chars().count();
        let (mut start, mut goal) = (None, None);
        let mut tiles = Vec::with_capacity(width * rows.len());
        for (y, row) in rows.iter().enumerate() {
            if row.chars().count() != width {
                return Err(format!("row {y} has {} columns, expected {width}", row.chars().count()));
            }
            for (x, c) in row.chars().enumerate() {
                let here = Point { x: x as i32, y: y as i32 };
                match c {
                    'S' => start = Some(here),
                    'G' => goal = Some(here),
                    _ => {}
                }
                tiles.push(Tile::try_from(c)?);
            }
        }
        Ok(Grid {
            width: width as i32,
            height: rows.len() as i32,
            tiles,
            start: start.ok_or("no start")?,
            goal: goal.ok_or("no goal")?,
        })
    }

    fn contains(&self, p: Point) -> bool {
        (0..self.width).contains(&p.x) && (0..self.height).contains(&p.y)
    }

    fn neighbours(&self, p: Point) -> impl Iterator<Item = (Point, u32)> + '_ {
        Point::NEIGHBOURS
            .iter()
            .map(move |&d| p + d)
            .filter(|&n| self.contains(n))
            .filter_map(|n| self[n].cost().map(|c| (n, c)))
    }

    fn astar(&self, heuristic: impl Fn(Point, Point) -> u32) -> Option<Route> {
        #[derive(PartialEq, Eq, PartialOrd, Ord)]
        struct Candidate {
            estimate: std::cmp::Reverse<u32>,
            cost: u32,
            point: Point,
        }
        let mut best: HashMap<Point, u32> = HashMap::from([(self.start, 0)]);
        let mut came_from: HashMap<Point, Point> = HashMap::new();
        let mut open = BinaryHeap::new();
        open.push(Candidate { estimate: std::cmp::Reverse(heuristic(self.start, self.goal)), cost: 0, point: self.start });
        let mut expanded = 0;
        while let Some(Candidate { cost, point, .. }) = open.pop() {
            if cost > best[&point] {
                continue;
            }
            expanded += 1;
            if point == self.goal {
                let mut path = vec![point];
                let mut at = point;
                while let Some(&previous) = came_from.get(&at) {
                    path.push(previous);
                    at = previous;
                }
                path.reverse();
                return Some(Route { cost, path, expanded });
            }
            for (next, step) in self.neighbours(point) {
                let next_cost = cost + step;
                if best.get(&next).is_none_or(|&old| next_cost < old) {
                    best.insert(next, next_cost);
                    came_from.insert(next, point);
                    open.push(Candidate { estimate: std::cmp::Reverse(next_cost + heuristic(next, self.goal)), cost: next_cost, point: next });
                }
            }
        }
        None
    }

    /// Fewest steps, ignoring terrain cost.
    fn bfs_steps(&self) -> Option<usize> {
        let mut seen = HashSet::from([self.start]);
        let mut queue = VecDeque::from([(self.start, 0)]);
        while let Some((point, steps)) = queue.pop_front() {
            if point == self.goal {
                return Some(steps);
            }
            for (next, _) in self.neighbours(point) {
                if seen.insert(next) {
                    queue.push_back((next, steps + 1));
                }
            }
        }
        None
    }

    fn draw(&self, route: &Route) -> String {
        let on_path: HashSet<Point> = route.path.iter().copied().collect();
        let mut out = String::new();
        for y in 0..self.height {
            for x in 0..self.width {
                let p = Point { x, y };
                out.push(match self[p] {
                    _ if p == self.start => 'S',
                    _ if p == self.goal => 'G',
                    Tile::Wall => '#',
                    tile if on_path.contains(&p) => if tile == Tile::Open { '*' } else { '+' },
                    Tile::Open => ' ',
                    Tile::Mud => ':',
                    Tile::Water => '~',
                });
            }
            out.push('\n');
        }
        out
    }
}

const MAP: &str = "
....................#.........
.S..#######.........#....~~...
....#.....#....::::.#...~~~~..
....#.###.#....::::.#..~~~~~..
....#.#.....########...~~~~...
....#.#####........#....~~....
....#.....#.::::...#......#...
....#####.#.::::...####...#...
..........#.::::.........##.G.
..........#...............#...
";

fn main() {
    let mut grid = Grid::parse(MAP).unwrap();
    println!("{}x{} map, start {:?}, goal {:?}", grid.width, grid.height, grid.start, grid.goal);
    let route = grid.astar(Point::manhattan).expect("the goal can be reached");
    let plain = grid.astar(|_, _| 0).unwrap();
    print!("{}", grid.draw(&route));
    println!("cost {} in {} steps; A* looked at {} tiles, Dijkstra at {}", route.cost, route.path.len() - 1, route.expanded, plain.expanded);
    assert_eq!(route.cost, plain.cost);
    println!("fewest steps without costs: {:?}", grid.bfs_steps());
    let turns = route.path.windows(3).filter(|w| w[1] - w[0] != w[2] - w[1]).count();
    let through: u32 = route.path.iter().skip(1).filter_map(|&p| grid[p].cost()).filter(|&c| c > 1).sum();
    println!("{turns} turns, {through} of the cost on slow ground");

    // Close the gaps and see the route change.
    for (x, y) in [(20, 4), (21, 4), (22, 4)] {
        grid[Point { x, y }] = Tile::Wall;
    }
    match grid.astar(Point::manhattan) {
        Some(r) => println!("after closing the gap: cost {} in {} steps", r.cost, r.path.len() - 1),
        None => println!("after closing the gap: no route"),
    }
    for y in 0..grid.height {
        grid[Point { x: 25, y }] = Tile::Wall;
    }
    println!("after a full wall: {:?}, bfs {:?}", grid.astar(Point::manhattan).map(|r| r.cost), grid.bfs_steps());
    for bad in ["", "S.\n.", "S.X\n..G", "..\n.G", "S."] {
        println!("{bad:?}: {}", Grid::parse(bad).err().unwrap());
    }
}
