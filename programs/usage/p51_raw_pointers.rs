// A fixed store of nodes, linked by raw pointers, and what one can do with an address.
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashSet};
use std::ptr;

struct Node { value: i64, next: *mut Node }

struct Store { nodes: [Node; 8], used: usize, head: *mut Node }

impl Store {
    fn new() -> Self {
        Store { nodes: std::array::from_fn(|_| Node { value: 0, next: ptr::null_mut() }), used: 0, head: ptr::null_mut() }
    }
    fn push(&mut self, value: i64) -> *mut Node {
        let at: *mut Node = &mut self.nodes[self.used];
        self.used += 1;
        unsafe {
            (*at).value = value;
            (*at).next = self.head;
        }
        self.head = at;
        at
    }
    fn reverse(&mut self) {
        let mut done: *mut Node = ptr::null_mut();
        let mut at = self.head;
        while !at.is_null() {
            let next = unsafe { (*at).next };
            unsafe { (*at).next = done };
            done = at;
            at = next;
        }
        self.head = done;
    }
    fn sum(&self) -> i64 {
        let (mut sum, mut at) = (0, self.head as *const Node);
        while at != ptr::null() {
            sum = sum * 10 + unsafe { (*at).value };
            at = unsafe { (*at).next };
        }
        sum
    }
}

fn add(x: &mut i32, n: i32) -> *const i32 {
    let p = x as *mut _;
    unsafe { *p += n };
    p
}

fn main() {
    let mut store = Store::new();
    let first = store.push(1);
    let second = store.push(2);
    store.push(3);
    println!("{} {}", store.sum(), first == second);
    store.reverse();
    println!("{}", store.sum());

    let mut x = 5;
    let p = add(&mut x, 3);
    println!("{} {}", unsafe { *p }, p == &x);

    // Addresses as numbers, and the way back.
    let numbers = [10u32, 20, 30, 40];
    let start = &numbers as *const u32;
    let third = (start as usize + 2 * 4) as *const u32;
    println!("{} {}", unsafe { *third }, third as usize - start as usize);
    println!("{:?} {:p} {:?}", ptr::null::<u8>(), 0x2a as *const u8, 4096usize as *mut i64);
    println!("[{:>8p}] [{:#010p}] [{:<8?}]", 0x2a as *const u8, 0x2a as *const u8, 0x2a as *const u8);

    // Pointers have an order, and can be in sets.
    println!("{} {:?} {:?}", start < third, third.cmp(&start), start.partial_cmp(&start) == Some(Ordering::Equal));
    let sorted: BTreeSet<*const u32> = [third, start, third].into_iter().collect();
    println!("{:?}", sorted.iter().map(|&p| unsafe { *p }).collect::<Vec<_>>());
    let set: HashSet<*mut Node> = [first, second, first].into_iter().collect();
    println!("{} {}", set.len(), set.contains(&second));
}
