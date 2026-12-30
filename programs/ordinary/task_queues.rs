use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet, VecDeque};
use std::collections::{binary_heap, btree_map, btree_set, hash_map, hash_set};
use std::io::{BufRead, Read, Write};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Job {
    id: u32,
    priority: u32,
    cost: u32,
}

fn rebalance_buckets(buckets: &mut HashMap<String, i32>, from: &str, to: &str, delta: i32) {
    let [a, b] = buckets.get_disjoint_mut([from, to]);
    if let (Some(src), Some(dst)) = (a, b) {
        let moved = (*src).min(delta);
        *src -= moved;
        *dst += moved;
    }
}

fn main() {
    // 1. HashMap get_disjoint_mut + extract_if + HashSet extract_if
    let mut budgets = HashMap::from([
        (String::from("web"), 120),
        (String::from("batch"), 40),
        (String::from("ml"), 15),
        (String::from("idle"), 0),
    ]);
    rebalance_buckets(&mut budgets, "web", "batch", 35);
    rebalance_buckets(&mut budgets, "web", "missing", 10);
    let low_it: hash_map::ExtractIf<'_, String, i32, _> = budgets.extract_if(|_, v| *v < 20);
    let mut low: Vec<(String, i32)> = low_it.collect();
    low.sort();
    let mut kept: Vec<(String, i32)> = budgets.into_iter().collect();
    kept.sort();
    println!("low={low:?} kept={kept:?}");

    let mut active_ids: HashSet<u32> = (1..=10).collect();
    let evens_it: hash_set::ExtractIf<'_, u32, _> = active_ids.extract_if(|id| id % 2 == 0);
    let mut evens: Vec<u32> = evens_it.collect();
    evens.sort();
    let mut odds: Vec<u32> = active_ids.into_iter().collect();
    odds.sort();
    println!("evens={evens:?} odds={odds:?}");

    // 2. BTreeMap + BTreeSet extract_if and Range<&T>
    let mut schedule: BTreeMap<u32, Job> = (1..=25)
        .map(|i| {
            (
                i * 10,
                Job {
                    id: i,
                    priority: (i * 7) % 11,
                    cost: i * 3,
                },
            )
        })
        .collect();
    let window_start = 60u32;
    let window_end = 180u32;
    let preview: Vec<u32> = schedule
        .range(&window_start..&window_end)
        .map(|(t, _)| *t)
        .collect();
    let urgent_it: btree_map::ExtractIf<'_, u32, Job, _, _> =
        schedule.extract_if(50..=200, |_, job| {
            job.cost += 1;
            job.priority >= 6
        });
    let urgent: Vec<(u32, u32)> = urgent_it.map(|(t, j)| (t, j.id)).collect();
    println!(
        "preview={} urgent={urgent:?} remaining={}",
        preview.len(),
        schedule.len()
    );

    let mut tags: BTreeSet<String> = [
        "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let lo = String::from("beta");
    let hi = String::from("gamma");
    let hi_end = String::from("zeta");
    let mid_range: Vec<String> = tags.range::<String, _>(&lo..&hi).cloned().collect();
    let removed_tags_it: btree_set::ExtractIf<'_, String, _, _> =
        tags.extract_if(&lo..=&hi_end, |s| s.len() >= 5);
    let removed_tags: Vec<String> = removed_tags_it.collect();
    println!("mid={mid_range:?} removed={removed_tags:?} left={tags:?}");

    // 3. VecDeque search/pop_if/push_*_mut/insert_mut + Read/BufRead/Write
    let mut queue: VecDeque<Job> = VecDeque::with_capacity(4);
    for id in [10u32, 20, 30, 40, 50] {
        let j = queue.push_back_mut(Job {
            id,
            priority: id / 10,
            cost: id * 2,
        });
        j.cost += 5;
    }
    let front_job = queue.push_front_mut(Job {
        id: 5,
        priority: 0,
        cost: 10,
    });
    front_job.priority = 1;
    let mid_job = queue.insert_mut(3, Job {
        id: 25,
        priority: 2,
        cost: 50,
    });
    mid_job.cost += 1;

    let found = queue.binary_search_by_key(&25, |j| j.id);
    let missing = queue.binary_search_by_key(&27, |j| j.id);
    let split = queue.partition_point(|j| j.id < 30);
    let p1 = queue.pop_front_if(|j| j.id < 10).map(|j| j.id);
    let p2 = queue.pop_front_if(|j| j.id < 10).map(|j| j.id);
    let b1 = queue.pop_back_if(|j| j.id >= 50).map(|j| j.id);
    println!("search={found:?}/{missing:?} split={split} pop={p1:?}/{p2:?}/{b1:?} len={}", queue.len());

    let mut wire: VecDeque<u8> = VecDeque::with_capacity(8);
    wire.write_all(b"GET /status\n").unwrap();
    let mut first_line = String::new();
    wire.read_line(&mut first_line).unwrap();
    wire.write_all(b"BODY:12345").unwrap();
    let mut body = Vec::new();
    wire.read_to_end(&mut body).unwrap();
    println!("wire={first_line:?} body={}", String::from_utf8(body).unwrap());

    // 4. BinaryHeap submodule iterators
    let mut heap = BinaryHeap::from([4, 1, 9, 2, 7]);
    let hi: binary_heap::Iter<'_, i32> = heap.iter();
    let sum: i32 = hi.copied().sum();
    let hd = heap.drain();
    let drained_count = hd.len();
    let hii: binary_heap::IntoIter<i32> = BinaryHeap::from([3, 8]).into_iter();
    println!("heap sum={sum} drained={drained_count} into_len={}", hii.len());
}
