use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dir {
    Up,
    Down,
    Idle,
}

#[derive(Debug, Clone)]
struct Request {
    time: u32,
    from: i32,
    to: i32,
    boarded: Option<u32>,
    dropped: Option<u32>,
}

struct Elevator {
    floor: i32,
    dir: Dir,
    targets: BTreeSet<i32>,
    carrying: Vec<usize>,
    moves: u32,
}

impl Elevator {
    fn new(start: i32) -> Self {
        Self {
            floor: start,
            dir: Dir::Idle,
            targets: BTreeSet::new(),
            carrying: Vec::new(),
            moves: 0,
        }
    }

    fn choose_direction(&mut self) {
        if self.targets.is_empty() {
            self.dir = Dir::Idle;
            return;
        }
        let has_above = self.targets.range((self.floor + 1)..).next().is_some();
        let has_below = self.targets.range(..self.floor).next().is_some();
        self.dir = match self.dir {
            Dir::Up => {
                if has_above { Dir::Up } else { Dir::Down }
            }
            Dir::Down => {
                if has_below { Dir::Down } else { Dir::Up }
            }
            Dir::Idle => {
                let nearest = *self
                    .targets
                    .iter()
                    .min_by_key(|&&f| ((f - self.floor).abs(), f))
                    .unwrap();
                if nearest > self.floor { Dir::Up } else { Dir::Down }
            }
        };
    }
}

fn main() {
    let mut reqs = vec![
        Request { time: 0, from: 1, to: 6, boarded: None, dropped: None },
        Request { time: 1, from: 3, to: 8, boarded: None, dropped: None },
        Request { time: 2, from: 7, to: 2, boarded: None, dropped: None },
        Request { time: 4, from: 5, to: 1, boarded: None, dropped: None },
        Request { time: 8, from: 2, to: 9, boarded: None, dropped: None },
    ];
    let mut elev = Elevator::new(1);
    let mut waiting: Vec<usize> = Vec::new();

    for t in 0..=40u32 {
        for (i, r) in reqs.iter().enumerate() {
            if r.time == t {
                waiting.push(i);
                elev.targets.insert(r.from);
            }
        }

        // Drop off passengers at current floor
        let mut still_carrying = Vec::new();
        for idx in elev.carrying.drain(..) {
            if reqs[idx].to == elev.floor {
                reqs[idx].dropped = Some(t);
            } else {
                still_carrying.push(idx);
            }
        }
        elev.carrying = still_carrying;

        // Board waiting passengers at current floor
        let mut still_waiting = Vec::new();
        for idx in waiting.drain(..) {
            if reqs[idx].from == elev.floor {
                reqs[idx].boarded = Some(t);
                elev.targets.insert(reqs[idx].to);
                elev.carrying.push(idx);
            } else {
                still_waiting.push(idx);
            }
        }
        waiting = still_waiting;
        elev.targets.remove(&elev.floor);

        if reqs.iter().all(|r| r.dropped.is_some()) {
            println!("all served at t={t}, total moves={}", elev.moves);
            break;
        }

        elev.choose_direction();
        match elev.dir {
            Dir::Up => {
                elev.floor += 1;
                elev.moves += 1;
            }
            Dir::Down => {
                elev.floor -= 1;
                elev.moves += 1;
            }
            Dir::Idle => {}
        }
    }

    for (i, r) in reqs.iter().enumerate() {
        let wait = r.boarded.unwrap() - r.time;
        let ride = r.dropped.unwrap() - r.boarded.unwrap();
        println!("req#{i}: {}->{} wait={wait} ride={ride}", r.from, r.to);
    }
}
