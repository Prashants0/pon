//! A generational arena (slot map) and a doubly linked list built on it, with unit tests.
use std::fmt::Debug;
use std::ops::{Index, IndexMut};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    index: u32,
    generation: u32,
}

#[derive(Debug)]
enum Slot<T> {
    Occupied { generation: u32, value: T },
    Free { generation: u32, next_free: Option<u32> },
}

#[derive(Debug)]
pub struct Arena<T> {
    slots: Vec<Slot<T>>,
    free_head: Option<u32>,
    len: usize,
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Arena { slots: Vec::new(), free_head: None, len: 0 }
    }
}

impl<T> Arena<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    pub fn insert(&mut self, value: T) -> Key {
        self.len += 1;
        match self.free_head {
            Some(index) => {
                let Slot::Free { generation, next_free } = self.slots[index as usize] else {
                    unreachable!("the free list only holds free slots")
                };
                self.free_head = next_free;
                self.slots[index as usize] = Slot::Occupied { generation, value };
                Key { index, generation }
            }
            None => {
                self.slots.push(Slot::Occupied { generation: 0, value });
                Key { index: self.slots.len() as u32 - 1, generation: 0 }
            }
        }
    }

    pub fn contains(&self, key: Key) -> bool {
        self.get(key).is_some()
    }

    pub fn get(&self, key: Key) -> Option<&T> {
        match self.slots.get(key.index as usize)? {
            Slot::Occupied { generation, value } if *generation == key.generation => Some(value),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, key: Key) -> Option<&mut T> {
        match self.slots.get_mut(key.index as usize)? {
            Slot::Occupied { generation, value } if *generation == key.generation => Some(value),
            _ => None,
        }
    }

    pub fn remove(&mut self, key: Key) -> Option<T> {
        if !self.contains(key) {
            return None;
        }
        let free = Slot::Free { generation: key.generation.wrapping_add(1), next_free: self.free_head };
        let old = std::mem::replace(&mut self.slots[key.index as usize], free);
        self.free_head = Some(key.index);
        self.len -= 1;
        match old {
            Slot::Occupied { value, .. } => Some(value),
            Slot::Free { .. } => unreachable!(),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (Key, &T)> {
        self.slots.iter().enumerate().filter_map(|(index, slot)| match slot {
            Slot::Occupied { generation, value } => Some((Key { index: index as u32, generation: *generation }, value)),
            Slot::Free { .. } => None,
        })
    }

    pub fn retain(&mut self, mut keep: impl FnMut(Key, &mut T) -> bool) {
        let keys: Vec<Key> = self.iter().map(|(key, _)| key).collect();
        for key in keys {
            if !keep(key, self.get_mut(key).unwrap()) {
                self.remove(key);
            }
        }
    }
}

impl<T> Index<Key> for Arena<T> {
    type Output = T;
    fn index(&self, key: Key) -> &T {
        self.get(key).expect("no value for this key; was it removed?")
    }
}

impl<T> IndexMut<Key> for Arena<T> {
    fn index_mut(&mut self, key: Key) -> &mut T {
        self.get_mut(key).expect("no value for this key; was it removed?")
    }
}

struct Node<T> {
    value: T,
    previous: Option<Key>,
    next: Option<Key>,
}

/// A doubly linked list without `unsafe`: the links are keys into an arena.
pub struct LinkedList<T> {
    nodes: Arena<Node<T>>,
    head: Option<Key>,
    tail: Option<Key>,
}

impl<T> LinkedList<T> {
    pub fn new() -> Self {
        LinkedList { nodes: Arena::new(), head: None, tail: None }
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn push_back(&mut self, value: T) -> Key {
        let key = self.nodes.insert(Node { value, previous: self.tail, next: None });
        match self.tail.replace(key) {
            Some(old_tail) => self.nodes[old_tail].next = Some(key),
            None => self.head = Some(key),
        }
        key
    }

    pub fn push_front(&mut self, value: T) -> Key {
        let key = self.nodes.insert(Node { value, previous: None, next: self.head });
        match self.head.replace(key) {
            Some(old_head) => self.nodes[old_head].previous = Some(key),
            None => self.tail = Some(key),
        }
        key
    }

    pub fn insert_after(&mut self, anchor: Key, value: T) -> Option<Key> {
        let next = self.nodes.get(anchor)?.next;
        let key = self.nodes.insert(Node { value, previous: Some(anchor), next });
        self.nodes[anchor].next = Some(key);
        match next {
            Some(next) => self.nodes[next].previous = Some(key),
            None => self.tail = Some(key),
        }
        Some(key)
    }

    /// Unlinks in constant time, from anywhere in the list.
    pub fn remove(&mut self, key: Key) -> Option<T> {
        let Node { value, previous, next } = self.nodes.remove(key)?;
        match previous {
            Some(previous) => self.nodes[previous].next = next,
            None => self.head = next,
        }
        match next {
            Some(next) => self.nodes[next].previous = previous,
            None => self.tail = previous,
        }
        Some(value)
    }

    pub fn move_to_front(&mut self, key: Key) -> bool {
        if self.head == Some(key) {
            return true;
        }
        let Some(value) = self.remove(key) else { return false };
        // The slot that was just freed is reused, but with a new generation.
        self.push_front(value);
        true
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> + '_ {
        std::iter::successors(self.head, |&key| self.nodes[key].next).map(|key| &self.nodes[key].value)
    }

    pub fn iter_back(&self) -> impl Iterator<Item = &T> + '_ {
        std::iter::successors(self.tail, |&key| self.nodes[key].previous).map(|key| &self.nodes[key].value)
    }
}

fn describe<T: Debug>(list: &LinkedList<T>) -> String {
    format!("{:?} / back {:?}", list.iter().collect::<Vec<_>>(), list.iter_back().collect::<Vec<_>>())
}

fn main() {
    let mut arena = Arena::new();
    let a = arena.insert("alpha");
    let b = arena.insert("beta");
    let c = arena.insert("gamma");
    println!("{a:?} {b:?} {c:?}; len {}", arena.len());
    println!("remove b: {:?}; again: {:?}; get b: {:?}", arena.remove(b), arena.remove(b), arena.get(b));
    let d = arena.insert("delta");
    println!("delta reuses the slot: {d:?}; the old key still fails: {}; capacity {}", !arena.contains(b), arena.capacity());
    arena[a] = "ALPHA";
    println!("{:?}", arena.iter().map(|(key, value)| format!("{}@{}:{value}", key.index, key.generation)).collect::<Vec<_>>());
    let mut numbers = Arena::new();
    let keys: Vec<Key> = (0..20).map(|n| numbers.insert(n * n)).collect();
    numbers.retain(|_, n| {
        *n += 1;
        *n % 3 != 2
    });
    println!("{} of 20 kept: {:?}", numbers.len(), numbers.iter().map(|(_, n)| *n).collect::<Vec<_>>());
    let alive = keys.iter().filter(|&&k| numbers.contains(k)).count();
    let refilled: Vec<u32> = (0..5).map(|n| numbers.insert(n).index).collect();
    println!("{alive} old keys still valid; new values went to slots {refilled:?}; capacity {}", numbers.capacity());

    let mut list = LinkedList::new();
    let keys: Vec<Key> = "one two three four five".split(' ').map(|w| list.push_back(w)).collect();
    list.push_front("zero");
    println!("{}", describe(&list));
    list.remove(keys[2]);
    list.insert_after(keys[0], "one and a half");
    list.move_to_front(keys[4]);
    println!("{}", describe(&list));
    println!("moving again with the old key: {}; removing with it: {:?}", list.move_to_front(keys[4]), list.remove(keys[4]));
    while let Some(head) = list.head {
        let value = list.remove(head).unwrap();
        print!("{value}{}", if list.len() > 0 { ", " } else { "\n" });
    }
    println!("empty: {} {:?} {:?}", list.len(), list.head, list.tail);
    let stale = arena[b];
    println!("not reached: {stale}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(n: usize) -> (Arena<usize>, Vec<Key>) {
        let mut arena = Arena::new();
        let keys = (0..n).map(|i| arena.insert(i)).collect();
        (arena, keys)
    }

    #[test]
    fn insert_and_get() {
        let (arena, keys) = filled(10);
        assert_eq!(arena.len(), 10);
        for (i, key) in keys.iter().enumerate() {
            assert_eq!(arena.get(*key), Some(&i));
        }
    }

    #[test]
    fn stale_keys_do_not_see_new_values() {
        let (mut arena, keys) = filled(3);
        assert_eq!(arena.remove(keys[1]), Some(1));
        let new = arena.insert(99);
        assert_eq!(new.index, keys[1].index);
        assert_ne!(new, keys[1]);
        assert_eq!(arena.get(keys[1]), None);
        assert_eq!(arena[new], 99);
    }

    #[test]
    fn free_slots_are_reused_last_in_first_out() {
        let (mut arena, keys) = filled(5);
        for &key in &keys[1..4] {
            arena.remove(key);
        }
        let order: Vec<u32> = (0..3).map(|_| arena.insert(0).index).collect();
        assert_eq!(order, [3, 2, 1]);
        assert_eq!(arena.capacity(), 5);
        assert!(!arena.is_empty());
    }

    #[test]
    #[should_panic(expected = "was it removed?")]
    fn indexing_a_removed_key_panics() {
        let (mut arena, keys) = filled(2);
        arena.remove(keys[0]);
        let _ = arena[keys[0]];
    }

    #[test]
    fn list_keeps_both_directions_in_step() {
        let mut list = LinkedList::new();
        let keys: Vec<Key> = (0..50).map(|i| list.push_back(i)).collect();
        for key in keys.iter().step_by(3) {
            list.remove(*key);
        }
        let forward: Vec<i32> = list.iter().copied().collect();
        let mut backward: Vec<i32> = list.iter_back().copied().collect();
        backward.reverse();
        assert_eq!(forward, backward);
        assert_eq!(forward.len(), list.len());
        assert!(forward.iter().all(|n| n % 3 != 0));
    }

    #[test]
    fn move_to_front_of_single_element() -> Result<(), String> {
        let mut list = LinkedList::new();
        let only = list.push_back('x');
        if !list.move_to_front(only) {
            return Err("the head could not be moved".into());
        }
        assert_eq!(list.iter().collect::<String>(), "x");
        Ok(())
    }

    #[test]
    #[ignore = "slow; shows that generations wrap around"]
    fn generations_wrap() {
        let mut arena = Arena::new();
        let mut key = arena.insert(0u8);
        for _ in 0..70_000 {
            arena.remove(key);
            key = arena.insert(0);
        }
        assert_eq!(key.generation, 70_000);
    }
}
