#[derive(Debug, Clone, PartialEq, Eq)]
struct Task {
    priority: u32,
    seq: u32,
    name: String,
}

impl Ord for Task {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.priority.cmp(&other.priority).then_with(|| self.seq.cmp(&other.seq))
    }
}

impl PartialOrd for Task {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

struct MinHeap<T: Ord> {
    data: Vec<T>,
}

impl<T: Ord> MinHeap<T> {
    fn new() -> Self {
        Self { data: Vec::new() }
    }

    fn from_vec(mut data: Vec<T>) -> Self {
        let n = data.len();
        let mut h = Self { data };
        for i in (0..n / 2).rev() {
            h.sift_down(i);
        }
        h
    }

    fn push(&mut self, item: T) {
        self.data.push(item);
        let idx = self.data.len() - 1;
        self.sift_up(idx);
    }

    fn pop(&mut self) -> Option<T> {
        if self.data.is_empty() {
            return None;
        }
        let last = self.data.len() - 1;
        self.data.swap(0, last);
        let min = self.data.pop();
        if !self.data.is_empty() {
            self.sift_down(0);
        }
        min
    }

    fn peek(&self) -> Option<&T> {
        self.data.first()
    }

    fn sift_up(&mut self, mut i: usize) {
        while i > 0 {
            let parent = (i - 1) / 2;
            if self.data[i] < self.data[parent] {
                self.data.swap(i, parent);
                i = parent;
            } else {
                break;
            }
        }
    }

    fn sift_down(&mut self, mut i: usize) {
        let n = self.data.len();
        loop {
            let left = 2 * i + 1;
            let right = 2 * i + 2;
            let mut smallest = i;
            if left < n && self.data[left] < self.data[smallest] {
                smallest = left;
            }
            if right < n && self.data[right] < self.data[smallest] {
                smallest = right;
            }
            if smallest != i {
                self.data.swap(i, smallest);
                i = smallest;
            } else {
                break;
            }
        }
    }

    fn into_sorted_vec(mut self) -> Vec<T> {
        let mut out = Vec::with_capacity(self.data.len());
        while let Some(v) = self.pop() {
            out.push(v);
        }
        out
    }
}

fn main() {
    let mut heap = MinHeap::new();
    let tasks = [
        (3, 1, "index"),
        (1, 2, "auth"),
        (2, 3, "cache"),
        (1, 4, "health"),
        (5, 5, "report"),
        (2, 6, "metrics"),
    ];
    for (p, s, name) in tasks {
        heap.push(Task { priority: p, seq: s, name: name.to_string() });
    }
    println!("top = {}", heap.peek().unwrap().name);
    for t in heap.into_sorted_vec() {
        println!("  p={} #{}: {}", t.priority, t.seq, t.name);
    }

    let nums = MinHeap::from_vec(vec![42, 7, 19, 3, 88, 12, 3, 55]);
    println!("sorted nums = {:?}", nums.into_sorted_vec());
}
